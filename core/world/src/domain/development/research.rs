use super::*;
use eu4_harmony_core_native::{
    objects::{gui::functions::ADD_MONTHS, Institution as NativeInstitution, PtrVec},
    points::GameFunction,
};
const ORIGINS: usize = 0x2288;
const SPREAD_TEXT: GameFunction<4> = GameFunction::at(0x8e9f00);
const COST_TEXT: GameFunction<6> = GameFunction::at(0x8e6c70);
const SPREAD: usize = 0xd2;
const EMBRACEMENT_COST: usize = 0xd0;
const AHEAD: GameFunction<2> = GameFunction::at(0xb6e820);
const YEARLY: usize = 0x233daa4;
const NEIGHBOR: usize = 0x3508;
const MODIFIER: usize = 0x58;
const REQUIRED: usize = 0xe0;
const PENALTY: usize = 8;
const NAME: GameFunction<2> = GameFunction::at(0xb701f0);
const INNOVATION: usize = 0x2438;
pub(super) const INNOVATION_ACTIVE: usize = 0x233ff38;
const DISABLED: usize = 0x233fed6;
pub const DLC_DISABLED: usize = DISABLED;
const KEY: usize = 0x10;
// The database getter initializes on first use. Read only the installed static object.
const INSTITUTIONS: usize = 0x2328b10;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10162c0usize, "48 8b 87 88 22 00 00", "Province of origin by institution").uses(&[ORIGINS]),
        Point::keep(SPREAD_TEXT, "48 89 5c 24 08 48 89 54 24 10 55 56 57 41 56", "Format a named country modifier"),
        Point::keep(COST_TEXT, "48 89 5c 24 08 48 89 74 24 10 55 57 41 54 41 56", "Format a country modifier value"),
        Point::keep(0x1015571usize, "41 b8 d2 00 00 00", "Institution spread modifier").uses(&[SPREAD]),
        Point::keep(0x10155e6usize, "41 b8 d0 00 00 00", "Embracement cost modifier").uses(&[EMBRACEMENT_COST]),
        Point::keep(0xb73835usize, "48 8d 05 ac 65 17 01 48 89 01 48 83 c1 10 48 83 7a 18 10", "Technology group localisation key").uses(&[KEY]),
        Point::keep(AHEAD, "40 53 48 83 ec 20 48 8b 81 28 01 00 00", "Years ahead of the category schedule"),
        Point::keep(0x1009506usize, "48 63 05 97 45 33 01", "Cost per year ahead").uses(&[YEARLY]),
        Point::keep(0x1009578usize, "48 8d 88 08 35 00 00 49 8b 86 40 01 00 00 44 8b 40 58", "Neighbor discount for a technology category")
            .uses(&[NEIGHBOR, MODIFIER]),
        Point::keep(0xb6da01usize, "48 8b 88 e8 00 00 00 48 89 4c 24 30 48 8b b8 e0 00 00 00", "Next level institution requirements").uses(&[REQUIRED]),
        Point::keep(0xb6da75usize, "8b 47 08 03 d8", "Cost of a missing institution").uses(&[PENALTY]),
        Point::keep(NAME, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55", "Localized technology level name"),
        Point::keep(0x1014b83usize, "49 8b 47 18 48 8b 1c f0 48 83 c3 10", "Technology category template suffix").uses(&[technology::CATEGORY_LIST, KEY]),
        Point::keep(0x1015fe0usize, "41 8b 85 38 24 00 00", "Country innovativeness").uses(&[INNOVATION]),
        Point::keep(0x1015fa3usize, "80 3d 8e 9f 32 01 00 74 09 80 3d 23 9f 32 01 00", "Innovativeness display flags").uses(&[INNOVATION_ACTIVE, DISABLED]),
        Point::keep(0x855af0usize, "48 8d 05 19 30 ad 01", "Installed institution database").uses(&[INSTITUTIONS]),
    ]
}

pub(super) fn cost(m: &Memory, spend: &mut power::Spending, actor: Tag) -> GResult<Price> {
    let (value, description) = game_string::written(m, |out| power::COST.call(m, [std::ptr::from_mut(spend) as usize, actor.0 as usize, out, 0]))?;
    Ok(Price { value: value as i32, description: text(description)? })
}
pub(super) struct Price {
    pub value: i32,
    pub description: GameText,
}

fn shortage(m: &Memory, c: Country, date: i32, kind: PowerKind, cost: i32, have: i32) -> GResult<GameText> {
    let power = loc(
        m,
        match kind {
            PowerKind::Adm => "MON_ADM_LONG",
            PowerKind::Dip => "MON_DIP_LONG",
            PowerKind::Mil => "MON_MIL_LONG",
        },
    )?;
    let need = format_text(
        m,
        c"CV_RESEARCH_TECH_NOPOWER",
        &[(c"TYPE", power.as_bytes()), (c"POWER_COST", cost.to_string().as_bytes()), (c"POWER_AVAILABLE", have.to_string().as_bytes())],
    )?;
    let amount = cost.saturating_mul(1000);
    let months = technology::MONTHS_UNTIL.call(m, [c.addr(), std::ptr::from_ref(&amount) as usize, kind as usize])? as i32;
    let when = if months <= 0 {
        loc(m, "RESEARCH_NEVER")?
    } else {
        let mut day = date;
        ADD_MONTHS.call(m, [std::ptr::from_mut(&mut day) as usize, months as usize])?;
        format_text(m, c"RESEARCH_WHEN", &[(c"DATE", crate::domain::date_text(m, day)?.as_bytes())])?
    };
    lines(&[&need, &when])
}

fn percent(value: i32) -> GResult<GameText> {
    let prefix: &[u8] = match value.cmp(&0) {
        std::cmp::Ordering::Less => b"\xa7G",
        std::cmp::Ordering::Equal => b"\xa7W",
        std::cmp::Ordering::Greater => b"\xa7R+",
    };
    text([prefix, format!("{}%", value / 10).as_bytes(), b"\xa7!"].concat())
}

// The view uses the all-institutions predicate. Traverse the same pairs once
// to publish both the penalty and the ordered icons for this level.
fn modifiers(m: &Memory, c: Country, cat: usize, level: usize, institutions: &[Institution], row: &mut Table) -> GResult<()> {
    let tech = c.technology(m)?.ok_or_else(|| "missing technology".to_string())?;
    let years = AHEAD.call(m, [tech.addr(), cat])? as i32;
    let neighbor = crate::modifiers::value(m, crate::modifiers::of_country(m, c.addr())? + NEIGHBOR, m.i32(cat + MODIFIER)?)?;
    let mut total = years.max(0).wrapping_mul(m.i32(m.at(YEARLY))?).wrapping_add(neighbor);
    let start = m.ptr(level + REQUIRED)?;
    let n = eu4_harmony_core_native::containers::span(start, m.ptr(level + REQUIRED + 8)?, 16, institutions::MOST)?;
    for j in 0..n {
        let pair = start + j * 16;
        let Some(it) = NativeInstitution::from_addr(m.ptr(pair)?) else { continue };
        let index = it.index(m)?;
        let Some(status) = institutions.iter().find(|i| i.index == index) else { continue };
        let frame = if status.embraced {
            4
        } else if status.appeared {
            5
        } else {
            2
        };
        let tooltip = if status.embraced {
            status.name.clone()
        } else {
            let penalty = m.i32(pair + PENALTY)?;
            total = total.wrapping_add(penalty);
            format_text(m, c"INSTITUTION_PENALTY_INFO", &[(c"NAME", status.name.as_bytes()), (c"PENALTY", percent(penalty)?.as_bytes())])?
        };
        row.requirements.push(Requirement { index, frame, tooltip, sprite: text(format!("GFX_tech_institution_{}", it.key().key(m)?))? });
    }
    row.time = percent(total)?;
    Ok(())
}

pub(super) fn name(m: &Memory, level: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| NAME.call(m, [level, out]))?.1)
}
fn table(m: &Memory, c: Country, date: i32, actor: Tag, t: technology::Category, institutions: &[Institution]) -> GResult<Table> {
    let key = game_string::key(m, t.address + KEY)?;
    let mut row = Table {
        index: t.index,
        name: loc(m, &key)?,
        key,
        level: text(t.level.to_string())?,
        next: GameText::empty(),
        cost: GameText::empty(),
        progress: 100,
        time: GameText::empty(),
        requirements: Vec::new(),
        benefits: Vec::new(),
        units: Vec::new(),
        buildings: Vec::new(),
        research: None,
    };
    if t.level >= t.last {
        row.next = loc(m, "CV_TECH_RESEARCH_MAXED")?;
        return Ok(row);
    }
    let next = usize::try_from(t.level + 1).map_err(|_| "negative technology level".to_string())?;
    let level = m.ptr(m.ptr(t.address + technology::CATEGORY_LEVELS)? + next * 8)?;
    if level == 0 {
        return Err("missing technology definition".to_string().into());
    }
    modifiers(m, c, t.address, level, institutions, &mut row)?;
    row.benefits = effects::benefits(m, level, true)?;
    row.units = unlocks::units(m, c, actor, level)?;
    row.buildings = unlocks::buildings(m, level)?;
    row.next = name(m, level)?;
    let mut spending = power::Spending::new(m, power::ADVANCE_TECH, t.kind, t.index)?;
    let price = cost(m, &mut spending, actor)?;
    let have = power::points_of(m, c.addr(), t.kind)?;
    row.progress = if price.value <= 0 { 1 } else { (have.saturating_mul(100) / price.value).clamp(1, 100) };
    row.cost = text(price.value.to_string())?;
    let enabled = have >= price.value;
    let why = if enabled { GameText::empty() } else { shortage(m, c, date, t.kind, price.value, have)? };
    row.research = Some(Offer {
        enabled,
        tooltip: lines(&[&row.next, &row.cost, &price.description, &why])?,
        command: Command::Research { kind: t.kind, index: t.index, level: t.level },
    });
    Ok(row)
}

pub(super) fn can_embrace(m: &Memory, c: Country, index: i32) -> GResult<bool> {
    let db = PtrVec::<NativeInstitution>::from_addr(m.at(INSTITUTIONS) + NativeInstitution::DATABASE_LIST)
        .ok_or_else(|| "missing institution database".to_string())?;
    for it in db.slots(m, institutions::MOST)?.into_iter().flatten() {
        if it.index(m)? == index {
            return Ok(game_string::written(m, |out| institutions::CAN_EMBRACE.call(m, [c.addr(), it.addr(), out, 1]))?.0 & 255 != 0);
        }
    }
    Ok(false)
}
fn institution(
    m: &Memory,
    c: Country,
    it: NativeInstitution,
    appeared: bool,
    origin: Option<crate::domain::ProvinceId>,
    origin_name: GameText,
) -> GResult<Institution> {
    let index = it.index(m)?;
    let key = it.key().key(m)?;
    let name = loc(m, &key)?;
    let sprite = text(format!("GFX_institution_tab_{key}"))?;
    let day = c.embraced().get(m, index as usize, institutions::MOST)?.unwrap_or_default();
    let embraced = day != 0;
    let when = loc(m, if embraced { "EMBRACED" } else { "WHEN_EMBRACED" })?;
    let date = if embraced { crate::domain::date_text(m, day)? } else { GameText::empty() };
    let value = |f: GameFunction<4>| -> GResult<i32> {
        let mut out = 0i32;
        f.call(m, [c.addr(), std::ptr::from_mut(&mut out) as usize, it.addr(), 0])?;
        Ok(out)
    };
    let fraction = value(institutions::SHARE)?;
    let progress = (fraction.saturating_add(5) / 10).clamp(0, 100);
    let share = text(format!("{:.1}%", f64::from(fraction) / 10.))?;
    let cost = if embraced || !appeared { GameText::empty() } else { text(format!("{:.2}", f64::from(value(institutions::COST)?) / 1000.))? };
    let (can, why) =
        if embraced || !appeared { (0, Vec::new()) } else { game_string::written(m, |out| institutions::CAN_EMBRACE.call(m, [c.addr(), it.addr(), out, 1]))? };
    let embrace = Offer { enabled: can & 255 != 0, command: Command::Embrace(index), tooltip: lines(&[&name, &share, &cost, &text(why)?])? };
    Ok(Institution { origin, origin_name, when, date, sprite, index, name, appeared, embraced, progress, share, cost, embrace })
}

pub(super) fn capture(m: &Memory, ctx: &World, c: Country, actor: Tag) -> GResult<Research> {
    let innovation = if m.u8(m.at(INNOVATION_ACTIVE))? != 0 && m.u8(m.at(DISABLED))? == 0 {
        Some(text(format!("{:.2}", f64::from(m.i32(c.addr() + INNOVATION)?) / 1000.))?)
    } else {
        None
    };
    let db = PtrVec::<NativeInstitution>::from_addr(m.at(INSTITUTIONS) + NativeInstitution::DATABASE_LIST)
        .ok_or_else(|| "missing institution database".to_string())?;
    let appeared = ctx.world.institutions().read(m, institutions::MOST)?;
    let mut institutions = Vec::new();
    let origins = ctx.world.addr() + ORIGINS;
    let first = m.ptr(origins)?;
    let count = eu4_harmony_core_native::containers::span(first, m.ptr(origins + 8)?, 4, institutions::MOST)?;
    let map = crate::province_array(m, ctx.world)?;
    for it in db.slots(m, institutions::MOST)?.into_iter().flatten() {
        let exists = appeared.get(it.index(m)? as usize).copied().unwrap_or_default() != 0;
        let at = it.index(m)? as usize;
        let origin = if exists && at < count { crate::domain::ProvinceId::new(m.u32(first + at * 4)?) } else { None };
        let mut origin_name = GameText::empty();
        if let Some(p) = origin.and_then(|id| map.get(id.get() as usize)) {
            if let Some(g) = p.geometry(m)? {
                origin_name = text(game_string::read(m, g.addr() + eu4_harmony_core_native::objects::ProvinceGeometry::NAME)?)?;
            }
        }
        institutions.push(institution(m, c, it, exists, origin, origin_name)?);
    }
    let tables: Vec<Table> = technology::categories(m, c)?.into_iter().map(|t| table(m, c, ctx.date, actor, t, &institutions)).collect::<GResult<_>>()?;
    let current = c.technology(m)?.ok_or_else(|| "missing technology".to_string())?;
    let totals = effects::benefits(m, current.addr(), false)?;
    let group = match c.tech_group(m)? {
        Some(g) => loc(m, &game_string::key(m, g.addr() + KEY)?)?,
        None => GameText::empty(),
    };
    let mut penalties = vec![&group];
    for table in &tables {
        for requirement in &table.requirements {
            if requirement.frame != 4 && !penalties.contains(&&requirement.tooltip) {
                penalties.push(&requirement.tooltip);
            }
        }
    }
    let penalty = lines(&penalties)?;
    let values = crate::modifiers::values(m, c.addr())?;
    let scale = 1000i32;
    let factor = std::ptr::from_ref(&scale) as usize;
    let mut base = 0i32;
    let spread = text(game_string::written(m, |out| SPREAD_TEXT.call(m, [values, out, SPREAD, factor]))?.1)?;
    let modifier =
        text(game_string::written(m, |out| COST_TEXT.call(m, [values, out, EMBRACEMENT_COST, factor, std::ptr::from_mut(&mut base) as usize, 0]))?.1)?;
    let embrace_cost = text([loc(m, "EMBRACEMENT_COST")?.as_bytes(), b" ", modifier.as_bytes()].concat())?;
    Ok(Research { units: unlocks::current(m, c)?, spread, embrace_cost, group, penalty, innovation, tables, institutions, totals })
}
