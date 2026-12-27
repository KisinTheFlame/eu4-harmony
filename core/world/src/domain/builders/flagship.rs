//! The same designer serves a province's ship panel and the naval map tool.
//! Only the unfiltered database index travels in the GUI demand. The build
//! order also keeps the unit and modification keys for the final recheck.
use super::*;
use crate::{
    domain::{internal::missionaries::PROGRESS_SEPARATOR, provinces::recruit},
    economy::{
        localized,
        Value::{Fixed, Integer, Text},
    },
    modifiers,
};
use eu4_harmony_core_native::{
    containers, game_heap, game_text,
    objects::{RouteOptions, UnitType},
};
use std::ffi::CString;

static LIST: CheckedCall<4> = CheckedCall::direct(0x10fa28a, "e8 21 b2 5d ff", "Eligible flagship modifications");
static NAME: CheckedCall<8> = CheckedCall::direct(0x10f9394, "e8 67 72 1d ff", "Generate a ship name with a local random generator");
static PRICE: CheckedCall<7> = CheckedCall::direct(0x10f9fe3, "e8 48 e3 24 ff", "Flagship construction price");
static UPKEEP: CheckedCall<4> = CheckedCall::direct(0x10f9573, "e8 98 ca 2c ff", "Base ship maintenance");
static NUMBER: CheckedCall<2> = CheckedCall::direct(0x10f995d, "e8 de a1 60 00", "Flagship ship values");
static SUMMARY: CheckedCall<4> = CheckedCall::direct(0x10fc00d, "e8 ee de 7e ff", "First flagship modification effect");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x10fc35b, "e8 80 f6 f8 fe", "Flagship modification help");
static NAVAL_PRODUCTION: CheckedCall<6> = CheckedCall::direct(0x120fc88, "e8 f3 e8 16 ff", "Ships in production by class");
static TEMPLATES_DLC: CheckedCall<0> = CheckedCall::direct(0x121070c, "e8 bf 98 fb ff", "Fleet templates enabled");
const MAX_MODIFICATIONS: usize = 0x233f004;
const DEFINITIONS: usize = 0x29a0;
const DEFINITION_COUNT: usize = 0x29ac;
const STRIDE: usize = 0x298;
const KEY: usize = 0x10;
const EFFECTS: usize = 0x30;
const DESCRIBE: usize = 0x50;
const MAINTENANCE: usize = 0x15e;

pub(super) fn points() -> Vec<Point> {
    vec![
        LIST.point(),
        NAME.point(),
        PRICE.point(),
        UPKEEP.point(),
        NUMBER.point(),
        SUMMARY.point(),
        DESCRIPTION.point(),
        NAVAL_PRODUCTION.point(),
        TEMPLATES_DLC.point(),
        Point::keep(0x10f9535, "8b 05 c9 5a 24 01", "Maximum flagship modifications").uses(&[MAX_MODIFICATIONS]),
        Point::keep(0x6d556b, "48 8b b1 a0 29 00 00", "Flagship modification definitions").uses(&[DEFINITIONS]),
        Point::keep(0x6d5572, "48 63 81 ac 29 00 00", "Flagship modification count").uses(&[DEFINITION_COUNT]),
        Point::keep(0x6d5579, "4c 69 f8 98 02 00 00", "Flagship modification size").uses(&[STRIDE]),
        Point::keep(0x10f9685, "49 8d 55 10", "Flagship modification key").uses(&[KEY]),
        Point::keep(0x10f970e, "4d 8d 45 30", "Flagship modification effects").uses(&[EFFECTS]),
        Point::keep(0x10fb9d2, "ff 50 50", "Describe selected flagship modification").uses(&[DESCRIBE]),
        Point::keep(0x10fbfe3, "41 81 f8 5e 01 00 00", "Exclude maintenance from the row summary").uses(&[MAINTENANCE]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NavyUnit {
    pub query: Query,
    pub kind: u8,
    pub category: u8,
    pub name: GameText,
    pub cost: GameText,
    pub amount: GameText,
    pub sailors: GameText,
    pub trade_power: GameText,
    pub hull_size: GameText,
    pub cannons: GameText,
    pub speed: GameText,
    pub tooltip: GameText,
    pub delayed: GameText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NavyMenu {
    pub limit: GameText,
    pub production: GameText,
    pub units: Box<[NavyUnit]>,
    pub flagship: bool,
    pub templates_dlc: bool,
    pub templates: Box<[Template]>,
    pub rows: Box<[Row]>,
    pub base_cost: GameText,
    pub sailors: GameText,
    pub enabled: bool,
    pub tooltip: GameText,
    pub delayed: GameText,
}

impl NavyMenu {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + rows_bytes(&self.rows)
            + size_of_val(&*self.units)
            + self
                .units
                .iter()
                .map(|u| {
                    [&u.name, &u.cost, &u.amount, &u.sailors, &u.trade_power, &u.hull_size, &u.cannons, &u.speed, &u.tooltip, &u.delayed]
                        .into_iter()
                        .map(GameText::byte_len)
                        .sum::<usize>()
                })
                .sum::<usize>()
            + size_of_val(&*self.templates)
            + self.templates.iter().map(|t| t.name.byte_len()).sum::<usize>()
            + self.limit.byte_len()
            + self.production.byte_len()
            + self.base_cost.byte_len()
            + self.sailors.byte_len()
            + self.tooltip.byte_len()
            + self.delayed.byte_len()
    }
}

fn number(m: &Memory, value: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| NUMBER.target().call(m, [out, &raw const value as usize]))?.1)
}

fn price(m: &Memory, c: Country, hull: u8, p: Option<Province>) -> GResult<i32> {
    let mut cost = 0i32;
    PRICE.target().call(m, [c.addr(), &raw mut cost as usize, 0, hull as usize, p.map_or(0, |p| p.addr()), 1, 0])?;
    Ok(cost)
}

fn unlocked(m: &Memory, c: Country) -> GResult<bool> {
    Ok(commands::movement::SETTING.call(m, [m.at(recruit::GOLDEN)])? as u8 != 0 && c.technology(m)?.map(|tech| tech.flagship(m)).transpose()?.unwrap_or(false))
}

fn navy_unit(m: &Memory, c: Country, u: UnitType, kind: u8, category: u8, queued: i32) -> GResult<NavyUnit> {
    let query = if category == 0 { Query::Recruit(kind) } else { Query::SpecialNavy { kind, category } };
    let (main, delayed) = land::unit_help(m, u, category, Tab::Navy, queued)?;
    let (name, cost, amount) = land::unit_row_labels(m, c, u, kind, category)?;
    let sailors = text((u.manpower_cost(m)? / 1000).to_string())?;
    let tp = u.trade_power(m)?;
    let trade_power = if tp > 0 { text(ledger::decimal(m, tp, 1)?)? } else { GameText::empty() };
    let hull_size = text(u.hull(m)?.to_string())?;
    let cannons = text(u.cannons(m)?.to_string())?;
    let speed = text(ledger::decimal(m, u.speed(m)?, 2)?)?;
    Ok(NavyUnit { query, kind, category, name, cost, amount, sailors, trade_power, hull_size, cannons, speed, tooltip: text(main)?, delayed: text(delayed)? })
}

fn with_naval_composition(mut limit: Vec<u8>, [heavy, light, galley, transport]: [Vec<u8>; 4]) -> GResult<GameText> {
    limit.extend(b" (");
    limit.extend(heavy);
    limit.extend(b"\xa3big_ship_icon_small\xa3 /");
    limit.extend(light);
    limit.extend(b"\xa3light_ship_icon_small\xa3/");
    limit.extend(galley);
    limit.extend(b"\xa3galley_icon_small\xa3/");
    limit.extend(transport);
    limit.extend(b"\xa3transport_icon_small\xa3)");
    text(limit)
}

pub(super) fn navy(m: &Memory, c: Country, rows: Box<[Row]>) -> GResult<Snapshot> {
    let mut light = 0i32;
    let mut heavy = 0i32;
    let mut galley = 0i32;
    let mut transport = 0i32;
    let queued = NAVAL_PRODUCTION
        .target()
        .call(m, [c.addr(), &raw mut light as usize, &raw mut heavy as usize, &raw mut galley as usize, &raw mut transport as usize, Tag::NONE.0 as usize])?
        as i32;
    let total = [b"\xa7Y".as_slice(), &ledger::integer(m, queued)?, b"\xa7!"].concat();
    let production = localized(
        m,
        c"MACRO_NAVAL_UNIT_PRODUCTION",
        [(c"VAL", Text(&total)), (c"LIGHT", Integer(light)), (c"HEAVY", Integer(heavy)), (c"GALLEY", Integer(galley)), (c"TRANSPORT", Integer(transport))],
    )?;
    let limit = game_string::written(m, |out| land::FORCE_LIMIT.call(m, [c.addr(), out, 0]))?.1;
    let count = |kind: usize| ledger::integer(m, land::COUNT.target().call(m, [c.addr() + Country::UNITS, kind])? as i32);
    let limit = with_naval_composition(limit, [count(3)?, count(4)?, count(5)?, count(6)?])?;
    let mut units = Vec::new();
    for kind in 3..7 {
        if let Some(u) = province::selected(m, c, kind)? {
            if m.call(m.vslot(u.addr(), UnitType::VALID)?, &[u.addr()])? as u8 != 0 {
                units.push(navy_unit(m, c, u, kind, 0, queued)?);
            }
        }
    }
    land::special_types_for(m, c, true, |u, kind, category| {
        units.push(navy_unit(m, c, u, kind, category, queued)?);
        Ok(())
    })?;
    let templates_dlc = TEMPLATES_DLC.target().call(m, [])? as u8 != 0;
    let templates = if templates_dlc { templates::all(m, c)?.into_iter().filter(|t| t.plan.fleet).collect() } else { Box::default() };
    let mut menu = NavyMenu { limit, production, templates_dlc, templates, rows, ..NavyMenu::default() };
    if !units.is_empty() && unlocked(m, c)? {
        menu.flagship = true;
        let (allowed, reason) = game_string::written(m, |out| recruit::FLAG_ALLOWED.target().call(m, [c.addr(), 0, 3, out]))?;
        menu.enabled = allowed as u8 != 0;
        let tip = recruit::flagship_tip(m, if menu.enabled { &[] } else { &reason })?;
        menu.tooltip = tip.main;
        menu.delayed = tip.delayed;
        let mut cost = number(m, price(m, c, 3, None)?)?;
        cost.push(0xa4);
        menu.base_cost = text(cost)?;
        menu.sailors = text(m.i32(m.at(recruit::FLAG_MEN))?.to_string())?;
    }
    menu.units = units.into_boxed_slice();
    Ok(Snapshot::Navy(Box::new(menu)))
}

pub(super) fn allowed(m: &Memory, c: Country, p: Province, hull: u8, out: usize) -> GResult<bool> {
    Ok((3..=5).contains(&hull)
        && p.port(m)? != 0
        && province::selected(m, c, hull)?.is_some()
        && recruit::FLAG_HERE.target().call(m, [c.addr(), p.addr(), 0, hull as usize, out])? as u8 != 0)
}

// Map selection checks a heavy ship before the designer lets the player
// change hulls. Use the construction command's flagship flag for both
// province-specific amounts and the recruitment marker's number formats.
pub(super) fn marker(m: &Memory, c: Country, p: Province, choice: &mut Choice) -> GResult<Option<GameText>> {
    if choice.order.is_none() {
        return Ok(None);
    }
    choice.cost = price(m, c, 3, Some(p))?;
    let mut label = ledger::decimal(m, choice.cost, 1)?;
    label.push(0xa4);
    choice.label = text(label)?;
    let days = recruit::DAYS.target().call(m, [c.addr(), 3, p.addr(), 1, 0])? as i32;
    let mut duration = ledger::integer(m, days)?;
    duration.push(b' ');
    duration.extend(game_string::localized(m, c"DAYS".as_ptr() as usize)?);
    duration.extend(b"\xa3time");
    Ok(Some(text(duration)?))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FlagshipDesign {
    pub province: ProvinceId,
    pub hull: u8,
    pub modifications: [Option<u32>; 3],
}
impl FlagshipDesign {
    pub fn new(province: ProvinceId) -> Self {
        Self { province, hull: 3, modifications: [None; 3] }
    }

    pub fn toggle(&mut self, id: u32) {
        if let Some(index) = self.modifications.iter().position(|&slot| slot == Some(id)) {
            self.modifications[index..].rotate_left(1);
            self.modifications[2] = None;
        } else if let Some(slot) = self.modifications.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(id);
        }
    }

    fn valid(&self, max: usize) -> bool {
        (3..=5).contains(&self.hull)
            && self
                .modifications
                .iter()
                .enumerate()
                .all(|(i, slot)| slot.is_none() || (i < max && !self.modifications[..i].contains(&None) && !self.modifications[..i].contains(slot)))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagshipModification {
    pub id: u32,
    pub title: GameText,
    pub texture: GameText,
    pub modifier: GameText,
    pub maintenance: GameText,
    pub tooltip: GameText,
    pub effects: GameText,
    pub selected: bool,
    pub enabled: bool,
    key: GameText,
    upkeep: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Designer {
    pub design: FlagshipDesign,
    pub name: GameText,
    pub province: GameText,
    pub count: GameText,
    pub maintenance: GameText,
    pub maintenance_tip: GameText,
    pub icon_tip: GameText,
    pub trade: GameText,
    pub hull_size: GameText,
    pub cannons: GameText,
    pub speed: GameText,
    pub tooltip: GameText,
    pub enabled: bool,
    pub modifications: Box<[FlagshipModification]>,
    actor: Tag,
    unit: GameText,
}

impl Designer {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(&*self.modifications)
            + [
                &self.name,
                &self.province,
                &self.count,
                &self.maintenance,
                &self.maintenance_tip,
                &self.icon_tip,
                &self.trade,
                &self.hull_size,
                &self.cannons,
                &self.speed,
                &self.tooltip,
                &self.unit,
            ]
            .into_iter()
            .map(GameText::byte_len)
            .sum::<usize>()
            + self
                .modifications
                .iter()
                .map(|r| [&r.title, &r.texture, &r.modifier, &r.maintenance, &r.tooltip, &r.effects, &r.key].into_iter().map(GameText::byte_len).sum::<usize>())
                .sum::<usize>()
    }

    pub fn build(&self, name: GameText) -> Option<Command> {
        if !self.enabled || !valid_text(&name) {
            return None;
        }
        let keys = self
            .design
            .modifications
            .iter()
            .flatten()
            .map(|id| self.modifications.iter().find(|row| row.id == *id && row.selected).map(|row| row.key.clone()))
            .collect::<Option<Box<[_]>>>()?;
        let order = Order { design: self.design, name, unit: self.unit.clone(), keys };
        Some(Command { actor: self.actor, owner: self.actor, province: Some(self.design.province), action: Action::Flagship(Box::new(order)) })
    }
}

struct Definition {
    id: u32,
    addr: usize,
    key: GameText,
}

// The native list filters the database with the country's scripted triggers.
// The returned pointers belong to the database, only the vector is temporary.
fn definitions(m: &Memory, actor: Tag) -> GResult<Vec<Definition>> {
    let db = m.ptr(m.at(recruit::FLAG_DB))?;
    if db == 0 {
        return Err("Missing flagship definitions".to_string().into());
    }
    let base = m.ptr(db + DEFINITIONS)?;
    let count = containers::bounded(m.i32(db + DEFINITION_COUNT)?, 4096)?;
    let mut vector = [0usize; 3];
    let mut result = 0usize;
    let entries = (|| {
        LIST.target().call(m, [db, &raw mut result as usize, actor.0 as usize, vector.as_mut_ptr() as usize])?;
        let n = containers::span(vector[0], vector[1], 8, count)?;
        (0..n)
            .map(|i| {
                let addr = m.ptr(vector[0] + i * 8)?;
                let id = containers::span(base, addr, STRIDE, count - 1)? as u32;
                let key = text(game_string::read(m, addr + KEY)?)?;
                Ok(Definition { id, addr, key })
            })
            .collect::<GResult<Vec<_>>>()
    })();
    game_heap::free_vector(m, vector)?;
    entries
}

fn modification(m: &Memory, def: Definition, selected: bool, enabled: bool, separator: &[u8]) -> GResult<FlagshipModification> {
    let lookup = CString::new(def.key.as_bytes()).map_err(|e| e.to_string())?;
    let set = def.addr + EFFECTS;
    let upkeep = modifiers::value(m, set, MAINTENANCE as i32)?;
    let modifier = if let Some((id, _)) = modifiers::pairs(m, set)?.into_iter().find(|(id, _)| *id != MAINTENANCE as i32) {
        let scale = 1000i32;
        text(game_string::written(m, |out| SUMMARY.target().call(m, [set, out, id as usize, &raw const scale as usize]))?.1)?
    } else {
        GameText::empty()
    };
    let effects = game_string::written(m, |out| m.call(m.vslot(set, DESCRIBE)?, &[set, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?.1;
    let mut tooltip = game_string::written(m, |out| DESCRIPTION.target().call(m, [def.addr, out]))?.1;
    tooltip.extend(separator);
    tooltip.extend(&effects);
    if !enabled {
        tooltip.extend(separator);
        tooltip.extend(separator);
        tooltip.extend(game_string::localized(m, c"FLAGSHIP_ALREADY_MAX_MODIFICATIONS".as_ptr() as usize)?);
    }
    Ok(FlagshipModification {
        id: def.id,
        title: text(game_string::localized(m, lookup.as_ptr() as usize)?)?,
        texture: text([b"GFX_flagship_".as_slice(), def.key.as_bytes()].concat())?,
        key: def.key,
        modifier,
        upkeep,
        enabled,
        selected,
        maintenance: localized(m, c"FLAGSHIP_MAINTENANCE_MODIFIER", [(c"VALUE", Fixed(upkeep))])?,
        effects: text(effects)?,
        tooltip: text(tooltip)?,
    })
}

fn limit(m: &Memory) -> GResult<usize> {
    Ok(m.i32(m.at(MAX_MODIFICATIONS))?.clamp(0, 3) as usize)
}

pub(super) fn capture(m: &Memory, ctx: &World, actor: Tag, design: FlagshipDesign, generate: bool) -> GResult<Snapshot> {
    let c = crate::country(m, ctx, actor)?;
    let max = limit(m)?;
    if !design.valid(max) || !unlocked(m, c)? {
        return Ok(Snapshot::Empty);
    }
    let Some(p) = crate::province_array(m, ctx.world)?.get(design.province.get() as usize) else { return Ok(Snapshot::Empty) };
    if p.owner(m)? != actor || p.id(m)? as u32 != design.province.get() {
        return Ok(Snapshot::Empty);
    }
    let Some(unit) = province::selected(m, c, design.hull)? else { return Ok(Snapshot::Empty) };
    let separator = game_string::read(m, m.at(PROGRESS_SEPARATOR))?;
    let count = design.modifications.iter().flatten().count();
    let modifications = definitions(m, actor)?
        .into_iter()
        .map(|def| {
            let selected = design.modifications.contains(&Some(def.id));
            modification(m, def, selected, selected || count < max, &separator)
        })
        .collect::<GResult<Box<[_]>>>()?;
    let mut upkeep = 0i32;
    UPKEEP.target().call(m, [c.addr(), &raw mut upkeep as usize, design.hull as usize, 0])?;
    let mut maintenance_tip = localized(m, c"FLAGSHIP_BASE_MAINTENANCE", [(c"VALUE", Fixed(upkeep))])?.into_bytes();
    maintenance_tip.extend(&separator);
    for id in design.modifications.iter().flatten() {
        let Some(row) = modifications.iter().find(|row| row.id == *id) else { return Ok(Snapshot::Empty) };
        upkeep = upkeep.wrapping_add(row.upkeep);
        maintenance_tip
            .extend(localized(m, c"FLAGSHIP_MODIFICATION_MAINTENANCE", [(c"NAME", Text(row.title.as_bytes())), (c"VALUE", Fixed(row.upkeep))])?.into_bytes());
        maintenance_tip.extend(&separator);
    }
    let (enabled, why) = game_string::written(m, |out| allowed(m, c, p, design.hull, out))?;
    let cost = price(m, c, design.hull, Some(p))?;
    let name = if generate {
        // The last argument selects the local generator instead of the simulation stream.
        text(game_string::written(m, |out| NAME.target().call(m, [c.addr(), out, unit.addr(), p.addr(), 0, 0, 0, 0]))?.1)?
    } else {
        GameText::empty()
    };
    Ok(Snapshot::Designer(Box::new(Designer {
        actor,
        design,
        enabled,
        name,
        modifications,
        unit: text(unit.name().read(m)?)?,
        province: localized(m, c"FLAGSHIP_BUILD_IN_PROVINCE", [(c"PROVINCE", Text(super::name(m, p)?.as_bytes()))])?,
        count: localized(m, c"FLAGSHIP_NUMBER_OF_MODIFICATIONS", [(c"CURRENT", Integer(count as i32)), (c"MAX", Integer(max as i32))])?,
        maintenance: localized(m, c"FLAGSHIP_MAINTENANCE_TOTAL", [(c"COST", Fixed(cost)), (c"MAINTENANCE", Fixed(upkeep))])?,
        icon_tip: localized(m, c"FLAGSHIP_ICON_TEXT_DESC", [(c"MODIFIERS", Text(&recruit::flagship_modifiers(m)?))])?,
        maintenance_tip: text(maintenance_tip)?,
        trade: text(number(m, unit.trade_power(m)?)?)?,
        hull_size: text(unit.hull(m)?.to_string())?,
        cannons: text(unit.cannons(m)?.to_string())?,
        speed: text(number(m, unit.speed(m)?)?)?,
        tooltip: if enabled { GameText::empty() } else { text(why)? },
    })))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Order {
    design: FlagshipDesign,
    unit: GameText,
    name: GameText,
    keys: Box<[GameText]>,
}

fn valid_text(text: &GameText) -> bool {
    !text.as_bytes().iter().any(|b| matches!(b, b'"' | 0 | b'\r' | b'\n'))
}

impl Order {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>() + self.unit.byte_len() + self.name.byte_len() + size_of_val(&*self.keys) + self.keys.iter().map(GameText::byte_len).sum::<usize>()
    }

    fn matches(&self, definitions: &[Definition]) -> bool {
        let ids = self.design.modifications.iter().flatten();
        ids.clone().count() == self.keys.len() && ids.zip(&self.keys).all(|(id, key)| definitions.iter().any(|def| def.id == *id && def.key == *key))
    }

    pub(super) fn allowed(&self, m: &Memory, c: Country, p: Province, out: usize) -> GResult<bool> {
        if p.id(m)? as u32 != self.design.province.get() || !self.design.valid(limit(m)?) || !allowed(m, c, p, self.design.hull, out)? {
            return Ok(false);
        }
        let Some(unit) = province::selected(m, c, self.design.hull)? else { return Ok(false) };
        Ok(unit.name().read(m)? == self.unit.as_bytes() && self.matches(&definitions(m, c.tag(m)?)?))
    }

    // The game's flagship writer repeats the modification key in selection order.
    pub(super) fn written(&self, actor: Tag, province: ProvinceId) -> Option<String> {
        if province != self.design.province
            || !self.design.valid(3)
            || !valid_text(&self.name)
            || self.unit.is_empty()
            || !valid_text(&self.unit)
            || self.design.modifications.iter().flatten().count() != self.keys.len()
        {
            return None;
        }
        let tag = actor.letters();
        let mut block = Block::new().quoted("name", game_text::to_utf8(self.name.as_bytes())).tag("original_owner", tag).word("is_captured", "no");
        for key in &self.keys {
            if key.is_empty() || !valid_text(key) {
                return None;
            }
            block = block.quoted("modification", game_text::to_utf8(key.as_bytes()));
        }
        Some(commands::write(
            "buildunit",
            Block::new().tag("country", tag).word("province", province.get()).quoted("unit", game_text::to_utf8(self.unit.as_bytes())).block("flagship", block),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inland_and_ineligible_provinces_never_publish_a_flagship_marker() {
        use eu4_harmony_core_native::{
            layout::NativeObject,
            test_image::{Image, Object},
        };
        let image = Image::new();
        let province = Object::new(Province::SIZE);
        let country = Object::new(Country::MIN_SIZE);
        let m = image.memory();
        let c = Country::from_addr(country.at()).unwrap();
        let p = Province::from_addr(province.at()).unwrap();
        assert!(!allowed(m, c, p, 3, 0).unwrap());
        province.set(Province::PORT, &1u64.to_le_bytes());
        assert_eq!(marker(m, c, p, &mut Choice::default()).unwrap(), None);
    }

    #[test]
    fn selections_stay_compact_in_click_order_and_obey_the_game_limit() {
        let mut design = FlagshipDesign::new(ProvinceId::new(183).unwrap());
        for id in [7, 0, 9, 8] {
            design.toggle(id);
        }
        assert_eq!(design.modifications, [Some(7), Some(0), Some(9)]);
        assert!(!design.valid(2));
        design.toggle(0);
        assert_eq!(design.modifications, [Some(7), Some(9), None]);
        assert!(design.valid(2));
        design.hull = 6;
        assert!(!design.valid(3));
        design.hull = 5;
        design.modifications = [Some(3), None, Some(5)];
        assert!(!design.valid(3));
        design.modifications = [Some(3), Some(3), None];
        assert!(!design.valid(3));
    }

    #[test]
    fn flagship_orders_keep_the_current_keys_port_and_ship_name() {
        let actor = Tag(0x415246);
        let port = ProvinceId::new(183).unwrap();
        let mut design = FlagshipDesign::new(port);
        design.toggle(7);
        design.toggle(1);
        let mut order = Order {
            design,
            unit: text("carrack").unwrap(),
            name: text(b"La D\xe9sir\xe9e").unwrap(),
            keys: Box::new([text("deck").unwrap(), text("sails").unwrap()]),
        };
        let mut defs = [Definition { id: 1, addr: 0, key: text("sails").unwrap() }, Definition { id: 7, addr: 0, key: text("deck").unwrap() }];
        assert!(order.matches(&defs));
        assert!(!order.matches(&defs[..1]));
        defs[0].key = text("guns").unwrap();
        assert!(!order.matches(&defs));
        assert_eq!(
            order.written(actor, port).unwrap(),
            r#"buildunit={ country="FRA" province=183 unit="carrack" flagship={ name="La Désirée" original_owner="FRA" is_captured=no modification="deck" modification="sails" } }"#
        );
        assert!(order.written(actor, ProvinceId::new(184).unwrap()).is_none());
        order.name = text(b"\" }").unwrap();
        assert!(order.written(actor, port).is_none());
        let select = Command { actor, owner: actor, province: Some(port), action: Action::FlagshipPort };
        assert!(select.written().is_none());
    }
}
