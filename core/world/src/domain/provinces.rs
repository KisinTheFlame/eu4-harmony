//! The GUI supplies only a selection key. Resolve it in the current world
//! and publish values and orders with the exact same province identity.
mod actions;
pub(super) use actions::DEVELOP;
mod civic;
pub(super) use civic::{AREA_KEY, OWNER_KEY};
mod construction;
pub(in crate::domain) use construction::building_sprites;
pub(super) mod recruit;
pub(in crate::domain) use recruit::GOLDEN;
pub use recruit::{QueuedUnit, Recruitment, RecruitmentPanel, RecruitmentRow, RecruitmentValue};
mod clients;
pub use clients::ClientSetup;
mod economics;
mod minorities;
pub use minorities::{Expulsions, Minority, MinorityPicker};
mod military;
mod society;
mod values;
pub(in crate::domain) use construction::completion as construction_completion;
pub use construction::{map_constructions, map_progress_bars, MapConstruction, MapProgressBar, MapProgressKind};
pub use construction::{GridBuilding, GridOverlay, Plot, PlotKind};
pub use values::Revolution;
pub(super) mod cores;
pub use cores::{CoreShield, ShieldKind};
mod details;
pub(super) use details::ENACT;
mod projects;
pub use projects::{Boost, ProjectRow};
mod geography;
mod growth;
pub use geography::trade_modifier_images;
mod history;
pub use history::HistoryRow;
mod claim;
mod companies;
mod controls;
mod foreign;
mod hover;
mod overview;
mod prompts;
mod razing;
mod reads;
mod siege;
pub use siege::{SiegeArt, SiegeView};
mod status;
pub(super) use reads::{region_name, unrest};
mod state;
pub(super) use state::PRICE;
mod trade;
pub use trade::{EnvoyOption, IncomingNode, MerchantChoice, PowerModifier, TradeDetails, TradePolicy};
mod tribal;
pub use tribal::Colony;

use super::{dialogs::hover::trim_tooltip_bytes, foreign::merchants, ConfirmPrompt, ProvinceId, Tip};
use crate::{
    commands::{write, Block, NativeCommand},
    economy::GameText,
    Ctx, GResult, Province, Tag, World,
};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
use std::{
    hash::{BuildHasher, RandomState},
    sync::LazyLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum View {
    Province,
    Colony,
    Siege,
    Trade,
}

/// The low word locates one slot relative to the simulation's current
/// array. A separate fingerprint checks the full address, including when
/// the array crosses a 4 GiB boundary. Neither value is a native pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Query {
    pub view: View,
    pub detail: Detail,
    pub history: bool,
    pub minorities: MinorityPicker,
    position: u32,
    selection: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Detail {
    #[default]
    Main,
    State,
    Institutions,
    Buildings,
    BuildingsAndInstitutions,
    Edicts,
}
impl Detail {
    pub const fn has_state(self) -> bool {
        matches!(self, Self::State | Self::Edicts)
    }
    pub const fn has_edicts(self) -> bool {
        matches!(self, Self::Edicts)
    }
    pub const fn has_buildings(self) -> bool {
        matches!(self, Self::Buildings | Self::BuildingsAndInstitutions)
    }
    pub const fn has_institutions(self) -> bool {
        matches!(self, Self::Institutions | Self::BuildingsAndInstitutions)
    }
}
const TRADE_COMPANY_NODE: usize = 0x130;
static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
impl Query {
    pub fn selected(view: View, reference: usize) -> Option<Self> {
        (reference != 0).then(|| Self {
            view,
            detail: Detail::Main,
            history: false,
            minorities: MinorityPicker::Closed,
            position: reference as u32,
            selection: KEYS.hash_one(reference),
        })
    }
    // A combat can end between the GUI selection and this read. Only
    // the simulation's live provinces can supply a siege to inspect.
    fn siege_province(&self, m: &Memory, array: crate::ProvinceArray) -> GResult<Option<Province>> {
        for p in (1..array.count).filter_map(|i| array.get(i)) {
            if self.matches(p.active_siege(m)?) {
                return Ok(Some(p));
            }
        }
        Ok(None)
    }
    fn matches(&self, reference: usize) -> bool {
        reference != 0 && self.position == reference as u32 && self.selection == KEYS.hash_one(reference)
    }
    pub fn with_view(mut self, view: View) -> Self {
        self.view = view;
        self
    }
    fn slot(&self, first: usize, count: usize, stride: usize) -> Option<usize> {
        if first == 0 || stride == 0 || count.checked_mul(stride)? > u32::MAX as usize {
            return None;
        }
        let offset = self.position.wrapping_sub(first as u32) as usize;
        let index = offset / stride;
        (index != 0 && index < count && offset.is_multiple_of(stride) && self.matches(first.checked_add(offset)?)).then_some(index)
    }
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    CapitalName,
    ImproveCost,
    TaxIncome,
    ProductionIncome,
    TotalIncome,
    Attrition,
    Defense,
    WarScore,
    LandQueue,
    NavalQueue,
    NodeName,
    Objective,
    Controller,
    CompanyIcon,
    CompanyRegion,
    CompanyProduction,
    EmpireIcon,
    ClientState,
    TradePostTip,
    CityTip,
    FortReligion,
    FortGroup,
    FortCulture,
    ForeignName,
    ForeignGovernment,
    ForeignAttitude,
    ForeignProgress,
    ForeignSubject,
    BuildAllowed,
    BuildCost,
    BuildTime,
    LandLimit,
    NavalLimit,
    RevolutionCenter,
    RevolutionSpread,
    RevolutionProgress,
    TradeCenter,
    CenterSprite,
    CapitalIcon,
    TradePortIcon,
    SeatIcon,
    StateKind,
    StateName,
    StateIncomeLabel,
    GoverningCapacityLabel,
    CurrentEdictEffect,
    EdictsTitle,
    ProsperityProgress,
    BannerCount,
    CawaCount,
    ToggleEdicts,
    SortState(u8),
    History,
    Rivers,
    Straits,
    CentralizeState,
    ConcentrateDevelopment,
    GrowthModifier,
    LatentGoods,
    ResourcePrice,
    GoodsProduction,
    TradeLeader,
    TradeLeaves,
    TradeStays,
    ReligiousConversion,
    ReligionTitle,
    CultureTitle,
    UnrestTitle,
    AutonomyTitle,
    ClaimsTitle,
    Opinion,
    MilitaryTech,
    Area,
    Region,
    Tax,
    Production,
    Manpower,
    Development,
    Autonomy,
    Unrest,
    Devastation,
    Prosperity,
    Edict,
    Culture,
    Religion,
    Goods,
    GoodDescription,
    MarketPrice,
    InstitutionName(u32),
    InstitutionProgress(u32),
    Spread(u32),
    Institutions,
    RecruitArmy,
    HireMercenaries,
    BuildNavy,
    BasePrice,
    Faction,
    TransferTitle,
    Produced,
    Garrison,
    Fort,
    Population,
    Growth,
    Arrival,
    SettlementChance,
    TribalOwner,
    ColonistName,
    ColonistProgress,
    ColonistStatus,
    ColonialRegion,
    NativesIcon,
    Natives,
    Aggression,
    Ferocity,
    Chance,
    Breach,
    Artillery,
    Roll,
    Progress,
    Leader,
    AttackerLeader,
    DefenderLeader,
    AttackerName,
    DefenderName,
    RegimentsNeeded,
    AttackerInfantry,
    AttackerCavalry,
    AttackerArtillery,
    AttackerAttrition,
    MoraleLabel,
    OpenSiegeProvince,
    OpenSiegeUnits,
    Blockade,
    FortPenalty,
    FortDefense,
    Timer,
    Local,
    Incoming,
    Outgoing,
    Total,
    Ships,
    Privateering,
    Retention,
    Distribution,
    Income,
    TradePower,
    TradeValue,
    Supply,
    Sailors,
    AvailableManpower,
    GoverningCost,
    StateCost,
    Maintenance,
    StateIncome,
    CoreCost,
    Terrain,
    TerrainSprite,
    Loot,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Improve(u8),
    Exploit(u8),
    Core,
    StateCore(ProvinceId),
    Raise,
    Lower,
    State,
    Territory,
    Raze,
    Missionary,
    Colonist,
    Expel(ProvinceId),
    RecallColonist,
    SettlementGrowth { start: Option<i32> },
    AbandonColony,
    Migrate,
    AddTribalLand,
    Assault,
    Barrage,
    NavalBarrage,
    Sortie,
    MergeSiegeUnits,
    Collect,
    Transfer,
    Recall,
    ReassignMerchant { envoy: i32, collect: bool },
    Steer(u32),
    Policy(i32),
    MoveCapital,
    MovePort,
    Frontier,
    Occupation,
    HandOver(Tag),
    Mothball(bool),
    LockFort(u8),
    Return(Tag),
    TradePost,
    Abandon,
    Claim,
    StopIntegration(bool),
    AlliedObjective(Tag),
    Settle,
    TradingCity,
    AddClientState(Tag),
    CreateClientState,
    Recruit(bool, u8),
    CancelQueued(usize, i32),
    Company(bool),
    JoinCompany,
    LeaveCompany,
    Empire(bool),
    Seat(bool),
    Expand,
    Reduce,
    Metropolitan,
    RaiseBanners,
    RaiseCawa,
    CreateJanissaries,
    HolyOrder(u64),
    Invest(i32),
    Centralize,
    Concentrate,
    Pasha(bool),
    CancelUnit(i32),
    StopCore(i32),
    StopConversion(i32),
    Convert(u32),
    CultureOptions,
    CenterUpgrade(i32),
    CenterDowngrade(i32),
    Build(i32),
    Destroy(i32),
    Cancel(i32, i32),
    BuildProject(u32),
    CancelProject { index: u32, start: i32, kind: u8, refund: i32 },
    BoostProject { index: u32, start: Option<i32>, payment: Boost, shift: bool },
    Upgrade(u32, u8),
    Move(u32, u8),
    Enact(Option<u32>),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    query: Query,
    actor: Tag,
    province: ProvinceId,
    owner: Tag,
    controller: Tag,
    combat: u64,
    pub action: Action,
    order: Order,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Order {
    Banners { target: ProvinceId, cavalry: i32, infantry: i32 },
    TradingCity(Option<GameText>),
    AddClientState(Tag),
    CreateClientState { name: Option<GameText>, government: u32, local_dynasty: bool },
    Cancel(GameText),
    Written(GameText),
}
impl Command {
    pub fn with_client_name(&self, name: &[u8], government: u32, local_dynasty: bool) -> Option<Self> {
        if !matches!(self.order, Order::CreateClientState { name: None, .. }) || name.is_empty() || name.contains(&0) || government > 2 {
            return None;
        }
        Some(Self { order: Order::CreateClientState { name: Some(text(name).ok()?), government, local_dynasty }, ..self.clone() })
    }
    pub fn with_city_name(&self, name: &[u8]) -> Option<Self> {
        if !matches!(self.order, Order::TradingCity(None)) || name.is_empty() || name.contains(&0) {
            return None;
        }
        Some(Self { order: Order::TradingCity(Some(text(name).ok()?)), ..self.clone() })
    }
}
impl Order {
    fn bytes(&self) -> usize {
        match self {
            Self::AddClientState(_) | Self::TradingCity(None) | Self::Banners { .. } => 0,
            Self::CreateClientState { name, .. } => name.as_ref().map_or(0, GameText::byte_len),
            Self::TradingCity(Some(s)) | Self::Written(s) | Self::Cancel(s) => s.byte_len(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub action: Action,
    pub tip: GameText,
    pub delayed: GameText,
    pub command: Option<Command>,
    pub confirm: Option<ConfirmPrompt>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CultureRow {
    pub token: u32,
    pub name: GameText,
    pub cost: GameText,
    pub acceptance: Option<i32>,
    pub cost_tip: GameText,
    pub origin_tip: GameText,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub identity: u64,
    pub name: GameText,
    pub amount: GameText,
    pub effect: GameText,
    pub progress: u8,
    pub choice: Option<Action>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TradeColor {
    pub kind: u32,
    pub red: u32,
    pub green: u32,
    pub blue: u32,
    pub alpha: u32,
    pub flags: u8,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct TradeShares {
    pub retain: i32,
    pub pull: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountryRow {
    pub color: Option<TradeColor>,
    pub tag: Tag,
    pub name: GameText,
    pub power: i32,
    pub income: i32,
    pub ships: i32,
    pub province: i32,
    pub indicator: u8,
    pub income_modifier: i32,
    pub power_modifier: i32,
    pub merchant: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressBar {
    pub tip: Tip,
    pub cancel_tip: GameText,
    pub action: Action,
    pub percent: u8,
    pub icon: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ModifierIcon {
    Texture(GameText),
    Sprite(GameText),
}
impl ModifierIcon {
    fn byte_len(&self) -> usize {
        match self {
            Self::Texture(path) | Self::Sprite(path) => path.byte_len(),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Modifier {
    pub tip: Tip,
    pub icon: ModifierIcon,
    pub enabled: bool,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateView {
    Banners,
    Cawa,
    Janissaries,
    Metropolitan,
    Pasha,
    HolyOrders,
    Investments,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Investment {
    pub index: i32,
    pub made: bool,
    pub price: GameText,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    pub id: u64,
    pub label: GameText,
    pub items: Vec<Investment>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingSlot {
    pub identity: u64,
    pub key: GameText,
    pub manufactory: bool,
    pub base_cost: i32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub move_capital: bool,
    pub integration: Option<Integration>,
    pub capital: bool,
    pub trade_port: bool,
    pub move_port: bool,
    pub parliament: bool,
    pub seat: bool,
    pub editable: bool,
    pub state: bool,
    pub state_tools: bool,
    pub religion: i32,
    pub conversion: bool,
    pub conversion_percent: u8,
    pub bad_religion: bool,
    pub fort: bool,
    pub maintenance: Option<u8>,
    pub siege: bool,
    pub objective: Option<bool>,
    pub node_known: bool,
    pub trade_leader: Option<Tag>,
    pub latent: Option<i32>,
    pub trade_post: Option<bool>,
    pub raze: bool,
    pub returnable: bool,
    pub core: bool,
    pub abandon: bool,
    pub client: bool,
    pub client_allowed: bool,
    pub trading_city: Option<bool>,
    pub empire: Option<bool>,
    pub company: Option<bool>,
    pub settle: Option<bool>,
    pub army: bool,
    pub navy: bool,
    pub mercenaries: bool,
    pub progress: bool,
    pub queue: bool,
    pub government: i32,
    pub attitude: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Integration {
    pub integrating: bool,
    pub percent: i32,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiplomaticStatus {
    pub sprite: GameText,
    pub tip: Tip,
    pub target: Option<Tag>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeCompany {
    pub owner: Tag,
    pub tip: Tip,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupplyDepots {
    pub frame: i32,
    pub tip: Tip,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StateHeader {
    pub show_edict_overlay: bool,
    pub show_edicts: bool,
    pub can_view_edicts: bool,
    pub edict_icon: Option<ModifierIcon>,
    pub prosperity_frame: i32,
    pub supply_depots: Option<SupplyDepots>,
}
impl StateHeader {
    fn bytes(&self) -> usize {
        self.edict_icon.as_ref().map_or(0, ModifierIcon::byte_len) + self.supply_depots.as_ref().map_or(0, |d| d.tip.bytes())
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateProvinceRow {
    pub id: ProvinceId,
    pub name: GameText,
    pub owner: Tag,
    pub owner_name: GameText,
    pub owner_tip: GameText,
    pub has_actor_core: bool,
    pub core_tip: GameText,
    pub in_trade_company: bool,
    pub trade_company_tip: GameText,
    pub development_raw: i32,
    pub development: GameText,
    pub development_tip: GameText,
    pub religion_frame: i32,
    pub religion_name: GameText,
    pub religion_tip: GameText,
    pub culture: GameText,
    pub culture_tip: Tip,
    pub unrest_raw: i32,
    pub unrest: GameText,
    pub unrest_tip: Tip,
    pub fort_level_raw: i32,
    pub fort_level: GameText,
    pub fort_tip: GameText,
    pub devastation_raw: i32,
    pub devastation: GameText,
    pub devastation_tip: Tip,
}
impl StateProvinceRow {
    fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.owner_name.byte_len()
            + self.owner_tip.byte_len()
            + self.core_tip.byte_len()
            + self.trade_company_tip.byte_len()
            + self.development.byte_len()
            + self.development_tip.byte_len()
            + self.religion_name.byte_len()
            + self.religion_tip.byte_len()
            + self.culture.byte_len()
            + self.culture_tip.bytes()
            + self.unrest.byte_len()
            + self.unrest_tip.bytes()
            + self.fort_level.byte_len()
            + self.fort_tip.byte_len()
            + self.devastation.byte_len()
            + self.devastation_tip.bytes()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdictRow {
    pub identity: u64,
    pub action: Action,
    pub caption: GameText,
    pub effect: GameText,
    pub icon: ModifierIcon,
    pub tip: Tip,
}
impl EdictRow {
    fn bytes(&self) -> usize {
        self.caption.byte_len() + self.effect.byte_len() + self.icon.byte_len() + self.tip.bytes()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstitutionRow {
    pub index: u32,
    pub sprite: GameText,
    pub appeared: bool,
    pub embraced: bool,
    pub progress: u8,
    pub name: GameText,
    pub status: GameText,
    pub monthly_growth: Option<GameText>,
    pub name_tip: Tip,
    pub progress_tip: Tip,
    pub growth_tip: Tip,
}
impl InstitutionRow {
    fn bytes(&self) -> usize {
        self.sprite.byte_len()
            + self.name.byte_len()
            + self.status.byte_len()
            + self.monthly_growth.as_ref().map_or(0, GameText::byte_len)
            + self.name_tip.bytes()
            + self.progress_tip.bytes()
            + self.growth_tip.bytes()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub revolution: Revolution,
    pub buildable: bool,
    pub native_buildings: bool,
    pub empty_enabled: bool,
    pub plots: Vec<Plot>,
    pub grid_buildings: Vec<GridBuilding>,
    pub statuses: Vec<DiplomaticStatus>,
    pub overview: Overview,
    pub state_header: StateHeader,
    pub state_provinces: Vec<StateProvinceRow>,
    pub edicts: Vec<EdictRow>,
    pub institutions: Vec<InstitutionRow>,
    pub client_setup: ClientSetup,
    pub recruiting: Recruitment,
    pub slots: Vec<BuildingSlot>,
    pub state_views: Vec<StateView>,
    pub categories: Vec<Category>,
    pub modifiers: Vec<Modifier>,
    pub strait: bool,
    pub river: bool,
    pub loot: u8,
    pub rebel_shield: Option<i32>,
    pub good_frame: i32,
    pub trade_node: Option<super::alerts::TradeNodeId>,
    pub trade_company_node: bool,
    pub node_companies: Vec<NodeCompany>,
    pub siege_percent: u8,
    pub siege: SiegeView,
    pub settlement_percent: u8,
    pub colony: Colony,
    pub expulsions: Option<Box<Expulsions>>,
    pub prosperity_percent: u8,
    pub construction: Option<ProgressBar>,
    pub recruitment: Option<ProgressBar>,
    pub query: Query,
    pub actor: Tag,
    pub province: ProvinceId,
    pub owner: Tag,
    pub controller: Tag,
    pub attacker: Option<Tag>,
    combat: u64,
    pub values: Vec<(Field, GameText)>,
    pub explanations: Vec<(Field, Tip)>,
    pub choices: Vec<Choice>,
    pub shares: TradeShares,
    pub trade_details: TradeDetails,
    pub trade_income_raw: i32,
    pub garrison_raw: i32,
    pub trade_outgoing: Option<i32>,
    pub countries: Vec<CountryRow>,
    pub cultures: Vec<CultureRow>,
    pub projects: Vec<ProjectRow>,
    pub history: Vec<HistoryRow>,
    pub rows: Vec<Row>,
    claims: Vec<Tag>,
    cores: Vec<Tag>,
    pub shields: Vec<CoreShield>,
}
impl Page {
    fn new(query: Query, actor: Tag, province: ProvinceId, owner: Tag, controller: Tag) -> Self {
        Self {
            query,
            actor,
            province,
            owner,
            controller,
            attacker: None,
            revolution: Revolution::default(),
            buildable: false,
            native_buildings: false,
            empty_enabled: false,
            plots: vec![],
            grid_buildings: vec![],
            statuses: vec![],
            overview: Overview::default(),
            state_header: StateHeader::default(),
            state_provinces: vec![],
            edicts: vec![],
            institutions: vec![],
            client_setup: ClientSetup::default(),
            recruiting: Recruitment::default(),
            modifiers: vec![],
            state_views: vec![],
            categories: vec![],
            river: false,
            strait: false,
            loot: 0,
            rebel_shield: None,
            good_frame: 0,
            trade_node: None,
            trade_company_node: false,
            node_companies: vec![],
            siege_percent: 0,
            siege: SiegeView::default(),
            settlement_percent: 0,
            colony: Colony::default(),
            expulsions: None,
            prosperity_percent: 0,
            construction: None,
            recruitment: None,
            combat: 0,
            values: vec![],
            explanations: vec![],
            choices: vec![],
            shares: TradeShares::default(),
            trade_details: TradeDetails::default(),
            trade_income_raw: 0,
            garrison_raw: 0,
            trade_outgoing: None,
            countries: vec![],
            cultures: vec![],
            projects: vec![],
            history: vec![],
            slots: vec![],
            rows: vec![],
            claims: vec![],
            cores: vec![],
            shields: vec![],
        }
    }
    fn put(&mut self, field: Field, value: impl AsRef<[u8]>) -> GResult<()> {
        self.values.push((field, text(value)?));
        Ok(())
    }
    fn explain(&mut self, field: Field, tip: impl AsRef<[u8]>) -> GResult<()> {
        self.explain_pair(field, tip, [])
    }
    fn explain_pair(&mut self, field: Field, main: impl AsRef<[u8]>, delayed: impl AsRef<[u8]>) -> GResult<()> {
        if !main.as_ref().is_empty() || !delayed.as_ref().is_empty() {
            self.explanations.push((field, Tip::new(text(main)?, text(delayed)?)));
        }
        Ok(())
    }
    fn choice(&mut self, action: Action, tip: impl AsRef<[u8]>, written: Option<String>) -> GResult<()> {
        self.choice_pair(action, tip, [], written)
    }
    fn choice_pair(&mut self, action: Action, main: impl AsRef<[u8]>, delayed: impl AsRef<[u8]>, written: Option<String>) -> GResult<()> {
        self.offer(action, Tip::new(text(main)?, text(delayed)?), written, None)
    }
    fn offer(&mut self, action: Action, tip: Tip, written: Option<String>, confirm: Option<ConfirmPrompt>) -> GResult<()> {
        let order = written.map(|s| text(s).map(Order::Written)).transpose()?;
        self.offer_order(action, tip, order, confirm)
    }
    fn offer_order(&mut self, action: Action, tip: Tip, order: Option<Order>, confirm: Option<ConfirmPrompt>) -> GResult<()> {
        let needs_dialog = matches!(
            action,
            Action::Claim
                | Action::RaiseBanners
                | Action::RaiseCawa
                | Action::CreateJanissaries
                | Action::StopIntegration(_)
                | Action::TradePost
                | Action::JoinCompany
                | Action::LeaveCompany
                | Action::Abandon
                | Action::Settle
                | Action::SettlementGrowth { .. }
                | Action::Migrate
                | Action::AddTribalLand
                | Action::Return(_)
                | Action::Convert(_)
                | Action::CenterUpgrade(_)
                | Action::CenterDowngrade(_)
                | Action::Destroy(_)
                | Action::Cancel(..)
                | Action::BuildProject(_)
                | Action::CancelProject { .. }
                | Action::BoostProject { .. }
                | Action::Upgrade(..)
                | Action::Move(..)
        );
        if (needs_dialog && order.is_some()) != confirm.is_some() {
            return Err("province dialog does not match its order".to_string().into());
        }
        self.publish_choice(action, tip, order, confirm);
        Ok(())
    }
    fn publish_choice(&mut self, action: Action, tip: Tip, order: Option<Order>, confirm: Option<ConfirmPrompt>) {
        let command = order.map(|order| Command {
            query: self.query,
            actor: self.actor,
            province: self.province,
            owner: self.owner,
            controller: self.controller,
            combat: self.combat,
            action,
            order,
        });
        self.choices.push(Choice { action, tip: tip.main, delayed: tip.delayed, command, confirm });
    }
    fn bytes(&self) -> usize {
        self.recruiting.bytes()
            + size_of_val(&*self.siege.attacker_units)
            + self.expulsions.as_ref().map_or(0, |e| e.bytes())
            + self.client_setup.bytes()
            + self.construction.iter().chain(&self.recruitment).map(|bar| bar.tip.bytes() + bar.cancel_tip.byte_len()).sum::<usize>()
            + self.plots.capacity() * size_of::<Plot>()
            + self.plots.iter().map(Plot::bytes).sum::<usize>()
            + self.grid_buildings.capacity() * size_of::<GridBuilding>()
            + self.grid_buildings.iter().map(GridBuilding::bytes).sum::<usize>()
            + self.state_header.bytes()
            + self.state_provinces.capacity() * size_of::<StateProvinceRow>()
            + self.state_provinces.iter().map(StateProvinceRow::bytes).sum::<usize>()
            + self.edicts.capacity() * size_of::<EdictRow>()
            + self.edicts.iter().map(EdictRow::bytes).sum::<usize>()
            + self.institutions.capacity() * size_of::<InstitutionRow>()
            + self.institutions.iter().map(InstitutionRow::bytes).sum::<usize>()
            + self.statuses.capacity() * size_of::<DiplomaticStatus>()
            + self.statuses.iter().map(|s| s.sprite.byte_len() + s.tip.bytes()).sum::<usize>()
            + self.slots.capacity() * size_of::<BuildingSlot>()
            + self.slots.iter().map(|s| s.key.byte_len()).sum::<usize>()
            + self.state_views.capacity() * size_of::<StateView>()
            + self.categories.capacity() * size_of::<Category>()
            + self
                .categories
                .iter()
                .map(|c| c.label.byte_len() + c.items.capacity() * size_of::<Investment>() + c.items.iter().map(|i| i.price.byte_len()).sum::<usize>())
                .sum::<usize>()
            + self.modifiers.capacity() * size_of::<Modifier>()
            + self.modifiers.iter().map(|item| item.tip.bytes() + item.icon.byte_len()).sum::<usize>()
            + self.rows.capacity() * size_of::<Row>()
            + self.rows.iter().map(|r| r.name.byte_len() + r.amount.byte_len() + r.effect.byte_len()).sum::<usize>()
            + self.projects.capacity() * size_of::<ProjectRow>()
            + self.projects.iter().map(ProjectRow::bytes).sum::<usize>()
            + self.history.capacity() * size_of::<HistoryRow>()
            + self.history.iter().map(HistoryRow::bytes).sum::<usize>()
            + self.cultures.capacity() * size_of::<CultureRow>()
            + self.cultures.iter().map(|r| r.name.byte_len() + r.cost.byte_len() + r.cost_tip.byte_len() + r.origin_tip.byte_len()).sum::<usize>()
            + (self.cores.capacity() + self.claims.capacity()) * size_of::<Tag>()
            + self.shields.capacity() * size_of::<CoreShield>()
            + self.shields.iter().map(|s| s.tip.bytes()).sum::<usize>()
            + self.explanations.capacity() * size_of::<(Field, Tip)>()
            + self.explanations.iter().map(|(_, t)| t.bytes()).sum::<usize>()
            + self.values.capacity() * size_of::<(Field, GameText)>()
            + self.values.iter().map(|(_, t)| t.byte_len()).sum::<usize>()
            + self.choices.capacity() * size_of::<Choice>()
            + self
                .choices
                .iter()
                .map(|c| {
                    c.tip.byte_len()
                        + c.delayed.byte_len()
                        + c.confirm.as_ref().map_or(0, ConfirmPrompt::bytes)
                        + c.command.as_ref().map_or(0, |x| x.order.bytes())
                })
                .sum::<usize>()
            + self.countries.capacity() * size_of::<CountryRow>()
            + self.trade_details.bytes()
            + self.node_companies.capacity() * size_of::<NodeCompany>()
            + self.node_companies.iter().map(|r| r.tip.bytes()).sum::<usize>()
            + self.countries.iter().map(|r| r.name.byte_len()).sum::<usize>()
    }
}
fn tooltip(m: &Memory, write: impl FnOnce(usize) -> eu4_harmony_core_base::Result<usize>) -> GResult<Tip> {
    let (main, delayed) = super::dialogs::hover::topbar::with_tooltip_aggregate(m, |out| write(out).map(|_| ()))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}
fn text(bytes: impl AsRef<[u8]>) -> GResult<GameText> {
    Ok(GameText::from_bytes(bytes).map_err(|_| "province text exceeds capacity".to_string())?)
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Redirect(View),
    Page(Box<Page>),
}
impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty | Self::Redirect(_) => 0,
            Self::Page(p) => size_of::<Page>() + p.bytes(),
        }
    }
}
pub fn points() -> Vec<Point> {
    [
        vec![
            Point::keep(0x13d1323, "38 98 30 01 00 00", "trade company node").uses(&[TRADE_COMPANY_NODE]),
            Point::keep(0x139c94f, "48 8b 46 28 f6 80 29 02 00 00 08", "Reject wasteland provinces in province view").uses(&[
                Province::GEOMETRY,
                eu4_harmony_core_native::objects::ProvinceGeometry::CLIMATE,
                eu4_harmony_core_native::objects::ProvinceGeometry::IMPASSABLE as usize,
            ]),
        ],
        prompts::points(),
        hover::points(),
        controls::points(),
        razing::points(),
        values::points(),
        economics::points(),
        minorities::points(),
        military::points(),
        society::points(),
        state::points(),
        actions::points(),
        construction::points(),
        civic::points(),
        cores::points(),
        details::points(),
        projects::points(),
        geography::points(),
        growth::points(),
        history::points(),
        reads::points(),
        siege::points(),
        overview::points(),
        clients::points(),
        recruit::points(),
        foreign::points(),
        status::points(),
        claim::points(),
        trade::points(),
        tribal::points(),
        companies::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
pub fn evaluate(m: &Memory, world: &World, query: &Query) -> GResult<Snapshot> {
    capture(m, world, query, None)
}
fn capture(m: &Memory, world: &World, query: &Query, admitted: Option<ProvinceId>) -> GResult<Snapshot> {
    let Some(actor) = world.player.acting() else { return Ok(Snapshot::Empty) };
    let ctx = Ctx { country: crate::country(m, world, actor)?, player: actor, world: world.world, countries: world.countries, date: world.date };
    let array = crate::province_array(m, ctx.world)?;
    let mut node = None;
    let selected = if query.view == View::Trade {
        use super::foreign::trade as t;
        let first = ctx.world.read_at::<usize>(m, t::NODES)?;
        let count = eu4_harmony_core_native::containers::bounded(ctx.world.read_at::<i32>(m, t::NODE_COUNT)?, t::MOST)?;
        let Some(index) = query.slot(first, count, t::NODE_SIZE) else { return Ok(Snapshot::Empty) };
        let address = first + index * t::NODE_SIZE;
        let definition = m.ptr(address + t::DEFINITION)?;
        if definition == 0 || m.i32(definition + t::INDEX)? as usize != index {
            return Ok(Snapshot::Empty);
        }
        let n = merchants::Node { address, definition, key: game_string::key(m, definition + t::KEY)? };
        let location = m.i32(n.definition + merchants::LOCATION)?;
        node = Some(n);
        array.get(location as usize)
    } else if query.view == View::Siege {
        if let Some(id) = admitted {
            array.get(id.get() as usize)
        } else {
            query.siege_province(m, array)?
        }
    } else {
        query.slot(array.first, array.count, Province::SIZE).and_then(|i| array.get(i))
    };
    let Some(p) = selected else { return Ok(Snapshot::Empty) };
    let Some(id) = ProvinceId::new(p.id(m)? as u32) else { return Ok(Snapshot::Empty) };
    if array.get(id.get() as usize) != Some(p) {
        return Ok(Snapshot::Empty);
    }
    let visibility = super::visibility(m, p, Some(actor))?;
    if visibility == super::ProvinceVisibility::TerraIncognita || (query.view == View::Siege && visibility != super::ProvinceVisibility::Visible) {
        return Ok(Snapshot::Empty);
    }
    let owner = p.owner(m)?;
    if matches!(query.view, View::Province | View::Colony) {
        let habitable = match p.geometry(m)? {
            Some(g) => {
                g.terrain(m)? & eu4_harmony_core_native::objects::ProvinceGeometry::LAND != 0
                    && g.climate(m)? & eu4_harmony_core_native::objects::ProvinceGeometry::IMPASSABLE == 0
            }
            None => false,
        };
        let Some(target) = province_view(habitable, owner.valid(), p.is_city(m)?, p.colony_size(m)?) else { return Ok(Snapshot::Empty) };
        if target != query.view {
            return Ok(Snapshot::Redirect(target));
        }
    }
    let mut page = Page::new(*query, actor, id, owner, p.controller(m)?);
    if let Some(n) = node {
        page.trade_company_node = m.u8(n.address + TRADE_COMPANY_NODE)? != 0;
        trade::capture(m, &ctx, p, &n, &mut page)?;
        if page.trade_company_node {
            companies::capture(m, &ctx, array, &n, &mut page)?;
        }
    } else if query.view == View::Siege {
        let siege = p.active_siege(m)?;
        if !query.matches(siege) || !reads::siege(m, siege, &mut page)? {
            return Ok(Snapshot::Empty);
        }
        reads::fort(m, p, &mut page)?;
        actions::siege(m, &ctx, p, siege, &mut page)?;
        siege::capture(m, &ctx, p, siege, &mut page)?;
    } else {
        if let Some(trade) = p.trade_node(m)? {
            page.trade_node = super::alerts::TradeNodeId::identify(m, ctx.world, trade.addr())?;
        }
        reads::province(m, &ctx, p, &mut page)?;
        hover::capture(m, p, &mut page)?;
        geography::capture(m, world, p, &array, &mut page)?;
        if query.view == View::Colony {
            actions::colony(m, &ctx, p, &mut page)?;
            tribal::colony_details(m, &ctx, p, &mut page)?;
            overview::colony_tips(m, &ctx, p, &mut page)?;
            economics::colony(m, &ctx, p, &mut page)?;
            society::colony(m, p, &mut page)?;
        } else {
            actions::province(m, &ctx, p, &mut page)?;
            civic::capture(m, &ctx, p, &mut page)?;
            details::capture(m, &ctx, p, &mut page)?;
            overview::capture(m, &ctx, p, &mut page)?;
            growth::capture(m, &ctx, p, &mut page)?;
            clients::capture(m, &ctx, p, &mut page)?;
            if query.detail.has_buildings() {
                values::capture(m, &ctx, p, &mut page)?;
                trade::center(m, &ctx, p, &mut page)?;
            }
            construction::capture(m, &ctx, p, &mut page)?;
            controls::capture(m, &ctx, p, &mut page)?;
            if page.overview.raze {
                razing::capture(m, &ctx, p, &mut page)?;
            }
            actions::core_buttons(m, &ctx, p, &mut page)?;
            military::capture(m, &ctx, p, &mut page)?;
            economics::capture(m, &ctx, p, &mut page)?;
            society::capture(m, &ctx, p, &mut page)?;
            if query.history && admitted.is_none() {
                page.history = history::capture(m, p)?;
            }
        }
    }
    Ok(Snapshot::Page(Box::new(page)))
}
fn province_view(habitable: bool, owned: bool, city: bool, size: i32) -> Option<View> {
    if !habitable {
        return None;
    }
    match (owned, city, size > 0) {
        (false, true, _) => None,
        (false, false, _) | (true, false, true) => Some(View::Colony),
        _ => Some(View::Province),
    }
}
pub fn build_command<'m>(m: &'m Memory, world: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || actor != world.player.acting() {
        return None;
    }
    if let Order::Cancel(written) = &command.order {
        let p = crate::province_array(m, world.world).ok()?.get(command.province.get() as usize)?;
        if command.owner != command.actor && crate::country(m, world, command.owner).ok()?.overlord(m).ok()? != command.actor {
            return None;
        }
        if !map_constructions(m, p, command.actor).ok()?.iter().any(|item| item.cancel.as_ref() == Some(command)) {
            return None;
        }
        return NativeCommand::from_written(m, std::str::from_utf8(written.as_bytes()).ok()?).ok();
    }
    if command.action == Action::MergeSiegeUnits {
        let p = crate::province_array(m, world.world).ok()?.get(command.province.get() as usize)?;
        let siege = p.active_siege(m).ok()?;
        if !command.query.matches(siege) || super::units::CAN_DISPLAY.call(m, [siege]).ok()? as u8 == 0 {
            return None;
        }
    }
    let Snapshot::Page(page) = capture(m, world, &command.query, Some(command.province)).ok()? else { return None };
    if let Order::TradingCity(Some(name)) | Order::CreateClientState { name: Some(name), .. } = &command.order {
        let setup = &page.client_setup;
        let initial = Command {
            order: match command.order {
                Order::CreateClientState { government, local_dynasty, .. } => {
                    if government > 2 || (government == 2 && !setup.revolution_available) || (!local_dynasty && !setup.own_dynasty_available) {
                        return None;
                    }
                    setup.initial()
                }
                _ => Order::TradingCity(None),
            },
            ..command.clone()
        };
        if !page.choices.iter().any(|c| c.command.as_ref() == Some(&initial)) {
            return None;
        }
        let manager = eu4_harmony_core_native::objects::CountryManager::current(m).ok()??;
        let count = manager.named_count(m).ok()?;
        if !(0..=manager.count(m).ok()?).contains(&count) {
            return None;
        }
        for index in 0..count as usize {
            if index != command.actor.index() as usize {
                let tag = world.countries.get(m, index).ok()??.tag(m).ok()?;
                if details::country_name(m, tag).ok()? == name.as_bytes() {
                    return None;
                }
            }
        }
        let p = crate::province_array(m, world.world).ok()?.get(command.province.get() as usize)?;
        if let Order::CreateClientState { government, local_dynasty, .. } = command.order {
            return NativeCommand::create_client_state(m, command.actor, p, name.as_bytes(), government, local_dynasty).ok();
        }
        return NativeCommand::trading_city(m, command.actor, p, name.as_bytes()).ok();
    }
    if !page.choices.iter().any(|c| c.command.as_ref() == Some(command)) {
        return None;
    }
    match &command.order {
        Order::Cancel(_) | Order::TradingCity(_) | Order::CreateClientState { .. } | Order::Banners { .. } => None,
        Order::AddClientState(tag) => clients::add(m, *tag, command.province),
        Order::Written(s) => NativeCommand::from_written(m, std::str::from_utf8(s.as_bytes()).ok()?).ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn selection() -> Query {
        Query::selected(View::Province, 27).unwrap()
    }
    #[test]
    fn colony_completion_changes_the_destination() {
        assert_eq!(province_view(false, false, false, 0), None);
        assert_eq!(province_view(false, true, true, 1000), None);
        assert_eq!(province_view(true, false, false, 0), Some(View::Colony));
        assert_eq!(province_view(true, true, false, 999), Some(View::Colony));
        assert_eq!(province_view(true, true, true, 1000), Some(View::Province));
        assert_eq!(province_view(true, true, false, 0), Some(View::Province));
        assert_eq!(province_view(true, false, true, 0), None);
    }
    #[test]
    fn sea_lakes_and_wastelands_produce_an_empty_province_snapshot() {
        use crate::{player::Player, CountryTable, NativeWorld};
        use eu4_harmony_core_native::{
            objects::{campaign::globals, Country, Map, ProvinceGeometry},
            test_image::{Image, Object},
        };
        let image = Image::new();
        let m = image.memory();
        let actor = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::TAG + 8).u64(Country::TAG, actor.0);
        let table = Object::new(16).points_to(8, country);
        let sea_geom = Object::new(ProvinceGeometry::CLIMATE + 4).u8(ProvinceGeometry::TERRAIN, 0).u8(ProvinceGeometry::CLIMATE, 0);
        let wasteland_geom = Object::new(ProvinceGeometry::CLIMATE + 4)
            .u8(ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND)
            .u8(ProvinceGeometry::CLIMATE, ProvinceGeometry::IMPASSABLE);
        let provinces = Object::new(3 * Province::SIZE)
            .i32(Province::SIZE + Province::ID, 1)
            .points_to(Province::SIZE + Province::GEOMETRY, sea_geom)
            .i32(2 * Province::SIZE + Province::ID, 2)
            .points_to(2 * Province::SIZE + Province::GEOMETRY, wasteland_geom);
        let first = provinces.at();
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 3 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        let native = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let world = World {
            world: NativeWorld::from_addr(native.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            player: Player::Plays(actor),
            date: 0,
        };
        for slot in [1, 2] {
            for view in [View::Province, View::Colony] {
                let query = Query::selected(view, first + slot * Province::SIZE).unwrap();
                assert_eq!(evaluate(m, &world, &query).unwrap(), Snapshot::Empty);
            }
        }
    }
    #[test]
    fn only_a_live_province_can_supply_the_selected_siege() {
        use crate::{player::Player, CountryTable, NativeWorld};
        use eu4_harmony_core_native::{
            objects::{campaign::globals, Country, Map},
            test_image::{Image, Object},
        };
        let image = Image::new();
        let m = image.memory();
        let actor = Tag(0x0100_0001_0041_5246);
        let country = Object::new(Country::TAG + 8).u64(Country::TAG, actor.0);
        let table = Object::new(16).points_to(8, country);
        let combat = Object::new(8);
        let slot = 2 * Province::SIZE + Province::ACTIVE_SIEGE;
        let provinces = Object::new(3 * Province::SIZE)
            .u64(Province::ACTIVE_SIEGE, combat.at() as u64)
            .u64(Province::SIZE + Province::ACTIVE_SIEGE, 1)
            .u64(slot, combat.at() as u64);
        let first = provinces.at();
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 3 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        let native = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let world = World {
            world: NativeWorld::from_addr(native.at()).unwrap(),
            countries: CountryTable::from_addr(table.at()).unwrap(),
            player: Player::Plays(actor),
            date: 0,
        };
        let query = Query::selected(View::Siege, combat.at()).unwrap();
        let array = crate::province_array(m, world.world).unwrap();
        assert_eq!(query.siege_province(m, array).unwrap(), array.get(2));
        provinces.set(slot, &0usize.to_ne_bytes());
        drop(combat);
        assert_eq!(query.siege_province(m, array).unwrap(), None);
        assert_eq!(evaluate(m, &world, &query).unwrap(), Snapshot::Empty);
    }
    #[test]
    fn combat_requires_the_original_reference() {
        let q = Query::selected(View::Siege, 37).unwrap();
        assert!(!q.matches(0));
        assert!(!q.matches(37 + (1usize << 32)));
        assert!(q.matches(37));
    }
    #[test]
    fn selections_require_one_live_match() {
        let q = selection();
        assert!(Query::selected(View::Province, 0).is_none());
        assert_eq!(q.variable_bytes(), 0);
        assert_eq!(q.slot(7, 3, 10), Some(2));
        assert_eq!(q.slot(7, 2, 10), None);
        assert_eq!(q.slot(8, 4, 10), None);
        assert_eq!(q.slot(27, 4, 10), None);
        assert_eq!(q.slot((1usize << 32) + 7, 3, 10), None);
        let first = (1usize << 32) - Province::SIZE;
        let last = Query::selected(View::Province, first + 49999 * Province::SIZE).unwrap();
        assert_eq!(last.slot(first, 50000, Province::SIZE), Some(49999));
        assert_eq!(last.slot(first, usize::MAX, Province::SIZE), None);
    }
    #[test]
    fn province_orders_requiring_a_dialog_cannot_be_published_for_immediate_execution() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(1), Tag(1));
        for action in [Action::Convert(2), Action::Cancel(3, 47), Action::Destroy(3), Action::Upgrade(4, 2), Action::Move(4, 2)] {
            assert!(page.choice(action, [], Some("order".into())).is_err());
            page.choice(action, [], None).unwrap();
            assert!(page.choices.last().unwrap().command.is_none());
            let dialog = ConfirmPrompt { title: text("title").unwrap(), body: text("body").unwrap() };
            page.offer(action, Tip::default(), Some("order".into()), Some(dialog.clone())).unwrap();
            let choice = page.choices.last().unwrap();
            assert_eq!(choice.confirm.as_ref(), Some(&dialog));
            assert_eq!(choice.command.as_ref().unwrap().action, action);
        }
        assert_eq!(page.bytes(), page.choices.capacity() * size_of::<Choice>() + 5 * (5 + 4 + 5));
    }
    #[test]
    fn delayed_only_help_survives_without_a_command() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(2), Tag(3));
        page.explain_pair(Field::RecruitArmy, [], b"under siege").unwrap();
        page.explain_pair(Field::BuildNavy, [], []).unwrap();
        page.choice_pair(Action::Reduce, [], b"foreign province", None).unwrap();
        assert_eq!(page.explanations.len(), 1);
        assert_eq!(page.explanations[0].1.delayed.as_bytes(), b"under siege");
        assert!(page.choices[0].tip.is_empty());
        assert_eq!(page.choices[0].delayed.as_bytes(), b"foreign province");
        assert!(page.choices[0].command.is_none());
    }
    #[test]
    fn count_capacity_and_each_owned_text() {
        assert_eq!(Snapshot::Empty.variable_bytes(), 0);
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(2), Tag(3));
        page.put(Field::Name, b"Rome").unwrap();
        page.explain_pair(Field::Name, b"Capital", b"city").unwrap();
        page.choice_pair(Action::Core, b"tip", b"reason", Some("order".into())).unwrap();
        page.rows.push(Row {
            identity: 7,
            name: text(b"entry").unwrap(),
            amount: text(b"12").unwrap(),
            effect: text(b"fx").unwrap(),
            progress: 0,
            choice: None,
        });
        page.countries.push(CountryRow {
            color: None,
            tag: Tag(1),
            name: text(b"Spain").unwrap(),
            power: 0,
            income: 0,
            ships: 0,
            province: 0,
            indicator: 1,
            income_modifier: 0,
            power_modifier: 0,
            merchant: false,
        });
        page.modifiers.push(Modifier {
            tip: Tip::new(text("fee").unwrap(), GameText::empty()),
            icon: ModifierIcon::Texture(text("asset").unwrap()),
            enabled: true,
        });
        page.cores.reserve(11);
        page.claims.push(Tag(4));
        page.state_views.push(StateView::Investments);
        page.categories.push(Category { id: 3, label: text("market").unwrap(), items: vec![Investment { index: 4, made: false, price: text("10").unwrap() }] });
        page.slots.push(BuildingSlot { identity: 2, key: text("mill").unwrap(), manufactory: true, base_cost: 100 });
        page.shields.push(CoreShield { tag: Tag(4), kind: ShieldKind::Claim, active: true, tip: Tip::new(text("core").unwrap(), text("date").unwrap()) });
        page.cultures.push(CultureRow {
            token: 23,
            name: text("French").unwrap(),
            cost: text("15").unwrap(),
            acceptance: None,
            cost_tip: text("cost").unwrap(),
            origin_tip: text("origin").unwrap(),
        });
        page.grid_buildings.push(GridBuilding {
            toggle_key: text("temple").unwrap(),
            sprite_key: text("temple").unwrap(),
            gold_manufactory: false,
            cost: text("100").unwrap(),
            enabled: true,
            left_click: true,
            action: Some(Action::Build(1)),
            overlay: GridOverlay::None,
            tip: Tip::new(text("church").unwrap(), text("tax").unwrap()),
        });
        page.state_header.edict_icon = Some(ModifierIcon::Sprite(text("icon").unwrap()));
        page.state_header.supply_depots = Some(SupplyDepots { frame: 1, tip: Tip::new(text("depot").unwrap(), GameText::empty()) });
        page.state_provinces.push(StateProvinceRow {
            id: ProvinceId::new(1).unwrap(),
            name: text("Kent").unwrap(),
            owner: Tag(1),
            owner_name: text("England").unwrap(),
            owner_tip: text("ENG").unwrap(),
            has_actor_core: true,
            core_tip: text("core").unwrap(),
            in_trade_company: false,
            trade_company_tip: GameText::empty(),
            development_raw: 12000,
            development: text("12").unwrap(),
            development_tip: text("dev").unwrap(),
            religion_frame: 1,
            religion_name: text("Catholic").unwrap(),
            religion_tip: text("rel").unwrap(),
            culture: text("English").unwrap(),
            culture_tip: Tip::new(text("cul").unwrap(), GameText::empty()),
            unrest_raw: 0,
            unrest: text("0%").unwrap(),
            unrest_tip: Tip::new(text("unr").unwrap(), GameText::empty()),
            fort_level_raw: 0,
            fort_level: text("0").unwrap(),
            fort_tip: GameText::empty(),
            devastation_raw: 0,
            devastation: text("0%").unwrap(),
            devastation_tip: Tip::default(),
        });
        page.edicts.push(EdictRow {
            identity: 1,
            action: Action::Enact(Some(0)),
            caption: text("edict").unwrap(),
            effect: text("spread").unwrap(),
            icon: ModifierIcon::Sprite(text("gfx").unwrap()),
            tip: Tip::new(text("main").unwrap(), text("sub").unwrap()),
        });
        page.institutions.push(InstitutionRow {
            index: 0,
            sprite: text("inst").unwrap(),
            appeared: true,
            embraced: true,
            progress: 100,
            name: text("Feudal").unwrap(),
            status: text("Done").unwrap(),
            monthly_growth: Some(text("+1").unwrap()),
            name_tip: Tip::new(text("nt").unwrap(), GameText::empty()),
            progress_tip: Tip::new(text("pt").unwrap(), text("pd").unwrap()),
            growth_tip: Tip::default(),
        });
        let extra = page.grid_buildings.capacity() * size_of::<GridBuilding>()
            + page.grid_buildings[0].bytes()
            + page.state_header.bytes()
            + page.state_provinces.capacity() * size_of::<StateProvinceRow>()
            + page.state_provinces[0].bytes()
            + page.edicts.capacity() * size_of::<EdictRow>()
            + page.edicts[0].bytes()
            + page.institutions.capacity() * size_of::<InstitutionRow>()
            + page.institutions[0].bytes();
        let allocations = page.slots.capacity() * size_of::<BuildingSlot>()
            + 4
            + page.cultures.capacity() * size_of::<CultureRow>()
            + 8
            + 4
            + 6
            + page.shields.capacity() * size_of::<CoreShield>()
            + 8
            + page.state_views.capacity() * size_of::<StateView>()
            + page.categories.capacity() * size_of::<Category>()
            + page.categories[0].items.capacity() * size_of::<Investment>()
            + 8
            + page.modifiers.capacity() * size_of::<Modifier>()
            + page.explanations.capacity() * size_of::<(Field, Tip)>()
            + 7
            + 4
            + page.values.capacity() * size_of::<(Field, GameText)>()
            + page.choices.capacity() * size_of::<Choice>()
            + 6
            + page.rows.capacity() * size_of::<Row>()
            + page.countries.capacity() * size_of::<CountryRow>()
            + (page.cores.capacity() + page.claims.capacity()) * size_of::<Tag>()
            + extra;
        assert_eq!(Snapshot::Page(Box::new(page)).variable_bytes(), size_of::<Page>() + allocations + 4 + 3 + 5 + 5 + 2 + 2 + 5 + 3 + 5);
    }
    #[test]
    fn identical_order_text_cannot_retarget_a_different_siege_or_owner() {
        let mut page = Page::new(selection(), Tag(1), ProvinceId::new(1).unwrap(), Tag(2), Tag(3));
        let mut capture = |combat, owner| {
            page.combat = combat;
            page.owner = Tag(owner);
            page.choice(Action::Assault, b"", Some("order".into())).unwrap();
            page.choices.pop().unwrap().command.unwrap()
        };
        let press = capture(41, 2);
        assert_ne!(press, capture(42, 2));
        assert_ne!(press, capture(41, 3));
        assert_eq!(press, capture(41, 2));
    }
}
