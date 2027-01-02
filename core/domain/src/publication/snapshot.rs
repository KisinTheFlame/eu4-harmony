use super::*;

use crate::Tag;
/// Maximum number of country summaries in one [`Publication`].
pub const MAX_PUBLISHED_COUNTRIES: usize = crate::MAX_COUNTRY_TAG_SLOTS;

/// Maximum number of province summaries in one [`Publication`].
pub const MAX_PUBLISHED_PROVINCES: usize = crate::MAX_PROVINCES;

/// Keep an ordinary map across builds, releasing larger allocations on recycle.
const RETAINED_PROVINCES: usize = 6_144;

/// Maximum total variable-length payload bytes (game text, content keys,
/// relation tables, and on-demand answers) stored in a single [`Publication`].
/// Allow a maximum-length culture on every province plus room for player and demand data.
pub const MAX_PUBLICATION_VARIABLE_BYTES: usize = MAX_PUBLISHED_PROVINCES * MAX_CONTENT_KEY_BYTES + 2 * 1024 * 1024;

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
    pub achievements_enabled: bool,
}

impl Default for SpeedPermissions {
    fn default() -> Self {
        Self { unpause_allowed: true, can_change: true, resume_blocked: false, faster_blocked: false, achievements_enabled: false }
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

/// Published session sender, actor country, and economy settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedPlayerState {
    pub has_player: bool,
    pub ironman: bool,
    pub observer_runs_time: bool,
    pub ai_preferences: Option<[u8; 0x44]>,
    pub session_sender: Tag,
    pub actor_country: Option<Tag>,
    pub topbar: Option<PublishedTopbar>,
    pub map_units: PublishedMapUnits,
    pub country_tabs: Option<crate::foreign::Tabs>,
    pub economy_sliders: EconomySliders,
}

impl PublishedPlayerState {
    pub fn variable_bytes(&self) -> usize {
        size_of_val(&*self.map_units.entries)
            + self.map_units.entries.iter().map(|unit| size_of_val(&*unit.aboard)).sum::<usize>()
            + self.topbar.as_ref().map_or(0, PublishedTopbar::variable_bytes)
    }
}

/// Small shared summary of one country published in full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountrySummary {
    pub interesting_to_viewer: bool,
    pub known_to_viewer: bool,
    pub great_power: bool,
    pub capital_position: Option<crate::dialogs::finder::Destination>,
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
    unowned_cores: std::collections::BTreeMap<i16, Box<[ProvinceId]>>,
}

impl PublishedCountries {
    pub fn summaries(&self) -> &[CountrySummary] {
        &self.summaries
    }

    pub fn active_order(&self) -> &[Tag] {
        &self.active_order
    }

    pub fn by_index(&self, index: i16) -> Option<&CountrySummary> {
        self.summaries.binary_search_by_key(&index, |c| c.tag.index()).ok().map(|i| &self.summaries[i])
    }
    pub fn find_by_tag(&self, tag: Tag) -> Option<&CountrySummary> {
        self.by_index(tag.index()).filter(|c| c.tag == tag)
    }

    pub fn unowned_cores(&self, tag: Tag) -> &[ProvinceId] {
        self.unowned_cores.get(&tag.index()).map_or(&[], Box::as_ref)
    }

    pub fn contains_tag(&self, tag: Tag) -> bool {
        self.find_by_tag(tag).is_some()
    }

    pub fn clear(&mut self) {
        self.summaries.clear();
        self.active_order.clear();
        self.unowned_cores.clear();
    }
}

/// A siege can be passed back to its native controller but never followed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SiegeIdentity(std::num::NonZeroUsize);

impl SiegeIdentity {
    pub fn from_native(address: usize) -> Option<Self> {
        std::num::NonZeroUsize::new(address).map(Self)
    }

    pub fn address(self) -> usize {
        self.0.get()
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
    pub displayable_siege: Option<SiegeIdentity>,
}

impl ProvinceSummary {
    pub fn variable_bytes(&self) -> usize {
        self.culture.byte_len()
    }
}

// Controller references are compared and reconstructed only within the
// array bound by this publication. Neither operation reads game memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ControllerArrayOrigin {
    stride: std::num::NonZeroUsize,
    first: std::num::NonZeroUsize,
    count: usize,
}

impl ControllerArrayOrigin {
    fn bind(first: usize, count: usize, stride: usize) -> Option<Self> {
        Some(Self { stride: std::num::NonZeroUsize::new(stride)?, first: std::num::NonZeroUsize::new(first)?, count })
    }

    fn slot(self, index: usize) -> Option<usize> {
        if !(1..self.count).contains(&index) {
            return None;
        }
        self.first.get().checked_add(index.checked_mul(self.stride.get())?)
    }

    fn index(self, reference: usize) -> Option<usize> {
        let offset = reference.checked_sub(self.first.get())?;
        let index = offset / self.stride.get();
        (self.slot(index)? == reference).then_some(index)
    }
}

/// Shared province ownership and visibility domain.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublishedProvinces {
    provinces: Vec<ProvinceSummary>,
    // Opaque origin for comparing native event references. The GUI never
    // follows it, and holes in the array must fail the summary lookup.
    origin: Option<ControllerArrayOrigin>,
}

impl PublishedProvinces {
    /// Compare an opaque native GUI controller slot without following it.
    pub fn identify(&self, reference: usize) -> Option<ProvinceId> {
        let id = ProvinceId::new(u32::try_from(self.origin?.index(reference)?).ok()?)?;
        self.get(id).map(|p| p.id)
    }

    /// Only for writing an opaque selection into a native GUI controller.
    /// The GUI must never dereference this value.
    pub fn province_controller_slot(&self, id: ProvinceId) -> Option<usize> {
        let _ = self.get(id)?;
        self.origin?.slot(id.get() as usize)
    }

    pub fn entries(&self) -> &[ProvinceSummary] {
        &self.provinces
    }

    pub fn get(&self, id: ProvinceId) -> Option<&ProvinceSummary> {
        self.provinces.binary_search_by_key(&id, |p| p.id).ok().map(|idx| &self.provinces[idx])
    }

    pub fn clear(&mut self) {
        self.provinces.clear();
        self.origin = None;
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

/// The serial distinguishes windows even when the game reuses their addresses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EventGoto {
    pub window: u64,
    pub option: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventTarget {
    pub province: ProvinceId,
    pub dest: crate::dialogs::finder::Destination,
    pub tooltip: GameText,
}

/// Drawing supplies its immutable payloads and the current retirement stamp.
/// The ring and queues have no dependency on the renderer or game objects.
pub trait Visuals {
    type Scene: std::fmt::Debug + Eq;
    type Flags: Clone + std::fmt::Debug + Eq;
    type Layers: Clone + std::fmt::Debug + Eq;
    type MeshStamp: Copy + std::fmt::Debug + Ord + Default;
    const PROVINCE_STRIDE: usize;
    const NODE_STRIDE: usize;
    fn mesh_stamp() -> Self::MeshStamp;
    fn flag_bytes(flags: &Self::Flags) -> usize;
}

/// Immutable publication of world data and demand results for the GUI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Publication<V: Visuals> {
    pub scene: Option<std::sync::Arc<V::Scene>>,
    pub flags: Option<V::Flags>,
    pub layers: Option<V::Layers>,
    pub mesh_stamp: V::MeshStamp,
    pub(super) data: PublicationData,
}

impl<V: Visuals> std::ops::Deref for Publication<V> {
    type Target = PublicationData;

    fn deref(&self) -> &PublicationData {
        &self.data
    }
}

/// The part every GUI pass can read without knowing how the map is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicationData {
    arrows: PublishedMovementArrows,
    root: PublicationRoot,
    sequence: PublicationSeq,
    time: PublishedTime,
    player: PublishedPlayerState,
    pub alerts: Option<PublishedAlerts>,
    pub outliner: Option<Box<PublishedOutliner>>,
    pub event_targets: std::collections::BTreeMap<EventGoto, EventTarget>,
    countries: PublishedCountries,
    provinces: PublishedProvinces,
    trade_node_origin: Option<ControllerArrayOrigin>,
    pub(super) demand_generation: u64,
    demands: Vec<CapturedDemand>,
    variable_bytes: usize,
}

impl<V: Visuals> Publication<V> {
    pub fn new_placeholder(root: PublicationRoot, sequence: PublicationSeq) -> Self {
        Self {
            mesh_stamp: Default::default(),
            scene: None,
            layers: None,
            flags: None,
            data: PublicationData {
                root,
                sequence,
                arrows: Default::default(),
                time: PublishedTime::default(),
                player: PublishedPlayerState::default(),
                alerts: None,
                outliner: None,
                event_targets: Default::default(),
                countries: PublishedCountries::default(),
                provinces: PublishedProvinces::default(),
                trade_node_origin: None,
                demand_generation: 0,
                demands: Vec::new(),
                variable_bytes: 0,
            },
        }
    }

    /// Release nested payloads as soon as the slot is free. Keep room for
    /// ordinary captures, without pinning an overhaul or demand burst.
    pub fn recycle(&mut self) {
        self.mesh_stamp = Default::default();
        self.scene = None;
        self.layers = None;
        self.flags = None;
        self.data.arrows = Default::default();
        self.data.time = PublishedTime::default();
        // Replacing the boxed unit slice releases its entire allocation and all cargo.
        self.data.player = PublishedPlayerState::default();
        self.data.alerts = None;
        self.data.outliner = None;
        self.data.event_targets.clear();
        self.data.countries.clear();
        self.data.provinces.clear();
        self.data.trade_node_origin = None;
        self.data.demands.clear();
        self.data.countries.summaries.shrink_to(2048);
        self.data.countries.active_order.shrink_to(2048);
        self.data.provinces.provinces.shrink_to(RETAINED_PROVINCES);
        self.data.demands.shrink_to(32);
        self.data.variable_bytes = 0;
    }

    pub fn reset_for_build(&mut self, root: PublicationRoot, sequence: PublicationSeq) {
        self.data.root = root;
        self.data.sequence = sequence;
        self.recycle();
    }

    pub fn set_root_revision(&mut self, revision: Revision) {
        self.data.root.revision = revision;
    }

    pub fn stamp_time(&mut self, count: usize, pause: Option<Ticket>, speed: Option<Ticket>) {
        self.data.time.pause_settled_through = pause;
        self.data.time.speed_settled_through = speed;
        self.data.time.pause.ordered_window_holds = count as u32;
    }
}

impl PublicationData {
    pub const fn root(&self) -> PublicationRoot {
        self.root
    }

    pub const fn sequence(&self) -> PublicationSeq {
        self.sequence
    }

    pub const fn time(&self) -> &PublishedTime {
        &self.time
    }

    /// Opaque native GUI controller slot. Never dereference it on the GUI thread.
    pub fn trade_node_controller_slot(&self, id: crate::alerts::TradeNodeId) -> Option<usize> {
        self.trade_node_origin?.slot(id.slot_index())
    }

    pub fn map_units(&self) -> &[super::PublishedMapUnit] {
        &self.player.map_units.entries
    }

    /// An absent unit establishes removal only when the visible list is complete.
    pub fn map_units_complete(&self) -> bool {
        self.player.map_units.complete
    }

    pub fn arrows(&self) -> &[PublishedUnitArrow] {
        &self.arrows.entries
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
pub struct PublicationBuilder<'a, V: Visuals> {
    target: &'a mut Publication<V>,
}

impl<'a, V: Visuals> PublicationBuilder<'a, V> {
    pub fn wrap(target: &'a mut Publication<V>) -> Self {
        Self { target }
    }

    pub const fn root(&self) -> PublicationRoot {
        self.target.data.root
    }

    pub const fn sequence(&self) -> PublicationSeq {
        self.target.data.sequence
    }

    pub fn event_target(&mut self, key: EventGoto, target: EventTarget) {
        let requested = self.target.data.variable_bytes + size_of::<EventGoto>() + size_of::<EventTarget>() + target.tooltip.byte_len();
        if requested <= MAX_PUBLICATION_VARIABLE_BYTES {
            self.target.data.variable_bytes = requested;
            self.target.data.event_targets.insert(key, target);
        }
    }

    pub fn set_time(&mut self, time: PublishedTime) -> Result<(), CapacityError> {
        let updated = self.target.data.variable_bytes - self.target.data.time.date_text.byte_len() + time.date_text.byte_len();
        if updated > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated });
        }
        self.target.data.variable_bytes = updated;
        self.target.data.time = time;
        Ok(())
    }
    pub fn apply_pause(&mut self, op: PauseInput) {
        let time = &mut self.target.data.time;
        match op {
            PauseInput::ResumeAll => time.pause = PauseSnapshot::default(),
            PauseInput::SetPlayerPaused(paused) => time.pause.player_paused = paused,
            PauseInput::ReleaseWindowHold(_) => time.pause.ordered_window_holds = time.pause.ordered_window_holds.saturating_sub(1),
        }
    }

    pub fn set_visuals(&mut self, flags: V::Flags, arrows: PublishedMovementArrows) -> Result<(), CapacityError> {
        let old = self.target.flags.as_ref().map_or(0, V::flag_bytes) + self.target.data.arrows.variable_bytes();
        let requested = self.target.data.variable_bytes - old + V::flag_bytes(&flags) + arrows.variable_bytes();
        if requested > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested });
        }
        self.target.data.variable_bytes = requested;
        self.target.flags = Some(flags);
        self.target.data.arrows = arrows;
        Ok(())
    }

    pub fn set_player(&mut self, player: PublishedPlayerState) -> Result<(), CapacityError> {
        let old_bytes = self.target.data.player.variable_bytes();
        let new_bytes = player.variable_bytes();
        let updated = self.target.data.variable_bytes.saturating_sub(old_bytes).saturating_add(new_bytes);
        if updated > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated });
        }
        self.target.data.variable_bytes = updated;
        self.target.data.player = player;
        Ok(())
    }

    pub fn set_panels(&mut self, alerts: Option<PublishedAlerts>, outliner: Option<Box<PublishedOutliner>>) -> Result<(), CapacityError> {
        let cost = |a: &Option<PublishedAlerts>, o: Option<&PublishedOutliner>| {
            a.as_ref().map_or(0, PublishedAlerts::variable_bytes) + o.map_or(0, |rows| size_of::<PublishedOutliner>() + rows.variable_bytes())
        };
        let updated = self
            .target
            .data
            .variable_bytes
            .saturating_sub(cost(&self.target.data.alerts, self.target.data.outliner.as_deref()))
            .saturating_add(cost(&alerts, outliner.as_deref()));
        if updated > MAX_PUBLICATION_VARIABLE_BYTES {
            return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated });
        }
        self.target.data.variable_bytes = updated;
        self.target.data.alerts = alerts;
        self.target.data.outliner = outliner;
        Ok(())
    }

    /// Populates countries and active country order in place, reusing the
    /// recycled slot's `Vec` allocations without reallocating.
    pub fn fill_countries(
        &mut self,
        summaries: impl IntoIterator<Item = CountrySummary>,
        active_order: impl IntoIterator<Item = Tag>,
    ) -> Result<(), CapacityError> {
        self.target.data.countries.summaries.clear();
        for summary in summaries {
            if self.target.data.countries.summaries.len() >= MAX_PUBLISHED_COUNTRIES {
                self.target.data.countries.summaries.clear();
                return Err(CapacityError { limit: MAX_PUBLISHED_COUNTRIES, requested: MAX_PUBLISHED_COUNTRIES + 1 });
            }
            self.target.data.countries.summaries.push(summary);
        }
        let countries = &mut self.target.data.countries;
        if !countries.summaries.is_sorted_by_key(|c| c.tag.index()) {
            countries.summaries.sort_unstable_by_key(|c| c.tag.index());
        }
        countries.active_order.clear();
        for tag in active_order {
            if self.target.data.countries.active_order.len() >= MAX_PUBLISHED_COUNTRIES {
                self.target.data.countries.summaries.clear();
                self.target.data.countries.active_order.clear();
                return Err(CapacityError { limit: MAX_PUBLISHED_COUNTRIES, requested: MAX_PUBLISHED_COUNTRIES + 1 });
            }
            self.target.data.countries.active_order.push(tag);
        }
        Ok(())
    }

    pub fn shield_cores(&mut self, tag: Tag, cores: impl Iterator<Item = ProvinceId>) -> Result<(), CapacityError> {
        let cores: Box<[_]> = cores.filter(|&id| self.target.data.provinces.get(id).is_some_and(|p| p.owner != Some(tag))).collect();
        if !cores.is_empty() {
            let requested = self.target.data.variable_bytes + size_of_val(&*cores);
            if requested > MAX_PUBLICATION_VARIABLE_BYTES {
                return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested });
            }
            self.target.data.variable_bytes = requested;
            self.target.data.countries.unowned_cores.insert(tag.index(), cores);
        }
        Ok(())
    }

    pub fn bind_trade_nodes(&mut self, origin: usize, count: usize) {
        self.target.data.trade_node_origin = ControllerArrayOrigin::bind(origin, count, V::NODE_STRIDE);
    }

    pub fn bind_provinces(&mut self, first: usize, count: usize) {
        self.target.data.provinces.origin = ControllerArrayOrigin::bind(first, count, V::PROVINCE_STRIDE);
    }

    /// Populates province summaries in place, reusing the recycled slot's
    /// `Vec<ProvinceSummary>` capacity without reallocating.
    pub fn fill_provinces(&mut self, provinces: impl IntoIterator<Item = ProvinceSummary>) -> Result<(), CapacityError> {
        let old_bytes: usize = self.target.data.provinces.provinces.iter().map(ProvinceSummary::variable_bytes).sum();
        self.target.data.variable_bytes = self.target.data.variable_bytes.saturating_sub(old_bytes);
        self.target.data.provinces.clear();

        // The live iterator filters the native array. Its upper bound avoids
        // geometric growth without reserving an overhaul map for every save.
        let provinces = provinces.into_iter();
        if let Some(count) = provinces.size_hint().1 {
            self.target.data.provinces.provinces.reserve_exact(count.min(MAX_PUBLISHED_PROVINCES));
        }
        let mut added_bytes = 0usize;
        for province in provinces {
            if self.target.data.provinces.provinces.len() >= MAX_PUBLISHED_PROVINCES {
                self.target.data.provinces.provinces.clear();
                return Err(CapacityError { limit: MAX_PUBLISHED_PROVINCES, requested: MAX_PUBLISHED_PROVINCES + 1 });
            }
            added_bytes = added_bytes.saturating_add(province.variable_bytes());
            let projected = self.target.data.variable_bytes.saturating_add(added_bytes);
            if projected > MAX_PUBLICATION_VARIABLE_BYTES {
                self.target.data.provinces.provinces.clear();
                return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: projected });
            }
            self.target.data.provinces.provinces.push(province);
        }
        let entries = &mut self.target.data.provinces.provinces;
        if !entries.is_sorted_by_key(|p| p.id) {
            entries.sort_unstable_by_key(|p| p.id);
        }
        self.target.data.variable_bytes = self.target.data.variable_bytes.saturating_add(added_bytes);
        Ok(())
    }

    /// Keep the rest of the publication when an answer exceeds capacity.
    /// If even the key cannot fit, leave the demand uncaptured for the next revision.
    pub fn capture_demand(&mut self, key: &DemandKey, value: ResolvedDemand) -> Result<(), DemandWriteError> {
        match self.insert_demand(key.clone(), value) {
            Err(DemandWriteError::Capacity(_)) => match self.insert_demand(key.clone(), ResolvedDemand::Unavailable(DemandUnavailable::BudgetExceeded)) {
                Err(DemandWriteError::Capacity(_)) => {
                    eu4_harmony_core_base::log_once!("publication: no room for a demand key");
                    Ok(())
                }
                other => other,
            },
            other => other,
        }
    }

    /// Validate and charge both the key and its answer before changing the
    /// publication. An unavailable answer still needs room for its key.
    pub fn insert_demand(&mut self, key: DemandKey, value: ResolvedDemand) -> Result<(), DemandWriteError> {
        key.validate_spec()?;
        match (&key.operation, &value) {
            (_, ResolvedDemand::Unavailable(_))
            | (PureOperation::Development(_), ResolvedDemand::Development(_))
            | (PureOperation::Governance(_), ResolvedDemand::Governance(_))
            | (PureOperation::Foreign(_), ResolvedDemand::Foreign(_))
            | (PureOperation::Internal(_), ResolvedDemand::Internal(_))
            | (PureOperation::Mechanic(_), ResolvedDemand::Mechanic(_))
            | (PureOperation::Provinces(_), ResolvedDemand::Provinces(_))
            | (PureOperation::Units(_), ResolvedDemand::Units(_))
            | (PureOperation::Builders(_), ResolvedDemand::Builders(_))
            | (PureOperation::Dialogs(_), ResolvedDemand::Dialogs(_))
            | (PureOperation::PureHover { .. }, ResolvedDemand::PureHover(_))
            | (PureOperation::Rule { .. }, ResolvedDemand::Rule(_)) => {}
            (PureOperation::Relations { target }, ResolvedDemand::Relations(snapshot)) if snapshot.target == *target => {}
            (PureOperation::CustomGuiWindow { spec }, ResolvedDemand::CustomGuiWindow(window)) => {
                window.validate_against(spec).map_err(|_| DemandWriteError::InvalidCustomGuiTree)?;
            }
            _ => return Err(DemandWriteError::KindMismatch),
        }
        let key = key.compact();
        let added_bytes = key.variable_bytes().saturating_add(value.variable_bytes());
        match self.target.data.demands.binary_search_by(|entry| entry.key.cmp(&key)) {
            Ok(idx) => {
                let previous = &self.target.data.demands[idx];
                let prev_bytes = previous.key.variable_bytes().saturating_add(previous.value.variable_bytes());
                let updated = self.target.data.variable_bytes.saturating_sub(prev_bytes).saturating_add(added_bytes);
                if updated > MAX_PUBLICATION_VARIABLE_BYTES {
                    return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated }.into());
                }
                self.target.data.variable_bytes = updated;
                self.target.data.demands[idx] = CapturedDemand { key, value };
                Ok(())
            }
            Err(idx) => {
                if self.target.data.demands.len() >= MAX_DEMAND_ENTRIES {
                    return Err(CapacityError { limit: MAX_DEMAND_ENTRIES, requested: self.target.data.demands.len() + 1 }.into());
                }
                let updated = self.target.data.variable_bytes.saturating_add(added_bytes);
                if updated > MAX_PUBLICATION_VARIABLE_BYTES {
                    return Err(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: updated }.into());
                }
                self.target.data.variable_bytes = updated;
                self.target.data.demands.insert(idx, CapturedDemand { key, value });
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod recycling_tests {
    use super::*;

    struct TestVisuals;
    impl Visuals for TestVisuals {
        type Scene = ();
        type Flags = ();
        type Layers = ();
        type MeshStamp = u64;
        const PROVINCE_STRIDE: usize = 8;
        const NODE_STRIDE: usize = 8;
        fn mesh_stamp() -> u64 {
            7
        }
        fn flag_bytes(_: &()) -> usize {
            0
        }
    }

    fn publication() -> Publication<TestVisuals> {
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(0)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        Publication::new_placeholder(root, PublicationSeq::new(1))
    }

    #[test]
    fn demand_bytes_include_the_key_once_until_recycled() {
        let mut data = publication();
        let key = DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new("income").unwrap() });
        let answer = |s: &str| ResolvedDemand::Rule(RuleAnswer::Text(GameText::from_bytes(s.as_bytes()).unwrap()));
        for text in ["12", "12345", "1"] {
            PublicationBuilder::wrap(&mut data).insert_demand(key.clone(), answer(text)).unwrap();
            assert_eq!(data.demands.len(), 1);
            assert_eq!(data.variable_bytes(), "income".len() + text.len());
        }
        PublicationBuilder::wrap(&mut data).insert_demand(key.clone(), ResolvedDemand::Unavailable(DemandUnavailable::BudgetExceeded)).unwrap();
        assert_eq!(data.variable_bytes(), "income".len());
        data.recycle();
        assert!(data.demands.is_empty());
        assert_eq!(data.variable_bytes(), 0);
        PublicationBuilder::wrap(&mut data).insert_demand(key, answer("345")).unwrap();
        assert_eq!(data.variable_bytes(), "income".len() + 3);
    }

    #[test]
    fn a_key_that_cannot_fit_leaves_prior_answers_intact() {
        let mut snapshot = publication();
        let key = DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new("income").unwrap() });
        let other = DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new("tax").unwrap() });
        snapshot.data.variable_bytes = MAX_PUBLICATION_VARIABLE_BYTES - "income".len();
        let mut builder = PublicationBuilder::wrap(&mut snapshot);
        builder.capture_demand(&key, ResolvedDemand::Rule(RuleAnswer::Text(GameText::from_bytes(b"1").unwrap()))).unwrap();
        builder.capture_demand(&other, ResolvedDemand::Rule(RuleAnswer::Integer(1))).unwrap();
        assert_eq!(snapshot.variable_bytes(), MAX_PUBLICATION_VARIABLE_BYTES);
        assert_eq!(snapshot.get_demand(&key).unwrap().value, ResolvedDemand::Unavailable(DemandUnavailable::BudgetExceeded));
        assert!(snapshot.get_demand(&other).is_none());
    }

    #[test]
    fn shield_cores_exclude_owned_and_missing_provinces_and_expire_on_recycle() {
        let mut data = publication();
        let mut builder = PublicationBuilder::wrap(&mut data);
        let tag = Tag(0x0100_0001_0041_5246);
        let ids = [1, 2, 3].map(|p| ProvinceId::new(p).unwrap());
        builder
            .fill_provinces(ids[..2].iter().map(|&id| ProvinceSummary {
                id,
                owner: (id == ids[0]).then_some(tag),
                controller: None,
                base_tax_milli: 0,
                base_production_milli: 0,
                base_manpower_milli: 0,
                culture: ContentKey::default(),
                state_flags: ProvinceStateFlags::from_bits(0),
                visibility: ProvinceVisibility::Visible,
                displayable_siege: None,
            }))
            .unwrap();
        builder.shield_cores(tag, ids.into_iter()).unwrap();
        assert_eq!(data.countries().unowned_cores(tag), &[ids[1]]);
        data.recycle();
        assert!(data.countries().unowned_cores(tag).is_empty());
    }

    #[test]
    fn controller_slots_require_a_published_province_in_the_current_array() {
        let mut data = publication();
        let mut builder = PublicationBuilder::wrap(&mut data);
        let id = ProvinceId::new(2).unwrap();
        builder
            .fill_provinces([ProvinceSummary {
                displayable_siege: None,
                id,
                owner: None,
                controller: None,
                base_tax_milli: 0,
                base_production_milli: 0,
                base_manpower_milli: 0,
                culture: ContentKey::default(),
                state_flags: ProvinceStateFlags::from_bits(0),
                visibility: ProvinceVisibility::Visible,
            }])
            .unwrap();
        let first = 1usize << 32;
        builder.bind_provinces(first, 3);
        let slot = first + 2 * TestVisuals::PROVINCE_STRIDE;
        assert_eq!(data.provinces().province_controller_slot(id), Some(slot));
        assert_eq!(data.provinces().identify(slot), Some(id));
        assert_eq!(data.provinces().identify(slot + 1), None);
        assert_eq!(data.provinces().identify(first + TestVisuals::PROVINCE_STRIDE), None);
        assert_eq!(data.provinces().province_controller_slot(ProvinceId::new(1).unwrap()), None);
        PublicationBuilder::wrap(&mut data).bind_provinces(first, 2);
        assert_eq!(data.provinces().identify(slot), None);
        assert_eq!(data.provinces().province_controller_slot(id), None);
        assert_eq!(ControllerArrayOrigin::bind(usize::MAX, 3, 8).unwrap().slot(1), None);
        data.recycle();
        assert_eq!(data.provinces().identify(slot), None);
        assert_eq!(data.provinces().province_controller_slot(id), None);
    }

    #[test]
    fn recycling_releases_burst_storage_before_the_next_checkout() {
        let mut snapshot = publication();
        snapshot.data.countries.summaries.reserve(MAX_PUBLISHED_COUNTRIES);
        snapshot.data.countries.active_order.reserve(MAX_PUBLISHED_COUNTRIES);
        snapshot.data.provinces.provinces.reserve(MAX_PUBLISHED_PROVINCES);
        snapshot.data.demands.reserve(MAX_DEMAND_ENTRIES);
        PublicationBuilder::wrap(&mut snapshot).bind_trade_nodes(1, 5);
        snapshot.recycle();
        assert!(snapshot.trade_node_origin.is_none());
        assert!(snapshot.countries.summaries.capacity() <= 2048);
        assert!(snapshot.countries.active_order.capacity() <= 2048);
        assert!(snapshot.provinces.provinces.capacity() <= RETAINED_PROVINCES);
        assert!(snapshot.demands.capacity() <= 32);
    }

    #[test]
    fn a_revoked_build_cannot_publish_or_cover_retirements() {
        let context = WorldContext {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(0)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        let mut ring = PublicationRing::<TestVisuals>::new();
        let stale = ring.checkout_build(context.root(), 0).unwrap();
        ring.revoke_all_and_release_storage(true);
        assert!(ring.commit_build(stale, vec![]).is_none());
        assert!(ring.acquire_slot(&context).is_none());
        assert!(!ring.covers_retirements(&context, 7));

        let fresh = ring.checkout_build(context.root(), 1).unwrap();
        let data = ring.commit_build(fresh, vec![]).unwrap();
        assert_eq!(data.mesh_stamp, 7);
        assert!(ring.covers_retirements(&context, 7));
        assert!(!ring.covers_retirements(&context, 8));
        let acquired = ring.acquire_slot(&context).unwrap();
        assert_eq!(acquired.data.sequence(), data.sequence());
        ring.release_lease(acquired.slot, acquired.epoch);
    }
}
