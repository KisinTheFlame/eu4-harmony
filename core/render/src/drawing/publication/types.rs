//! Distinct domain types, identities, pure-read demands, ordered inputs,
//! tickets, and FIFO output events for simulation-to-interface publication.
//!
//! Every value crossing between the simulation thread and the OS main thread
//! is owned and self-contained: no native pointers, event scopes, GUI element
//! handles, or closures appear in publications or events.

pub use crate::input::HeldModifiers;
pub use eu4_harmony_core_world::domain::alerts::{AlertAction, AlertSlotId, PublishedAlerts};
pub use eu4_harmony_core_world::domain::outliner::{Order as OutlinerOrder, OutlinerRowKey, PublishedOutliner};
pub use eu4_harmony_core_world::ScriptedControlName as ScriptedName;
pub use eu4_harmony_core_world::{
    commands::{
        movement::{ArmyMissionKind, AutoTransportPrompt, MissionCancelKind, MissionCancelOrder, MissionCancelPrompt, MAX_ORDERED_INPUTS},
        ConfirmedTransport, DecisionSeed, EventNumber, EventOptionIndex, QuestionId, UnitMove,
    },
    domain::{EnvoySlotTarget, MapUnitId, MapUnitKind, ProvinceId, ProvinceStateFlags, ProvinceVisibility, PublishedTopbar, RelationFlags},
    economy::{
        CountryPageIndex, CountryPageSelection, EconomyControlSlots, EconomySliders, GameText, MaintenanceSettings, Permille, SpriteFrame, MAX_GAME_TEXT_BYTES,
    },
    scripted_gui::{
        ClickCustomButton, CustomWindowGate, HoverFlags, NamedButtonEval, NamedIconEval, NamedTextBoxEval, ScriptedButtonAppearance, ScriptedButtonEval,
        ScriptedChildWindowEval, ScriptedChildWindowSpec, ScriptedControlKind, ScriptedControlName, ScriptedHostScope, ScriptedIconEval, ScriptedProvince,
        ScriptedTextBoxEval, ScriptedWindowTreeEval, ScriptedWindowTreeSpec, ShieldAtlasSlot, ShieldFlagColor, ShieldPatternTextureId, ShieldVisual,
        ShieldVisualMode, MAX_SCRIPTED_GUI_CONTROLS, MAX_SCRIPTED_GUI_DEPTH, MAX_SCRIPTED_NAME_LEN,
    },
    CapacityError, ScriptedNameError,
};
use eu4_harmony_core_world::{player::Player, scripted_gui::ScriptedTreeError, Tag};
use std::fmt;
use std::num::NonZeroU64;
use std::sync::Arc;

/// Maximum number of active pure-read `(scope, operation)` demand entries kept
/// across bindings at once.
pub const MAX_DEMAND_ENTRIES: usize = 256;

/// Usual dispatch limit. A single movement submission can require the entire queue.
pub const MAX_INPUT_BATCH_PREFIX: usize = 32;

/// Maximum number of writeback notifications one simulation task may emit.
pub const MAX_TASK_WRITEBACKS: usize = 16;

/// Maximum number of unread, unacknowledged, and pre-reserved output event
/// slots in the FIFO event queue.
pub const MAX_OUTPUT_EVENTS: usize = 1536;

/// A mission cancellation can both post a command and prompt for transport.
pub const MAX_EXTRA_EVENTS_PER_INPUT: usize = 2;

/// Maximum number of recent input serials retained per world/viewer context to
/// deduplicate retried submissions while preserving distinct native repeats.
pub const MAX_RECENT_INPUT_SERIALS: usize = 512;

/// Maximum number of tickets retained in the status ledger at once.
pub const MAX_TRACKED_TICKETS: usize = 512;

/// Maximum number of active sequenced window pause holds at once.
pub const MAX_WINDOW_HOLDS: usize = 4096 + MAX_ORDERED_INPUTS + MAX_INPUT_BATCH_PREFIX;

/// Maximum byte length of a single [`ContentKey`].
pub const MAX_CONTENT_KEY_BYTES: usize = MAX_SCRIPTED_NAME_LEN;

/// Maximum number of country summaries in one [`Publication`].
pub const MAX_PUBLISHED_COUNTRIES: usize = eu4_harmony_core_world::MAX_COUNTRY_TAG_SLOTS;

/// Maximum number of province summaries in one [`Publication`].
pub const MAX_PUBLISHED_PROVINCES: usize = eu4_harmony_core_world::MAX_PROVINCES;

/// Keep an ordinary map across builds, releasing larger allocations on recycle.
const RETAINED_PROVINCES: usize = 6_144;

/// Maximum total variable-length payload bytes (game text, content keys,
/// relation tables, and on-demand answers) stored in a single [`Publication`].
/// Allow a maximum-length culture on every province plus room for player and demand data.
pub const MAX_PUBLICATION_VARIABLE_BYTES: usize = MAX_PUBLISHED_PROVINCES * MAX_CONTENT_KEY_BYTES + 2 * 1024 * 1024;

// Compile-time guarantee that even when all tracked tickets hold permanent
// terminal receipt reservations, enough free output event slots remain to
// dispatch a full ordered input prefix plus its maximum task writeback budget.
const _: () = assert!(MAX_ORDERED_INPUTS * MAX_EXTRA_EVENTS_PER_INPUT + MAX_TASK_WRITEBACKS + MAX_TRACKED_TICKETS <= MAX_OUTPUT_EVENTS);

/// Numbered single-player session identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId(NonZeroU64);

impl SessionId {
    pub const FIRST: Self = match NonZeroU64::new(1) {
        Some(v) => Self(v),
        None => unreachable!(),
    };

    pub const fn new(raw: u64) -> Option<Self> {
        match NonZeroU64::new(raw) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }

    #[must_use]
    pub const fn next(self) -> Self {
        let next = self.0.get().saturating_add(1);
        match NonZeroU64::new(next) {
            Some(v) => Self(v),
            None => Self::FIRST,
        }
    }
}

/// Monotonically increasing world incarnation counter.
///
/// Advances on every world reset (including within a session), in-game load,
/// idler replacement, or shutdown, even when native `CWorld` or `CSession`
/// addresses are reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WorldIncarnation(u64);

impl WorldIncarnation {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Who is viewing the session, distinguishing normal country play from observe
/// mode and its optional country in view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    /// Playing as a specific country.
    Player(Tag),
    /// Observe mode, optionally with one country in view.
    Observe { session_sender: Tag, country_in_view: Option<Tag> },
}

impl std::hash::Hash for Viewer {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        match self {
            Self::Player(tag) => {
                0u8.hash(state);
                tag.0.hash(state);
            }
            Self::Observe { session_sender, country_in_view } => {
                1u8.hash(state);
                session_sender.0.hash(state);
                country_in_view.map(|t| t.0).hash(state);
            }
        }
    }
}

impl Viewer {
    pub const fn from_player(player: Player) -> Self {
        match player {
            Player::Plays(tag) => Self::Player(tag),
            Player::Observes { own, in_view } => Self::Observe { session_sender: own, country_in_view: in_view },
        }
    }
    pub fn from_tags(sender: Tag, in_view: Tag) -> Self {
        if sender.kind() == eu4_harmony_core_world::NativeWorld::OBSERVE {
            Self::Observe { session_sender: sender, country_in_view: in_view.normal().then_some(in_view) }
        } else {
            Self::Player(sender)
        }
    }
    pub const fn sender_tag(self) -> Tag {
        match self {
            Self::Player(tag) => tag,
            Self::Observe { session_sender, .. } => session_sender,
        }
    }
    pub const fn seen_as(self) -> Tag {
        match self.country_in_view() {
            Some(tag) => tag,
            None => self.sender_tag(),
        }
    }

    /// The country in whose name interface actions act: the player's country,
    /// or the country in view during observe mode when valid.
    pub fn acting_country(self) -> Option<Tag> {
        match self {
            Self::Player(tag) => tag.normal().then_some(tag),
            Self::Observe { country_in_view, .. } => country_in_view.filter(|t| t.normal()),
        }
    }

    pub const fn is_observing(self) -> bool {
        matches!(self, Self::Observe { .. })
    }

    pub const fn country_in_view(self) -> Option<Tag> {
        match self {
            Self::Player(_) => None,
            Self::Observe { country_in_view, .. } => country_in_view,
        }
    }
}

/// Monotonically increasing serial bumped on every viewer switch so switching
/// away and back still invalidates visibility, bindings, and unposted inputs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ViewerSerial(u64);

impl ViewerSerial {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Completed simulation world revision.
///
/// Advances after initial installation and after each completed write batch.
/// Completing a pure-read demand produces a new publication at the same `Revision`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(u64);

impl Revision {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Advances with each publication, including pure-read completions at the
/// same [`Revision`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PublicationSeq(u64);

impl PublicationSeq {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Graphics device generation counter, incremented on Direct3D 9 `Reset` to
/// revoke device resources without revoking same-world simulation state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceGeneration(u64);

impl DeviceGeneration {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Monotonic binding revocation epoch advanced whenever readers, presses, and
/// bindings are revoked across the session (world reset, in-game load, idler
/// switch, viewer switch, or shutdown).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BindingEpoch(u64);

impl BindingEpoch {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Provenance root of an immutable [`Publication`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PublicationRoot {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer: Viewer,
    pub viewer_serial: ViewerSerial,
    pub revision: Revision,
}

impl PublicationRoot {
    /// Checks whether two roots belong to the exact same session, world
    /// incarnation, viewer, and viewer serial (allowing different revisions).
    pub fn same_context(&self, other: &Self) -> bool {
        self.session == other.session && self.incarnation == other.incarnation && self.viewer == other.viewer && self.viewer_serial == other.viewer_serial
    }

    /// Checks whether a pinned hover root may be accepted for presentation when
    /// simulation may already have advanced, requiring matching session,
    /// incarnation, viewer, viewer serial, intent, binding, and that the GUI
    /// has not displayed a newer revision.
    pub fn accepts_pinned_hover(
        &self,
        active: &WorldContext,
        displayed_revision: Option<Revision>,
        expected_intent: IntentSerial,
        current_intent: IntentSerial,
        expected_binding: BindingLifetime,
        current_binding: BindingLifetime,
    ) -> bool {
        self.session == active.session
            && self.incarnation == active.incarnation
            && self.viewer == active.viewer
            && self.viewer_serial == active.viewer_serial
            && expected_intent == current_intent
            && expected_binding == current_binding
            && displayed_revision.is_none_or(|shown| shown <= self.revision)
    }
}

/// Active world context installed on the publication bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldContext {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer: Viewer,
    pub viewer_serial: ViewerSerial,
    pub revision: Revision,
}

impl WorldContext {
    pub const fn root(&self) -> PublicationRoot {
        PublicationRoot {
            session: self.session,
            incarnation: self.incarnation,
            viewer: self.viewer,
            viewer_serial: self.viewer_serial,
            revision: self.revision,
        }
    }
}

/// Monotonically issued lifetime identifier of one bound host window or element
/// instance. Rebinding an element at the same memory address issues a distinct
/// `BindingLifetime`, invalidating in-progress presses in O(1) without bounded
/// blacklist wraparound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct BindingLifetime(u64);

impl BindingLifetime {
    pub const NONE: Self = Self(0);
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Serial number identifying one pure-read or hover intent on the GUI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntentSerial(u64);

impl IntentSerial {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Serial number identifying one logical ordered input attempt from the GUI.
///
/// Retrying the same [`InputSerial`] is rejected as [`SubmitRefusal::Duplicate`],
/// whereas distinct native repeat clicks issue distinct [`InputSerial`] values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct InputSerial(u64);

impl InputSerial {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Stable identifier of a hovered target on the GUI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HoverTargetId(u64);

impl HoverTargetId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Sequenced pause hold reserved when a window must hold play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct WindowHoldId(u64);

impl WindowHoldId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Stamp captured on button press and re-verified on release and submission so
/// world resets, in-game loads, viewer switches, or control rebinds invalidate
/// in-progress presses even at the same memory address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PressStamp {
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer_serial: ViewerSerial,
    pub binding_epoch: BindingEpoch,
    pub binding: BindingLifetime,
}

/// Bitmask of simulation-invalidated interface domains in [`WritebackKind::DirtyFlags`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DirtyDomainFlags(u64);

impl DirtyDomainFlags {
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u64 {
        self.0
    }
}

/// A validated name preserving the exact game text used for lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentKey(Arc<ScriptedControlName>);
impl ContentKey {
    pub fn from_bytes(bytes: impl AsRef<[u8]>) -> Result<Self, ScriptedNameError> {
        ScriptedControlName::try_from_bytes(bytes).map(Arc::new).map(Self)
    }
    pub fn new(key: impl AsRef<str>) -> Result<Self, ScriptedNameError> {
        ScriptedControlName::try_from_str(key.as_ref()).map(Arc::new).map(Self)
    }
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
    pub fn byte_len(&self) -> usize {
        self.0.byte_len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn to_scripted_name(&self) -> ScriptedControlName {
        self.0.as_ref().clone()
    }
}
impl From<ContentKey> for ScriptedControlName {
    fn from(key: ContentKey) -> Self {
        Arc::unwrap_or_clone(key.0)
    }
}
impl TryFrom<ScriptedControlName> for ContentKey {
    type Error = ScriptedNameError;
    fn try_from(name: ScriptedControlName) -> Result<Self, Self::Error> {
        name.checked().map(Arc::new).map(Self)
    }
}
impl AsRef<[u8]> for ContentKey {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}
impl fmt::Display for ContentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Encoded in-game calendar date value of a session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionDate(i32);

impl SessionDate {
    pub const fn new(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> i32 {
        self.0
    }
}

/// Clamped game speed step (`0..=4`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GameSpeedStep(u8);

impl GameSpeedStep {
    pub const fn new(step: u8) -> Self {
        Self(if step > 4 { 4 } else { step })
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

/// Distinct pause sources published with session time state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PauseSnapshot {
    pub player_paused: bool,
    pub native_window_holds: u32,
    pub ordered_window_holds: u32,
}

impl PauseSnapshot {
    pub const fn active_window_holds(self) -> u32 {
        self.native_window_holds.saturating_add(self.ordered_window_holds)
    }

    pub const fn is_paused(self) -> bool {
        self.player_paused || self.native_window_holds != 0 || self.ordered_window_holds != 0
    }
}

/// Speed policy and peer delay checks for this publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeedPermissions {
    pub unpause_allowed: bool,
    pub can_change: bool,
    pub resume_blocked: bool,
    pub faster_blocked: bool,
}

impl Default for SpeedPermissions {
    fn default() -> Self {
        Self { unpause_allowed: true, can_change: true, resume_blocked: false, faster_blocked: false }
    }
}

/// Published session time and pause state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedTime {
    pub pause_settled_through: Option<Ticket>,
    pub speed_settled_through: Option<Ticket>,
    pub permissions: SpeedPermissions,
    pub date_text: GameText,
    pub date: SessionDate,
    pub speed: GameSpeedStep,
    pub pause: PauseSnapshot,
}

/// Published war taxes state, signed button frame (`1 + i32::from(raised)`),
/// eligibility, and both main and delayed formatted tooltip game strings for
/// the current actor country (supporting observe mode's country in view).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarTaxesSnapshot {
    pub actor: Tag,
    pub raised: bool,
    pub frame: SpriteFrame,
    pub eligible: bool,
    pub main_tooltip: GameText,
    pub delayed_tooltip: GameText,
}

impl WarTaxesSnapshot {
    pub fn variable_bytes(&self) -> usize {
        self.main_tooltip.byte_len().saturating_add(self.delayed_tooltip.byte_len())
    }
}

/// Published session sender, actor country, war taxes, and economy settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedPlayerState {
    pub session_sender: Tag,
    pub actor_country: Option<Tag>,
    pub topbar: Option<PublishedTopbar>,
    pub map_units: Box<[super::PublishedMapUnit]>,
    pub war_taxes: Option<WarTaxesSnapshot>,
    pub economy_sliders: EconomySliders,
}

impl PublishedPlayerState {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.map_units)
            + self.map_units.iter().map(|unit| size_of_val(&*unit.aboard)).sum::<usize>()
            + self.war_taxes.as_ref().map_or(0, WarTaxesSnapshot::variable_bytes)
            + self.topbar.as_ref().map_or(0, PublishedTopbar::variable_bytes)
    }
}

/// Small shared summary of one country published in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountrySummary {
    pub tag: Tag,
    pub overlord: Option<Tag>,
    pub capital: Option<ProvinceId>,
    pub owned_provinces: u32,
    pub prestige_milli: i32,
    pub treasury_milli: i64,
    pub adm_power: i32,
    pub dip_power: i32,
    pub mil_power: i32,
    pub war_taxes_raised: bool,
}

/// Shared country domain keeping active country order separate from tag lookup.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedCountries {
    summaries: Vec<CountrySummary>,
    active_order: Vec<Tag>,
}

impl PublishedCountries {
    pub fn summaries(&self) -> &[CountrySummary] {
        &self.summaries
    }

    pub fn active_order(&self) -> &[Tag] {
        &self.active_order
    }

    pub fn find_by_tag(&self, tag: Tag) -> Option<&CountrySummary> {
        let index = self.summaries.binary_search_by_key(&tag.index(), |c| c.tag.index()).ok()?;
        self.summaries.get(index).filter(|c| c.tag == tag)
    }

    pub fn contains_tag(&self, tag: Tag) -> bool {
        self.find_by_tag(tag).is_some()
    }

    pub fn clear(&mut self) {
        self.summaries.clear();
        self.active_order.clear();
    }
}

/// Small shared summary of one province published in full.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProvinceSummary {
    pub id: ProvinceId,
    pub owner: Option<Tag>,
    pub controller: Option<Tag>,
    pub base_tax_milli: i32,
    pub base_production_milli: i32,
    pub base_manpower_milli: i32,
    pub culture: ContentKey,
    pub state_flags: ProvinceStateFlags,
    pub visibility: ProvinceVisibility,
}

impl ProvinceSummary {
    pub fn variable_bytes(&self) -> usize {
        self.culture.byte_len()
    }
}

/// Shared province ownership and visibility domain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedProvinces {
    provinces: Vec<ProvinceSummary>,
}

impl PublishedProvinces {
    pub fn entries(&self) -> &[ProvinceSummary] {
        &self.provinces
    }

    pub fn get(&self, id: ProvinceId) -> Option<&ProvinceSummary> {
        self.provinces.binary_search_by_key(&id, |p| p.id).ok().map(|idx| &self.provinces[idx])
    }

    pub fn clear(&mut self) {
        self.provinces.clear();
    }
}

/// Bilateral opinion and relation flags toward one country for a selected target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountryRelationEntry {
    pub other: Tag,
    pub opinion_of_other: i16,
    pub other_opinion_of_target: i16,
    pub relation_flags: RelationFlags,
}

/// Relations gathered on demand for a selected target country.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetRelationsSnapshot {
    pub target: Tag,
    pub entries: Vec<CountryRelationEntry>,
}

impl TargetRelationsSnapshot {
    pub fn variable_bytes(&self) -> usize {
        self.entries.capacity().saturating_mul(std::mem::size_of::<CountryRelationEntry>())
    }
}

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
struct PureOperationKey<'a> {
    tag_kind: u8,
    target_tag: u64,
    spec: Option<&'a ScriptedWindowTreeSpec>,
    hover_route: Option<HoverRoute>,
    hover_hit: Option<&'a HoverHitTarget>,
    modifiers: Option<(bool, bool, bool)>,
    name: Option<&'a ContentKey>,
}

impl PureOperation {
    fn ord_key(&self) -> PureOperationKey<'_> {
        match self {
            Self::WarTaxes => PureOperationKey { tag_kind: 0, target_tag: 0, spec: None, hover_route: None, hover_hit: None, modifiers: None, name: None },
            Self::Relations { target } => {
                PureOperationKey { tag_kind: 1, target_tag: target.0, spec: None, hover_route: None, hover_hit: None, modifiers: None, name: None }
            }
            Self::CustomGuiWindow { spec } => {
                PureOperationKey { tag_kind: 2, target_tag: 0, spec: Some(spec.as_ref()), hover_route: None, hover_hit: None, modifiers: None, name: None }
            }
            Self::PureHover { route, hit, modifiers } => PureOperationKey {
                tag_kind: 3,
                target_tag: 0,
                spec: None,
                hover_route: Some(*route),
                hover_hit: Some(hit),
                modifiers: Some((modifiers.shift, modifiers.ctrl, modifiers.alt)),
                name: None,
            },
            Self::Rule { key } => {
                PureOperationKey { tag_kind: 4, target_tag: 0, spec: None, hover_route: None, hover_hit: None, modifiers: None, name: Some(key) }
            }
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
            Self::Rule(v) => v.variable_bytes(),
        }
    }
}

/// Captured pure-read entry inside a [`Publication`], sorted by [`DemandKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedDemand {
    pub key: DemandKey,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
    pub value: ResolvedDemand,
}

/// Immutable publication of world data and demand results for the GUI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Publication {
    root: PublicationRoot,
    sequence: PublicationSeq,
    time: PublishedTime,
    player: PublishedPlayerState,
    pub(crate) alerts: Option<PublishedAlerts>,
    pub(crate) outliner: Option<Box<PublishedOutliner>>,
    countries: PublishedCountries,
    provinces: PublishedProvinces,
    demands: Vec<CapturedDemand>,
    variable_bytes: usize,
}

impl Publication {
    pub(crate) fn new_placeholder(root: PublicationRoot, sequence: PublicationSeq) -> Self {
        Self {
            root,
            sequence,
            time: PublishedTime::default(),
            player: PublishedPlayerState::default(),
            alerts: None,
            outliner: None,
            countries: PublishedCountries::default(),
            provinces: PublishedProvinces::default(),
            demands: Vec::new(),
            variable_bytes: 0,
        }
    }

    /// Release nested payloads as soon as the slot is free. Keep room for
    /// ordinary captures, without pinning an overhaul or demand burst.
    pub(crate) fn recycle(&mut self) {
        self.time = PublishedTime::default();
        // Replacing the boxed unit slice releases its entire allocation and all cargo.
        self.player = PublishedPlayerState::default();
        self.alerts = None;
        self.outliner = None;
        self.countries.clear();
        self.provinces.clear();
        self.demands.clear();
        self.countries.summaries.shrink_to(2048);
        self.countries.active_order.shrink_to(2048);
        self.provinces.provinces.shrink_to(RETAINED_PROVINCES);
        self.demands.shrink_to(32);
        self.variable_bytes = 0;
    }

    pub(crate) fn reset_for_build(&mut self, root: PublicationRoot, sequence: PublicationSeq) {
        self.root = root;
        self.sequence = sequence;
        self.recycle();
    }

    pub(crate) fn set_root_revision(&mut self, revision: Revision) {
        self.root.revision = revision;
    }

    pub const fn root(&self) -> PublicationRoot {
        self.root
    }

    pub const fn sequence(&self) -> PublicationSeq {
        self.sequence
    }

    pub(crate) fn stamp_time(&mut self, count: usize, pause: Option<Ticket>, speed: Option<Ticket>) {
        self.time.pause_settled_through = pause;
        self.time.speed_settled_through = speed;
        self.time.pause.ordered_window_holds = count as u32;
    }

    pub const fn time(&self) -> &PublishedTime {
        &self.time
    }

    pub fn map_units(&self) -> &[super::PublishedMapUnit] {
        &self.player.map_units
    }

    pub const fn player(&self) -> &PublishedPlayerState {
        &self.player
    }

    pub const fn countries(&self) -> &PublishedCountries {
        &self.countries
    }

    pub const fn provinces(&self) -> &PublishedProvinces {
        &self.provinces
    }

    pub fn demands(&self) -> &[CapturedDemand] {
        &self.demands
    }

    pub fn get_demand(&self, key: &DemandKey) -> Option<&CapturedDemand> {
        self.demands.binary_search_by(|entry| entry.key.cmp(key)).ok().map(|idx| &self.demands[idx])
    }

    pub const fn variable_bytes(&self) -> usize {
        self.variable_bytes
    }
}

/// Bounded builder populating one recycled [`Publication`] slot on the
/// simulation thread outside the mailbox lock, reusing existing `Vec` capacity.
pub struct PublicationBuilder<'a> {
    target: &'a mut Publication,
}

impl<'a> PublicationBuilder<'a> {
    pub(crate) fn wrap(target: &'a mut Publication) -> Self {
        Self { target }
    }

    pub const fn root(&self) -> PublicationRoot {
        self.target.root
    }

    pub const fn sequence(&self) -> PublicationSeq {
        self.target.sequence
    }

    pub fn set_time(&mut self, time: PublishedTime) -> Result<(), CapacityError> {
        let updated = self.target.variable_bytes - self.target.time.date_text.byte_len() + time.date_text.byte_len();
        if updated > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated });
        }
        self.target.variable_bytes = updated;
        self.target.time = time;
        Ok(())
    }
    pub(crate) fn apply_pause(&mut self, op: PauseInput) {
        let time = &mut self.target.time;
        match op {
            PauseInput::ResumeAll => time.pause = PauseSnapshot::default(),
            PauseInput::SetPlayerPaused(paused) => time.pause.player_paused = paused,
            PauseInput::ReleaseWindowHold(_) => time.pause.ordered_window_holds = time.pause.ordered_window_holds.saturating_sub(1),
        }
    }

    pub fn set_player(&mut self, player: PublishedPlayerState) -> Result<(), CapacityError> {
        let old_bytes = self.target.player.variable_bytes();
        let new_bytes = player.variable_bytes();
        let updated = self.target.variable_bytes.saturating_sub(old_bytes).saturating_add(new_bytes);
        if updated > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated });
        }
        self.target.variable_bytes = updated;
        self.target.player = player;
        Ok(())
    }

    pub(crate) fn set_panels(&mut self, alerts: Option<PublishedAlerts>, outliner: Option<Box<PublishedOutliner>>) -> Result<(), CapacityError> {
        let cost = |a: &Option<PublishedAlerts>, o: Option<&PublishedOutliner>| {
            a.as_ref().map_or(0, PublishedAlerts::variable_bytes) + o.map_or(0, |rows| size_of::<PublishedOutliner>() + rows.variable_bytes())
        };
        let updated = self
            .target
            .variable_bytes
            .saturating_sub(cost(&self.target.alerts, self.target.outliner.as_deref()))
            .saturating_add(cost(&alerts, outliner.as_deref()));
        if updated > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated });
        }
        self.target.variable_bytes = updated;
        self.target.alerts = alerts;
        self.target.outliner = outliner;
        Ok(())
    }

    /// Populates countries and active country order in place, reusing the
    /// recycled slot's `Vec` allocations without reallocating.
    pub fn fill_countries(
        &mut self,
        summaries: impl IntoIterator<Item = CountrySummary>,
        active_order: impl IntoIterator<Item = Tag>,
    ) -> Result<(), CapacityError> {
        self.target.countries.summaries.clear();
        for summary in summaries {
            if self.target.countries.summaries.len() >= MAX_PUBLISHED_COUNTRIES {
                self.target.countries.summaries.clear();
                return Err(CapacityError { limit: MAX_PUBLISHED_COUNTRIES, requested: MAX_PUBLISHED_COUNTRIES + 1 });
            }
            self.target.countries.summaries.push(summary);
        }
        let countries = &mut self.target.countries;
        if !countries.summaries.is_sorted_by_key(|c| c.tag.index()) {
            countries.summaries.sort_unstable_by_key(|c| c.tag.index());
        }
        countries.active_order.clear();
        for tag in active_order {
            if self.target.countries.active_order.len() >= MAX_PUBLISHED_COUNTRIES {
                self.target.countries.summaries.clear();
                self.target.countries.active_order.clear();
                return Err(CapacityError { limit: MAX_PUBLISHED_COUNTRIES, requested: MAX_PUBLISHED_COUNTRIES + 1 });
            }
            self.target.countries.active_order.push(tag);
        }
        Ok(())
    }

    /// Populates province summaries in place, reusing the recycled slot's
    /// `Vec<ProvinceSummary>` capacity without reallocating.
    pub fn fill_provinces(&mut self, provinces: impl IntoIterator<Item = ProvinceSummary>) -> Result<(), CapacityError> {
        let old_bytes: usize = self.target.provinces.provinces.iter().map(ProvinceSummary::variable_bytes).sum();
        self.target.variable_bytes = self.target.variable_bytes.saturating_sub(old_bytes);
        self.target.provinces.provinces.clear();

        // The live iterator filters the native array. Its upper bound avoids
        // geometric growth without reserving an overhaul map for every save.
        let provinces = provinces.into_iter();
        if let Some(count) = provinces.size_hint().1 {
            self.target.provinces.provinces.reserve_exact(count.min(MAX_PUBLISHED_PROVINCES));
        }
        let mut added_bytes = 0usize;
        for province in provinces {
            if self.target.provinces.provinces.len() >= MAX_PUBLISHED_PROVINCES {
                self.target.provinces.provinces.clear();
                return Err(CapacityError { limit: MAX_PUBLISHED_PROVINCES, requested: MAX_PUBLISHED_PROVINCES + 1 });
            }
            added_bytes = added_bytes.saturating_add(province.variable_bytes());
            let projected = self.target.variable_bytes.saturating_add(added_bytes);
            if projected > MAX_PUBLICATION_VARIABLE_BYTES {
                self.target.provinces.provinces.clear();
                return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: projected });
            }
            self.target.provinces.provinces.push(province);
        }
        let entries = &mut self.target.provinces.provinces;
        if !entries.is_sorted_by_key(|p| p.id) {
            entries.sort_unstable_by_key(|p| p.id);
        }
        self.target.variable_bytes = self.target.variable_bytes.saturating_add(added_bytes);
        Ok(())
    }

    /// Validates the key and answer before changing the publication. If a
    /// payload exceeds the byte limit, the caller can still insert a zero-byte
    /// `ResolvedDemand::Unavailable(DemandUnavailable::BudgetExceeded)`.
    pub fn insert_demand(&mut self, key: DemandKey, intent: IntentSerial, binding: BindingLifetime, value: ResolvedDemand) -> Result<(), DemandWriteError> {
        key.validate_spec()?;
        match (&key.operation, &value) {
            (_, ResolvedDemand::Unavailable(_))
            | (PureOperation::WarTaxes, ResolvedDemand::WarTaxes(_))
            | (PureOperation::PureHover { .. }, ResolvedDemand::PureHover(_))
            | (PureOperation::Rule { .. }, ResolvedDemand::Rule(_)) => {}
            (PureOperation::Relations { target }, ResolvedDemand::Relations(snapshot)) if snapshot.target == *target => {}
            (PureOperation::CustomGuiWindow { spec }, ResolvedDemand::CustomGuiWindow(window)) => {
                window.validate_against(spec).map_err(|_| DemandWriteError::InvalidCustomGuiTree)?;
            }
            _ => return Err(DemandWriteError::KindMismatch),
        }
        let added_bytes = value.variable_bytes();
        match self.target.demands.binary_search_by(|entry| entry.key.cmp(&key)) {
            Ok(idx) => {
                let prev_bytes = self.target.demands[idx].value.variable_bytes();
                let updated = self.target.variable_bytes.saturating_sub(prev_bytes).saturating_add(added_bytes);
                if updated > MAX_PUBLICATION_VARIABLE_BYTES {
                    return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated }.into());
                }
                self.target.variable_bytes = updated;
                self.target.demands[idx] = CapturedDemand { key: key.compact(), intent, binding, value };
                Ok(())
            }
            Err(idx) => {
                if self.target.demands.len() >= MAX_DEMAND_ENTRIES {
                    return Err(CapacityError { limit: MAX_DEMAND_ENTRIES, requested: self.target.demands.len() + 1 }.into());
                }
                let updated = self.target.variable_bytes.saturating_add(added_bytes);
                if updated > MAX_PUBLICATION_VARIABLE_BYTES {
                    return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated }.into());
                }
                self.target.variable_bytes = updated;
                self.target.demands.insert(idx, CapturedDemand { key: key.compact(), intent, binding, value });
                Ok(())
            }
        }
    }
}

impl OrderedCommand {
    /// Submit the whole sequence with one submit_batch. The session can still
    /// see the old task when the move is constructed.
    pub fn confirmed_mission_move(prompt: &MissionCancelPrompt) -> impl Iterator<Item = Self> + '_ {
        let kind = prompt.kind.mission();
        let actor = prompt.actor;
        let cancellations = prompt.cancel_armies.iter().map(move |&army| Self::CancelUnitMission { actor, army, kind });
        cancellations.chain(prompt.order.moves().map(move |order| Self::MoveUnits { actor, destination: prompt.destination, order }))
    }
}

/// Identities captured while the native confirmation is being built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionMoveConfirmation {
    pub actor: Tag,
    pub moving_unit: MapUnitId,
    pub armies: Box<[(MapUnitId, ArmyMissionKind)]>,
    pub destination: ProvinceId,
    pub shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedStepDirection {
    Faster,
    Slower,
}

impl SpeedStepDirection {
    pub fn predict(self, speed: GameSpeedStep) -> GameSpeedStep {
        GameSpeedStep::new(match self {
            Self::Faster => speed.get() + 1,
            Self::Slower => speed.get().saturating_sub(1),
        })
    }
}

/// Pure-value semantic command payload admitted 1:1 with a [`Ticket`] through
/// `submit` or `submit_batch`.
///
/// Economy slider commits expand on the GUI thread in native order (colonies,
/// corruption, missionaries, then armies and fleets together when both exist)
/// and submit atomically via `Executor::submit_batch`, giving each native
/// `CCommand*` instance its own 1:1 [`Ticket`] lifecycle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderedCommand {
    Outliner {
        actor: Tag,
        key: OutlinerRowKey,
        order: OutlinerOrder,
    },
    ConfirmMissionCancelMove(MissionMoveConfirmation),
    ChangeSpeed(SpeedStepDirection),
    CancelUnitMission {
        actor: Tag,
        army: MapUnitId,
        kind: ArmyMissionKind,
    },
    MoveUnits {
        actor: Tag,
        destination: ProvinceId,
        order: UnitMove,
    },
    SelectEventOption {
        actor: Tag,
        pending_id: QuestionId,
        /// Numeric definition ID captured from the bound event window.
        event_id: EventNumber,
        seed: i32,
        option: EventOptionIndex,
    },
    ExecuteDecision {
        actor: Tag,
        decision_name: ScriptedName,
        seed: DecisionSeed,
    },
    /// War taxes toggle targeting the explicit opposite setting of the bound actor.
    WarTaxes {
        actor: Tag,
        expected_raised: bool,
        target_raised: bool,
    },
    /// Colonial maintenance slider post (`0x5d9d50`, permille `0..=1000`).
    ColonialMaintenance {
        actor: Tag,
        permille: Permille,
    },
    /// Root-out-corruption slider post (`0x5dbfd0`, permille `0..=1000`).
    RootOutCorruption {
        actor: Tag,
        permille: Permille,
    },
    /// Missionary maintenance slider post (`0x5da120`, permille `0..=1000`).
    MissionaryMaintenance {
        actor: Tag,
        permille: Permille,
    },
    /// Combined land and naval maintenance slider post (`change_maintenance`
    /// `0x5d9880`), emitted only when both army and fleet slider controls are
    /// present on the economy page (`0..=1000`).
    LandNavalMaintenance {
        actor: Tag,
        land_permille: Permille,
        naval_permille: Permille,
    },
    CustomButton(ClickCustomButton),
    /// Serialized written game command constructed via `read` + `came_back`.
    Written {
        actor: Option<Tag>,
        written: GameText,
    },
}

/// Native economy page pricing path triggered on the GUI thread, preserving
/// seed-from-settings, row-refresh temporary `-1000` prices, ten-slot balance
/// guard, and tab visibility updates distinctly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EconomyPricingAction {
    /// Page open or post-step reopen (`0xeb7840`): seeds the four simulation
    /// prices from `actor`'s current simulation-side country settings without
    /// testing the ten control slots or nested update guard.
    SeedFromCountrySettings {
        actor: Tag,
    },
    /// Row refresh (`0xeb7cb0`): stores `-1000` temporary prices first, then
    /// recalculates the four simulation prices from `sliders` without checking
    /// the ten control slots.
    RowRefresh {
        actor: Tag,
        sliders: EconomySliders,
    },
    /// Recalculate only when all ten controls are present.
    BalanceUpdate {
        actor: Tag,
        controls: EconomyControlSlots,
        sliders: EconomySliders,
    },
    PageRecreated,
    /// Page open state or selected tab changed without recalculating prices.
    VisibilityOnly,
}

/// Economy page visibility, selected tab, and pricing action sent in the
/// ordered input stream before input and after the time step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EconomyPreviewInput {
    pub any_country_page_open: bool,
    pub selected_page: Option<CountryPageIndex>,
    pub action: EconomyPricingAction,
}

/// Side-effecting hover script evaluation submitted once in the ordered input
/// stream so `trigger_switch`, temporary event targets, and random state run
/// in native order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderedHoverInput {
    pub target: HoverTargetId,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
    pub route: HoverRoute,
    pub hit: HoverHitTarget,
    pub scope: DemandScope,
    pub modifiers: HeldModifiers,
}

/// Distinct player pause, and window hold operations applied in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseInput {
    SetPlayerPaused(bool),
    ReleaseWindowHold(WindowHoldId),
    /// Clears player pause and window holds reserved through admission.
    ResumeAll,
}

/// Payload variants accepted by `submit` and `submit_batch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputPayload {
    Command { binding: BindingLifetime, command: OrderedCommand },
    EconomyPreview(EconomyPreviewInput),
    HoverScript(OrderedHoverInput),
    Pause(PauseInput),
}

impl InputPayload {
    /// Number of batch-immediate event slots + permanent terminal-receipt slot
    /// required before dispatching this ordered input.
    ///
    /// For commands that post without settling in the same batch, the second
    /// reserved slot transfers directly to the unsettled ticket so its later
    /// terminal `Settled` receipt can never be lost even when the event queue
    /// is otherwise full.
    pub const fn required_event_slots(&self) -> usize {
        match self {
            // 1 `Posted` receipt + 1 permanent `Settled` receipt slot.
            Self::Command { .. } => 2,
            // 1 `HoverResolved` event + 1 `Settled` receipt slot.
            Self::HoverScript(_) => 2,
            // 1 `Settled` receipt slot.
            Self::EconomyPreview(_) | Self::Pause(_) => 1,
        }
    }

    pub const fn may_pin_hover_root(&self) -> bool {
        matches!(self, Self::HoverScript(_))
    }
}

/// Ordered input submission envelope carrying serial and expected context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderedInput {
    pub serial: InputSerial,
    pub session: SessionId,
    pub incarnation: WorldIncarnation,
    pub viewer_serial: ViewerSerial,
    pub press: Option<PressStamp>,
    pub payload: InputPayload,
}

impl OrderedInput {
    pub fn new(serial: InputSerial, session: SessionId, incarnation: WorldIncarnation, viewer_serial: ViewerSerial, payload: InputPayload) -> Self {
        Self { serial, session, incarnation, viewer_serial, press: None, payload }
    }

    pub fn with_press(mut self, press: PressStamp) -> Self {
        self.press = Some(press);
        self
    }
}

/// Explicit refusal returned by `submit` / `submit_batch` before consumption.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubmitRefusal {
    /// A scripted name is empty, exceeds its byte limit or contains a NUL.
    InvalidName,
    /// Bounded ordered input queue or unsettled ticket ledger is full.
    Full,
    /// Retried submission with an [`InputSerial`] already pending, running, or
    /// recently admitted in the active world and viewer context.
    Duplicate,
    /// Session, world incarnation, viewer serial, press stamp, or executor
    /// lifecycle has moved on.
    Expired,
}

/// Handle returned on `submit` tracking delivery and terminal outcome separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticket(NonZeroU64);

impl Ticket {
    pub(crate) const fn new(raw: u64) -> Self {
        match NonZeroU64::new(raw) {
            Some(v) => Self(v),
            None => unreachable!(),
        }
    }

    pub const fn get(self) -> u64 {
        self.0.get()
    }
}

/// Admission and delivery tracking of an accepted [`Ticket`], separate from its
/// terminal execution outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketDelivery {
    /// Admitted into the bus FIFO queue, awaiting simulation dispatch.
    Queued,
    /// Picked up by the simulation thread.
    Dispatched,
    /// Pushed into the native session local command handler, accumulating how
    /// many native session checks postponed it before final execution.
    Posted { postponed_count: u32 },
    /// Refused before pushing into the native session handler.
    RefusedBeforePost,
}

/// Unique terminal outcome settled at most once per [`Ticket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketOutcome {
    /// Passed session checks and executed (or completed ordered evaluation).
    Executed,
    /// Ordered evaluation and its effects ran, but the display output was
    /// dropped because the hover target or binding became obsolete or no
    /// publication root was available. Callers must not retry the input.
    ExecutedDisplayDropped,
    /// Failed target validation or native session command check.
    Rejected,
    /// Dropped/destroyed from the native command queue without executing.
    Discarded,
    /// Revoked by world reset, in-game load, viewer switch (if unposted), idler
    /// switch, or shutdown.
    Revoked,
}

/// Combined status snapshot of one [`Ticket`], keeping delivery separate from
/// terminal outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TicketStatus {
    pub serial: InputSerial,
    pub delivery: TicketDelivery,
    pub outcome: Option<TicketOutcome>,
}

/// Transition reported in a FIFO [`CommandReceipt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReceiptTransition {
    Posted,
    Settled {
        outcome: TicketOutcome,
        postponed_count: u32,
        /// First revision that includes the executed time input.
        applied_revision: Option<Revision>,
        /// Native speed at the end of the session update.
        settled_speed: Option<GameSpeedStep>,
    },
}

/// FIFO receipt emitted for ticket delivery and terminal outcome transitions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandReceipt {
    pub ticket: Ticket,
    pub serial: InputSerial,
    pub transition: ReceiptTransition,
}

/// Graphical invalidation domain sent in [`WritebackKind::GraphicalInvalidation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidationKind {
    MapColors,
    Borders,
    Flags,
    Icons,
    Names,
}

/// Selection target communicated from simulation writeback to the OS main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionTarget {
    Cleared,
    Province(ProvinceId),
    Country(Tag),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EconomySliderWriteback {
    Colonial { actor: Tag, permille: Permille },
    RootOutCorruption { actor: Tag, permille: Permille },
    Missionary { actor: Tag, permille: Permille },
    LandNaval { actor: Tag, land: Permille, naval: Permille },
}

impl EconomySliderWriteback {
    pub const fn actor(self) -> Tag {
        match self {
            Self::Colonial { actor, .. } | Self::RootOutCorruption { actor, .. } | Self::Missionary { actor, .. } | Self::LandNaval { actor, .. } => actor,
        }
    }
}
impl std::hash::Hash for EconomySliderWriteback {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        std::mem::discriminant(self).hash(state);
        self.actor().0.hash(state);
        match self {
            Self::Colonial { permille, .. } | Self::RootOutCorruption { permille, .. } | Self::Missionary { permille, .. } => permille.hash(state),
            Self::LandNaval { land, naval, .. } => (land, naval).hash(state),
        }
    }
}

/// Ordered simulation-to-GUI writeback and navigation notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WritebackKind {
    HideMissionStatusPanel(ArmyMissionKind),
    MissionCancelPrompt(MissionCancelPrompt),
    /// The original ticket ends here. Acceptance submits a new confirmed group.
    AutoTransportPrompt {
        ticket: Ticket,
        prompt: AutoTransportPrompt,
    },
    /// Original slider values sent back even when country settings clamped them.
    EconomySliders(EconomySliderWriteback),
    DirtyFlags {
        flags: DirtyDomainFlags,
    },
    ListChanged {
        list: ContentKey,
    },
    GraphicalInvalidation {
        kind: InvalidationKind,
    },
    SelectionChanged {
        target: SelectionTarget,
    },
    WindowChange {
        window: ContentKey,
        open: bool,
    },
    QuestionOpened {
        question: QuestionId,
    },
    Sound {
        sound_name: ContentKey,
    },
}

impl WritebackKind {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::MissionCancelPrompt(prompt) => prompt.variable_bytes(),
            Self::AutoTransportPrompt { prompt, .. } => prompt.variable_bytes(),
            Self::ListChanged { list } => list.byte_len(),
            Self::WindowChange { window, .. } => window.byte_len(),
            Self::Sound { sound_name } => sound_name.byte_len(),
            Self::HideMissionStatusPanel(_)
            | Self::EconomySliders(_)
            | Self::DirtyFlags { .. }
            | Self::GraphicalInvalidation { .. }
            | Self::SelectionChanged { .. }
            | Self::QuestionOpened { .. } => 0,
        }
    }
}

/// Simulation-side writeback notification delivered in FIFO order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimulationWriteback {
    pub root: Option<PublicationRoot>,
    pub kind: WritebackKind,
}

impl SimulationWriteback {
    pub fn variable_bytes(&self) -> usize {
        self.kind.variable_bytes()
    }
}

/// Ordered hover script result delivered together with its pinned [`PublicationRoot`].
///
/// Its matching immutable [`Publication`] remains pinned in the ring's `pickup`
/// slot and is read exclusively through [`super::PublicationLease`] (`Executor::acquire`),
/// so dropping the reader lease always runs under the mailbox lock and wakes
/// any waiting simulation build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedHoverEvent {
    pub ticket: Ticket,
    pub serial: InputSerial,
    pub target: HoverTargetId,
    pub intent: IntentSerial,
    pub binding: BindingLifetime,
    pub root: PublicationRoot,
    pub outcome: HoverRouteOutcome,
}

/// FIFO event consumed once via `take_events()`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublicationEvent {
    Receipt(CommandReceipt),
    Writeback(SimulationWriteback),
    HoverResolved(Box<ResolvedHoverEvent>),
}

impl PublicationEvent {
    pub(super) fn variable_bytes(&self) -> usize {
        match self {
            Self::Receipt(_) => 0,
            Self::Writeback(wb) => wb.variable_bytes(),
            Self::HoverResolved(hover) => hover.outcome.variable_bytes(),
        }
    }
}

#[cfg(test)]
mod recycling_tests {
    use super::*;

    #[test]
    fn recycling_releases_burst_storage_before_the_next_checkout() {
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(0)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        let mut data = Publication::new_placeholder(root, PublicationSeq::new(1));
        data.countries.summaries.reserve(MAX_PUBLISHED_COUNTRIES);
        data.countries.active_order.reserve(MAX_PUBLISHED_COUNTRIES);
        data.provinces.provinces.reserve(MAX_PUBLISHED_PROVINCES);
        data.demands.reserve(MAX_DEMAND_ENTRIES);
        data.recycle();
        assert!(data.countries.summaries.capacity() <= 2048);
        assert!(data.countries.active_order.capacity() <= 2048);
        assert!(data.provinces.provinces.capacity() <= RETAINED_PROVINCES);
        assert!(data.demands.capacity() <= 32);
    }
}
