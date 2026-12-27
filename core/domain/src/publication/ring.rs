//! Three-slot immutable publication ring and hover root pinning.
//!
//! At any moment the ring keeps at most:
//! - one `in_use` publication pinned for the GUI thread's active pass,
//! - one `pickup` publication awaiting GUI acquisition, and
//! - one `building` publication being populated by the simulation thread.
//!
//! Total `Publication<V>` allocations across the ring never exceed three, and all
//! external reads go exclusively through [`PublicationLease`] so dropping a
//! reader always runs under the mailbox lock and wakes waiting simulation work.

use super::{
    BindingEpoch, BindingLifetime, DemandHandle, HoverTargetId, Publication, PublicationBuilder, PublicationRoot, PublicationSeq, ResolvedDemand, Revision,
    Visuals, WorldContext,
};
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// Strict upper bound on simultaneous publication slots (`in_use`, `pickup`, `building`).
pub const MAX_PUBLICATION_SLOTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotIndex(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinnedHoverItem {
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

enum PhysicalSlot<V: Visuals> {
    /// No allocation held.
    Empty,
    /// Recycled heap buffer available for the next build without allocating.
    Free(Box<Publication<V>>),
    /// Checked out by the simulation thread outside the mailbox lock.
    Building { epoch: BindingEpoch, sequence: PublicationSeq },
    /// Completed immutable publication.
    Published { epoch: BindingEpoch, data: Arc<Publication<V>>, leases: usize, in_use: bool, pickup: bool, revoked: bool, pin: Option<RootPin> },
}

impl<V: Visuals> PhysicalSlot<V> {
    fn recycle(mut buffer: Box<Publication<V>>) -> Self {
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
/// active task so even if the caller drops `CheckedOutBuild<V>` without returning
/// it in `SimulationCompletion`, the `Building` slot is rolled back cleanly.
pub struct CheckedOutBuild<V: Visuals> {
    pub slot: SlotIndex,
    pub epoch: BindingEpoch,
    pub sequence: PublicationSeq,
    pub demand_generation: u64,
    pub buffer: Box<Publication<V>>,
}

impl<V: Visuals> CheckedOutBuild<V> {
    pub fn root(&self) -> PublicationRoot {
        self.buffer.root()
    }

    pub fn sequence(&self) -> PublicationSeq {
        self.sequence
    }

    pub fn builder(&mut self) -> PublicationBuilder<'_, V> {
        PublicationBuilder::wrap(&mut self.buffer)
    }
}

pub struct AcquiredSlot<V: Visuals> {
    pub slot: SlotIndex,
    pub epoch: BindingEpoch,
    pub data: Arc<Publication<V>>,
    pub opened_build_space: bool,
}

/// Three-slot publication ring state protected by the executor's mailbox lock.
pub struct PublicationRing<V: Visuals> {
    slots: [PhysicalSlot<V>; MAX_PUBLICATION_SLOTS],
    epoch: BindingEpoch,
    next_sequence: PublicationSeq,
    dirty_revision: Option<Revision>,
    publication_ready: bool,
}

impl<V: Visuals> Default for PublicationRing<V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<V: Visuals> PublicationRing<V> {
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

    #[cfg(feature = "dev")]
    pub fn latest_published_sequence(&self, context: &WorldContext) -> Option<u64> {
        for idx in self.find_pickup().into_iter().chain(self.find_in_use()) {
            if let PhysicalSlot::Published { data, revoked: false, .. } = &self.slots[idx] {
                if data.root().same_context(&context.root()) {
                    return Some(data.sequence().get());
                }
            }
        }
        None
    }

    pub fn covers_retirements(&self, context: &WorldContext, through: V::MeshStamp) -> bool {
        self.slots.iter().any(|slot| {
            matches!(slot,
            PhysicalSlot::Published { data, revoked: false, .. }
                if data.root().same_context(&context.root()) && data.mesh_stamp >= through)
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
    pub fn current_revision_publication(&self, context: &WorldContext) -> Option<&Publication<V>> {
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
    pub fn checkout_build(&mut self, root: PublicationRoot, demand_generation: u64) -> Option<CheckedOutBuild<V>> {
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
        buffer.data.demand_generation = demand_generation;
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
    pub fn cancel_build(&mut self, checked_out: CheckedOutBuild<V>) {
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
    /// without returning its [`CheckedOutBuild<V>`], guaranteeing the ring can
    /// never wedge in `Building`.
    pub fn abort_missing_build(&mut self, slot: SlotIndex, epoch: BindingEpoch, sequence: PublicationSeq) {
        if self.slots[slot.0].matches_build(epoch, sequence) {
            self.slots[slot.0] = PhysicalSlot::Empty;
        }
    }

    /// Commits a finished `building` slot into `pickup`, clearing any
    /// `dirty_revision` covered by this build.
    pub fn commit_build(&mut self, mut checked_out: CheckedOutBuild<V>, pinned_hovers: Vec<PinnedHoverItem>) -> Option<Arc<Publication<V>>> {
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

        // Seal the simulation batch before another dispatch can retire
        // meshes. A coalesced publication covers every preceding retirement.
        checked_out.buffer.mesh_stamp = V::mesh_stamp();
        let data = Arc::new(*checked_out.buffer);
        let pin = RootPin::new(pinned_hovers);
        self.slots[idx] = PhysicalSlot::Published { epoch: self.epoch, data: data.clone(), leases: 0, in_use: false, pickup: true, revoked: false, pin };
        self.publication_ready = true;
        self.reclaim_unused();
        Some(data)
    }

    pub fn can_commit(&self, build: &CheckedOutBuild<V>) -> bool {
        self.slots[build.slot.0].matches_build(build.epoch, build.sequence) && self.epoch == build.epoch && !self.is_pickup_pinned()
    }

    /// Pins one immutable publication for the current GUI pass.
    ///
    /// The `opened_build_space` flag
    /// is true whenever promoting `pickup` either released a hover pin or freed
    /// the previous unleased `in_use` slot.
    pub fn acquire_slot(&mut self, context: &WorldContext) -> Option<AcquiredSlot<V>> {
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
    /// buffers immediately. Called after the simulation thread has quiesced;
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
pub trait LeaseOwner: Sync {
    fn accepts_demand(&self, epoch: BindingEpoch, handle: &DemandHandle, generation: u64) -> bool;
    fn is_epoch_current(&self, epoch: BindingEpoch) -> bool;
    fn release_publication_lease(&self, slot: SlotIndex, epoch: BindingEpoch);
}

/// Pinned immutable [`Publication<V>`] lease held by the GUI thread for one pass.
///
/// Dropping the lease releases the reader pin and notifies the simulation
/// thread if it was waiting for a free build slot.
pub struct PublicationLease<'a, V: Visuals> {
    owner: &'a dyn LeaseOwner,
    slot: SlotIndex,
    epoch: BindingEpoch,
    data: Option<Arc<Publication<V>>>,
}

impl<'a, V: Visuals> PublicationLease<'a, V> {
    pub fn new(owner: &'a dyn LeaseOwner, slot: SlotIndex, epoch: BindingEpoch, data: Arc<Publication<V>>) -> Self {
        Self { owner, slot, epoch, data: Some(data) }
    }

    /// A pinned result does not keep the window that requested it alive.
    pub fn read(&self, handle: &DemandHandle) -> Option<&ResolvedDemand> {
        if !self.root().same_context(&handle.context) || !self.owner.accepts_demand(self.epoch, handle, self.demand_generation) {
            return None;
        }
        Some(&self.get_demand(&handle.key)?.value)
    }

    /// Wait only for a live registration newer than this publication. A
    /// retired binding or a missing result in its own generation is final.
    pub fn awaiting_publication(&self, handle: &DemandHandle) -> bool {
        self.root().same_context(&handle.context)
            && !self.owner.accepts_demand(self.epoch, handle, self.demand_generation)
            && self.owner.accepts_demand(self.epoch, handle, u64::MAX)
    }

    pub fn publication(&self) -> &Publication<V> {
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

impl<V: Visuals> fmt::Debug for PublicationLease<'_, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicationLease")
            .field("slot", &self.slot)
            .field("epoch", &self.epoch)
            .field("root", &self.root())
            .field("sequence", &self.sequence())
            .finish()
    }
}

impl<V: Visuals> Deref for PublicationLease<'_, V> {
    type Target = Publication<V>;

    fn deref(&self) -> &Self::Target {
        self.publication()
    }
}

impl<V: Visuals> Drop for PublicationLease<'_, V> {
    fn drop(&mut self) {
        let _ = self.data.take();
        self.owner.release_publication_lease(self.slot, self.epoch);
    }
}
