use super::*;
use eu4_harmony_core_world::scripted_gui::ScriptedTreeError;
use eu4_harmony_core_world::{domain, Tag};
use std::sync::Arc;
/// Maximum number of active pure-read `(scope, operation)` demand entries kept
/// across bindings at once.
pub const MAX_DEMAND_ENTRIES: usize = 256;

/// Kind of scripted `custom_gui` element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CustomControlKind {
    Button,
    Shield,
    TextBox,
    Icon,
    Window,
}

/// Named scripted element identity (`(kind, name)`) declared in the effective
/// `.gui` tree.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptedControlRef {
    pub kind: CustomControlKind,
    pub name: ContentKey,
}

/// Confirmed element identity from the effective `.gui` tree under a hover hit,
/// ensuring ordinary unscripted controls never accidentally match a same-named
/// definition from another window in `0x242bee0`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HoverHitTarget {
    /// Mission slot entry in `countrymissionsview` (`0xfc4fc0` tries the mission
    /// entry first, and if unhandled tries the window's scripted controls when
    /// `scripted_fallback` is present).
    MissionEntry { mission: ContentKey, scripted_fallback: Option<ScriptedControlRef> },
    /// Element declared as scripted in the effective `.gui` definition.
    ScriptedControl(ScriptedControlRef),
}

impl HoverHitTarget {
    pub(super) fn valid_names(&self) -> bool {
        match self {
            Self::MissionEntry { mission, scripted_fallback } => !mission.is_empty() && scripted_fallback.as_ref().is_none_or(|c| !c.name.is_empty()),
            Self::ScriptedControl(control) => !control.name.is_empty(),
        }
    }
}

/// Native tooltip provider routing across all 29 supported host window paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HoverRoute {
    /// `countrymissionsview` (bound to `country_view`): tries matching mission
    /// entry first, then window `0x149af80`; terminates there even on an empty
    /// answer and **never** enters the `0xb7f54d` general player fallback.
    MissionsCountryView,
    /// Other `country_view` pages (`countryeconomyview`, `countrydiplomacyview`,
    /// `countrycourtview`, etc.): runs window `0x149af80` and terminates there
    /// even on an empty answer, **never** entering `0xb7f54d`.
    CountryView,
    /// `state_window` (`0x134b230`): tries `0x149af80` with province scope when
    /// a province is present, and if absent or unhandled retries `0x149af80`
    /// with player scope (`0x134b3d7`).
    StateWindow,
    /// Non-`country_view` host windows (`ages_view`, `hre_window`,
    /// `papacy_window`, `province_window`, `siege`, etc.): runs window
    /// `0x149af80`, and if unhandled with a live element and no province scope,
    /// may fall through to the `0xb7f54d` (`0x149b6d0`) general player fallback.
    WindowWithPlayerFallback,
    /// Hosts without a `0x149af80` window provider (such as `topbar`): runs
    /// only the `0xb7f54d` (`0x149b6d0`) element-level player fallback.
    PlayerFallbackOnly,
    ClaimedHostWindow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoverRouteOutcome {
    Resolved(HoverContent),
    TerminatedClaimedEmpty,
    Unhandled,
}

impl HoverRouteOutcome {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Resolved(content) => content.variable_bytes(),
            Self::TerminatedClaimedEmpty | Self::Unhandled => 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HoverContent {
    pub main: GameText,
    pub delayed: GameText,
    pub flags: HoverFlags,
}

impl HoverContent {
    pub fn empty() -> Self {
        Self::default()
    }
    pub fn new(main: GameText, delayed: GameText) -> Self {
        Self::with_flags(main, delayed, HoverFlags::DEFAULT)
    }
    pub fn with_flags(main: GameText, delayed: GameText, flags: HoverFlags) -> Self {
        Self { main, delayed, flags }
    }
    pub fn is_empty(&self) -> bool {
        self.main.is_empty() && self.delayed.is_empty()
    }
    pub fn variable_bytes(&self) -> usize {
        self.main.byte_len().saturating_add(self.delayed.byte_len())
    }
}

/// General resolved value for an expensive pure rule query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleAnswer {
    Flag(bool),
    Integer(i64),
    Key(ContentKey),
    Text(GameText),
}

impl RuleAnswer {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Flag(_) | Self::Integer(_) => 0,
            Self::Key(k) => k.byte_len(),
            Self::Text(t) => t.byte_len(),
        }
    }
}

/// Pure-value evaluation scope for on-demand queries and scripted GUI hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DemandScope {
    Viewer,
    Country { root: Tag, from: Tag },
    Province { province: ProvinceId, from: Tag },
    HostWindow { host_window: ContentKey, scope: ScriptedHostScope },
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
enum DemandScopeOrder<'a> {
    Viewer,
    Country(u64, u64),
    Province(u64, ProvinceId),
    HostWindow(&'a ContentKey, ScriptedHostScope),
}
impl DemandScope {
    // ContentKey constructors check length and NULs, but its default is
    // an empty placeholder for absent values in a publication.
    pub(super) fn valid_name(&self) -> bool {
        !matches!(self, Self::HostWindow { host_window, .. } if host_window.is_empty())
    }

    fn ord_key(&self) -> DemandScopeOrder<'_> {
        match self {
            Self::Viewer => DemandScopeOrder::Viewer,
            Self::Country { root, from } => DemandScopeOrder::Country(root.0, from.0),
            Self::Province { province, from } => DemandScopeOrder::Province(from.0, *province),
            Self::HostWindow { host_window, scope } => DemandScopeOrder::HostWindow(host_window, *scope),
        }
    }
}

impl PartialOrd for DemandScope {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for DemandScope {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.ord_key().cmp(&other.ord_key())
    }
}

impl std::hash::Hash for DemandScope {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.ord_key().hash(state);
    }
}

/// Pure read operation requested for a [`DemandScope`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PureOperation {
    Development(domain::development::Query),
    Governance(domain::governance::Query),
    Foreign(domain::foreign::Query),
    Internal(domain::internal::Query),
    Mechanic(domain::mechanics::Query),
    Provinces(domain::provinces::Query),
    Units(domain::units::Query),
    Builders(domain::builders::Query),
    Dialogs(domain::dialogs::Query),
    WarTaxes,
    Relations {
        target: Tag,
    },
    /// Evaluates an effective `.gui` scripted control tree under one shared
    /// host scope, skipping failed `custom_window` subtrees.
    CustomGuiWindow {
        spec: Arc<ScriptedWindowTreeSpec>,
    },
    PureHover {
        route: HoverRoute,
        hit: HoverHitTarget,
        modifiers: HeldModifiers,
    },
    Rule {
        key: ContentKey,
    },
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
enum PureOperationKey<'a> {
    WarTaxes,
    Relations(u64),
    CustomGuiWindow(&'a ScriptedWindowTreeSpec),
    PureHover(HoverRoute, &'a HoverHitTarget, bool, bool, bool),
    Rule(&'a ContentKey),
    Development(&'a domain::development::Query),
    Governance(&'a domain::governance::Query),
    Foreign(&'a domain::foreign::Query),
    Internal(&'a domain::internal::Query),
    Mechanic(&'a domain::mechanics::Query),
    Provinces(&'a domain::provinces::Query),
    Units(&'a domain::units::Query),
    Builders(&'a domain::builders::Query),
    Dialogs(&'a domain::dialogs::Query),
}

impl PureOperation {
    fn ord_key(&self) -> PureOperationKey<'_> {
        match self {
            Self::WarTaxes => PureOperationKey::WarTaxes,
            Self::Relations { target } => PureOperationKey::Relations(target.0),
            Self::CustomGuiWindow { spec } => PureOperationKey::CustomGuiWindow(spec),
            Self::PureHover { route, hit, modifiers } => PureOperationKey::PureHover(*route, hit, modifiers.shift, modifiers.ctrl, modifiers.alt),
            Self::Rule { key } => PureOperationKey::Rule(key),
            Self::Development(query) => PureOperationKey::Development(query),
            Self::Governance(query) => PureOperationKey::Governance(query),
            Self::Foreign(query) => PureOperationKey::Foreign(query),
            Self::Internal(query) => PureOperationKey::Internal(query),
            Self::Mechanic(query) => PureOperationKey::Mechanic(query),
            Self::Provinces(query) => PureOperationKey::Provinces(query),
            Self::Units(query) => PureOperationKey::Units(query),
            Self::Builders(query) => PureOperationKey::Builders(query),
            Self::Dialogs(query) => PureOperationKey::Dialogs(query),
        }
    }
}

impl PartialOrd for PureOperation {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PureOperation {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.ord_key().cmp(&other.ord_key())
    }
}

impl std::hash::Hash for PureOperation {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.ord_key().hash(state);
    }
}

/// Deduplicated lookup key combining [`DemandScope`] and [`PureOperation`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DemandKey {
    pub scope: DemandScope,
    pub operation: PureOperation,
}

impl DemandKey {
    /// Only retain the validated elements, never a caller's spare allocation.
    pub(super) fn compact(mut self) -> Self {
        if let PureOperation::CustomGuiWindow { spec } = &mut self.operation {
            if spec.has_spare_capacity() {
                *spec = Arc::new(spec.as_ref().clone());
            }
        }
        self
    }

    pub(super) fn validate_spec(&self) -> Result<(), DemandWriteError> {
        if !self.scope.valid_name()
            || matches!(&self.operation, PureOperation::PureHover { hit, .. } if !hit.valid_names())
            || matches!(&self.operation, PureOperation::Rule { key } if key.is_empty())
        {
            return Err(DemandWriteError::InvalidCustomGuiTree);
        }
        if let PureOperation::CustomGuiWindow { spec } = &self.operation {
            if !matches!(self.scope, DemandScope::HostWindow { .. }) {
                return Err(DemandWriteError::InvalidCustomGuiTree);
            }
            spec.checked_bounds().map_err(|err| match err {
                ScriptedTreeError::Capacity(cap) => DemandWriteError::Capacity(cap),
                ScriptedTreeError::Name(err) => err.into(),
            })?;
        }
        Ok(())
    }

    pub fn new(scope: DemandScope, operation: PureOperation) -> Self {
        Self { scope, operation }
    }
}

/// One desired pure-read entry carrying its intent serial and binding lifetime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemandQuery {
    pub key: DemandKey,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
}

/// Which subset of desired pure reads a [`DemandRequest`] replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DemandReplaceScope {
    /// Replace the entire desired set of pure reads across all scopes.
    All,
    /// Replace only pure reads belonging to one specific [`DemandScope`].
    Scope(DemandScope),
    /// Replace only pure reads belonging to one specific [`BindingLifetime`].
    Binding(BindingLifetime),
}

/// Pure-read replacement request submitted via `request(demand)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DemandRequest {
    pub replace: DemandReplaceScope,
    pub queries: Vec<DemandQuery>,
}

impl DemandRequest {
    pub fn replace_all(intent: IntentSerial, binding: BindingLifetime, keys: impl IntoIterator<Item = DemandKey>) -> Self {
        Self { replace: DemandReplaceScope::All, queries: keys.into_iter().map(|key| DemandQuery { key, intent, binding }).collect() }
    }

    pub fn replace_scope(scope: DemandScope, intent: IntentSerial, binding: BindingLifetime, operations: impl IntoIterator<Item = PureOperation>) -> Self {
        let queries = operations.into_iter().map(|operation| DemandQuery { key: DemandKey::new(scope.clone(), operation), intent, binding }).collect();
        Self { replace: DemandReplaceScope::Scope(scope), queries }
    }

    pub fn replace_binding(binding: BindingLifetime, intent: IntentSerial, keys: impl IntoIterator<Item = DemandKey>) -> Self {
        Self { replace: DemandReplaceScope::Binding(binding), queries: keys.into_iter().map(|key| DemandQuery { key, intent, binding }).collect() }
    }
}

/// Outcome of `request(demand)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemandOutcome {
    /// Every requested pure read is already present in the current revision's
    /// active publication at `root`.
    Ready { root: PublicationRoot },
    /// At least one requested pure read missed (or a newer world revision is
    /// dirty/building); the desired set was updated and the simulation thread
    /// has been notified.
    Pending,
}

/// Explicit failure from `request(demand)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemandError {
    /// Desired demand set or tree spec exceeded its fixed capacity bound.
    CapacityExceeded(CapacityError),
    /// Too many live key and binding pairs.
    ConsumerCapacityExceeded(CapacityError),
    /// Total retained key data exceeds the registration budget.
    ByteCapacityExceeded(CapacityError),
    InvalidCustomGuiTree,
    /// No active world context or executor has been stopped/revoked.
    Revoked,
}

/// Terminal reason a pure read has no value at this root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemandUnavailable {
    MissingTarget,
    MissingDefinition,
    BudgetExceeded,
    EvaluationFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemandWriteError {
    WorldRead,
    Capacity(CapacityError),
    KindMismatch,
    InvalidCustomGuiTree,
}

impl From<ScriptedNameError> for DemandWriteError {
    fn from(error: ScriptedNameError) -> Self {
        match error {
            ScriptedNameError::TooLong(cap) => Self::Capacity(cap),
            ScriptedNameError::Empty | ScriptedNameError::InteriorNul => Self::InvalidCustomGuiTree,
        }
    }
}
impl From<CapacityError> for DemandWriteError {
    fn from(error: CapacityError) -> Self {
        Self::Capacity(error)
    }
}

/// Resolved pure-read payload stored inside a [`Publication`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedDemand {
    Development(Box<domain::development::Snapshot>),
    Governance(Box<domain::governance::Snapshot>),
    Foreign(Box<domain::foreign::Snapshot>),
    Internal(Box<domain::internal::Snapshot>),
    Mechanic(Box<domain::mechanics::Snapshot>),
    Provinces(Box<domain::provinces::Snapshot>),
    Units(Box<domain::units::Snapshot>),
    Builders(Box<domain::builders::Snapshot>),
    Dialogs(Box<domain::dialogs::Snapshot>),
    Unavailable(DemandUnavailable),
    /// Resolved war taxes state, or `None` when observe mode currently has no
    /// country in view (allowing the pure demand to settle cleanly without
    /// re-dispatching continuously).
    WarTaxes(Option<WarTaxesSnapshot>),
    Relations(TargetRelationsSnapshot),
    CustomGuiWindow(ScriptedWindowTreeEval),
    PureHover(HoverRouteOutcome),
    Rule(RuleAnswer),
}

impl ResolvedDemand {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Unavailable(_) => 0,
            Self::WarTaxes(v) => v.as_ref().map_or(0, WarTaxesSnapshot::variable_bytes),
            Self::Relations(v) => v.variable_bytes(),
            Self::CustomGuiWindow(v) => v.variable_bytes(),
            Self::PureHover(v) => v.variable_bytes(),
            Self::Development(snap) => size_of::<domain::development::Snapshot>() + snap.variable_bytes(),
            Self::Governance(snap) => size_of::<domain::governance::Snapshot>() + snap.variable_bytes(),
            Self::Foreign(snap) => size_of::<domain::foreign::Snapshot>() + snap.variable_bytes(),
            Self::Internal(snap) => size_of::<domain::internal::Snapshot>() + snap.variable_bytes(),
            Self::Mechanic(snap) => size_of::<domain::mechanics::Snapshot>() + snap.variable_bytes(),
            Self::Provinces(snap) => size_of::<domain::provinces::Snapshot>() + snap.variable_bytes(),
            Self::Units(snap) => size_of::<domain::units::Snapshot>() + snap.variable_bytes(),
            Self::Builders(snap) => size_of::<domain::builders::Snapshot>() + snap.variable_bytes(),
            Self::Dialogs(snap) => size_of::<domain::dialogs::Snapshot>() + snap.variable_bytes(),
            Self::Rule(v) => v.variable_bytes(),
        }
    }
}

/// Captured pure-read entry inside a [`Publication`], sorted by [`DemandKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedDemand {
    pub key: DemandKey,
    pub value: ResolvedDemand,
}

use super::ring::PublicationRing;
pub(crate) struct DemandEvaluation {
    pub outcome: DemandOutcome,
    pub wake_worker: bool,
}

pub(crate) struct DemandSnapshot {
    pub generation: u64,
    pub queries: Vec<DemandKey>,
}

/// Evaluates `request(demand)` against `ring` and `demands` under the mailbox lock.
pub(in crate::drawing) fn handle_demand_request(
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

pub const MAX_DEMAND_CONSUMERS: usize = MAX_DEMAND_ENTRIES * 4;
pub const MAX_DEMAND_BYTES: usize = MAX_PUBLICATION_VARIABLE_BYTES;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Consumer {
    binding: BindingLifetime,
    intent: IntentSerial,
    registered: u64,
}

/// The registration generation also distinguishes removal followed by reuse
/// of exactly the same binding and intent while an older capture is running.
#[derive(Clone)]
pub struct DemandHandle {
    pub(in crate::drawing) context: PublicationRoot,
    pub(in crate::drawing) key: DemandKey,
    consumer: Consumer,
}

impl DemandHandle {
    pub fn binding(&self) -> BindingLifetime {
        self.consumer.binding
    }
}

impl DemandKey {
    pub(super) fn variable_bytes(&self) -> usize {
        fn tree(spec: &ScriptedWindowTreeSpec) -> usize {
            let names = spec.buttons.iter().chain(&spec.icons).chain(&spec.text_boxes);
            names.map(|n| n.byte_len() + size_of::<ScriptedControlName>()).sum::<usize>()
                + spec.children.iter().map(|c| size_of::<ScriptedChildWindowSpec>() + c.name.byte_len() + tree(&c.subtree)).sum::<usize>()
        }
        let scope = match &self.scope {
            DemandScope::HostWindow { host_window, .. } => host_window.as_bytes().len(),
            _ => 0,
        };
        scope
            + match &self.operation {
                PureOperation::Development(query) => query.variable_bytes(),
                PureOperation::Governance(query) => query.variable_bytes(),
                PureOperation::Foreign(query) => query.variable_bytes(),
                PureOperation::Internal(query) => query.variable_bytes(),
                PureOperation::Mechanic(query) => query.variable_bytes(),
                PureOperation::Provinces(query) => query.variable_bytes(),
                PureOperation::Units(query) => query.variable_bytes(),
                PureOperation::Builders(query) => query.variable_bytes(),
                PureOperation::Dialogs(query) => query.variable_bytes(),
                PureOperation::Rule { key } => key.as_bytes().len(),
                PureOperation::CustomGuiWindow { spec } => tree(spec),
                PureOperation::PureHover { hit, .. } => match hit {
                    HoverHitTarget::MissionEntry { mission, scripted_fallback } => {
                        mission.as_bytes().len() + scripted_fallback.as_ref().map_or(0, |c| c.name.as_bytes().len())
                    }
                    HoverHitTarget::ScriptedControl(c) => c.name.as_bytes().len(),
                },
                _ => 0,
            }
    }
}

#[derive(Clone)]
struct Entry {
    consumers: Vec<Consumer>,
    bytes: usize,
    // Registrations newer than this build need a follow-up even at the same revision.
    captured: u64,
}

type Entries = std::collections::BTreeMap<DemandKey, Entry>;

#[derive(Default)]
pub(crate) struct DemandTable {
    entries: Entries,
    generation: u64,
    dirty: bool,
}

impl DemandTable {
    pub const fn new() -> Self {
        Self { entries: Entries::new(), generation: 0, dirty: false }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn demand_count(&self) -> usize {
        self.entries.len()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    fn update_dirty(&mut self) {
        self.dirty = self.entries.values().any(|e| e.consumers.iter().any(|c| c.registered > e.captured));
    }

    fn apply(&mut self, request: DemandRequest, current: Option<&Publication>, saturated: bool) -> Result<bool, DemandError> {
        if matches!(&request.replace, DemandReplaceScope::Scope(scope) if !scope.valid_name()) {
            return Err(DemandError::InvalidCustomGuiTree);
        }
        // Stage the replacement so a refusal cannot displace a live consumer.
        let mut next = self.entries.clone();
        next.retain(|key, entry| {
            entry.consumers.retain(|c| match &request.replace {
                DemandReplaceScope::All => saturated && c.registered > entry.captured,
                DemandReplaceScope::Scope(scope) => &key.scope != scope,
                DemandReplaceScope::Binding(binding) => c.binding != *binding,
            });
            !entry.consumers.is_empty()
        });
        let mut count = next.values().map(|e| e.consumers.len()).sum::<usize>();
        let mut bytes = next.values().map(|e| e.bytes).sum::<usize>();
        let generation = self.generation + 1;
        for DemandQuery { key, intent, binding } in request.queries {
            key.validate_spec().map_err(|err| match err {
                DemandWriteError::Capacity(cap) => DemandError::CapacityExceeded(cap),
                _ => DemandError::InvalidCustomGuiTree,
            })?;
            let prior = self.entries.get(&key);
            let old = prior.and_then(|e| e.consumers.iter().find(|c| c.binding == binding && c.intent == intent));
            let consumer = old.copied().unwrap_or(Consumer { binding, intent, registered: generation });
            let keys = next.len();
            let entry = match next.entry(key) {
                std::collections::btree_map::Entry::Occupied(slot) => slot.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    if keys == MAX_DEMAND_ENTRIES {
                        return Err(DemandError::CapacityExceeded(CapacityError { limit: MAX_DEMAND_ENTRIES, requested: keys + 1 }));
                    }
                    let key = slot.into_key().compact();
                    let cost = key.variable_bytes();
                    bytes += cost;
                    if bytes > MAX_DEMAND_BYTES {
                        return Err(DemandError::ByteCapacityExceeded(CapacityError { limit: MAX_DEMAND_BYTES, requested: bytes }));
                    }
                    next.entry(key).or_insert_with(|| Entry { consumers: Vec::new(), bytes: cost, captured: prior.map_or(0, |e| e.captured) })
                }
            };
            if let Some(existing) = entry.consumers.iter_mut().find(|c| c.binding == binding) {
                *existing = consumer;
            } else {
                count += 1;
                if count > MAX_DEMAND_CONSUMERS {
                    return Err(DemandError::ConsumerCapacityExceeded(CapacityError { limit: MAX_DEMAND_CONSUMERS, requested: count }));
                }
                entry.consumers.push(consumer);
            }
        }
        if next.len() != self.entries.len()
            || next.iter().any(|(k, e)| {
                self.entries.get(k).is_none_or(|old| old.consumers.len() != e.consumers.len()) || e.consumers.iter().any(|c| c.registered == generation)
            })
        {
            self.generation = generation;
        }
        self.entries = next;
        if current.is_none() {
            self.mark_all_uncaptured();
        } else {
            self.update_dirty();
        }
        Ok(!self.is_dirty())
    }

    pub fn handle(&self, context: PublicationRoot, key: &DemandKey, binding: BindingLifetime) -> Option<DemandHandle> {
        let (key, entry) = self.entries.get_key_value(key)?;
        let consumer = *entry.consumers.iter().find(|c| c.binding == binding)?;
        Some(DemandHandle { context, key: key.clone(), consumer })
    }

    pub fn accepts(&self, handle: &DemandHandle, generation: u64) -> bool {
        handle.consumer.registered <= generation && self.entries.get(&handle.key).is_some_and(|entry| entry.consumers.contains(&handle.consumer))
    }

    pub fn snapshot_queries(&self) -> DemandSnapshot {
        DemandSnapshot { generation: self.generation, queries: self.entries.keys().cloned().collect() }
    }

    pub fn note_published(&mut self, generation: u64, publication: &Publication) {
        for (key, entry) in &mut self.entries {
            entry.captured = if publication.get_demand(key).is_some() { generation } else { 0 };
        }
        self.update_dirty();
    }

    pub fn mark_all_uncaptured(&mut self) {
        for entry in self.entries.values_mut() {
            entry.captured = 0;
        }
        self.dirty = !self.entries.is_empty();
    }

    pub fn remove_binding(&mut self, binding: BindingLifetime) {
        let mut removed = false;
        self.entries.retain(|_, entry| {
            entry.consumers.retain(|c| {
                removed |= c.binding == binding;
                c.binding != binding
            });
            !entry.consumers.is_empty()
        });
        if removed {
            self.update_dirty();
            self.generation += 1;
        }
    }

    pub fn revoke_and_release(&mut self) {
        self.entries.clear();
        self.dirty = false;
        self.generation += 1;
    }
}
