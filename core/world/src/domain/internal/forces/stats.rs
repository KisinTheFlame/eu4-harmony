//! The military page's country formatters. The page dispatcher also reads
//! the current GUI selection, so pass the captured country to its leaves.
use super::*;
use crate::{
    domain::{development::modifier_lines, dialogs::hover::topbar::with_tooltip_aggregate, CheckedCall},
    economy::{
        localized as format_text,
        Value::{Fixed, Integer, Text},
        FORMAT_MODIFIER_BREAKDOWN,
    },
    modifiers,
};
use std::ffi::CStr;

static DECIMAL: CheckedCall<4> = CheckedCall::direct(0xfb4fbe, "e8 7d ec 74 00", "Format a military value in thousandths");
static PERCENT: CheckedCall<4> = CheckedCall::direct(0xfb9b1c, "e8 ff 2a 50 00", "Format the discipline contribution to tactics");
static ARMY_CHANGE: CheckedCall<3> = CheckedCall::direct(0xfb7f11, "e8 7a 8a 45 ff", "Army tradition change");
static NAVY_CHANGE: CheckedCall<3> = CheckedCall::direct(0xfb7d75, "e8 46 8c 45 ff", "Navy tradition change");
static ARMY_EFFECT: CheckedCall<1> = CheckedCall::direct(0xfb7f21, "e8 ea 2c ff ff", "Army tradition modifier");
static NAVY_EFFECT: CheckedCall<1> = CheckedCall::direct(0xfb7d85, "e8 a6 2e ff ff", "Navy tradition modifier");
static LAND_MORALE: CheckedCall<3> = CheckedCall::direct(0xfb824d, "e8 1e 7d 38 ff", "Land morale breakdown");
static NAVAL_MORALE: CheckedCall<3> = CheckedCall::direct(0xfb82fd, "e8 1e 89 38 ff", "Naval morale breakdown");
static ARMY_LIMIT: CheckedCall<2> = CheckedCall::direct(0xfb837a, "e8 e1 cf 37 ff", "Land force limit tooltip");
static NAVY_LIMIT: CheckedCall<2> = CheckedCall::direct(0xfb84d9, "e8 d2 d1 37 ff", "Naval force limit tooltip");
static REGIMENTS: CheckedCall<2> = CheckedCall::direct(0xfb8441, "e8 3a 1c 39 ff", "Regiment count");
static COUNTED: CheckedCall<2> = CheckedCall::direct(0xfb845a, "e8 51 1c 39 ff", "Regiments counted against the force limit");
static SHIPS: CheckedCall<1> = CheckedCall::direct(0xfb1585, "e8 36 0d dc ff", "Ships counted against the force limit");
pub(super) static SIGNED_PERCENT: CheckedCall<5> = CheckedCall::direct(0xfb0b08, "e8 83 b3 50 00", "Signed military modifiers");
static PROFESSIONALISM: CheckedCall<4> = CheckedCall::direct(0xfb9424, "e8 b7 51 00 00", "Professionalism value in game text");
static PROFESSIONALISM_EFFECT: CheckedCall<1> = CheckedCall::direct(0xfb93f8, "e8 53 18 ff ff", "Professionalism modifier");
static ENGAGEMENT: CheckedCall<3> = CheckedCall::direct(0xfb9c50, "e8 fb 21 37 ff", "Naval engagement width breakdown");
const YEARLY: i32 = 0x132;
const CAVALRY: i32 = 299;
const DURABILITY: i32 = 200;
const SIEGE: i32 = 0xb6;
const DEFENSE: i32 = 0x7f;
const DISCIPLINE_MODIFIER: i32 = 0x77;

pub(super) fn points() -> Vec<Point> {
    vec![
        DECIMAL.point(),
        PERCENT.point(),
        ARMY_CHANGE.point(),
        NAVY_CHANGE.point(),
        ARMY_EFFECT.point(),
        NAVY_EFFECT.point(),
        LAND_MORALE.point(),
        NAVAL_MORALE.point(),
        ARMY_LIMIT.point(),
        NAVY_LIMIT.point(),
        REGIMENTS.point(),
        COUNTED.point(),
        PROFESSIONALISM.point(),
        PROFESSIONALISM_EFFECT.point(),
        ENGAGEMENT.point(),
        SHIPS.point(),
        SIGNED_PERCENT.point(),
        Point::keep(0xfb157e, "49 8d 8e 18 0d 00 00", "Country unit list for the naval force limit").uses(&[crate::Country::UNITS]),
        Point::keep(0xfb89a6, "41 b8 32 01 00 00", "Yearly professionalism modifier").uses(&[YEARLY as usize]),
        Point::keep(0xfb9597, "41 b8 2b 01 00 00", "Cavalry ratio modifier").uses(&[CAVALRY as usize]),
        Point::keep(0xfb9d9d, "41 b8 b6 00 00 00", "Siege ability modifier").uses(&[SIEGE as usize]),
        Point::keep(0xfb9e6e, "41 b8 7f 00 00 00", "Defensiveness modifier").uses(&[DEFENSE as usize]),
        Point::keep(0xfb9fec, "41 b8 77 00 00 00", "Discipline modifier").uses(&[DISCIPLINE_MODIFIER as usize]),
        Point::keep(0xfba16a, "41 b8 c8 00 00 00", "Ship durability modifier").uses(&[DURABILITY as usize]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeaderPool {
    pub title: GameText,
    pub tip: Tip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MilitaryTips {
    pub land_morale: Tip,
    pub naval_morale: Tip,
    pub army_limit: Tip,
    pub navy_limit: Tip,
    pub army_tradition: Tip,
    pub navy_tradition: Tip,
    pub width: Tip,
    pub tactics: Tip,
    pub discipline: Tip,
    pub siege: Tip,
    pub defense: Tip,
    pub professionalism: Tip,
    pub progress: Tip,
    pub cavalry: Tip,
    pub engagement: Tip,
    pub durability: Tip,
    pub cavalry_value: GameText,
    pub engagement_value: GameText,
    pub durability_value: GameText,
}

impl MilitaryTips {
    pub(in crate::domain::internal) fn bytes(&self) -> usize {
        [
            &self.land_morale,
            &self.naval_morale,
            &self.army_limit,
            &self.navy_limit,
            &self.army_tradition,
            &self.navy_tradition,
            &self.width,
            &self.tactics,
            &self.discipline,
            &self.siege,
            &self.defense,
            &self.professionalism,
            &self.progress,
            &self.cavalry,
            &self.engagement,
            &self.durability,
        ]
        .into_iter()
        .map(Tip::bytes)
        .sum::<usize>()
            + self.cavalry_value.byte_len()
            + self.engagement_value.byte_len()
            + self.durability_value.byte_len()
    }
}

pub(in crate::domain::internal) fn decimal(m: &Memory, value: i32, precision: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const value as usize, precision, 0]))?.1)
}

#[derive(Clone, Copy, Default)]
pub(super) struct Count {
    pub total: usize,
    pub on_mission: usize,
}
pub(super) fn pool(m: &Memory, country: usize, count: Count, limit: GameFunction<2>, label: &CStr, key: &CStr) -> GResult<LeaderPool> {
    let (maximum, delayed) = game_string::written(m, |out| limit.call(m, [country, out]))?;
    let maximum = maximum as i32;
    let value = decimal(m, maximum.wrapping_mul(1000), 0)?;
    // Both branches append the colored plus around an empty string.
    let mission: &[u8] = if count.on_mission == 0 { b"" } else { b" \xa7G+\xa7!" };
    let title = format_text(m, label, [(c"CURR", Integer(count.total as i32)), (c"FREE", Integer(maximum)), (c"MISSION", Text(mission))])?;
    Ok(LeaderPool { title, tip: Tip::new(format_text(m, key, [(c"NUM", Text(&value))])?, text(delayed)?) })
}

fn heading(m: &Memory, key: &str) -> GResult<Vec<u8>> {
    Ok([b"\xa7Y".as_slice(), localized(m, key)?.as_bytes(), b"\xa7!\n"].concat())
}

fn append_change(m: &Memory, country: usize, change: &CheckedCall<3>, main: &mut Vec<u8>) -> GResult<i32> {
    let mut value = 0i32;
    let (_, lines) = game_string::written(m, |out| {
        game_string::append_checked(m, out, main)?;
        change.target().call(m, [country, &raw mut value as usize, out])
    })?;
    *main = lines;
    Ok(value)
}

fn tradition(m: &Memory, country: usize, key: &str, delayed: &str, change: &CheckedCall<3>, effect: &CheckedCall<1>) -> GResult<Tip> {
    let mut main = heading(m, key)?;
    append_change(m, country, change, &mut main)?;
    let modifiers = modifier_lines(m, effect.target().call(m, [country])?, false)?;
    if !modifiers.is_empty() {
        if !main.is_empty() {
            main.push(b'\n');
        }
        main.extend(localized(m, "CURRENT_EFFECTS")?.as_bytes());
        main.push(b'\n');
        main.extend(modifiers.as_bytes());
    }
    Ok(Tip::new(text(main)?, localized(m, delayed)?))
}

fn count(m: &Memory, country: usize, getter: &CheckedCall<2>) -> GResult<i32> {
    let mut value = 0i32;
    getter.target().call(m, [country, &raw mut value as usize])?;
    Ok(value / 1000)
}

pub(super) fn support(m: &Memory, country: usize, land: bool, amount: i32) -> GResult<GameText> {
    let used = if land { count(m, country, &COUNTED)? } else { SHIPS.target().call(m, [country + crate::Country::UNITS])? as i32 };
    let capacity = amount / 1000;
    let color = match used.cmp(&capacity) {
        std::cmp::Ordering::Less => b"\xa7G",
        std::cmp::Ordering::Equal => b"\xa7Y",
        std::cmp::Ordering::Greater => b"\xa7R",
    };
    text([color.as_slice(), &decimal(m, used.wrapping_mul(1000), 0)?, b"/", &decimal(m, capacity * 1000, 0)?, b"\xa7!"].concat())
}

// Both formatters consult the session's player and country in view tags to
// choose the support sentence. Neither accesses the session's map manager.
fn limit(m: &Memory, country: usize, land: bool) -> GResult<Tip> {
    let (key, read) = if land { ("LAND_FORCELIMIT", &ARMY_LIMIT) } else { ("NAVAL_FORCELIMIT", &NAVY_LIMIT) };
    let (first, second) = with_tooltip_aggregate(m, |out| read.target().call(m, [country, out]).map(|_| ()))?;
    let mut main = heading(m, key)?;
    main.extend(first);
    main.push(b'\n');
    main.extend(second);
    let mut delayed = GameText::empty();
    if land {
        let difference = count(m, country, &REGIMENTS)? - count(m, country, &COUNTED)?;
        if difference != 0 {
            delayed = format_text(m, c"OVER_FORCELIMIT_BUT_SOME_DONT_COUNT", [(c"NUMBER", Integer(difference))])?;
        }
    }
    Ok(Tip::new(text(main)?, delayed))
}

fn colored_tactics(m: &Memory, value: i32, precision: usize) -> GResult<GameText> {
    let color = if value > 500 { b"\xa7G" } else { b"\xa7Y" };
    text([color.as_slice(), &decimal(m, value, precision)?, b"\xa7!"].concat())
}

pub(super) fn tactics_label(m: &Memory, value: i32) -> GResult<GameText> {
    colored_tactics(m, value, 1)
}

pub(super) fn morale_label(m: &Memory, value: i32) -> GResult<GameText> {
    let color = if value >= 0 { b"\xa7G" } else { b"\xa7R" };
    text([color.as_slice(), &decimal(m, value, 2)?].concat())
}

pub(super) fn yellow(m: &Memory, value: i32) -> GResult<GameText> {
    text([b"\xa7Y".as_slice(), &decimal(m, value, 0)?, b"\xa7!"].concat())
}

pub(super) fn tradition_label(m: &Memory, value: i32) -> GResult<GameText> {
    text([b"\xa7G".as_slice(), &decimal(m, value, 1)?, b"\xa7!"].concat())
}

pub(super) fn discipline_label(m: &Memory, value: i32) -> GResult<GameText> {
    let color = match value.cmp(&1000) {
        std::cmp::Ordering::Less => b"\xa7R",
        std::cmp::Ordering::Equal => b"\xa7Y",
        std::cmp::Ordering::Greater => b"\xa7G",
    };
    text([color.as_slice(), &decimal(m, value.wrapping_mul(100), 1)?, b"%\xa7!"].concat())
}

pub(super) fn signed_percent(m: &Memory, value: i32) -> GResult<GameText> {
    text(game_string::written(m, |out| SIGNED_PERCENT.target().call(m, [out, &raw const value as usize, 1, 1, 1]))?.1)
}

fn tactics(m: &Memory, discipline: i32, adjusted: i32, sources: &[u8]) -> GResult<Tip> {
    let mut main = [b"\xa7Y".as_slice(), localized(m, "MILITARY_TACTICS")?.as_bytes(), b"\xa7W\n"].concat();
    main.extend(format_text(m, c"CURRENT_VALUE", [(c"VALUE", Text(colored_tactics(m, adjusted, 2)?.as_bytes()))])?.as_bytes());
    main.push(b'\n');
    main.extend(format_text(m, c"TRADE_BASE_VALUE", [(c"VAL", Text(&decimal(m, 500, 2)?))])?.as_bytes());
    main.push(b'\n');
    main.extend(sources);
    if discipline > 1000 {
        let contribution = discipline - 1000;
        let (_, percent) = game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const contribution as usize, 1, 1]))?;
        let value = [b"\xa7G+\xa7W".as_slice(), &percent].concat();
        main.extend(format_text(m, c"FROM_DISCIPLINE", [(c"VALUE", Text(&value))])?.as_bytes());
        main.push(b'\n');
    }
    Ok(Tip::new(text(main)?, localized(m, "MIL_TACTICS_EXPLAINED")?))
}

pub(super) fn breakdown(m: &Memory, values: usize, index: i32) -> GResult<Vec<u8>> {
    let scale = 1000i32;
    Ok(game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, index as usize, &raw const scale as usize, 0, 0]))?.1)
}

fn professionalism(m: &Memory, values: usize) -> GResult<Tip> {
    let main = [localized(m, "ARMY_PROFESSIONALISM_TITLE")?.as_bytes(), b"\n", localized(m, "ARMY_PROFESSIONALISM_DESC")?.as_bytes()].concat();
    let mut delayed = Vec::new();
    if modifiers::value(m, values, YEARLY)? != 0 {
        let sources = breakdown(m, values, YEARLY)?;
        delayed.extend(format_text(m, c"ARMY_PROFESSIONALISM_YEARLY_MODIFIERS_DESC", [(c"MODIFIER", Text(&sources))])?.as_bytes());
    }
    delayed.extend(localized(m, "ARMY_PROFESSIONALISM_STATIC_MODIFIERS_DESC")?.as_bytes());
    Ok(Tip::new(text(main)?, text(delayed)?))
}

pub(super) fn capture(m: &Memory, country: usize, professionalism_value: i64, discipline: i32, adjusted: i32, sources: &[u8]) -> GResult<MilitaryTips> {
    let values = modifiers::values(m, country)?;
    let morale = |key: &str, read: &CheckedCall<3>| -> GResult<Tip> {
        let mut main = heading(m, key)?;
        main.extend(game_string::written(m, |out| read.target().call(m, [country, out, 0]))?.1);
        Ok(Tip::new(text(main)?, localized(m, "MIL_VIEW_LAND_DESCR")?))
    };
    let modifier = |key: &str, delayed: &str, index: i32| -> GResult<Tip> {
        let mut main = heading(m, key)?;
        if matches!(index, DISCIPLINE_MODIFIER | DURABILITY) {
            let base = [b"\xa7Y".as_slice(), &decimal(m, 100_000, 1)?, b"%\xa7W"].concat();
            main.extend(format_text(m, c"TRADE_BASE_VALUE", [(c"VAL", Text(&base))])?.as_bytes());
            main.push(b'\n');
        }
        main.extend(breakdown(m, values, index)?);
        Ok(Tip::new(text(main)?, localized(m, delayed)?))
    };
    let mut width = heading(m, "COMBAT_WIDTH")?;
    width.extend(localized(m, "HINT_COMBATWIDTH_TEXT")?.as_bytes());
    let mut engagement = heading(m, "NAVAL_ENGAGEMENT_WIDTH")?;
    let engagement_value = append_change(m, country, &ENGAGEMENT, &mut engagement)?;
    let cavalry = modifiers::value(m, values, CAVALRY)?.wrapping_mul(100);
    let durability = modifiers::value(m, values, DURABILITY)?;
    let mut ratio = heading(m, "MODIFIER_CAV_TO_INF_RATIO")?;
    ratio.extend(breakdown(m, values, CAVALRY)?);
    let (_, progress) = game_string::written(m, |out| {
        PROFESSIONALISM
            .target()
            .call(m, [out, c"ARMY_PROFESSIONALISM_VALUE".as_ptr() as usize, c"VALUE".as_ptr() as usize, &raw const professionalism_value as usize])
    })?;
    Ok(MilitaryTips {
        land_morale: morale("LAND_MORALE", &LAND_MORALE)?,
        naval_morale: morale("NAVAL_MORALE", &NAVAL_MORALE)?,
        army_limit: limit(m, country, true)?,
        navy_limit: limit(m, country, false)?,
        army_tradition: tradition(m, country, "army_tradition", "ARMY_TRADITION_DRO", &ARMY_CHANGE, &ARMY_EFFECT)?,
        navy_tradition: tradition(m, country, "navy_tradition", "NAVY_TRADITION_DRO", &NAVY_CHANGE, &NAVY_EFFECT)?,
        width: Tip::from(text(width)?),
        tactics: tactics(m, discipline, adjusted, sources)?,
        discipline: modifier("DISCIPLINE", "DISCIPLINE_LONG", DISCIPLINE_MODIFIER)?,
        siege: modifier("MODIFIER_SIEGE_ABILITY", "SIEGE_ABILITY_LONG", SIEGE)?,
        defense: modifier("DEFENSIVENESS", "DEFENSIVENESS_LONG", DEFENSE)?,
        durability: modifier("MODIFIER_SHIP_DURABILITY", "SHIP_DURABILITY_LONG", DURABILITY)?,
        professionalism: professionalism(m, values)?,
        progress: Tip::new(text(progress)?, modifier_lines(m, PROFESSIONALISM_EFFECT.target().call(m, [country])?, false)?),
        cavalry: Tip::new(text(ratio)?, format_text(m, c"CAV_TO_INF_RATIO", [(c"MAX", Fixed(cavalry))])?),
        engagement: Tip::new(text(engagement)?, localized(m, "NAVAL_ENGAGEMENT_WIDTH_DESC")?),
        cavalry_value: yellow(m, cavalry)?,
        engagement_value: yellow(m, engagement_value)?,
        durability_value: if durability == 1000 {
            discipline_label(m, durability)?
        } else {
            text(game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const durability as usize, 1, 1]))?.1)?
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_progress_and_icon_text_separately_from_stat_values() {
        let tips = MilitaryTips {
            progress: Tip::new(number(123).unwrap(), number(4).unwrap()),
            professionalism: Tip::new(number(5).unwrap(), number(678).unwrap()),
            durability_value: number(90).unwrap(),
            durability: Tip::from(number(12345).unwrap()),
            ..Default::default()
        };
        assert_eq!(tips.bytes(), 4 + 4 + 2 + 5);
    }
}
