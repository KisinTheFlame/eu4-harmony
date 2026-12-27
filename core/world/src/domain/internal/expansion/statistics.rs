//! The stability page's country-only tooltip branches.
use super::*;
use crate::{
    domain::development::{has_effects, modifier_lines, MAX_WAR_EXHAUSTION},
    economy::{
        localized as format_text,
        Value::{Fixed, Integer, Text},
        FORMAT_MODIFIER_BREAKDOWN,
    },
    modifiers,
};
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, CountryModifiers, ModifierSet, RouteOptions};
mod areas;
static REBELS: CheckedCall<0> = CheckedCall::direct(0xf8acf9, "e8 d2 a3 af ff", "Rebel manager");
static COLLAPSE: CheckedCall<4> = CheckedCall::direct(0xf8ad0c, "e8 1f b4 af ff", "Progress toward breaking the country");

const STABILITY_DESCRIPTION: GameFunction<1> = GameFunction::at(0xf899d0);
const WE_IMPACT: usize = 0x233fb14;
const OVEREXTENSION_THRESHOLD: usize = 0x233e32c;
const MONTHLY_EXHAUSTION: usize = 0x53;
const EFFICIENCY_MODIFIER: usize = 0x111;
const UNREST: usize = 0xb;
const OVER_CAPACITY: usize = 0x10c0;
const UNDER_CAPACITY: usize = 0x10d0;
const CAPACITY_COMPLEMENT: usize = 0x1350;
static BALANCE: CheckedCall<5> = CheckedCall::direct(0xf8bf30, "e8 1b 0b 53 00", "Signed monthly balance on the stability page");
static PERCENT: CheckedCall<5> = CheckedCall::direct(0xf8be00, "e8 8b 00 53 00", "Administrative efficiency from technology");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0xf8c1b8, "e8 83 7a 77 00", "Fixed-point figures for war exhaustion and overextension");
static OVER_FACTOR: CheckedCall<3> = CheckedCall::direct(0xf8ba5e, "e8 8d 79 46 ff", "Excess governing capacity factor");
static UNDER_FACTOR: CheckedCall<3> = CheckedCall::direct(0xf8bb5f, "e8 0c 79 46 ff", "Remaining governing capacity factor");
static COPY: CheckedCall<2> = CheckedCall::direct(0xf8ba7f, "e8 0c 3d 22 ff", "Copy excess capacity effects");
static SCALE: CheckedCall<2> = CheckedCall::direct(0xf8ba99, "e8 82 ee 95 ff", "Scale governing capacity effects");
static DESTROY: CheckedCall<1> = CheckedCall::direct(0xf8bb34, "e8 37 88 10 ff", "Release governing capacity effects");
static EMPTY: CheckedCall<1> = CheckedCall::direct(0xf8bb79, "e8 a2 a5 95 ff", "Initialize the remaining capacity effects");
static ASSIGN: CheckedCall<2> = CheckedCall::direct(0xf8bbb6, "e8 15 e7 95 ff", "Assign the remaining capacity modifier set");
static ADD: CheckedCall<3> = CheckedCall::direct(0xf8bc12, "e8 c9 e5 95 ff", "Combine the two remaining capacity sets");
static DESCRIBE: CheckedCall<7> = CheckedCall::direct(0xf8bae1, "e8 ba c2 95 ff", "Describe the scaled governing capacity effects");
pub(super) static AFFECTS: CheckedCall<2> = CheckedCall::direct(0xf8c58f, "e8 8c 97 a9 ff", "Province affects overextension");
pub(super) static IMPACT: CheckedCall<2> = CheckedCall::direct(0xf8c72b, "e8 30 2b 44 ff", "Overextension per point of development");
static TAX: CheckedCall<4> = CheckedCall::direct(0xf8c5c0, "e8 eb 10 a8 ff", "Order provinces contributing to overextension");
pub(super) static DEVELOPMENT: CheckedCall<5> = CheckedCall::direct(0xf8c71c, "e8 5f 0a a8 ff", "Development for an overextension entry");

pub(super) fn points() -> Vec<Point> {
    vec![
        REBELS.point(),
        COLLAPSE.point(),
        Point::keep(STABILITY_DESCRIPTION, "48 89 5c 24 20 48 89 54 24 10 48 89 4c 24 08 55", "Stability modifier descriptions"),
        Point::keep(0xf8bddb, "8b 48 6c", "Technology contribution to administrative efficiency").uses(&[Technology::ADMINISTRATIVE_EFFICIENCY]),
        Point::keep(0xf8c2e8, "48 63 0d 25 38 3b 01", "War exhaustion annexation impact").uses(&[WE_IMPACT]),
        Point::keep(0xf8c435, "6b 05 f0 1e 3b 01 64", "Overextension threshold").uses(&[OVEREXTENSION_THRESHOLD]),
        Point::keep(0xf8c098, "41 b8 53 00 00 00", "Monthly war exhaustion modifier").uses(&[MONTHLY_EXHAUSTION]),
        Point::keep(0xf8be8d, "41 b8 11 01 00 00", "Administrative efficiency modifier").uses(&[EFFICIENCY_MODIFIER]),
        Point::keep(0xf8b4d8, "44 8d 41 0b", "National unrest modifier").uses(&[UNREST]),
        Point::keep(0xf8a8d0, "48 8d 88 10 1a 00 00 48 8b 01 4c 8b 50 50", "Country overextension effects").uses(&[CountryModifiers::OVEREXTENSION]),
        Point::keep(0xf8ba30, "48 8d 90 c0 10 00 00", "Excess capacity modifier set").uses(&[OVER_CAPACITY]),
        Point::keep(0xf8bb3e, "48 8b b8 d0 10 00 00", "Remaining capacity modifier set").uses(&[UNDER_CAPACITY]),
        Point::keep(0xf8bb84, "48 8d 90 50 13 00 00", "Complementary capacity effects").uses(&[CAPACITY_COMPLEMENT]),
        BALANCE.point(),
        PERCENT.point(),
        DECIMAL.point(),
        OVER_FACTOR.point(),
        UNDER_FACTOR.point(),
        COPY.point(),
        SCALE.point(),
        DESTROY.point(),
        EMPTY.point(),
        ASSIGN.point(),
        ADD.point(),
        DESCRIBE.point(),
        AFFECTS.point(),
        IMPACT.point(),
        TAX.point(),
        DEVELOPMENT.point(),
    ]
    .into_iter()
    .chain(areas::points())
    .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statistics {
    pub collapse: Tip,
    pub collapse_frame: i32,
    pub rebel_title: GameText,
    pub stability_icon: Tip,
    pub stability: Tip,
    pub exhaustion: Tip,
    pub war_frame: i32,
    pub monthly: Tip,
    pub monthly_label: GameText,
    pub monthly_frame: i32,
    pub range: Tip,
    pub growth: Tip,
    pub efficiency: Tip,
    pub capacity: Tip,
    pub states: Tip,
    pub states_label: GameText,
    pub territories: Tip,
    pub territories_label: GameText,
    pub overextension: Tip,
    pub unrest: Tip,
    pub disasters: Tip,
    pub core_all: Tip,
}

impl Statistics {
    pub(in crate::domain::internal) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.rebel_title.byte_len()
            + self.states_label.byte_len()
            + self.territories_label.byte_len()
            + self.monthly_label.byte_len()
            + [
                &self.stability_icon,
                &self.stability,
                &self.exhaustion,
                &self.monthly,
                &self.range,
                &self.growth,
                &self.efficiency,
                &self.capacity,
                &self.states,
                &self.territories,
                &self.overextension,
                &self.unrest,
                &self.disasters,
                &self.collapse,
                &self.core_all,
            ]
            .into_iter()
            .map(Tip::bytes)
            .sum::<usize>()
    }
}

fn balance(m: &Memory, value: i32, signed: bool) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| BALANCE.target().call(m, [out, (&raw const value) as usize, 2, usize::from(signed), 0]))?.1)
}

pub(super) fn decimal(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    text(game_string::written(m, |out| DECIMAL.target().call(m, [out, (&raw const value) as usize, precision, 0]))?.1)
}

fn exhaustion(m: &Memory, ctx: &Ctx, mods: usize) -> GResult<Tip> {
    let value = ctx.country.war_exhaustion(m)?;
    if value < 1 {
        return Ok(localized(m, "CV_WAREX_NONE")?.into());
    }
    let max = m.i32(m.at(MAX_WAR_EXHAUSTION))?.to_string();
    let heading = format_text(m, c"CV_WAREX_PROGRESS", [(c"WE", Text(decimal(m, value, 2)?.as_bytes())), (c"MAX", Text(max.as_bytes()))])?;
    let impact = (i64::from(m.i32(m.at(WE_IMPACT))?) * i64::from(value) / 1000) as i32;
    let annex = format_text(m, c"WE_IMPACT_ON_ANNEX_INTEGRATE", [(c"VAL", Text(&balance(m, impact, true)?))])?;
    let effects = modifier_lines(m, mods + CountryModifiers::WAR_EXHAUSTION, false)?;
    Ok(text([heading.as_bytes(), b"\n", localized(m, "CURRENT_EFFECTS")?.as_bytes(), b"\n", annex.as_bytes(), effects.as_bytes()].concat())?.into())
}

fn capacity_effects(m: &Memory, db: usize, factor: i32, over: bool) -> GResult<GameText> {
    let mut storage = [0usize; ModifierSet::BASE_SIZE / size_of::<usize>()];
    let set = storage.as_mut_ptr() as usize;
    let first = m.ptr(db + if over { OVER_CAPACITY } else { UNDER_CAPACITY })?;
    if over {
        COPY.target().call(m, [set, first])?;
    } else {
        EMPTY.target().call(m, [set])?;
    }
    let result = (|| -> GResult<GameText> {
        let scale = |v: i32| SCALE.target().call(m, [set, (&raw const v) as usize]);
        if over {
            scale(factor)?;
        } else {
            let second = m.ptr(db + CAPACITY_COMPLEMENT)?;
            let complement = 1000i32.wrapping_sub(factor);
            if has_effects(m, first)? {
                ASSIGN.target().call(m, [set, first])?;
                scale(factor)?;
                if has_effects(m, second)? {
                    ADD.target().call(m, [set, second, (&raw const complement) as usize])?;
                }
            } else if has_effects(m, second)? {
                ASSIGN.target().call(m, [set, second])?;
                scale(complement)?;
            }
        }
        let (_, effects) = game_string::written(m, |out| DESCRIBE.target().call(m, [set, out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?;
        if effects.is_empty() {
            return Ok(GameText::empty());
        }
        let key = if over { c"OVER_GOVERNING_CAPACITY_TOOLTIP" } else { c"UNDER_GOVERNING_CAPACITY_TOOLTIP" };
        format_text(m, key, [(c"MOD", Text(&effects))])
    })();
    DESTROY.target().call(m, [set])?;
    result
}

fn capacity_tip(m: &Memory, ctx: &Ctx, values: usize, maximum: i32, lines: &[u8]) -> GResult<Tip> {
    let used = ctx.country.used_governing_capacity(m)?;
    let mut main = format_text(m, c"GOVERNING_CAPACITY_TOOLTIP", [(c"CAPACITY", Fixed(maximum)), (c"USED", Fixed(used)), (c"MOD", Text(lines))])?.into_bytes();
    let db = STATIC_MODIFIERS.call(m, [])?;
    for (getter, over) in [(&OVER_FACTOR, true), (&UNDER_FACTOR, false)] {
        let mut factor = 0i32;
        getter.target().call(m, [ctx.country.addr(), (&raw mut factor) as usize, values])?;
        if factor > 0 {
            main.extend(capacity_effects(m, db, factor, over)?.as_bytes());
        }
    }
    Ok(Tip::new(text(main)?, localized(m, "STATE_DRO")?))
}

fn overextension(m: &Memory, ctx: &Ctx, mods: usize) -> GResult<Tip> {
    let effects = modifier_lines(m, mods + CountryModifiers::OVEREXTENSION, false)?;
    let mut main = if effects.byte_len() < 2 {
        localized(m, "NO_EFF_NOT_CURR_OVEREXT")?.into_bytes()
    } else {
        [localized(m, "CVIEW_OVEREXTENSION_AFFECTS")?.as_bytes(), b"\n", effects.as_bytes()].concat()
    };
    let evil = decimal(m, m.i32(m.at(OVEREXTENSION_THRESHOLD))?.wrapping_mul(100), 0)?;
    main.push(b'\n');
    main.extend(format_text(m, c"OVEREXT_DESC", [(c"EVIL", Text(evil.as_bytes()))])?.as_bytes());
    let mut provinces = Vec::new();
    for p in crate::provinces_owned_by(m, ctx.world, ctx.player)? {
        if AFFECTS.target().call(m, [p.addr(), ctx.player.0 as usize])? as u8 != 0 {
            let mut tax = 0i32;
            TAX.target().call(m, [p.addr(), (&raw mut tax) as usize, 1, 0])?;
            provinces.push((std::cmp::Reverse(tax), p));
        }
    }
    if provinces.is_empty() {
        return Ok(Tip::new(text(main)?, localized(m, "NO_OVEREXT_PROVS")?));
    }
    provinces.sort_by_key(|row| row.0);
    let mut factor = 0i32;
    IMPACT.target().call(m, [ctx.country.addr(), (&raw mut factor) as usize])?;
    let mut delayed = Vec::new();
    let development = localized(m, "development")?;
    for &(_, p) in provinces.iter().take(15) {
        let mut amount = 0i32;
        DEVELOPMENT.target().call(m, [p.addr(), (&raw mut amount) as usize, 0, 1, 0])?;
        let impact = (i64::from(amount) * i64::from(factor) / 1000) as i32;
        delayed.extend(province_name(m, p)?.as_bytes());
        delayed.extend(b" \xa7Y");
        delayed.extend(decimal(m, impact, 2)?.as_bytes());
        delayed.extend(b"%\xa7W (");
        delayed.extend(decimal(m, amount, 0)?.as_bytes());
        delayed.push(b' ');
        delayed.extend(development.as_bytes());
        delayed.extend(b")\n");
    }
    if provinces.len() > 15 {
        delayed.extend(b"...");
    }
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn core_all(m: &Memory, provinces: &[Core]) -> GResult<Tip> {
    let mut list = Vec::new();
    let mut total = 0i32;
    let mut count = 0;
    for row in provinces.iter().filter(|p| p.included) {
        let cost = row.points.saturating_mul(1000);
        total = total.saturating_add(cost);
        count += 1;
        let line = format_text(m, c"CORE_ALL_PROVINCES_LIST_ENTRY", [(c"PROVINCE", Text(row.name.main.as_bytes())), (c"COST", Fixed(cost))])?;
        list.extend(line.as_bytes());
    }
    if count == 0 {
        return Ok(localized(m, "CORE_ALL_TOO_EXPENSIVE")?.into());
    }
    Ok(Tip::new(
        format_text(m, c"CORE_ALL_DESC", [(c"COST", Fixed(total)), (c"NUM", Integer(count))])?,
        format_text(m, c"CORE_ALL_PROVINCES_LIST", [(c"PROVINCES", Text(&list))])?,
    ))
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, tech: Technology, maximum: i32, lines: &[u8], provinces: &[Core]) -> GResult<Statistics> {
    let mods = modifiers::of_country(m, ctx.country.addr())?;
    let values = mods + CountryModifiers::OWN;
    let breakdown = |index| -> GResult<GameText> {
        let scale = 1000i32;
        text(game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, index, (&raw const scale) as usize, 0, 0]))?.1)
    };
    let description = text(game_string::written(m, |out| STABILITY_DESCRIPTION.call(m, [out]))?.1)?;
    let state = ctx.country.stability(m)?;
    let stability = if state == 0 {
        description.clone()
    } else {
        let sign = if state > 0 { CountryModifiers::POSITIVE_STABILITY } else { CountryModifiers::NEGATIVE_STABILITY };
        text([modifier_lines(m, mods + CountryModifiers::STABILITY, false)?.as_bytes(), b"\n", modifier_lines(m, mods + sign, false)?.as_bytes()].concat())?
    };
    let change = modifiers::value(m, values, MONTHLY_EXHAUSTION as i32)?;
    let rounded = change.wrapping_add(change.signum() * 5);
    let monthly_label = decimal(m, rounded, 2)?;
    let monthly_label = if change > 0 { text([b"+".as_slice(), monthly_label.as_bytes()].concat())? } else { monthly_label };
    let monthly_frame = match change {
        ..=-101 => 1,
        -100..=-1 => 2,
        0 => 3,
        1..=100 => 4,
        _ => 5,
    };
    let war_frame = ctx.country.war_exhaustion(m)?.checked_div(m.i32(m.at(MAX_WAR_EXHAUSTION))?).unwrap_or(0) / 10;
    let states = areas::count(m, ctx, true)?;
    let territories = areas::count(m, ctx, false)? - states;
    let monthly = format_text(m, c"WAREX_DEVELOPMENT", [(c"VALUE", Text(&balance(m, rounded, false)?))])?;
    let range = localized(m, "MODIFIER_COLONIAL_RANGE")?;
    let (_, range) = game_string::written(m, |out| {
        game_string::append_checked(m, out, range.as_bytes())?;
        game_string::append_checked(m, out, b"\n")?;
        let mut amount = 0i32;
        RANGE.call(m, [ctx.country.addr(), (&raw mut amount) as usize, out])
    })?;
    let growth = text(
        [
            localized(m, "MODIFIER_COLONIAL_GROWTH")?.as_bytes(),
            b"\n",
            localized(m, "FROM_TECH")?.as_bytes(),
            b"\xa7G",
            &balance(m, tech.colonial_growth(m)?, true)?,
            b"\xa7!",
            breakdown(GROWTH as usize)?.as_bytes(),
        ]
        .concat(),
    )?;
    let gain = tech.administrative_efficiency(m)?;
    let (_, pct) = game_string::written(m, |out| PERCENT.target().call(m, [out, (&raw const gain) as usize, 2, 1, 1]))?;
    let from_tech = format_text(m, c"FROM_TECH", [(c"VAL", Text(&pct))])?;
    let efficiency = trim(
        m,
        &[
            b"\xa7Y".as_slice(),
            localized(m, "ADMINISTRATIVE_EFFICIENCY")?.as_bytes(),
            b"\xa7!\n",
            from_tech.as_bytes(),
            b"\n",
            breakdown(EFFICIENCY_MODIFIER)?.as_bytes(),
        ]
        .concat(),
    )?;
    let manager = REBELS.target().call(m, [])?;
    let mut progress = 0i32;
    let (_, collapse) = game_string::written(m, |out| COLLAPSE.target().call(m, [manager, &raw mut progress as usize, ctx.country.addr(), out]))?;
    Ok(Statistics {
        collapse: Tip::new(text(collapse)?, localized(m, "CV_BREAK_COUNTRY_DESC")?),
        collapse_frame: progress / 10,
        rebel_title: localized(m, "REBELS_AND_POSSIBLE_REBELS")?,
        stability_icon: Tip::new(localized(m, "CV_STABILITY_DESC")?, description),
        stability: stability.into(),
        exhaustion: exhaustion(m, ctx, mods)?,
        war_frame,
        monthly_label,
        monthly_frame,
        monthly: Tip::new(monthly, breakdown(MONTHLY_EXHAUSTION)?),
        range: text(range)?.into(),
        growth: growth.into(),
        efficiency: Tip::new(efficiency, localized(m, "HINT_ADMINISTRATIVE_EFFICIENCY_TEXT")?),
        capacity: capacity_tip(m, ctx, values, maximum, lines)?,
        states: areas::capture(m, ctx, true)?,
        states_label: format_text(m, c"STATES_INFO_TEXT", [(c"VAL", Integer(states))])?,
        territories: areas::capture(m, ctx, false)?,
        territories_label: format_text(m, c"TERRITORIES_INFO_TEXT", [(c"VAL", Integer(territories))])?,
        overextension: overextension(m, ctx, mods)?,
        unrest: breakdown(UNREST)?.into(),
        disasters: localized(m, "CV_DISASTERS_DESC")?.into(),
        core_all: core_all(m, provinces)?,
    })
}
