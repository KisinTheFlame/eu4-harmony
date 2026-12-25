//! The GUI supplies only a selection key. Resolve it in the current world
//! and publish values and orders with the exact same province identity.
mod actions;
pub(super) use actions::DEVELOP;
mod civic;
pub(super) use civic::{AREA_KEY, OWNER_KEY};
mod construction;
mod recruit;
pub(in crate::domain) use recruit::GOLDEN;
pub use recruit::{QueuedUnit, Recruitment, RecruitmentPanel, RecruitmentRow, RecruitmentValue};
mod clients;
pub use clients::ClientSetup;
mod economics;
mod military;
mod society;
mod values;
pub(in crate::domain) use construction::progress as construction_progress;
pub use construction::{map_constructions, MapConstruction};
pub use construction::{Plot, PlotKind};
pub use values::Revolution;
pub(super) mod cores;
mod details;
pub(super) use details::ENACT;
mod geography;
pub use geography::trade_modifier_images;
mod claim;
mod controls;
mod foreign;
mod hover;
mod overview;
mod prompts;
mod razing;
mod reads;
mod status;
pub(super) use reads::{region_name, unrest};
mod state;
pub(super) use state::PRICE;
mod trade;

use super::{foreign::merchants, ConfirmPrompt, ProvinceId, Tip};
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
    Edicts,
}
const TRADE_COMPANY_NODE: usize = 0x130;
static KEYS: LazyLock<RandomState> = LazyLock::new(RandomState::new);
impl Query {
    pub fn selected(view: View, reference: usize) -> Option<Self> {
        (reference != 0).then(|| Self { view, detail: Detail::Main, position: reference as u32, selection: KEYS.hash_one(reference) })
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
    ProsperityProgress,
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
    RecallColonist,
    Assault,
    Barrage,
    NavalBarrage,
    Sortie,
    Collect,
    Transfer,
    Recall,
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
    Empire(bool),
    Seat(bool),
    Expand,
    Reduce,
    Metropolitan,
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
            Self::AddClientState(_) | Self::TradingCity(None) => 0,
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
pub struct Modifier {
    pub tip: GameText,
    pub image: GameText,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateView {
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
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub move_capital: bool,
    pub integration: Option<Integration>,
    pub capital: bool,
    pub trade_port: bool,
    pub move_port: bool,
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
pub struct Page {
    pub revolution: Revolution,
    pub buildable: bool,
    pub native_buildings: bool,
    pub empty_enabled: bool,
    pub plots: Vec<Plot>,
    pub statuses: Vec<DiplomaticStatus>,
    pub overview: Overview,
    pub client_setup: ClientSetup,
    pub recruiting: Recruitment,
    pub inactive_cores: Vec<Tag>,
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
    pub siege_percent: u8,
    pub settlement_percent: u8,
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
    pub trade_outgoing: Option<i32>,
    pub countries: Vec<CountryRow>,
    pub cultures: Vec<CultureRow>,
    pub rows: Vec<Row>,
    pub claims: Vec<Tag>,
    pub cores: Vec<Tag>,
    /// Shield order is all cores followed by all claims.
    pub core_tips: Vec<Tip>,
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
            statuses: vec![],
            overview: Overview::default(),
            client_setup: ClientSetup::default(),
            recruiting: Recruitment::default(),
            inactive_cores: vec![],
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
            siege_percent: 0,
            settlement_percent: 0,
            prosperity_percent: 0,
            construction: None,
            recruitment: None,
            combat: 0,
            values: vec![],
            explanations: vec![],
            choices: vec![],
            shares: TradeShares::default(),
            trade_outgoing: None,
            countries: vec![],
            cultures: vec![],
            slots: vec![],
            rows: vec![],
            claims: vec![],
            cores: vec![],
            core_tips: vec![],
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
        let needs_dialog = matches!(
            action,
            Action::Claim
                | Action::StopIntegration(_)
                | Action::TradePost
                | Action::Abandon
                | Action::Settle
                | Action::Return(_)
                | Action::Convert(_)
                | Action::CenterUpgrade(_)
                | Action::CenterDowngrade(_)
                | Action::Destroy(_)
                | Action::Cancel(..)
                | Action::Upgrade(..)
                | Action::Move(..)
        );
        if (needs_dialog && written.is_some()) != confirm.is_some() {
            return Err("province dialog does not match its order".to_string().into());
        }
        let order = written.map(|s| text(s).map(Order::Written)).transpose()?;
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
            + self.client_setup.bytes()
            + self.construction.iter().chain(&self.recruitment).map(|bar| bar.tip.bytes() + bar.cancel_tip.byte_len()).sum::<usize>()
            + self.plots.capacity() * size_of::<Plot>()
            + self.plots.iter().map(Plot::bytes).sum::<usize>()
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
            + self.modifiers.iter().map(|item| item.tip.byte_len() + item.image.byte_len()).sum::<usize>()
            + self.rows.capacity() * size_of::<Row>()
            + self.rows.iter().map(|r| r.name.byte_len() + r.amount.byte_len()).sum::<usize>()
            + self.cultures.capacity() * size_of::<CultureRow>()
            + self.cultures.iter().map(|r| r.name.byte_len() + r.cost.byte_len() + r.cost_tip.byte_len() + r.origin_tip.byte_len()).sum::<usize>()
            + (self.cores.capacity() + self.claims.capacity() + self.inactive_cores.capacity()) * size_of::<Tag>()
            + self.core_tips.capacity() * size_of::<Tip>()
            + self.core_tips.iter().map(Tip::bytes).sum::<usize>()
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
        vec![Point::keep(0x13d1323, "38 98 30 01 00 00", "trade company node").uses(&[TRADE_COMPANY_NODE])],
        prompts::points(),
        hover::points(),
        controls::points(),
        razing::points(),
        values::points(),
        economics::points(),
        military::points(),
        society::points(),
        state::points(),
        actions::points(),
        construction::points(),
        civic::points(),
        cores::points(),
        details::points(),
        geography::points(),
        reads::points(),
        overview::points(),
        clients::points(),
        recruit::points(),
        foreign::points(),
        status::points(),
        claim::points(),
        trade::points(),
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
        let Some(target) = province_view(owner.valid(), p.is_city(m)?, p.colony_size(m)?) else { return Ok(Snapshot::Empty) };
        if target != query.view {
            return Ok(Snapshot::Redirect(target));
        }
    }
    let mut page = Page::new(*query, actor, id, owner, p.controller(m)?);
    if let Some(n) = node {
        page.trade_company_node = m.u8(n.address + TRADE_COMPANY_NODE)? != 0;
        trade::capture(m, &ctx, p, &n, &mut page)?;
    } else if query.view == View::Siege {
        let siege = p.active_siege(m)?;
        if !query.matches(siege) || !reads::siege(m, p, siege, &mut page)? {
            return Ok(Snapshot::Empty);
        }
        reads::fort(m, p, &mut page)?;
        actions::siege(m, &ctx, p, siege, &mut page)?;
    } else {
        if let Some(trade) = p.trade_node(m)? {
            page.trade_node = super::alerts::TradeNodeId::identify(m, ctx.world, trade.addr())?;
        }
        reads::province(m, &ctx, p, &mut page)?;
        hover::capture(m, p, &mut page)?;
        geography::capture(m, p, &array, &mut page)?;
        if query.view == View::Colony {
            actions::colony(m, &ctx, p, &mut page)?
        } else {
            actions::province(m, &ctx, p, &mut page)?;
            civic::capture(m, &ctx, p, &mut page)?;
            details::capture(m, &ctx, p, &mut page)?;
            overview::capture(m, &ctx, p, &mut page)?;
            clients::capture(m, &ctx, p, &mut page)?;
            if query.detail == Detail::Buildings {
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
        }
    }
    Ok(Snapshot::Page(Box::new(page)))
}
fn province_view(owned: bool, city: bool, size: i32) -> Option<View> {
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
        Order::Cancel(_) | Order::TradingCity(_) | Order::CreateClientState { .. } => None,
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
        assert_eq!(province_view(false, false, 0), Some(View::Colony));
        assert_eq!(province_view(true, false, 999), Some(View::Colony));
        assert_eq!(province_view(true, true, 1000), Some(View::Province));
        assert_eq!(province_view(true, false, 0), Some(View::Province));
        assert_eq!(province_view(false, true, 0), None);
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
        page.rows.push(Row { identity: 7, name: text(b"entry").unwrap(), amount: text(b"12").unwrap(), progress: 0, choice: None });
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
        page.modifiers.push(Modifier { tip: text("fee").unwrap(), image: text("asset").unwrap() });
        page.cores.reserve(11);
        page.claims.push(Tag(4));
        page.state_views.push(StateView::Investments);
        page.categories.push(Category { id: 3, label: text("market").unwrap(), items: vec![Investment { index: 4, made: false, price: text("10").unwrap() }] });
        page.slots.push(BuildingSlot { identity: 2, key: text("mill").unwrap(), manufactory: true });
        page.core_tips.push(Tip::new(text("core").unwrap(), text("date").unwrap()));
        page.cultures.push(CultureRow {
            token: 23,
            name: text("French").unwrap(),
            cost: text("15").unwrap(),
            acceptance: None,
            cost_tip: text("cost").unwrap(),
            origin_tip: text("origin").unwrap(),
        });
        let allocations = page.slots.capacity() * size_of::<BuildingSlot>()
            + 4
            + page.cultures.capacity() * size_of::<CultureRow>()
            + 8
            + 4
            + 6
            + page.core_tips.capacity() * size_of::<Tip>()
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
            + (page.cores.capacity() + page.claims.capacity()) * size_of::<Tag>();
        assert_eq!(Snapshot::Page(Box::new(page)).variable_bytes(), size_of::<Page>() + allocations + 4 + 3 + 5 + 5 + 2 + 5 + 3 + 5);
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
