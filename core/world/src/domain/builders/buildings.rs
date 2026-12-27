//! The selected slot is not necessarily a building identity. Resolve a
//! shared manufactory for each destination and retain that exact index on
//! its command so that changes of trade good invalidate a held order.
use super::*;
use crate::{
    commands::movement::SETTING,
    domain::{
        development::{technology, TRADE_GOOD_IS_GOLD},
        dialogs::hover::topbar::with_tooltip_aggregate,
        foreign::subjects::can_send_tribute,
        provinces::building_sprites,
    },
    economy::{
        localized,
        Value::{Integer, Text},
    },
};
use eu4_harmony_core_native::objects::{Building, Construction, PtrVec};

const LIMIT: usize = 10000;
use eu4_harmony_core_native::objects::campaign::globals::BUILDING_DATABASE;
const DEFINITIONS: usize = 0x10;
const NATIVE: usize = 0x68;
const UNIQUE: usize = 0x69;
const MANUFACTORY: usize = 0x6b;
const TECH_BUILDINGS: usize = 0x100;
static NATIVE_GOVERNMENT: CheckedCall<1> = CheckedCall::direct(0x11fff61, "e8 ba a7 20 ff", "Native government building categories");
static VISIBLE: CheckedCall<2> = CheckedCall::direct(0x124dc4b, "e8 80 e9 f9 fe", "Building visibility triggers");
static GENERIC: CheckedCall<2> = CheckedCall::direct(0x120183d, "e8 ce c1 fe fe", "Shared manufactory for a province's trade good");
static FIND: CheckedCall<2> = CheckedCall::direct(0x124fbd9, "e8 52 62 f9 fe", "Find the shared manufactory description");
static DESCRIBE_GENERIC: CheckedCall<5> = CheckedCall::direct(0x124fc28, "e8 33 a1 f9 fe", "Generic manufactory description");
static DESCRIBE: CheckedCall<5> = CheckedCall::direct(0x124f101, "e8 0a aa f9 fe", "Macrobuilder building description");
static EFFECTS: CheckedCall<5> = CheckedCall::direct(0x124f76e, "e8 cd 8d f9 fe", "Built or pending building description");
static NAME: CheckedCall<3> = CheckedCall::direct(0x1200d0d, "e8 de f6 fd fe", "Building name in the builder's religion");
static ACTIVE: CheckedCall<1> = CheckedCall::direct(0x32ae1e, "e8 7d 06 6f 00", "Building under construction");
static BUILD: CheckedCall<7> = CheckedCall::direct(0x1201b6b, "e8 40 91 12 ff", "Building eligibility");
static COST: CheckedCall<4> = CheckedCall::direct(0x1201852, "e8 c9 8b 12 ff", "Building price");
static BENEFIT: CheckedCall<7> = CheckedCall::direct(0x12018ce, "e8 6d 8e fe fe", "Building improvement");
static IMPROVEMENT: CheckedCall<4> = CheckedCall::direct(0xe1cdfa, "e8 61 e0 3c ff", "Formatted building improvement");
static FREE_SLOTS: CheckedCall<1> = CheckedCall::direct(0x12017f3, "e8 f8 1c 80 ff", "Remaining building slots");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1e5419, "48 8b 05 68 66 24 02", "Read the installed building database").uses(&[BUILDING_DATABASE]),
        Point::keep(0x1250007, "48 8b 48 18 48 2b 48 10", "Macrobuilder definition vector").uses(&[DEFINITIONS + 8, DEFINITIONS]),
        Point::keep(0x12501a4, "0f b6 4b 68", "Native building").uses(&[NATIVE]),
        Point::keep(0x12501f6, "40 38 7b 69", "One building per country").uses(&[UNIQUE]),
        Point::keep(0x124e619, "80 78 6b 00", "Manufactory category").uses(&[MANUFACTORY]),
        Point::keep(0x124e623, "80 b8 7b 07 00 00 00", "Manufactory has its own toggle").uses(&[Building::NOT_GENERIC_MANUFACTORY]),
        Point::keep(0x124d80a, "49 8b 85 40 24 00 00 48 8b 88 00 01 00 00", "Building technology flags").uses(&[Country::TECHNOLOGY, TECH_BUILDINGS]),
        Point::keep(0x120197c, "48 63 97 40 07 00 00", "Base price for improvement sorting").uses(&[Building::BASE_COST]),
        NATIVE_GOVERNMENT.point(),
        VISIBLE.point(),
        GENERIC.point(),
        FIND.point(),
        DESCRIBE_GENERIC.point(),
        DESCRIBE.point(),
        EFFECTS.point(),
        NAME.point(),
        ACTIVE.point(),
        BUILD.point(),
        COST.point(),
        BENEFIT.point(),
        IMPROVEMENT.point(),
        FREE_SLOTS.point(),
    ]
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BuildingMenu {
    pub native: bool,
    pub default_sort_column: u8,
    pub title: GameText,
    pub tooltip: GameText,
    pub slots: Box<[BuildingSlot]>,
    pub rows: Box<[Row]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingSlot {
    pub query: Query,
    pub key: GameText,
    pub sprites: Box<[GameText]>,
    pub price: GameText,
    pub tooltip: GameText,
    pub delayed: GameText,
    pub enabled: bool,
    pub cannot_select: bool,
    pub cannot_afford: bool,
    pub obsolete: bool,
    pub all_built: bool,
    pub built: bool,
}

impl BuildingMenu {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.title.byte_len()
            + self.tooltip.byte_len()
            + rows_bytes(&self.rows)
            + size_of_val(&*self.slots)
            + self
                .slots
                .iter()
                .map(|s| {
                    s.key.byte_len()
                        + s.price.byte_len()
                        + s.tooltip.byte_len()
                        + s.delayed.byte_len()
                        + size_of_val(&*s.sprites)
                        + s.sprites.iter().map(GameText::byte_len).sum::<usize>()
                })
                .sum::<usize>()
    }
}

#[derive(Clone, Copy)]
struct Database(usize);
impl Database {
    fn read(m: &Memory) -> GResult<Self> {
        let db = m.ptr(m.at(BUILDING_DATABASE))?;
        if db == 0 {
            return Err("missing building definitions".to_string().into());
        }
        Ok(Self(db))
    }
    fn all(self) -> PtrVec<Building> {
        PtrVec::from_addr(self.0 + DEFINITIONS).unwrap()
    }
    fn get(self, m: &Memory, index: u32) -> GResult<Option<Building>> {
        Ok(self.all().get(m, index as usize, LIMIT)?.filter(|b| index != 0 && b.index(m) == Ok(index as i32)))
    }
    fn resolve(self, m: &Memory, p: Province) -> GResult<Option<Building>> {
        let Some(good) = p.trade_good(m)? else { return Ok(None) };
        if TRADE_GOOD_IS_GOLD.target().call(m, [good.addr()])? as u8 != 0 {
            return Ok(None);
        }
        let Some(b) = Building::from_addr(GENERIC.target().call(m, [self.0, good.addr()])?) else { return Ok(None) };
        Ok((b.index(m)? > 0 && generic(m, b)?).then_some(b))
    }
    fn resolve_row(self, m: &Memory, p: Province, actor: Tag, native: bool) -> GResult<Option<Building>> {
        let Some(good) = p.trade_good(m)? else { return Ok(None) };
        if TRADE_GOOD_IS_GOLD.target().call(m, [good.addr()])? as u8 != 0 {
            return Ok(None);
        }
        let Some(b) = Building::from_addr(GENERIC.target().call(m, [self.0, good.addr()])?) else { return Ok(None) };
        if b.index(m)? > 0 && generic(m, b)? {
            return Ok(visible(m, b, actor, native)?.then_some(b));
        }
        Ok(self.all().get(m, 0, LIMIT)?.filter(|zero| zero.index(m) == Ok(0)))
    }
}
pub(in crate::domain) fn generic(m: &Memory, b: Building) -> GResult<bool> {
    Ok(m.u8(b.addr() + MANUFACTORY)? != 0 && b.not_generic_manufactory(m)? == 0)
}
fn visible(m: &Memory, b: Building, actor: Tag, native: bool) -> GResult<bool> {
    Ok((m.u8(b.addr() + NATIVE)? != 0) == native && VISIBLE.target().call(m, [b.addr(), actor.0 as usize])? as u8 != 0)
}
fn price(m: &Memory, c: Country, b: Building, p: Option<Province>) -> GResult<i32> {
    let mut value = 0;
    COST.target().call(m, [c.addr(), &raw mut value as usize, b.addr(), p.map_or(0, |p| p.addr())])?;
    Ok(value)
}
fn cost_text(price: i32) -> GResult<GameText> {
    text([(price / 1000).to_string().as_bytes(), b"\xa4"].concat())
}
fn building_name(m: &Memory, c: Country, b: Building) -> GResult<Vec<u8>> {
    let Some(religion) = c.state_religion(m)? else { return Ok(b.default_name().read(m)?) };
    Ok(game_string::written(m, |out| NAME.target().call(m, [b.addr(), out, religion.addr()]))?.1)
}
fn unlocked(m: &Memory, c: Country, b: Building) -> GResult<bool> {
    let Some(tech) = c.technology(m)? else { return Ok(false) };
    let flags = m.ptr(tech.addr() + TECH_BUILDINGS)?;
    let index = b.index(m)?;
    Ok(flags != 0 && (1..LIMIT as i32).contains(&index) && m.u8(flags + index as usize)? != 0)
}

#[derive(Debug, PartialEq, Eq)]
enum State {
    AllBuilt,
    Blocked(Vec<u8>),
    Available,
    Obsolete(Building),
    Built,
    Building,
}

struct Availability {
    state: State,
    affordable: bool,
}

// 0x124fc80 reaches the idler for its country. Use the publication's actor
// and the same province checks as 0x124d6a0 without calling the GUI.
fn availability(m: &Memory, c: Country, b: Building, provinces: &[Province]) -> GResult<Availability> {
    let mut state = State::AllBuilt;
    let unique = m.u8(b.addr() + UNIQUE)? != 0;
    let index = b.index(m)? as usize;
    let mut affordable = false;
    let treasury = c.treasury(m)?;
    for &p in provinces {
        if let Some(slot) = p.buildings().get(m, index, LIMIT)? {
            if let Some(built) = slot.building(m)? {
                if built.index(m)? != 0 {
                    if unique && p.owner(m)? == c.tag(m)? {
                        state = State::Built;
                        break;
                    }
                    continue;
                }
            }
        }
        if p.colony_size(m)? > 0 && !p.is_city(m)? {
            continue;
        }
        if unique && p.owner(m)? == c.tag(m)? {
            if let Some(active) = Construction::from_addr(ACTIVE.target().call(m, [p.addr()])?) {
                if active.makes(m)? == b.addr() {
                    state = State::Building;
                    break;
                }
            }
        }
        let (allowed, why) = game_string::written(m, |out| BUILD.target().call(m, [c.addr(), b.addr(), p.addr(), out, 0, 0, 0]))?;
        if allowed as u8 == 0 {
            if !matches!(state, State::Available | State::Obsolete(_)) {
                state = State::Blocked(why);
            }
            continue;
        }
        state = State::Available;
        if let Some(next) = b.upgrade(m)? {
            if unlocked(m, c, next)? {
                state = State::Obsolete(next);
            }
        }
        affordable |= price(m, c, b, Some(p))? <= treasury;
        if affordable && !unique {
            break;
        }
    }
    Ok(Availability { state, affordable })
}

fn describe(m: &Memory, c: Country, b: Building, state: &State, slot: &mut BuildingSlot) -> GResult<()> {
    let tag = c.tag(m)?.0 as usize;
    let shared = slot.query == Query::Manufactory;
    if matches!(state, State::Built | State::Building) && !shared {
        slot.tooltip = text(game_string::written(m, |out| EFFECTS.target().call(m, [b.addr(), out, tag, 0, 0]))?.1)?;
        let key = if *state == State::Built { c"BUILDING_BUILT" } else { c"BUILDING_BEING_BUILT" };
        slot.delayed = text(game_string::localized(m, key.as_ptr() as usize)?)?;
        return Ok(());
    }
    let describe = if shared { &DESCRIBE_GENERIC } else { &DESCRIBE };
    let (main, mut delayed) = with_tooltip_aggregate(m, |out| describe.target().call(m, [b.addr(), out, tag, 0, 0]).map(|_| ()))?;
    if !shared {
        let suffix = match state {
            State::AllBuilt => game_string::localized(m, c"MACRO_BUILDING_ALL_BUILT".as_ptr() as usize)?,
            State::Blocked(reason) => {
                let mut result = reason.clone();
                if !unlocked(m, c, b)? {
                    for category in technology::categories(m, c)? {
                        if let Some(level) = category.building_level(m, b.index(m)? as usize)? {
                            result = localized(
                                m,
                                c"MACRO_WRONG_TECH",
                                [(c"BUILDING", Text(&building_name(m, c, b)?)), (c"TECH", Text(&category.display_name(m)?)), (c"LEVEL", Integer(level))],
                            )?
                            .into_bytes();
                            break;
                        }
                    }
                }
                result
            }
            State::Obsolete(next) => {
                let mut newest = *next;
                for _ in 0..LIMIT {
                    let Some(upgrade) = newest.upgrade(m)? else { break };
                    if !unlocked(m, c, upgrade)? {
                        break;
                    }
                    newest = upgrade;
                }
                game_string::localized_with(
                    m,
                    c"MACRO_OBSOLETE_BY_TECH".as_ptr() as usize,
                    &[(c"BUILDING", &building_name(m, c, b)?), (c"NEW", &building_name(m, c, newest)?)],
                )?
            }
            _ => Vec::new(),
        };
        if !suffix.is_empty() {
            if !delayed.is_empty() && !delayed.ends_with(b"\n") {
                delayed.push(b'\n');
            }
            delayed.extend(suffix);
        }
    }
    while matches!(delayed.last(), Some(b' ' | b'\n')) {
        delayed.pop();
    }
    slot.tooltip = text(main)?;
    slot.delayed = text(delayed)?;
    Ok(())
}

#[derive(Default)]
struct Shared {
    sample: Option<Building>,
    selectable: bool,
    affordable: bool,
}

impl Shared {
    fn add(&mut self, b: Building, availability: &Availability) {
        self.sample = Some(b);
        if availability.state == State::Available {
            self.selectable = true;
            self.affordable |= availability.affordable;
        }
    }
}

fn slots(m: &Memory, db: Database, c: Country, actor: Tag, native: bool, provinces: &[Province]) -> GResult<Box<[BuildingSlot]>> {
    let mut result = Vec::new();
    let mut shared = Shared::default();
    for (index, entry) in db.all().slots(m, LIMIT)?.into_iter().enumerate().skip(1) {
        let Some(b) = entry.filter(|b| b.index(m) == Ok(index as i32)) else { continue };
        if !visible(m, b, actor, native)? {
            continue;
        }
        let availability = availability(m, c, b, provinces)?;
        if generic(m, b)? {
            shared.add(b, &availability);
            continue;
        }
        let state = availability.state;
        let mut slot = BuildingSlot {
            query: Query::Building(index as u32),
            key: text(b.name().read(m)?)?,
            sprites: building_sprites(m, c, b)?.into_boxed_slice(),
            price: cost_text(price(m, c, b, None)?)?,
            tooltip: GameText::empty(),
            delayed: GameText::empty(),
            enabled: !matches!(state, State::Built | State::Building),
            cannot_select: matches!(state, State::Blocked(_)),
            cannot_afford: matches!(state, State::Available | State::Obsolete(_)) && !availability.affordable,
            obsolete: matches!(state, State::Obsolete(_)),
            all_built: state == State::AllBuilt,
            built: matches!(state, State::Built | State::Building),
        };
        describe(m, c, b, &state, &mut slot)?;
        result.push(slot);
    }
    if let Some(sample) = shared.sample {
        let mut slot = BuildingSlot {
            query: Query::Manufactory,
            key: text("manufactory")?,
            sprites: Box::new([text("GFX_manufactory")?]),
            price: cost_text(price(m, c, sample, None)?)?,
            tooltip: GameText::empty(),
            delayed: GameText::empty(),
            enabled: true,
            cannot_select: !shared.selectable,
            cannot_afford: !shared.affordable,
            obsolete: false,
            all_built: false,
            built: false,
        };
        let wharf = game_string::with_string(m, b"wharf", |key| FIND.target().call(m, [db.0, key]))?;
        let example = Building::from_addr(wharf).filter(|b| b.index(m).is_ok_and(|i| i > 0)).unwrap_or(sample);
        describe(m, c, example, &State::Available, &mut slot)?;
        result.push(slot);
    }
    Ok(result.into_boxed_slice())
}

fn improvement_value(gain: i32, base: i32, cost: i32) -> i32 {
    if cost == 0 {
        return gain;
    }
    let scaled = (i64::from(base) * i64::from(gain) / 1000) as i32;
    (i64::from(scaled) * 1000 / i64::from(cost)) as i32
}

fn province_name(actor: Tag, owner: Tag, name: GameText) -> GResult<GameText> {
    if actor == owner {
        return Ok(name);
    }
    text([b"@".as_slice(), &owner.letters(), b" ", name.as_bytes()].concat())
}

fn row(m: &Memory, c: Country, actor: Tag, p: Province, b: Building, shared: bool) -> GResult<Option<Row>> {
    let Some(province) = ProvinceId::new(p.id(m)? as u32) else { return Ok(None) };
    if BUILD.target().call(m, [c.addr(), b.addr(), p.addr(), 0, 1, 0, 0])? as u8 == 0 {
        return Ok(None);
    }
    let owner = p.owner(m)?;
    let cost = price(m, c, b, Some(p))?;
    let (allowed, why) = game_string::written(m, |out| BUILD.target().call(m, [c.addr(), b.addr(), p.addr(), out, 0, 0, 0]))?;
    let index = b.index(m)? as u32;
    let map_icon = index > 0 && allowed as u8 != 0;
    let action = if shared { Action::Manufactory(index) } else { Action::Build(index) };
    let order = (map_icon && cost <= c.treasury(m)?).then_some(Command { actor, owner, province: Some(province), action });
    let mut current = 0i32;
    let mut gain = 0i32;
    let mut decimals = 0i32;
    BENEFIT.target().call(m, [b.addr(), p.addr(), &raw mut current as usize, &raw mut gain as usize, &raw mut decimals as usize, 0, 0])?;
    let (prefix, suffix) = with_tooltip_aggregate(m, |out| IMPROVEMENT.target().call(m, [b.addr(), p.addr(), out, out + game_string::OBJECT]).map(|_| ()))?;
    let choice = Choice {
        cost,
        gain,
        order,
        improvement_value: improvement_value(gain, b.base_cost(m)?, cost),
        label: text([prefix, suffix].concat())?,
        tooltip: text(why)?,
        ..Choice::default()
    };
    Ok(Some(Row {
        province,
        territory: false,
        map_icon,
        name: province_name(actor, owner, name(m, p)?)?,
        development: crate::domain::development(m, p)?,
        autonomy: 0,
        autonomy_floor: 0,
        unrest: 0,
        unrest_text: GameText::empty(),
        rebel_name: GameText::empty(),
        autonomy_tooltip: GameText::empty(),
        culture_tooltip: GameText::empty(),
        culture_delayed: GameText::empty(),
        culture_status_frame: None,
        icon: p.trade_good(m)?.map(|g| g.frame(m)).transpose()?.unwrap_or_default(),
        free_slots: FREE_SLOTS.target().call(m, [p.addr()])? as i32,
        progress: None,
        detail: cost_text(cost)?,
        choices: Box::new([choice]),
    }))
}

fn subject_allowed(m: &Memory, ctx: &World, owner: Tag) -> GResult<bool> {
    Ok(owner.normal() && !can_send_tribute(m, owner, crate::country(m, ctx, owner)?)?)
}

pub(super) fn valid(m: &Memory, ctx: &World, c: Country, p: Province, command: &Command) -> GResult<bool> {
    let db = Database::read(m)?;
    let building = match command.action {
        Action::Build(index) => db.get(m, index)?,
        Action::Manufactory(index) => db.resolve(m, p)?.filter(|b| b.index(m) == Ok(index as i32)),
        _ => None,
    };
    let Some(b) = building else { return Ok(false) };
    let native = NATIVE_GOVERNMENT.target().call(m, [c.addr()])? as u8 != 0;
    Ok((command.owner == command.actor || subject_allowed(m, ctx, command.owner)?)
        && visible(m, b, command.actor, native)?
        && price(m, c, b, Some(p))? <= c.treasury(m)?
        && BUILD.target().call(m, [c.addr(), b.addr(), p.addr(), 0, 0, 0, 0])? as u8 != 0)
}

fn owned_provinces_in_country_order(m: &Memory, ctx: &World, owners: &[Tag]) -> GResult<Vec<Province>> {
    use eu4_harmony_core_native::containers;
    let map = crate::province_array(m, ctx.world)?;
    let mut provinces = Vec::new();
    for &tag in owners {
        let owner_country = crate::country(m, ctx, tag)?;
        let ids = owner_country.owned(m)?;
        let count = containers::bounded(owner_country.owned_count(m)?, map.count)?;
        for index in 0..count {
            let id = m.u32(ids + index * size_of::<u32>())? as usize;
            let Some(p) = map.get(id) else { continue };
            if p.owner(m)? == tag {
                provinces.push(p);
            }
        }
    }
    Ok(provinces)
}

fn default_sort_column(m: &Memory, c: Country, sample: Option<Building>, provinces: &[Province]) -> GResult<u8> {
    let Some(sample) = sample else { return Ok(12) };
    let has_benefit = |p: Province| -> GResult<bool> {
        let mut current = 0i32;
        let mut gain = 0i32;
        let mut decimals = 0i32;
        BENEFIT.target().call(m, [sample.addr(), p.addr(), &raw mut current as usize, &raw mut gain as usize, &raw mut decimals as usize, 0, 0])?;
        Ok(current != 0 || gain != 0)
    };
    if let Some(cap) = c.capital(m)? {
        if has_benefit(cap)? {
            return Ok(14);
        }
        let cap_gold = match cap.trade_good(m)? {
            Some(g) => TRADE_GOOD_IS_GOLD.target().call(m, [g.addr()])? as u8 != 0,
            None => false,
        };
        if cap_gold {
            for &p in provinces {
                let is_gold = match p.trade_good(m)? {
                    Some(g) => TRADE_GOOD_IS_GOLD.target().call(m, [g.addr()])? as u8 != 0,
                    None => false,
                };
                if !is_gold {
                    if has_benefit(p)? {
                        return Ok(14);
                    }
                    break;
                }
            }
        }
    }
    Ok(12)
}

pub(super) fn capture(m: &Memory, ctx: &World, actor: Tag, query: Query) -> GResult<Snapshot> {
    let db = Database::read(m)?;
    let c = crate::country(m, ctx, actor)?;
    let native = NATIVE_GOVERNMENT.target().call(m, [c.addr()])? as u8 != 0;
    let menu = query == Query::Tab(Tab::Buildings);
    let mut owners = vec![actor];
    if matches!(query, Query::BuildingWithSubjects(_) | Query::ManufactoryWithSubjects)
        || (menu && !native && SETTING.call(m, [m.at(governance::RIGHTS)])? as u8 != 0)
    {
        for tag in c.subjects().read(m, 4096)? {
            if subject_allowed(m, ctx, tag)? {
                owners.push(tag);
            }
        }
    }
    let provinces = owned_provinces_in_country_order(m, ctx, &owners)?;
    let mut page = BuildingMenu { native, default_sort_column: 12, ..BuildingMenu::default() };
    let fixed = match query {
        Query::Tab(Tab::Buildings) => {
            page.title = text(game_string::localized(m, c"CV_TECH_BUILDINGS".as_ptr() as usize)?)?;
            page.slots = slots(m, db, c, actor, native, &provinces)?;
            return Ok(Snapshot::Buildings(Box::new(page)));
        }
        Query::Building(index) | Query::BuildingWithSubjects(index) => {
            let Some(b) = db.get(m, index)? else { return Ok(Snapshot::Empty) };
            if generic(m, b)? || !visible(m, b, actor, native)? {
                return Ok(Snapshot::Empty);
            }
            page.title = text(building_name(m, c, b)?)?;
            page.tooltip =
                text(game_string::localized_with(m, c"MACRO_BUILDING_LIST_WINDOW_TITLE".as_ptr() as usize, &[(c"BUILDINGNAME", page.title.as_bytes())])?)?;
            page.default_sort_column = default_sort_column(m, c, Some(b), &provinces)?;
            Some(b)
        }
        Query::Manufactory | Query::ManufactoryWithSubjects => {
            page.title = text(game_string::localized(m, c"MACRO_BUILD_MANUFACTORY_TITLE".as_ptr() as usize)?)?;
            page.tooltip = text(game_string::localized(m, c"MACRO_BUILDING_LIST_WINDOW_MANUFACTORIES_TITLE".as_ptr() as usize)?)?;
            let wharf = game_string::with_string(m, b"wharf", |key| FIND.target().call(m, [db.0, key]))?;
            let sample = Building::from_addr(wharf).filter(|b| b.index(m).is_ok_and(|i| i > 0));
            page.default_sort_column = default_sort_column(m, c, sample, &provinces)?;
            None
        }
        _ => return Ok(Snapshot::Empty),
    };
    let mut rows = Vec::new();
    for p in provinces {
        let b = match fixed {
            Some(b) => b,
            None => {
                let Some(b) = db.resolve_row(m, p, actor, native)? else { continue };
                b
            }
        };
        if let Some(item) = row(m, c, actor, p, b, fixed.is_none())? {
            rows.push(item);
        }
    }
    page.rows = rows.into_boxed_slice();
    Ok(Snapshot::Buildings(Box::new(page)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn only_visible_shared_manufactories_collapse_and_native_buildings_stay_separate() {
        extern "C" fn visible(b: usize, _: usize) -> usize {
            unsafe { usize::from(*((b + Building::INDEX) as *const i32) != 38) }
        }
        extern "C" fn cost(_: usize, out: *mut i32, _: usize, _: usize) -> usize {
            unsafe {
                *out = 499_999;
            }
            out as usize
        }
        extern "C" fn find(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn describe(_: usize, out: usize, _: usize, _: usize, _: usize) -> usize {
            unsafe {
                game_string::set_inline(out as *mut u8, b"main");
            }
            out
        }
        extern "C" fn lookup(out: usize, _: usize, _: usize, _: usize) -> usize {
            unsafe {
                game_string::set_inline(out as *mut u8, b"reason");
            }
            out
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }

        let image = Image::new();
        image
            .function(VISIBLE.target().rva(), visible as *const ())
            .function(COST.target().rva(), cost as *const ())
            .function(FIND.target().rva(), find as *const ())
            .function(DESCRIBE.target().rva(), describe as *const ())
            .function(DESCRIBE_GENERIC.target().rva(), describe as *const ())
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let definitions = (0..39)
            .map(|i| {
                Object::new(0x780)
                    .i32(Building::INDEX, i)
                    .string(Building::NAME, &format!("b_{i}"))
                    .u8(NATIVE, u8::from(i == 37))
                    .u8(MANUFACTORY, u8::from((25..=36).contains(&i)))
                    .u8(Building::NOT_GENERIC_MANUFACTORY, u8::from((25..=29).contains(&i)))
            })
            .collect::<Vec<_>>();
        let country = Object::new(0x1900);
        let actor = Country::from_addr(country.at()).unwrap();
        let list = |n| Object::new(0x30).vector(DEFINITIONS, &definitions.iter().take(n).map(|b| b.at() as u64).collect::<Vec<_>>());
        let full = list(39);
        let db = Database(full.at());
        let options = slots(image.memory(), db, actor, Tag(1), false, &[]).unwrap();
        assert_eq!(options.len(), 30);
        assert_eq!(options[28].query, Query::Building(29));
        assert_eq!(options[28].delayed.as_bytes(), b"reason");
        let slot = &options[29];
        assert_eq!(slot.query, Query::Manufactory);
        assert_eq!(slot.price.as_bytes(), b"499\xa4");
        assert_eq!(slot.sprites[0].as_bytes(), b"GFX_manufactory");
        assert!(slot.enabled && slot.cannot_select && slot.cannot_afford);
        assert_eq!(slot.tooltip.as_bytes(), b"main");
        let natives = slots(image.memory(), db, actor, Tag(1), true, &[]).unwrap();
        assert_eq!(natives.len(), 1);
        assert_eq!(natives[0].query, Query::Building(37));
        let separate_only = list(30);
        assert_eq!(slots(image.memory(), Database(separate_only.at()), actor, Tag(1), false, &[]).unwrap().len(), 29);
    }

    #[test]
    fn map_and_list_orders_keep_the_resolved_building_and_the_actor() {
        extern "C" fn gold(good: usize) -> usize {
            unsafe { *(good as *const usize) }
        }
        extern "C" fn resolve(_: usize, good: usize) -> usize {
            unsafe { *((good + 8) as *const usize) }
        }
        let image = Image::new();
        image.function(TRADE_GOOD_IS_GOLD.target().rva(), gold as *const ()).function(GENERIC.target().rva(), resolve as *const ());
        let db = Database(1);
        let actor = Tag(0x415246);
        let owner = Tag(0x474e45);
        assert_eq!(province_name(actor, owner, text("London").unwrap()).unwrap().as_bytes(), b"@ENG London");
        let m = image.memory();
        let example = |index, gold, separate| {
            let building = Object::new(0x780).i32(Building::INDEX, index).u8(MANUFACTORY, 1).u8(Building::NOT_GENERIC_MANUFACTORY, separate);
            let good = Object::new(16).u64(0, gold).points_to(8, building);
            let p = Object::new(Province::SIZE).points_to(Province::TRADE_GOOD, good);
            db.resolve(m, Province::from_addr(p.at()).unwrap()).unwrap().map(|b| {
                let action = Action::Manufactory(b.index(m).unwrap() as u32);
                Command { actor, owner, province: ProvinceId::new(236), action }.written().unwrap()
            })
        };
        assert_eq!(example(33, 0, 0).unwrap(), r#"constructbuilding={ building=33 province=236 builder="FRA" }"#);
        assert_ne!(example(33, 0, 0), example(34, 0, 0));
        assert_eq!(example(0, 0, 0), None);
        assert_eq!(example(33, 1, 0), None);
        assert_eq!(example(33, 0, 1), None);
        assert_eq!(improvement_value(1000, 500_000, 400_000), 1250);
        assert_eq!(improvement_value(101, 19, 0), 101);
    }
}
