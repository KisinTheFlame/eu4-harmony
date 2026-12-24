//! Unit types and the five columns of the military overview.
use super::*;
use crate::{
    domain::{
        development::{unit_text, Effect},
        CheckedCall,
    },
    economy::{
        localized as format_text,
        Value::{Integer, Text},
    },
    modifiers,
};
use eu4_harmony_core_native::objects::UnitType;

static GROUP: CheckedCall<1> = CheckedCall::direct(0xfb4eed, "e8 3e 6e 37 ff", "Military unit group");
static LAND_MAINT: CheckedCall<6> = CheckedCall::direct(0xfb5915, "e8 56 10 41 ff", "Regiment maintenance and sources");
static COST_TEXT: CheckedCall<3> = CheckedCall::direct(0xfb592c, "e8 ff e4 74 00", "Unit maintenance amount");
static COUNT: CheckedCall<2> = CheckedCall::direct(0xfb5da4, "e8 87 cc db ff", "Count military units by kind");
static DETAIL: CheckedCall<3> = CheckedCall::direct(0xfb5e68, "e8 63 e0 db ff", "Regiment counts by type");
static COST: CheckedCall<7> = CheckedCall::direct(0xfb6a67, "e8 c4 18 39 ff", "Military unit price and sources");
static SHIP_MAINT: CheckedCall<5> = CheckedCall::direct(0xfb6a82, "e8 89 f5 40 ff", "Ship maintenance by kind");
static CANNONS: CheckedCall<1> = CheckedCall::direct(0xfb6c12, "e8 c9 4e b2 ff", "Ship cannon count");
static HULL: CheckedCall<1> = CheckedCall::direct(0xfb6d17, "e8 f4 fc 30 ff", "Ship hull size");
static SHORT: CheckedCall<2> = CheckedCall::direct(0xfb3388, "e8 b3 07 75 00", "Fire and shock values without trailing zeros");
const GROUP_NAME: usize = 0x40;
const POWER: [i32; 7] = [0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c];
const FIRE: [i32; 3] = [0x178, 0x179, 0x17a];
const SHOCK: [i32; 3] = [0x17b, 0x17c, 0x17d];

pub(super) fn points() -> Vec<Point> {
    vec![
        GROUP.point(),
        LAND_MAINT.point(),
        COST_TEXT.point(),
        COUNT.point(),
        DETAIL.point(),
        COST.point(),
        SHIP_MAINT.point(),
        CANNONS.point(),
        HULL.point(),
        SHORT.point(),
        Point::keep(0xfb4ef5, "4c 8b 41 40", "Unit group display name").uses(&[GROUP_NAME]),
        Point::keep(0xfb328d, "41 b8 46 00 00 00", "Infantry combat ability").uses(&[POWER[0] as usize]),
        Point::keep(0xfb5f75, "41 b8 47 00 00 00", "Cavalry combat ability").uses(&[POWER[1] as usize]),
        Point::keep(0xfb652d, "41 b8 48 00 00 00", "Artillery combat ability").uses(&[POWER[2] as usize]),
        Point::keep(0xfb6b30, "41 b8 49 00 00 00", "Heavy ship combat ability").uses(&[POWER[3] as usize]),
        Point::keep(0xfb6fe0, "41 b8 4a 00 00 00", "Light ship combat ability").uses(&[POWER[4] as usize]),
        Point::keep(0xfb7490, "41 b8 4b 00 00 00", "Galley combat ability").uses(&[POWER[5] as usize]),
        Point::keep(0xfb7940, "41 b8 4c 00 00 00", "Transport combat ability").uses(&[POWER[6] as usize]),
        Point::keep(0xfb5aba, "41 b8 78 01 00 00", "Infantry fire modifier").uses(&[FIRE[0] as usize]),
        Point::keep(0xfb6053, "41 b8 79 01 00 00", "Cavalry fire modifier").uses(&[FIRE[1] as usize]),
        Point::keep(0xfb6644, "41 b8 7a 01 00 00", "Artillery fire modifier").uses(&[FIRE[2] as usize]),
        Point::keep(0xfb5c16, "41 b8 7b 01 00 00", "Infantry shock modifier").uses(&[SHOCK[0] as usize]),
        Point::keep(0xfb61af, "41 b8 7c 01 00 00", "Cavalry shock modifier").uses(&[SHOCK[1] as usize]),
        Point::keep(0xfb67a0, "41 b8 7d 01 00 00", "Artillery shock modifier").uses(&[SHOCK[2] as usize]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Column {
    pub value: GameText,
    pub tip: Tip,
}

impl Column {
    fn bytes(&self) -> usize {
        self.value.byte_len() + self.tip.bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Row {
    pub kind: Column,
    pub cost: Column,
    pub power: Column,
    pub fire: Column,
    pub shock: Column,
    pub count: Column,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overview {
    pub rows: [Row; 7],
    pub technology: Column,
    pub regiment_cost: Tip,
    pub ship_cost: Tip,
    pub amount: Tip,
    pub power: Tip,
    pub fire: Tip,
    pub shock: Tip,
    pub cannons: Tip,
    pub hull: Tip,
}

impl Overview {
    pub(in crate::domain::internal) fn bytes(&self) -> usize {
        self.technology.bytes()
            + [&self.regiment_cost, &self.ship_cost, &self.amount, &self.power, &self.fire, &self.shock, &self.cannons, &self.hull]
                .into_iter()
                .map(Tip::bytes)
                .sum::<usize>()
            + self.rows.iter().flat_map(|r| [&r.kind, &r.cost, &r.power, &r.fire, &r.shock, &r.count]).map(Column::bytes).sum::<usize>()
    }
}

fn technology_label(m: &Memory, country: usize) -> GResult<Column> {
    let group = GROUP.target().call(m, [country])?;
    let method = m.vslot(group, GROUP_NAME)?;
    let name = game_string::written(m, |out| m.call(method, &[group, out]))?.1;
    let mut main = format_text(m, c"UNIT_TECH_DRO", [(c"TYPE", Text(&name))])?.into_bytes();
    main.push(b'\n');
    Ok(Column { value: text([b"\xa7Y".as_slice(), &name, b" ", localized(m, "UNIT_TECH")?.as_bytes(), b"\xa7W"].concat())?, tip: Tip::from(text(main)?) })
}

fn count(m: &Memory, country: usize, kind: usize, name: &GameText) -> GResult<Column> {
    let units = country + crate::Country::UNITS;
    let count = COUNT.target().call(m, [units, kind])? as i32;
    let mut main = format_text(m, c"MIL_VIEW_NUMBER", [(c"TYPE", Text(name.as_bytes())), (c"NO", Integer(count))])?.into_bytes();
    if kind < 3 {
        main.extend(game_string::written(m, |out| DETAIL.target().call(m, [units, out, kind]))?.1);
    }
    Ok(Column { value: text([b"\xa7Y".as_slice(), number(count)?.as_bytes()].concat())?, tip: Tip::from(text(main)?) })
}

fn cost(m: &Memory, country: usize, kind: usize, unit: UnitType) -> GResult<Column> {
    if kind == 2 && m.call(m.vslot(unit.addr(), UnitType::VALID)?, &[unit.addr()])? as u8 == 0 {
        return Ok(Column::default());
    }
    let land = kind < 3;
    let mut price = 0i32;
    let mut maintenance = 0i32;
    let unit_kind = unit.kind(m)? as usize;
    let (_, price_lines) =
        game_string::written(m, |out| COST.target().call(m, [country, &raw mut price as usize, 0, unit_kind, 0, 0, if land { 0 } else { out }]))?;
    let lines = if land {
        game_string::written(m, |out| LAND_MAINT.target().call(m, [country, &raw mut maintenance as usize, kind, 0, 0, out]))?.1
    } else {
        SHIP_MAINT.target().call(m, [country, &raw mut maintenance as usize, kind, 0, 0])?;
        price_lines
    };
    let amount = game_string::written(m, |out| COST_TEXT.target().call(m, [out, &raw const maintenance as usize, 2]))?.1;
    let upkeep = format_text(m, c"MACRO_MAINTENANCE_COST", [(c"COST", Text(&amount))])?;
    let tip = if land { Tip::new(upkeep, text(lines)?) } else { Tip::new(text(lines)?, upkeep) };
    Ok(Column { value: stats::yellow(m, price)?, tip })
}

fn power(m: &Memory, values: usize, kind: usize) -> GResult<Column> {
    let key = ["INFANTRY_POWER", "CAVALRY_POWER", "ARTILLERY_POWER", "HEAVYSHIP_POWER", "LIGHTSHIP_POWER", "GALLEY_POWER", "TRANSPORT_POWER"][kind];
    let index = POWER[kind];
    let value = modifiers::value(m, values, index)?;
    let (_, caption) = game_string::written(m, |out| stats::SIGNED_PERCENT.target().call(m, [out, &raw const value as usize, 0, 1, 1]))?;
    let mut main = localized(m, key)?.into_bytes();
    main.push(b'\n');
    main.extend(stats::breakdown(m, values, index)?);
    Ok(Column { value: text(caption)?, tip: Tip::from(text(main)?) })
}

fn stat(m: &Memory, key: &str, value: GameText, amount: &[u8]) -> GResult<Column> {
    let main = [localized(m, key)?.as_bytes(), b": \xa7Y", amount, b"\xa7!"].concat();
    Ok(Column { value, tip: Tip::from(text(main)?) })
}

fn land_stat(m: &Memory, technology: usize, values: usize, effect: Effect, index: i32, key: &str) -> GResult<Column> {
    let amount = m.i32(technology + effect as usize)?.wrapping_add(modifiers::value(m, values, index)?);
    let caption = game_string::written(m, |out| SHORT.target().call(m, [out, &raw const amount as usize]))?.1;
    stat(m, key, text(caption)?, &stats::decimal(m, amount, 2)?)
}

fn ship_stat(m: &Memory, unit: UnitType, getter: &CheckedCall<1>, key: &str) -> GResult<Column> {
    let amount = number(getter.target().call(m, [unit.addr()])? as i32)?;
    stat(m, key, amount.clone(), amount.as_bytes())
}

fn ship_type(m: &Memory, unit: UnitType, transport: bool) -> GResult<Column> {
    let value = unit_text(m, unit, UnitType::DISPLAY_NAME)?;
    let mut main = [value.as_bytes(), b"\n", unit_text(m, unit, UnitType::STATS)?.as_bytes()].concat();
    if transport {
        main.push(b'\n');
        main.extend(localized(m, "CAN_TRANSPORT_UNITS")?.as_bytes());
        main.push(b'\n');
    }
    Ok(Column { value, tip: Tip::from(text(main)?) })
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, technology: usize) -> GResult<Overview> {
    let country = ctx.country.addr();
    let values = modifiers::values(m, country)?;
    let mut rows: [Row; 7] = Default::default();
    for (kind, row) in rows.iter_mut().enumerate() {
        let class = localized(m, ["INF", "CAV", "ART", "BIGSHIP", "SMALLSHIP", "GALLEY", "TRANSPORT"][kind])?;
        row.count = count(m, country, kind, &class)?;
        row.power = power(m, values, kind)?;
        let unit = ctx.country.unit_types().get(m, kind)?;
        if let Some(unit) = unit {
            row.cost = cost(m, country, kind, unit)?;
        }
        if kind < 3 {
            row.kind.tip = Tip::from(class);
            let fire = [Effect::InfFire, Effect::CavFire, Effect::ArtFire][kind];
            let shock = [Effect::InfShock, Effect::CavShock, Effect::ArtShock][kind];
            row.fire = land_stat(m, technology, values, fire, FIRE[kind], ["LEDGER_INFANTRY_FIRE", "LEDGER_CAVALRY_FIRE", "LEDGER_ARTILLERY_FIRE"][kind])?;
            row.shock =
                land_stat(m, technology, values, shock, SHOCK[kind], ["LEDGER_INFANTRY_SHOCK", "LEDGER_CAVALRY_SHOCK", "LEDGER_ARTILLERY_SHOCK"][kind])?;
        } else if let Some(unit) = unit {
            row.kind = ship_type(m, unit, kind == 6)?;
            row.fire = ship_stat(m, unit, &CANNONS, "CANNONS")?;
            row.shock = ship_stat(m, unit, &HULL, "HULLSIZE")?;
        }
    }
    Ok(Overview {
        rows,
        technology: technology_label(m, country)?,
        regiment_cost: Tip::from(localized(m, "REGIMENT_COST")?),
        ship_cost: Tip::from(localized(m, "SHIP_COST")?),
        amount: Tip::from(localized(m, "LEDGER_AMOUNT")?),
        power: Tip::new(localized(m, "COMBAT_ABILITY")?, localized(m, "COMBAT_ABILITY_TIP")?),
        fire: Tip::new(localized(m, "FIRE_MOD")?, localized(m, "FIRE_MOD_TIP")?),
        shock: Tip::new(localized(m, "SHOCK_MOD")?, localized(m, "SHOCK_MOD_TIP")?),
        cannons: Tip::from(localized(m, "CANNONS")?),
        hull: Tip::from(localized(m, "HULLSIZE")?),
    })
}
