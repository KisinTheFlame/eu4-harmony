use super::*;
use crate::{
    commands::movement::SETTING,
    domain::CheckedCall,
    economy::{
        ensure_paragraph_break, localized,
        Value::{Fixed, Integer, Text},
    },
};
use eu4_harmony_core_native::{
    objects::{
        campaign::functions::{COUNTRY_NAME, NEXT_MONTH_YEAR, STATIC_MODIFIERS},
        gui::functions::ADD_MONTHS,
        Building, Institution as NativeInstitution, PtrVec, ValVec,
    },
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
const AHEAD_BONUS: usize = 0x80;
const LEVEL_YEAR: usize = 0x14;
static TECHNOLOGY_KNOWN: CheckedCall<3> = CheckedCall::direct(0x1000db3, "e8 b8 a2 b2 ff", "Technology past its innovativeness grace period");
static PENALTY_PERCENT: CheckedCall<5> = CheckedCall::direct(0xb6da9f, "e8 ec e3 94 00", "Missing institution penalty percentage");
static NEIGHBOR_PERCENT: CheckedCall<4> = CheckedCall::direct(0x101445b, "e8 e0 f7 6e 00", "Neighbor bonus with one decimal place");
const NAME: GameFunction<2> = GameFunction::at(0xb701f0);
const DESCRIPTION: GameFunction<2> = GameFunction::at(0xb707e0);
const BREAKDOWN: GameFunction<5> = GameFunction::at(0xb6dc60);
pub(super) const RECORD_DATE: GameFunction<2> = GameFunction::at(0x6e4c20);
const CATEGORY_NAME: usize = 0x40;
const RESEARCHED_EFFECT: usize = 0x90;
const RECORDS: usize = 0x25d8;
const RECORD_LEVEL: usize = 0x10;
const RECORD_DAY: usize = 0x14;
const FIRST_TECH: usize = 0x233e17c;
pub(super) const FIRST_IDEA: usize = 0x233e184;
const MONTHLY_AHEAD: usize = 0x233e304;
const MONTHLY_BEHIND: usize = 0x233e310;
pub(super) const GRACE_DAYS: usize = 0x233f360;
pub(super) const INNOVATION_GAIN: usize = 0x13b;
const FULL_INNOVATION: usize = 0x1090;
const HAS_EFFECTS: usize = 0x90;
const INNOVATION: usize = 0x2438;
pub(in crate::domain) const INNOVATION_ACTIVE: usize = 0x233ff38;
use eu4_harmony_core_native::objects::gui::DLC_DISABLED as DISABLED;
pub const DLC_DISABLED: usize = DISABLED;
const KEY: usize = 0x10;
// The database getter initializes on first use. Read only the installed static object.
const INSTITUTIONS: usize = 0x2328b10;
pub(super) fn points() -> Vec<Point> {
    vec![
        TECHNOLOGY_KNOWN.point(),
        Point::keep(0x1000b92usize, "8b 5a 14", "Year of the next technology level").uses(&[LEVEL_YEAR]),
        Point::keep(0x101252busize, "e8 10 36 6d ff", "Research availability month and year").uses(const { &[NEXT_MONTH_YEAR.rva()] }),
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
        Point::keep(0x1014191usize, "48 83 b8 80 00 00 00 00", "Modifier for being ahead of time").uses(&[AHEAD_BONUS]),
        PENALTY_PERCENT.point(),
        NEIGHBOR_PERCENT.point(),
        Point::keep(NAME, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55", "Localized technology level name"),
        Point::keep(DESCRIPTION, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 55", "Technology level description"),
        Point::keep(BREAKDOWN, "48 89 5c 24 08 44 89 4c 24 20 48 89 54 24 10 55", "Technology cost breakdown"),
        Point::keep(RECORD_DATE, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55", "Date of the first country to research a technology"),
        Point::keep(0x1013a55usize, "49 8b 8e 40 01 00 00 48 8b 11 ff 52 40", "Technology category name").uses(&[CATEGORY_NAME]),
        Point::keep(0x10128c8usize, "48 8b 87 90 00 00 00 48 8b 58 58", "Effect of researching a technology").uses(&[RESEARCHED_EFFECT]),
        Point::keep(0x1012611usize, "48 8b 8f d8 25 00 00", "World technology records").uses(&[RECORDS]),
        Point::keep(0x10126d2usize, "8b 44 ca 10 89 85 68 02 00 00 8b 44 ca 14", "First technology level and date by category")
            .uses(&[RECORD_LEVEL, RECORD_DAY]),
        Point::keep(0x10175dausize, "8b 05 9c 6b 32 01", "Innovativeness for the first technology").uses(&[FIRST_TECH]),
        Point::keep(0x10175feusize, "8b 05 80 6b 32 01", "Innovativeness for the first idea").uses(&[FIRST_IDEA]),
        Point::keep(0x1017622usize, "8b 05 dc 6c 32 01", "Monthly innovativeness ahead of time").uses(&[MONTHLY_AHEAD]),
        Point::keep(0x1017646usize, "8b 05 c4 6c 32 01", "Monthly innovativeness behind neighbors").uses(&[MONTHLY_BEHIND]),
        Point::keep(0x101272fusize, "8b 0d 2b cc 32 01", "Days to earn innovativeness after the first country").uses(&[GRACE_DAYS]),
        Point::keep(0x1012635usize, "41 b8 3b 01 00 00", "Innovativeness gain modifier").uses(&[INNOVATION_GAIN]),
        Point::keep(0x10176bausize, "48 8b 98 90 10 00 00 48 8b 03 48 8b cb ff 90 90 00 00 00", "Effects at full innovativeness")
            .uses(&[FULL_INNOVATION, HAS_EFFECTS]),
        Point::keep(0x1014b83usize, "49 8b 47 18 48 8b 1c f0 48 83 c3 10", "Technology category template suffix").uses(&[technology::CATEGORY_LIST, KEY]),
        Point::keep(0x1015fe0usize, "41 8b 85 38 24 00 00", "Country innovativeness").uses(&[INNOVATION]),
        Point::keep(0x1015fa3usize, "80 3d 8e 9f 32 01 00 74 09 80 3d 23 9f 32 01 00", "Innovativeness display flags").uses(&[INNOVATION_ACTIVE, DISABLED]),
        Point::keep(0x855af0usize, "48 8d 05 19 30 ad 01", "Installed institution database").uses(&[INSTITUTIONS]),
    ]
}

pub(in crate::domain) fn has_effects(m: &Memory, modifier: usize) -> GResult<bool> {
    Ok(modifier != 0 && m.call(m.vslot(modifier, HAS_EFFECTS)?, &[modifier])? as u8 != 0)
}

fn innovation_tip(m: &Memory) -> GResult<Tip> {
    let main = text([b"\xa7Y".as_slice(), loc(m, "innovativeness")?.as_bytes(), b"\xa7!"].concat())?;
    // The lookup takes three fixed-point values and a whole number for the penalty.
    let mut delayed = localized(
        m,
        c"INNOVATIVENESS_DESC",
        [
            (c"FIRSTINTECH", Fixed(m.i32(m.at(FIRST_TECH))?)),
            (c"FIRSTINIDEA", Fixed(m.i32(m.at(FIRST_IDEA))?)),
            (c"AHEADOFTIME", Fixed(m.i32(m.at(MONTHLY_AHEAD))?)),
            (c"BEHINDNEIGHBOURS", Integer(m.i32(m.at(MONTHLY_BEHIND))?)),
        ],
    )?;
    let db = STATIC_MODIFIERS.call(m, [])?;
    if db != 0 {
        let modifier = m.ptr(db + FULL_INNOVATION)?;
        if has_effects(m, modifier)? {
            let description = groups::modifier_lines(m, modifier, false)?;
            if !description.is_empty() {
                let full = format_text(m, c"INNOVATIVENESS_FULL_MOD_DESC", &[(c"MOD", description.as_bytes())])?;
                delayed = text([delayed.as_bytes(), full.as_bytes()].concat())?;
            }
        }
    }
    Ok(Tip::new(main, delayed))
}

pub(super) fn power_name(m: &Memory, kind: PowerKind) -> GResult<GameText> {
    loc(
        m,
        match kind {
            PowerKind::Adm => "MON_ADM_LONG",
            PowerKind::Dip => "MON_DIP_LONG",
            PowerKind::Mil => "MON_MIL_LONG",
        },
    )
}

fn shortage(m: &Memory, c: Country, date: i32, kind: PowerKind, cost: i32, have: i32) -> GResult<GameText> {
    let power = power_name(m, kind)?;
    let need =
        localized(m, c"CV_RESEARCH_TECH_NOPOWER", [(c"TYPE", Text(power.as_bytes())), (c"POWER_COST", Integer(cost)), (c"POWER_AVAILABLE", Integer(have))])?;
    let amount = cost.saturating_mul(1000);
    let months = technology::MONTHS_UNTIL.call(m, [c.addr(), std::ptr::from_ref(&amount) as usize, kind as usize])? as i32;
    let when = if months <= 0 {
        loc(m, "RESEARCH_NEVER")?
    } else {
        let mut day = date;
        ADD_MONTHS.call(m, [std::ptr::from_mut(&mut day) as usize, months as usize])?;
        let (_, when) = game_string::written(m, |out| NEXT_MONTH_YEAR.call(m, [std::ptr::from_ref(&day) as usize, out]))?;
        localized(m, c"RESEARCH_WHEN", [(c"DATE", Text(&when))])?
    };
    text([need.as_bytes(), when.as_bytes()].concat())
}

impl technology::Category {
    pub(in crate::domain) fn key(&self, m: &Memory) -> GResult<String> {
        Ok(game_string::key(m, self.address + KEY)?)
    }

    pub(in crate::domain) fn display_name(&self, m: &Memory) -> GResult<Vec<u8>> {
        Ok(game_string::read(m, m.call(m.vslot(self.address, CATEGORY_NAME)?, &[self.address])?)?)
    }
}

fn progress_cost(m: &Memory, t: &technology::Category, cost: &GameText) -> GResult<GameText> {
    let category = t.display_name(m)?;
    format_text(m, c"CV_RESEARCH_TECH_DESC", &[(c"NAME", &category), (c"POWER_COST", cost.as_bytes()), (c"TYPE", power_name(m, t.kind)?.as_bytes())])
}

fn research_prompt(m: &Memory, ctx: &World, c: Country, t: &technology::Category, level: usize, row: &Table) -> GResult<ConfirmPrompt> {
    use eu4_harmony_core_native::objects::campaign::functions::DATE_YEAR_FN;
    let name = row.next.as_bytes();
    let title = format_text(m, c"CV_RESEARCH_TECH", &[(c"NAME", name)])?;
    let base =
        format_text(m, c"CV_RESEARCH_TECH_DESC", &[(c"NAME", name), (c"POWER_COST", row.cost.as_bytes()), (c"TYPE", power_name(m, t.kind)?.as_bytes())])?;
    let mut body = base.into_bytes();
    let year = GameFunction::<1>::at(DATE_YEAR_FN).call(m, [std::ptr::from_ref(&ctx.date) as usize])? as i32;
    let years = m.i32(level + LEVEL_YEAR)?.wrapping_sub(year);
    let bonus = m.ptr(t.address + AHEAD_BONUS)?;
    if years > 0 && bonus != 0 {
        body.extend_from_slice(b"\n\n");
        body.extend_from_slice(localized(m, c"WILL_GET_AHEAD_OF_TIME_BONUS", [(c"YEARS", Integer(years))])?.as_bytes());
        body.push(b'\n');
        body.extend_from_slice(groups::modifier_lines(m, bonus, false)?.as_bytes());
    }
    if SETTING.call(m, [m.at(INNOVATION_ACTIVE)])? as u8 != 0 {
        let records = m.ptr(ctx.world.addr() + RECORDS)?;
        if records != 0 && TECHNOLOGY_KNOWN.target().call(m, [records, t.index as usize, (t.level + 1) as usize])? as u8 == 0 {
            let rate = crate::modifiers::value(m, crate::modifiers::values(m, c.addr())?, INNOVATION_GAIN as i32)?;
            let gain = i64::from(m.i32(m.at(FIRST_TECH))?) * i64::from(rate.wrapping_add(1000)) / 1000;
            body.push(b'\n');
            body.extend_from_slice(localized(m, c"TECH_WILL_INCREASE_INNOVATIVENESS", [(c"VAL", Fixed(gain as i32))])?.as_bytes());
        }
    }
    Ok(ConfirmPrompt { title, body: text(body)? })
}

// The record covers the highest level reached. The grace period includes
// its last day. Game dates store hours and the epoch falls at midnight.
fn innovation_record(m: &Memory, ctx: &World, c: Country, t: &technology::Category, out: &mut Vec<u8>) -> GResult<()> {
    let records = m.ptr(ctx.world.addr() + RECORDS)?;
    if records == 0 {
        return Err("missing technology records".to_string().into());
    }
    let record = records + t.index as usize * 8;
    let level = m.i32(record + RECORD_LEVEL)?;
    let day = m.i32(record + RECORD_DAY)?;
    let days = m.i32(m.at(GRACE_DAYS))?.wrapping_add(day.div_euclid(24) - ctx.date.div_euclid(24));
    let next = t.level + 1;
    let within = level == next && days >= 0;
    if next as u32 > level as u32 || within {
        let rate = crate::modifiers::value(m, crate::modifiers::values(m, c.addr())?, INNOVATION_GAIN as i32)?;
        let gain = i64::from(m.i32(m.at(FIRST_TECH))?) * i64::from(rate.wrapping_add(1000)) / 1000;
        out.extend_from_slice(localized(m, c"TECH_WILL_INCREASE_INNOVATIVENESS", [(c"VAL", Fixed(gain as i32))])?.as_bytes());
    }
    if within {
        out.extend_from_slice(localized(m, c"TECH_INNOVATIVENESS_DAYS_LEFT", [(c"DAYS", Integer(days))])?.as_bytes());
    }
    let (_, date) = game_string::written(m, |at| RECORD_DATE.call(m, [std::ptr::from_ref(&day) as usize, at]))?;
    out.extend_from_slice(localized(m, c"TECH_INNOVATIVENESS_DATE", [(c"TECH", Integer(level)), (c"DATE", Text(&date))])?.as_bytes());
    Ok(())
}

fn research_details(m: &Memory, ctx: &World, c: Country, actor: Tag, t: &technology::Category, level: usize) -> GResult<GameText> {
    let technology = c.technology(m)?.ok_or_else(|| "missing technology".to_string())?;
    let mut total = 0i32;
    let (_, mut delayed) =
        game_string::written(m, |out| BREAKDOWN.call(m, [technology.addr(), std::ptr::from_mut(&mut total) as usize, t.address, usize::MAX, out]))?;
    if SETTING.call(m, [m.at(INNOVATION_ACTIVE)])? as u8 != 0 {
        innovation_record(m, ctx, c, t, &mut delayed)?;
    }
    let effect = effect_tip(m, actor, level + RESEARCHED_EFFECT, c"TECHNOLOGY_RESEARCHED_EFFECT")?;
    if !effect.is_empty() {
        ensure_paragraph_break(&mut delayed);
        delayed.extend_from_slice(effect.as_bytes());
    }
    text(delayed)
}

fn percent(value: i32) -> GResult<GameText> {
    let prefix: &[u8] = match value.cmp(&0) {
        std::cmp::Ordering::Less => b"\xa7G-",
        std::cmp::Ordering::Equal => b"\xa7W",
        std::cmp::Ordering::Greater => b"\xa7R+",
    };
    text([prefix, format!("{}%", value.unsigned_abs() / 10).as_bytes()].concat())
}

fn timing(m: &Memory, cat: usize, years: i32, yearly: i32, neighbor: i32, row: &mut Table) -> GResult<()> {
    // Both controls start with the same ordered institution lines. The icon
    // replaces those lines when the category awards a bonus for being ahead.
    let mut delayed = Vec::new();
    for requirement in &row.requirements {
        if requirement.frame != 4 {
            delayed.extend_from_slice(requirement.tooltip.as_bytes());
        }
    }
    let bonus = m.ptr(cat + AHEAD_BONUS)?;
    let icon_details = if bonus == 0 {
        text(&delayed)?
    } else {
        text([loc(m, "AHEAD_OF_TIME_BONUS_DESC")?.as_bytes(), b"\n", groups::modifier_lines(m, bonus, false)?.as_bytes()].concat())?
    };
    let icon = if years > 0 {
        let penalty = (yearly.wrapping_mul(100) / 1000).wrapping_mul(years);
        delayed.extend_from_slice(localized(m, c"TECH_EXPL_YEARS_AHEAD", [(c"VAL", Integer(penalty)), (c"YEAR", Integer(years))])?.as_bytes());
        format_text(m, c"TECH_YEARS_AHEAD", &[(c"YEARS", years.to_string().as_bytes())])?
    } else {
        loc(m, "TECH_NOT_AHEAD")?
    };
    let discount = neighbor.wrapping_mul(100);
    if discount < 0 {
        let (_, value) = game_string::written(m, |out| NEIGHBOR_PERCENT.target().call(m, [out, std::ptr::from_ref(&discount) as usize, 1, 0]))?;
        delayed.extend_from_slice(loc(m, "neighbor_bonus")?.as_bytes());
        delayed.extend_from_slice(b": \xa7G");
        delayed.extend(value);
        delayed.extend_from_slice(b"%\xa7!");
    }
    row.time_icon_tip = Tip::new(icon, icon_details);
    row.time_value_tip = Tip::new(loc(m, "TIME_TECH_INFO")?, text(delayed)?);
    Ok(())
}

// The view uses the all-institutions predicate. Traverse the same pairs once
// to publish both the penalty and the ordered icons for this level.
fn modifiers(m: &Memory, c: Country, cat: usize, level: Option<usize>, institutions: &[Institution], row: &mut Table) -> GResult<()> {
    let tech = c.technology(m)?.ok_or_else(|| "missing technology".to_string())?;
    let years = AHEAD.call(m, [tech.addr(), cat])? as i32;
    let neighbor = crate::modifiers::value(m, crate::modifiers::of_country(m, c.addr())? + NEIGHBOR, m.i32(cat + MODIFIER)?)?;
    let yearly = m.i32(m.at(YEARLY))?;
    let Some(level) = level else {
        return timing(m, cat, years, yearly, neighbor, row);
    };
    let mut total = years.max(0).wrapping_mul(yearly).wrapping_add(neighbor);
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
            let (_, value) = game_string::written(m, |out| PENALTY_PERCENT.target().call(m, [out, std::ptr::from_ref(&penalty) as usize, 0, 0, 1]))?;
            format_text(m, c"INSTITUTION_PENALTY_INFO", &[(c"NAME", status.name.as_bytes()), (c"PENALTY", &value)])?
        };
        row.requirements.push(Requirement { index, frame, tooltip, sprite: text(format!("GFX_tech_institution_{}", it.key().key(m)?))? });
    }
    row.time = percent(total)?;
    timing(m, cat, years, yearly, neighbor, row)
}

pub(super) fn name(m: &Memory, level: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| NAME.call(m, [level, out]))?.1)
}
fn table(
    m: &Memory,
    c: Country,
    ctx: &World,
    actor: Tag,
    t: technology::Category,
    institutions: &[Institution],
    buildings: &[Option<Building>],
) -> GResult<Table> {
    let key = t.key(m)?;
    let levels = m.ptr(t.address + technology::CATEGORY_LEVELS)?;
    let current_tip = if (0..=t.last).contains(&t.level) {
        let current = m.ptr(levels + t.level as usize * 8)?;
        if current == 0 {
            return Err("missing current technology definition".to_string().into());
        }
        format_text(m, c"CURRENT_TECH_DESC", &[(c"TECH", name(m, current)?.as_bytes())])?
    } else {
        GameText::empty()
    };
    let mut row = Table {
        index: t.index,
        name: loc(m, &key)?,
        key,
        level: text(t.level.to_string())?,
        current_tip,
        progress_tip: GameText::empty(),
        history: effects::history(m, c, actor, &t, buildings)?,
        next: GameText::empty(),
        cost: GameText::empty(),
        progress: 100,
        time: GameText::empty(),
        time_icon_tip: Tip::default(),
        time_value_tip: Tip::default(),
        requirements: Vec::new(),
        benefits: Vec::new(),
        units: Vec::new(),
        buildings: Vec::new(),
        research: None,
    };
    if t.level >= t.last {
        row.next = loc(m, "CV_TECH_RESEARCH_MAXED")?;
        modifiers(m, c, t.address, None, institutions, &mut row)?;
        return Ok(row);
    }
    let next = usize::try_from(t.level + 1).map_err(|_| "negative technology level".to_string())?;
    let level = m.ptr(levels + next * 8)?;
    if level == 0 {
        return Err("missing technology definition".to_string().into());
    }
    modifiers(m, c, t.address, Some(level), institutions, &mut row)?;
    row.benefits = effects::benefits(m, level, true)?;
    row.units = unlocks::units(m, c, actor, level)?;
    row.buildings = unlocks::buildings(m, level, c, buildings, false)?;
    row.next = name(m, level)?;
    let mut spending = power::Spending::new(m, power::ADVANCE_TECH, t.kind, t.index)?;
    let cost = spending.cost(m, actor)?;
    let have = power::points_of(m, c.addr(), t.kind)?;
    row.progress = if cost <= 0 { 1 } else { (have.saturating_mul(100) / cost).clamp(1, 100) };
    row.cost = text(cost.to_string())?;
    let enabled = spending.allowed(m, actor)?;
    row.progress_tip = if enabled { progress_cost(m, &t, &row.cost)? } else { shortage(m, c, ctx.date, t.kind, cost, have)? };
    let (_, description) = game_string::written(m, |out| DESCRIPTION.call(m, [level, out]))?;
    let mut main = [b"\xa7Y".as_slice(), row.next.as_bytes(), b"\xa7!\n", &description].concat();
    if !enabled {
        ensure_paragraph_break(&mut main);
        main.extend_from_slice(row.progress_tip.as_bytes());
    }
    row.research = Some(Offer {
        confirm: enabled.then(|| research_prompt(m, ctx, c, &t, level, &row)).transpose()?,
        enabled,
        tooltip: text(main)?,
        delayed: research_details(m, ctx, c, actor, &t, level)?,
        command: Command::Research { kind: t.kind, index: t.index, level: t.level },
    });
    Ok(row)
}

fn institution(m: &Memory, index: i32) -> GResult<Option<NativeInstitution>> {
    let db = PtrVec::<NativeInstitution>::from_addr(m.at(INSTITUTIONS) + NativeInstitution::DATABASE_LIST)
        .ok_or_else(|| "missing institution database".to_string())?;
    for it in db.slots(m, institutions::MOST)?.into_iter().flatten() {
        if it.index(m)? == index {
            return Ok(Some(it));
        }
    }
    Ok(None)
}

pub(super) fn can_embrace(m: &Memory, c: Country, index: i32) -> GResult<bool> {
    let Some(it) = institution(m, index)? else { return Ok(false) };
    Ok(game_string::written(m, |out| institutions::CAN_EMBRACE.call(m, [c.addr(), it.addr(), out, 1]))?.0 & 255 != 0)
}

fn origins(ctx: &World) -> GResult<ValVec<u32>> {
    ValVec::from_addr(ctx.world.addr() + ORIGINS).ok_or_else(|| "missing institution origins".to_string().into())
}

pub(super) fn institution_tips(m: &Memory, ctx: &World, c: Country, index: i32) -> GResult<InstitutionTips> {
    let Some(it) = institution(m, index)? else { return Ok(InstitutionTips::default()) };
    let index = usize::try_from(index).map_err(|_| "negative institution index".to_string())?;
    let Some(day) = ctx.world.institutions().get(m, index, institutions::MOST)? else { return Ok(InstitutionTips::default()) };
    let mut tips = InstitutionTips::default();
    if day != 0 {
        tips.spread = institutions::spread_tip(m, c, it)?;
        if origins(ctx)?.get(m, index, institutions::MOST)?.and_then(crate::domain::ProvinceId::new).is_some() {
            return Ok(tips);
        }
    }
    tips.origin = institutions::origin_tip(m, c, it, crate::province_array(m, ctx.world)?)?;
    Ok(tips)
}

pub(super) fn capture(m: &Memory, ctx: &World, c: Country, actor: Tag) -> GResult<Research> {
    let innovation = if m.u8(m.at(INNOVATION_ACTIVE))? != 0 && m.u8(m.at(DISABLED))? == 0 {
        Some(text(economy::decimal(m, m.i32(c.addr() + INNOVATION)?, 1)?)?)
    } else {
        None
    };
    let db = PtrVec::<NativeInstitution>::from_addr(m.at(INSTITUTIONS) + NativeInstitution::DATABASE_LIST)
        .ok_or_else(|| "missing institution database".to_string())?;
    let appeared = ctx.world.institutions().read(m, institutions::MOST)?;
    let mut institutions = Vec::new();
    let origins = origins(ctx)?.read(m, institutions::MOST)?;
    let map = crate::province_array(m, ctx.world)?;
    for it in db.slots(m, institutions::MOST)?.into_iter().flatten() {
        let at = it.index(m)? as usize;
        let exists = appeared.get(at).copied().unwrap_or_default() != 0;
        let origin = if exists { origins.get(at).copied().and_then(crate::domain::ProvinceId::new) } else { None };
        institutions.push(institutions::capture(m, c, it, exists, origin, map)?);
    }
    let buildings = unlocks::definitions(m)?;
    let tables: Vec<Table> =
        technology::categories(m, c)?.into_iter().map(|t| table(m, c, ctx, actor, t, &institutions, &buildings)).collect::<GResult<_>>()?;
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
    let embrace_cost = text([loc(m, "EMBRACEMENT_COST")?.as_bytes(), b": ", modifier.as_bytes()].concat())?;
    let country = game_string::read(m, COUNTRY_NAME.call(m, [c.addr() + Country::TAG, 0, 0, 0])?)?;
    let presence = format_text(m, c"PRESENCE_IN_COUNTRY", &[(c"NAME", &country)])?;
    Ok(Research {
        units: unlocks::current(m, c)?,
        progress_label: text([presence.as_bytes(), b":"].concat())?,
        spread,
        spread_tip: institutions::sources(m, values, SPREAD)?,
        embrace_cost,
        embrace_cost_tip: institutions::sources(m, values, EMBRACEMENT_COST)?,
        group,
        penalty,
        innovation_tip: if innovation.is_some() { innovation_tip(m)? } else { Tip::default() },
        innovation,
        show_institutions: loc(m, "SHOW_INSTITUTIONS")?,
        tables,
        institutions,
        totals,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn timing_keeps_the_color_open_after_the_percent_sign() {
        assert_eq!(percent(0).unwrap().as_bytes(), b"\xa7W0%");
        assert_eq!(percent(-50).unwrap().as_bytes(), b"\xa7G-5%");
        assert_eq!(percent(-1).unwrap().as_bytes(), b"\xa7G-0%");
        assert_eq!(percent(100).unwrap().as_bytes(), b"\xa7R+10%");
    }

    #[test]
    fn shortage_appends_the_next_month_without_a_line_break() {
        extern "C" fn months(_: usize, cost: &i32, kind: usize) -> usize {
            if *cost == 598_000 && kind == PowerKind::Adm as usize {
                285
            } else {
                0
            }
        }
        extern "C" fn advance(day: &mut i32, months: i32) -> usize {
            *day += months;
            0
        }
        extern "C" fn date(day: &i32, out: usize) -> usize {
            if *day == 385 {
                unsafe { game_string::set_inline(out as *mut u8, b"September, 1468") };
            }
            out
        }
        extern "C" fn lookup(out: usize, key: *const std::ffi::c_char, args: usize, count: usize) -> usize {
            let key = unsafe { CStr::from_ptr(key) };
            let value: &[u8] = match (key.to_bytes(), count) {
                (b"MON_ADM_LONG", 0) => b"Administrative",
                (b"CV_RESEARCH_TECH_NOPOWER", 3) => b"available.",
                (b"RESEARCH_NEVER", 0) => b"Never.",
                (b"RESEARCH_WHEN", 1) => unsafe { game_string::text((args + game_string::VALUE_TEXT) as *const u8) },
                _ => b"",
            };
            unsafe { game_string::set_inline(out as *mut u8, value) };
            out
        }
        extern "C" fn initialize(arg: usize) -> usize {
            unsafe { *((arg + game_string::VALUE_TEXT + game_string::CAPACITY) as *mut usize) = game_string::INLINE };
            arg
        }
        extern "C" fn destroy(_: usize) -> usize {
            0
        }

        let image = Image::new();
        image
            .function(technology::MONTHS_UNTIL.rva(), months as *const ())
            .function(ADD_MONTHS.rva(), advance as *const ())
            .function(NEXT_MONTH_YEAR.rva(), date as *const ())
            .function(game_string::LOCALIZE_AT.rva(), lookup as *const ())
            .function(game_string::VALUE_NEW.rva(), initialize as *const ())
            .function(game_string::VALUE_DESTROY.rva(), destroy as *const ())
            .function(game_string::DESTROY_AT.rva(), destroy as *const ());
        let country = Country::from_addr(1).unwrap();
        let tip = |cost| shortage(image.memory(), country, 100, PowerKind::Adm, cost, 28).unwrap();
        assert_eq!(tip(598).as_bytes(), b"available.September, 1468");
        assert_eq!(tip(600).as_bytes(), b"available.Never.");
    }
}
