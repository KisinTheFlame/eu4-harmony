use super::ConfirmPrompt;
use super::ProvinceId;
use super::Tip;
use crate::economy::GameText;
use crate::Tag;
pub use clients::ClientSetup;
pub use construction::GridBuilding;
pub use construction::GridOverlay;
pub use construction::MapConstruction;
pub use construction::MapProgressBar;
pub use construction::MapProgressKind;
pub use construction::Plot;
pub use construction::PlotKind;
pub use cores::CoreShield;
pub use cores::ShieldKind;
pub use history::HistoryRow;
pub use minorities::Expulsions;
pub use minorities::Minority;
pub use minorities::MinorityPicker;
pub use projects::Boost;
pub use projects::ProjectRow;

pub use recruit::QueuedUnit;
pub use recruit::Recruitment;
pub use recruit::RecruitmentPanel;
pub use recruit::RecruitmentRow;
pub use recruit::RecruitmentValue;
pub use siege::SiegeArt;
pub use siege::SiegeView;
use std::hash::BuildHasher;
use std::hash::RandomState;
use std::sync::LazyLock;
pub use trade::EnvoyOption;
pub use trade::IncomingNode;
pub use trade::MerchantChoice;
pub use trade::PowerModifier;
pub use trade::TradeDetails;
pub use trade::TradePolicy;
pub use tribal::Colony;
pub use values::Revolution;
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
    pub position: u32,
    pub selection: u64,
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

pub static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);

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
    pub fn matches(&self, reference: usize) -> bool {
        reference != 0 && self.position == reference as u32 && self.selection == KEYS.hash_one(reference)
    }
    pub fn with_view(mut self, view: View) -> Self {
        self.view = view;
        self
    }
    pub fn slot(&self, first: usize, count: usize, stride: usize) -> Option<usize> {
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
    pub query: Query,
    pub actor: Tag,
    pub province: ProvinceId,
    pub owner: Tag,
    pub controller: Tag,
    pub combat: u64,
    pub action: Action,
    pub order: Order,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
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
        Some(Self { order: Order::CreateClientState { name: Some(GameText::from_bytes(name).ok()?), government, local_dynasty }, ..self.clone() })
    }
    pub fn with_city_name(&self, name: &[u8]) -> Option<Self> {
        if !matches!(self.order, Order::TradingCity(None)) || name.is_empty() || name.contains(&0) {
            return None;
        }
        Some(Self { order: Order::TradingCity(Some(GameText::from_bytes(name).ok()?)), ..self.clone() })
    }
}

impl Order {
    pub fn bytes(&self) -> usize {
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
    pub fn byte_len(&self) -> usize {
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
    pub fn bytes(&self) -> usize {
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
    pub fn bytes(&self) -> usize {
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
    pub fn bytes(&self) -> usize {
        self.caption.byte_len() + self.effect.byte_len() + self.icon.byte_len() + self.tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HolyOrderRow {
    pub identity: u64,
    pub sprite: GameText,
    pub description: GameText,
    pub icon_frame: i32,
    pub selectable: bool,
    pub action: Option<Action>,
    pub icon_tip: Option<Tip>,
}

impl HolyOrderRow {
    pub fn bytes(&self) -> usize {
        self.sprite.byte_len() + self.description.byte_len() + self.icon_tip.as_ref().map_or(0, Tip::bytes)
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
    pub fn bytes(&self) -> usize {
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
    pub state_cores_confirm: Option<ConfirmPrompt>,
    pub state_provinces: Vec<StateProvinceRow>,
    pub edicts: Vec<EdictRow>,
    pub holy_order_founder: Option<GameText>,
    pub holy_orders: Vec<HolyOrderRow>,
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
    pub combat: u64,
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
    pub claims: Vec<Tag>,
    pub cores: Vec<Tag>,
    pub shields: Vec<CoreShield>,
}

impl Page {
    pub fn new(query: Query, actor: Tag, province: ProvinceId, owner: Tag, controller: Tag) -> Self {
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
            state_cores_confirm: None,
            state_provinces: vec![],
            edicts: vec![],
            holy_order_founder: None,
            holy_orders: vec![],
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
    pub fn publish_choice(&mut self, action: Action, tip: Tip, order: Option<Order>, confirm: Option<ConfirmPrompt>) {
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
    pub fn bytes(&self) -> usize {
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
            + self.state_cores_confirm.as_ref().map_or(0, ConfirmPrompt::bytes)
            + self.state_provinces.capacity() * size_of::<StateProvinceRow>()
            + self.state_provinces.iter().map(StateProvinceRow::bytes).sum::<usize>()
            + self.edicts.capacity() * size_of::<EdictRow>()
            + self.edicts.iter().map(EdictRow::bytes).sum::<usize>()
            + self.holy_order_founder.as_ref().map_or(0, GameText::byte_len)
            + self.holy_orders.capacity() * size_of::<HolyOrderRow>()
            + self.holy_orders.iter().map(HolyOrderRow::bytes).sum::<usize>()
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

pub mod clients;
pub mod construction;
pub mod cores;
pub mod history;
pub mod minorities;
pub mod projects;
pub mod recruit;
pub mod siege;
pub mod trade;
pub mod tribal;
pub mod values;
