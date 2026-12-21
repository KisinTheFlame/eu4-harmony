//! Three-slot immutable publication ring, pure-read demand table, and hover
//! root pinning.
//!
//! At any moment the ring keeps at most:
//! - one `in_use` publication pinned for the GUI thread's active pass,
//! - one `pickup` publication awaiting GUI acquisition, and
//! - one `building` publication being populated by the simulation thread.
//!
//! Total `Publication` allocations across the ring never exceed three, and all
//! external reads go exclusively through [`PublicationLease`] so dropping a
//! reader always runs under the mailbox lock and wakes waiting simulation work.

use super::types::{
    BindingEpoch, BindingLifetime, CapacityError, DemandError, DemandKey, DemandOutcome, DemandQuery, DemandReplaceScope, DemandRequest, DemandWriteError,
    HoverTargetId, IntentSerial, Publication, PublicationBuilder, PublicationRoot, PublicationSeq, Revision, WorldContext, MAX_DEMAND_ENTRIES,
};
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// Strict upper bound on simultaneous publication slots (`in_use`, `pickup`, `building`).
pub const MAX_PUBLICATION_SLOTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SlotIndex(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PinnedHoverItem {
    pub event_id: u64,
    pub target: HoverTargetId,
    pub binding: BindingLifetime,
    pub event_acknowledged: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RootPin {
    root_acquired: bool,
    items: Vec<PinnedHoverItem>,
}

impl RootPin {
    fn new(items: Vec<PinnedHoverItem>) -> Option<Self> {
        (!items.is_empty()).then_some(Self { root_acquired: false, items })
    }

    fn is_active(&self) -> bool {
        self.items.iter().any(|item| !self.root_acquired || !item.event_acknowledged)
    }

    fn mark_root_acquired(&mut self) -> bool {
        self.root_acquired = true;
        !self.is_active()
    }

    fn acknowledge_events(&mut self, event_ids: &[u64]) -> bool {
        for item in &mut self.items {
            if event_ids.contains(&item.event_id) {
                item.event_acknowledged = true;
            }
        }
        !self.is_active()
    }

    fn invalidate_target(&mut self, target: HoverTargetId) -> bool {
        self.items.retain(|item| item.target != target);
        !self.is_active()
    }

    fn invalidate_binding(&mut self, binding: BindingLifetime) -> bool {
        self.items.retain(|item| item.binding != binding);
        !self.is_active()
    }
}

enum PhysicalSlot {
    /// No allocation held.
    Empty,
    /// Recycled heap buffer available for the next build without allocating.
    Free(Box<Publication>),
    /// Checked out by the simulation thread outside the mailbox lock.
    Building { epoch: BindingEpoch, sequence: PublicationSeq },
    /// Completed immutable publication.
    Published { epoch: BindingEpoch, data: Arc<Publication>, leases: usize, in_use: bool, pickup: bool, revoked: bool, pin: Option<RootPin> },
}

impl PhysicalSlot {
    fn recycle(mut buffer: Box<Publication>) -> Self {
        buffer.recycle();
        Self::Free(buffer)
    }

    fn matches_build(&self, epoch: BindingEpoch, sequence: PublicationSeq) -> bool {
        matches!(self, Self::Building { epoch: e, sequence: s } if *e == epoch && *s == sequence)
    }

    fn is_building(&self) -> bool {
        matches!(self, Self::Building { .. })
    }

    fn is_in_use(&self) -> bool {
        matches!(self, Self::Published { in_use: true, .. })
    }

    fn is_pickup(&self) -> bool {
        matches!(self, Self::Published { pickup: true, .. })
    }

    fn is_pinned_pickup(&self) -> bool {
        matches!(self, Self::Published { pickup: true, pin: Some(pin), .. } if pin.is_active())
    }
}

/// Buffer held exclusively while building a publication outside the mailbox lock.
///
/// The executor tracks the checked-out `(SlotIndex, BindingEpoch, PublicationSeq)` on the
/// active task so even if the caller drops `CheckedOutBuild` without returning
/// it in `SimulationCompletion`, the `Building` slot is rolled back cleanly.
pub struct CheckedOutBuild {
    pub(crate) slot: SlotIndex,
    pub(crate) epoch: BindingEpoch,
    pub(crate) sequence: PublicationSeq,
    pub(crate) demand_generation: u64,
    pub(crate) buffer: Box<Publication>,
}

impl CheckedOutBuild {
    pub fn root(&self) -> PublicationRoot {
        self.buffer.root()
    }

    pub fn sequence(&self) -> PublicationSeq {
        self.sequence
    }

    pub fn builder(&mut self) -> PublicationBuilder<'_> {
        PublicationBuilder::wrap(&mut self.buffer)
    }
}

pub(crate) struct AcquiredSlot {
    pub slot: SlotIndex,
    pub epoch: BindingEpoch,
    pub data: Arc<Publication>,
    pub opened_build_space: bool,
}

pub(crate) struct DemandEvaluation {
    pub outcome: DemandOutcome,
    pub wake_worker: bool,
}

pub(crate) struct DemandSnapshot {
    pub generation: u64,
    pub queries: Vec<DemandQuery>,
}

/// Tracked pure-read demand entry inside [`DemandTable`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TrackedDemand {
    defined_at_generation: u64,
    pub key: DemandKey,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
    pub captured: bool,
}

/// Bounded pure-read demand table keyed by `(DemandScope, PureOperation)`.
#[derive(Default)]
pub(crate) struct DemandTable {
    entries: Vec<TrackedDemand>,
    generation: u64,
    dirty: bool,
}

impl DemandTable {
    pub const fn new() -> Self {
        Self { entries: Vec::new(), generation: 0, dirty: false }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn demand_count(&self) -> usize {
        self.entries.len()
    }

    /// Replaces the targeted slice (`All`, `Scope`, or `Binding`) of desired
    /// pure reads while preserving and merging uncaptured reads from other
    /// scopes/bindings.
    ///
    /// When `preserve_replaced_uncaptured` is true (only for `ReplaceScope::All`
    /// while all three ring slots are saturated with zero free build slots),
    /// uncaptured entries are merged so saturating ring pressure cannot drop an
    /// earlier uncaptured pure demand before capture.
    pub fn apply(
        &mut self,
        request: DemandRequest,
        current_revision_publication: Option<&Publication>,
        preserve_replaced_uncaptured: bool,
    ) -> Result<bool, DemandError> {
        if matches!(&request.replace, DemandReplaceScope::Scope(scope) if !scope.valid_name()) {
            return Err(DemandError::InvalidCustomGuiTree);
        }
        for q in &request.queries {
            q.key.validate_spec().map_err(|err| match err {
                DemandWriteError::Capacity(cap) => DemandError::CapacityExceeded(cap),
                _ => DemandError::InvalidCustomGuiTree,
            })?;
        }

        let mut next = Vec::with_capacity(self.entries.len().saturating_add(request.queries.len()).min(MAX_DEMAND_ENTRIES));
        for existing in &self.entries {
            let targeted = match &request.replace {
                DemandReplaceScope::All => true,
                DemandReplaceScope::Scope(scope) => &existing.key.scope == scope,
                DemandReplaceScope::Binding(binding) => existing.binding == *binding,
            };
            let merge_across_all = matches!(request.replace, DemandReplaceScope::All) && preserve_replaced_uncaptured && !existing.captured;
            if !targeted || merge_across_all {
                next.push(existing.clone());
            }
        }

        // Compare the final sorted set, so duplicate queries and intent updates
        // cannot invalidate a capture already in progress.
        for DemandQuery { key, intent, binding } in request.queries {
            match next.binary_search_by(|entry| entry.key.cmp(&key)) {
                Ok(idx) => {
                    next[idx].intent = intent;
                    next[idx].binding = binding;
                }
                Err(idx) => {
                    if next.len() == MAX_DEMAND_ENTRIES {
                        return Err(DemandError::CapacityExceeded(CapacityError { limit: MAX_DEMAND_ENTRIES, requested: next.len() + 1 }));
                    }
                    next.insert(idx, TrackedDemand { key: key.compact(), intent, binding, captured: false, defined_at_generation: 0 });
                }
            }
        }

        // Both lists are sorted. Match each retained binding once, even when
        // earlier keys were removed. A poll cannot promote an answer rejected
        // by note_published because the binding was defined during that build.
        let mut previous = self.entries.iter().peekable();
        let mut changed = next.len() != self.entries.len();
        for entry in &mut next {
            while previous.peek().is_some_and(|old| old.key < entry.key) {
                previous.next();
            }
            let same_binding = previous.next_if(|old| old.key == entry.key && old.binding == entry.binding);
            if let Some(old) = same_binding {
                entry.defined_at_generation = old.defined_at_generation;
                entry.captured = old.captured && current_revision_publication.is_some();
            } else {
                changed = true;
                entry.defined_at_generation = self.generation + 1;
                entry.captured = current_revision_publication.and_then(|p| p.get_demand(&entry.key)).is_some_and(|value| value.binding == entry.binding);
            }
        }
        if changed {
            self.generation += 1;
        }
        self.dirty = next.iter().any(|entry| !entry.captured);
        self.entries = next;
        Ok(!self.dirty)
    }

    pub fn snapshot_queries(&self) -> DemandSnapshot {
        let queries = self.entries.iter().map(|entry| DemandQuery { key: entry.key.clone(), intent: entry.intent, binding: entry.binding }).collect();
        DemandSnapshot { generation: self.generation, queries }
    }

    pub fn note_published(&mut self, captured_generation: u64, publication: &Publication) {
        for entry in &mut self.entries {
            entry.captured =
                entry.defined_at_generation <= captured_generation && publication.get_demand(&entry.key).is_some_and(|value| value.binding == entry.binding);
        }
        self.dirty = self.entries.iter().any(|entry| !entry.captured);
    }

    /// Marks all currently desired entries uncaptured so a coalesced dirty-revision
    /// rebuild re-evaluates them against the latest world state.
    pub fn mark_all_uncaptured(&mut self) {
        for entry in &mut self.entries {
            entry.captured = false;
        }
        self.dirty = !self.entries.is_empty();
    }

    /// Removes pure-read demands owned by an invalidated [`BindingLifetime`].
    pub fn remove_binding(&mut self, binding: BindingLifetime) {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.binding != binding);
        if self.entries.len() != before {
            self.generation += 1;
            self.dirty = self.entries.iter().any(|entry| !entry.captured);
        }
    }

    pub fn revoke_and_release(&mut self) {
        self.entries = Vec::new();
        self.generation = self.generation.wrapping_add(1);
        self.dirty = false;
    }
}

/// Three-slot publication ring state protected by the executor's mailbox lock.
pub(crate) struct PublicationRing {
    slots: [PhysicalSlot; MAX_PUBLICATION_SLOTS],
    epoch: BindingEpoch,
    next_sequence: PublicationSeq,
    dirty_revision: Option<Revision>,
    publication_ready: bool,
}

impl PublicationRing {
    pub const fn new() -> Self {
        Self {
            slots: [PhysicalSlot::Empty, PhysicalSlot::Empty, PhysicalSlot::Empty],
            epoch: BindingEpoch::new(1),
            next_sequence: PublicationSeq::new(0),
            dirty_revision: None,
            publication_ready: false,
        }
    }

    pub const fn epoch(&self) -> BindingEpoch {
        self.epoch
    }

    pub const fn publication_ready(&self) -> bool {
        self.publication_ready
    }

    pub const fn dirty_revision(&self) -> Option<Revision> {
        self.dirty_revision
    }

    pub fn is_building(&self) -> bool {
        self.slots.iter().any(PhysicalSlot::is_building)
    }

    pub fn has_publication(&self, context: &WorldContext) -> bool {
        self.slots.iter().any(|slot| match slot {
            PhysicalSlot::Published { data, revoked: false, .. } => data.root().same_context(&context.root()),
            _ => false,
        })
    }

    pub fn is_pickup_pinned(&self) -> bool {
        self.slots.iter().any(PhysicalSlot::is_pinned_pickup)
    }

    /// Count of physical slots currently holding a live or building buffer
    /// (always `<= MAX_PUBLICATION_SLOTS`).
    pub fn occupied_slots(&self) -> usize {
        self.slots.iter().filter(|slot| matches!(slot, PhysicalSlot::Building { .. } | PhysicalSlot::Published { .. })).count()
    }

    /// Returns the active publication *only* when its root matches `context`
    /// at the exact current `context.revision` and no newer revision is dirty
    /// or currently building. Prevents stale-revision false hits on `request()`.
    pub fn current_revision_publication(&self, context: &WorldContext) -> Option<&Publication> {
        if self.is_building() || self.dirty_revision.is_some() {
            return None;
        }
        let expected = context.root();
        if let Some(idx) = self.find_pickup() {
            if let PhysicalSlot::Published { data, revoked: false, .. } = &self.slots[idx] {
                if data.root() == expected {
                    return Some(data.as_ref());
                }
            }
        }
        if let Some(idx) = self.find_in_use() {
            if let PhysicalSlot::Published { data, revoked: false, .. } = &self.slots[idx] {
                if data.root() == expected {
                    return Some(data.as_ref());
                }
            }
        }
        None
    }

    fn find_in_use(&self) -> Option<usize> {
        self.slots.iter().position(PhysicalSlot::is_in_use)
    }

    fn find_pickup(&self) -> Option<usize> {
        self.slots.iter().position(PhysicalSlot::is_pickup)
    }

    /// Attempts to reclaim any unleased, unpinned, non-retained published slots
    /// whose external `Arc` references have all dropped.
    pub fn reclaim_unused(&mut self) {
        for idx in 0..MAX_PUBLICATION_SLOTS {
            let can_free = matches!(
                &self.slots[idx],
                PhysicalSlot::Published { data, leases: 0, in_use: false, pickup: false, .. }
                    if Arc::strong_count(data) == 1
            );
            if can_free {
                let prev = std::mem::replace(&mut self.slots[idx], PhysicalSlot::Empty);
                if let PhysicalSlot::Published { data, revoked, .. } = prev {
                    if !revoked {
                        if let Some(pub_val) = Arc::into_inner(data) {
                            self.slots[idx] = PhysicalSlot::recycle(Box::new(pub_val));
                        }
                    }
                }
            }
        }
    }

    /// True when zero free/empty slots exist and `pickup` is pinned (or all 3
    /// slots are genuinely occupied), as distinct from an active `building`
    /// checkout.
    pub fn is_slot_space_exhausted(&mut self) -> bool {
        self.reclaim_unused();
        self.is_pickup_pinned() || (!self.is_building() && self.find_buildable_slot().is_none())
    }

    /// Whether a publication build slot is available and `pickup` is unpinned.
    pub fn can_reserve_build(&mut self) -> bool {
        if self.is_building() || self.is_pickup_pinned() {
            return false;
        }
        self.reclaim_unused();
        self.find_buildable_slot().is_some()
    }

    fn find_buildable_slot(&self) -> Option<usize> {
        if let Some(idx) = self.slots.iter().position(|s| matches!(s, PhysicalSlot::Free(_))) {
            return Some(idx);
        }
        if let Some(idx) = self.slots.iter().position(|s| matches!(s, PhysicalSlot::Empty)) {
            return Some(idx);
        }
        self.slots.iter().position(|s| {
            matches!(
                s,
                PhysicalSlot::Published { data, leases: 0, in_use: false, pickup: false, .. }
                    if Arc::strong_count(data) == 1
            )
        })
    }

    /// Reserves the single `building` slot before simulation dispatch.
    ///
    /// Does not clear `dirty_revision` until [`Self::commit_build`] succeeds so
    /// an aborted or failed build never loses a remembered dirty revision.
    pub fn checkout_build(&mut self, root: PublicationRoot, demand_generation: u64) -> Option<CheckedOutBuild> {
        if !self.can_reserve_build() {
            return None;
        }
        let idx = self.find_buildable_slot()?;
        let sequence = self.next_sequence.next();
        self.next_sequence = sequence;
        let epoch = self.epoch;

        let prev = std::mem::replace(&mut self.slots[idx], PhysicalSlot::Building { epoch, sequence });
        let mut buffer = match prev {
            PhysicalSlot::Free(b) => b,
            PhysicalSlot::Empty => Box::new(Publication::new_placeholder(root, sequence)),
            PhysicalSlot::Published { data, .. } => match Arc::into_inner(data) {
                Some(pub_val) => Box::new(pub_val),
                None => unreachable!("checked Arc::strong_count == 1 before recycling"),
            },
            PhysicalSlot::Building { .. } => unreachable!("checked !is_building()"),
        };
        buffer.reset_for_build(root, sequence);
        Some(CheckedOutBuild { slot: SlotIndex(idx), epoch, sequence, demand_generation, buffer })
    }

    /// Records that a newer world revision became dirty while no build slot was
    /// available, coalescing until a reader or pin releases space.
    pub fn remember_dirty_revision(&mut self, revision: Revision) {
        self.dirty_revision = Some(match self.dirty_revision {
            Some(prev) if prev > revision => prev,
            _ => revision,
        });
    }

    /// Returns a checked-out build buffer without publishing (on cancellation or capacity error).
    pub fn cancel_build(&mut self, checked_out: CheckedOutBuild) {
        let idx = checked_out.slot.0;
        if self.slots[idx].matches_build(checked_out.epoch, checked_out.sequence) {
            if checked_out.epoch == self.epoch {
                self.slots[idx] = PhysicalSlot::recycle(checked_out.buffer);
            } else {
                self.slots[idx] = PhysicalSlot::Empty;
            }
        }
    }

    /// Recovers a `Building` slot when a simulation task finished or aborted
    /// without returning its [`CheckedOutBuild`], guaranteeing the ring can
    /// never wedge in `Building`.
    pub fn abort_missing_build(&mut self, slot: SlotIndex, epoch: BindingEpoch, sequence: PublicationSeq) {
        if self.slots[slot.0].matches_build(epoch, sequence) {
            self.slots[slot.0] = PhysicalSlot::Empty;
        }
    }

    /// Commits a finished `building` slot into `pickup`, clearing any
    /// `dirty_revision` covered by this build.
    pub fn commit_build(&mut self, checked_out: CheckedOutBuild, pinned_hovers: Vec<PinnedHoverItem>) -> Option<Arc<Publication>> {
        let idx = checked_out.slot.0;
        if !self.slots[idx].matches_build(checked_out.epoch, checked_out.sequence) {
            return None;
        }
        if checked_out.epoch != self.epoch {
            // World or viewer was revoked while building: release storage immediately.
            self.slots[idx] = PhysicalSlot::Empty;
            return None;
        }

        if let Some(old_pickup) = self.find_pickup() {
            if self.slots[old_pickup].is_pinned_pickup() {
                self.remember_dirty_revision(checked_out.buffer.root().revision);
                self.slots[idx] = PhysicalSlot::recycle(checked_out.buffer);
                return None;
            }
            if let PhysicalSlot::Published { pickup, pin, .. } = &mut self.slots[old_pickup] {
                *pickup = false;
                *pin = None;
            }
        }

        let committed_rev = checked_out.buffer.root().revision;
        if self.dirty_revision.is_some_and(|dirty| dirty <= committed_rev) {
            self.dirty_revision = None;
        }

        let data = Arc::new(*checked_out.buffer);
        let pin = RootPin::new(pinned_hovers);
        self.slots[idx] = PhysicalSlot::Published { epoch: self.epoch, data: data.clone(), leases: 0, in_use: false, pickup: true, revoked: false, pin };
        self.publication_ready = true;
        self.reclaim_unused();
        Some(data)
    }

    /// Attaches hover root-pin items to an already-committed `pickup` slot
    /// within the same mailbox lock critical section.
    pub fn attach_hover_pins(&mut self, slot: SlotIndex, items: Vec<PinnedHoverItem>) {
        if items.is_empty() {
            return;
        }
        if let PhysicalSlot::Published { pickup: true, pin, .. } = &mut self.slots[slot.0] {
            *pin = RootPin::new(items);
        }
    }

    /// Pins one immutable publication for the current GUI pass.
    ///
    /// The `opened_build_space` flag
    /// is true whenever promoting `pickup` either released a hover pin or freed
    /// the previous unleased `in_use` slot.
    pub fn acquire_slot(&mut self, context: &WorldContext) -> Option<AcquiredSlot> {
        if let Some(in_use_idx) = self.find_in_use() {
            if let PhysicalSlot::Published { epoch, data, leases, revoked, .. } = &mut self.slots[in_use_idx] {
                if *leases > 0 {
                    if *revoked || !data.root().same_context(&context.root()) {
                        return None;
                    }
                    *leases += 1;
                    return Some(AcquiredSlot { slot: SlotIndex(in_use_idx), epoch: *epoch, data: data.clone(), opened_build_space: false });
                }
            }
        }

        let was_pinned = self.is_pickup_pinned();
        let occupied_before = self.occupied_slots();

        if let Some(pickup_idx) = self.find_pickup() {
            let valid = matches!(
                &self.slots[pickup_idx],
                PhysicalSlot::Published { data, revoked: false, .. } if data.root().same_context(&context.root())
            );
            if valid {
                let mut demoted_old_in_use = false;
                if let Some(old_in_use) = self.find_in_use() {
                    if old_in_use != pickup_idx {
                        if let PhysicalSlot::Published { in_use, .. } = &mut self.slots[old_in_use] {
                            *in_use = false;
                            demoted_old_in_use = true;
                        }
                    }
                }
                let acquired = if let PhysicalSlot::Published { epoch, data, leases, in_use, pickup, pin, .. } = &mut self.slots[pickup_idx] {
                    *in_use = true;
                    *leases += 1;
                    if let Some(root_pin) = pin {
                        if root_pin.mark_root_acquired() {
                            *pin = None;
                            *pickup = false;
                        }
                    } else {
                        *pickup = false;
                    }
                    Some((SlotIndex(pickup_idx), *epoch, data.clone()))
                } else {
                    None
                };
                self.publication_ready = false;
                self.reclaim_unused();
                let unpinned = was_pinned && !self.is_pickup_pinned();
                let freed_slot = demoted_old_in_use || self.occupied_slots() < occupied_before;
                return acquired.map(|(slot, epoch, data)| AcquiredSlot { slot, epoch, data, opened_build_space: unpinned || freed_slot });
            }
        }

        if let Some(in_use_idx) = self.find_in_use() {
            if let PhysicalSlot::Published { epoch, data, leases, revoked: false, .. } = &mut self.slots[in_use_idx] {
                if data.root().same_context(&context.root()) {
                    *leases += 1;
                    return Some(AcquiredSlot { slot: SlotIndex(in_use_idx), epoch: *epoch, data: data.clone(), opened_build_space: false });
                }
            }
        }

        None
    }

    /// Releases one GUI reader lease on `slot`, returning `true` when freeing
    /// this lease may have opened build capacity for waiting simulation work.
    pub fn release_lease(&mut self, slot: SlotIndex, lease_epoch: BindingEpoch) -> bool {
        let mut freed_active = false;
        if let PhysicalSlot::Published { epoch, leases, revoked, in_use, pickup, .. } = &mut self.slots[slot.0] {
            if *epoch == lease_epoch && *leases > 0 {
                *leases -= 1;
                if *leases == 0 {
                    freed_active = true;
                    if *revoked {
                        *in_use = false;
                        *pickup = false;
                    }
                }
            }
        }
        self.reclaim_unused();
        freed_active
    }

    /// Marks hover events acknowledged on any active root pin, unpinning
    /// `pickup` once both `acquire()` and event acknowledgment have completed.
    pub fn acknowledge_hover_events(&mut self, event_ids: &[u64]) -> bool {
        if event_ids.is_empty() {
            self.reclaim_unused();
            return false;
        }
        let mut unpinned = false;
        for slot in &mut self.slots {
            if let PhysicalSlot::Published { in_use, pickup, pin, .. } = slot {
                if let Some(root_pin) = pin {
                    if root_pin.acknowledge_events(event_ids) {
                        *pin = None;
                        if *in_use {
                            *pickup = false;
                        }
                        unpinned = true;
                    }
                }
            }
        }
        self.reclaim_unused();
        unpinned
    }

    /// Releases any root pin held for `target` when the GUI leaves that hover target.
    pub fn invalidate_hover_target(&mut self, target: HoverTargetId) -> bool {
        let mut unpinned = false;
        for slot in &mut self.slots {
            if let PhysicalSlot::Published { in_use, pickup, pin, .. } = slot {
                if let Some(root_pin) = pin {
                    if root_pin.invalidate_target(target) {
                        *pin = None;
                        if *in_use {
                            *pickup = false;
                        }
                        unpinned = true;
                    }
                }
            }
        }
        self.reclaim_unused();
        unpinned
    }

    /// Releases any root pin held for `binding` when the bound control or host
    /// window rebinds or is destroyed.
    pub fn invalidate_hover_binding(&mut self, binding: BindingLifetime) -> bool {
        let mut unpinned = false;
        for slot in &mut self.slots {
            if let PhysicalSlot::Published { in_use, pickup, pin, .. } = slot {
                if let Some(root_pin) = pin {
                    if root_pin.invalidate_binding(binding) {
                        *pin = None;
                        if *in_use {
                            *pickup = false;
                        }
                        unpinned = true;
                    }
                }
            }
        }
        self.reclaim_unused();
        unpinned
    }

    /// Revokes all active and retained publications and releases unleased heap
    /// buffers immediately. Called after the simulation worker has quiesced;
    /// any orphaned `Building` slot (e.g. from an unwound task) is reset to
    /// `Empty` when `!worker_active`.
    pub fn revoke_all_and_release_storage(&mut self, worker_active: bool) {
        self.epoch = self.epoch.next();
        self.dirty_revision = None;
        self.publication_ready = false;
        for idx in 0..MAX_PUBLICATION_SLOTS {
            match &mut self.slots[idx] {
                PhysicalSlot::Free(_) | PhysicalSlot::Empty => {
                    self.slots[idx] = PhysicalSlot::Empty;
                }
                PhysicalSlot::Building { .. } => {
                    if !worker_active {
                        self.slots[idx] = PhysicalSlot::Empty;
                    }
                }
                PhysicalSlot::Published { data, leases, in_use, pickup, revoked, pin, .. } => {
                    *in_use = false;
                    *pickup = false;
                    *revoked = true;
                    *pin = None;
                    if *leases == 0 && Arc::strong_count(data) == 1 {
                        self.slots[idx] = PhysicalSlot::Empty;
                    }
                }
            }
        }
    }
}

/// Callback interface allowing [`PublicationLease`] to release its slot under
/// the executor's mailbox lock without exposing internal lock details.
pub(crate) trait LeaseOwner: Sync {
    fn is_epoch_current(&self, epoch: BindingEpoch) -> bool;
    fn release_publication_lease(&self, slot: SlotIndex, epoch: BindingEpoch);
}

/// Pinned immutable [`Publication`] lease held by the GUI thread for one pass.
///
/// Dropping the lease releases the reader pin and notifies the simulation
/// thread if it was waiting for a free build slot.
pub struct PublicationLease<'a> {
    owner: &'a dyn LeaseOwner,
    slot: SlotIndex,
    epoch: BindingEpoch,
    data: Option<Arc<Publication>>,
}

impl<'a> PublicationLease<'a> {
    pub(crate) fn new(owner: &'a dyn LeaseOwner, slot: SlotIndex, epoch: BindingEpoch, data: Arc<Publication>) -> Self {
        Self { owner, slot, epoch, data: Some(data) }
    }

    pub fn publication(&self) -> &Publication {
        self.data.as_deref().expect("publication lease alive")
    }

    pub fn root(&self) -> PublicationRoot {
        self.publication().root()
    }

    pub fn sequence(&self) -> PublicationSeq {
        self.publication().sequence()
    }

    /// Whether a lifecycle transition (world reset, in-game load, viewer switch,
    /// idler replacement, or shutdown) has revoked this lease since acquisition.
    pub fn is_revoked(&self) -> bool {
        !self.owner.is_epoch_current(self.epoch)
    }
}

impl fmt::Debug for PublicationLease<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicationLease")
            .field("slot", &self.slot)
            .field("epoch", &self.epoch)
            .field("root", &self.root())
            .field("sequence", &self.sequence())
            .finish()
    }
}

impl Deref for PublicationLease<'_> {
    type Target = Publication;

    fn deref(&self) -> &Self::Target {
        self.publication()
    }
}

impl Drop for PublicationLease<'_> {
    fn drop(&mut self) {
        let _ = self.data.take();
        self.owner.release_publication_lease(self.slot, self.epoch);
    }
}

/// Evaluates `request(demand)` against `ring` and `demands` under the mailbox lock.
pub(crate) fn handle_demand_request(
    ring: &mut PublicationRing,
    demands: &mut DemandTable,
    context: Option<&WorldContext>,
    request: DemandRequest,
) -> Result<DemandEvaluation, DemandError> {
    let Some(ctx) = context else {
        return Err(DemandError::Revoked);
    };
    let preserve_replaced_uncaptured = ring.is_slot_space_exhausted();
    let current_pub = ring.current_revision_publication(ctx);
    let current_root = current_pub.map(Publication::root);
    let all_satisfied = demands.apply(request, current_pub, preserve_replaced_uncaptured)?;
    if all_satisfied {
        if let Some(root) = current_root {
            return Ok(DemandEvaluation { outcome: DemandOutcome::Ready { root }, wake_worker: false });
        }
    }
    let should_wake_worker = demands.is_dirty() || ring.dirty_revision().is_some();
    Ok(DemandEvaluation { outcome: DemandOutcome::Pending, wake_worker: should_wake_worker })
}
