use super::*;
use eu4_harmony_core_native::points::GameFunction;

use eu4_harmony_core_native::objects::Religion;
const UNITY_SUM: usize = 0xee4;
static WEIGHT: CheckedCall<2> = CheckedCall::direct(0x93fc1b, "e8 50 91 0e 00", "Province weight in religious unity");
static FACTOR: CheckedCall<4> = CheckedCall::direct(0x93fc4d, "e8 1e 0e 9c ff", "Contribution of provincial tolerance to religious unity");
static MODIFIER: GameFunction<3> = GameFunction::at(0x11eb830);
static STYLE: CheckedCall<4> = CheckedCall::direct(0x11ef07e, "e8 7d fc ff ff", "Development column color");
static MOD_HELP: CheckedCall<4> = CheckedCall::direct(0x11ee66a, "e8 01 02 00 00", "Development modifier breakdown");
static HELP: [CheckedCall<2>; 3] = [
    CheckedCall::direct(0x11ee5a3, "e8 28 af 83 ff", "Tax development help"),
    CheckedCall::direct(0x11ee5d8, "e8 b3 af 83 ff", "Production development help"),
    CheckedCall::direct(0x11ee60d, "e8 8e b2 83 ff", "Manpower development help"),
];
static CORE_TIME: CheckedCall<2> = CheckedCall::direct(0x11c8585, "e8 26 92 1b ff", "Core duration in months");
static CULTURE_TIME: CheckedCall<3> = CheckedCall::direct(0x11c9131, "e8 fa 23 1c ff", "Culture conversion duration in months");
static PROGRESS: CheckedCall<4> = CheckedCall::direct(0x11c9493, "e8 38 c8 18 ff", "Missionary progress per day");
static MONTHS: CheckedCall<5> = CheckedCall::direct(0x12063cb, "e8 00 ec 14 ff", "Missionary months and monthly progress");
static EXTENSION: CheckedCall<2> = CheckedCall::direct(0x12157d6, "e8 85 9a 1b ff", "Overextension per development");
static COUNTS: CheckedCall<2> = CheckedCall::direct(0x12156fd, "e8 1e 06 81 ff", "Province contributes overextension");
pub(super) fn points() -> Vec<Point> {
    let mut p = vec![
        Point::keep(MODIFIER, "40 55 53 56 57 41 55 41 56 41 57 48 8b ec 48 83", "Development sort modifier"),
        STYLE.point(),
        WEIGHT.point(),
        FACTOR.point(),
        Point::keep(0x1198518, "41 8b 86 70 05 00 00", "Religion icon frame").uses(&[Religion::ICON]),
        Point::keep(0x93fc70, "01 95 e4 0e 00 00", "Weighted religious unity").uses(&[UNITY_SUM]),
        Point::keep(0x93fc83, "8b 8d e8 0e 00 00", "Total weight in religious unity").uses(&[Country::UNITY_WEIGHT]),
        Point::keep(0x93fbf8, "83 bb f8 03 00 00 00 7e 09 f6 83 58 09 00 00 10 74 6c f6 83 58 09 00 00 04", "Province exclusions for religious unity")
            .uses(&[Province::COLONY_SIZE, Province::HIDDEN]),
        MOD_HELP.point(),
        MONTHS.point(),
        CORE_TIME.point(),
        CULTURE_TIME.point(),
        PROGRESS.point(),
        Point::keep(0x11ee302, "48 8b 88 58 04 00 00 8b 51 78", "Trade good frame on development row").uses(&[Province::TRADE_GOOD, 0x78]),
        Point::keep(0x12062ab, "48 8b 91 48 04 00 00 48 81 c2 b0 00 00 00", "Missionary row religion name").uses(&[Province::RELIGION, Religion::NAME]),
        EXTENSION.point(),
        COUNTS.point(),
    ];
    p.extend(HELP.iter().map(|h| h.point()));
    p
}
fn read_help(m: &Memory, fill: impl FnOnce(usize) -> eu4_harmony_core_base::Result<usize>) -> GResult<(GameText, GameText)> {
    let mut aggregate = [game_string::empty(), game_string::empty(), [0; 4]];
    let at = aggregate.as_mut_ptr() as usize;
    let result = (|| -> GResult<_> {
        fill(at)?;
        Ok((text(game_string::read(m, at)?)?, text(game_string::read(m, at + game_string::OBJECT)?)?))
    })();
    let first = game_string::destroy_checked(m, at);
    game_string::destroy_checked(m, at + game_string::OBJECT)?;
    first?;
    result
}
pub(super) fn development(m: &Memory, p: Province, kind: usize, choice: &mut Choice) -> GResult<()> {
    let number = [0x19, 0x13, 0x2e][kind];
    let title = [c"TAX_MODIFIERS", c"PRODUCTION_MODIFIERS", c"MANPOWER_MODIFIERS"][kind];
    let province = p.addr();
    let mut modifier = 0i32;
    MODIFIER.call(m, [std::ptr::from_mut(&mut modifier) as usize, province, number])?;
    choice.gain = modifier;
    let d = crate::domain::development(m, p)?;
    let value = ([d.tax, d.production, d.manpower][kind] / 1000).to_string();
    choice.label = text(game_string::with_string(m, value.as_bytes(), |s| {
        game_string::written::<_, String>(m, |out| STYLE.target().call(m, [out, province, s, number])).map(|v| v.1)
    })?)?;
    let (main, delayed) = read_help(m, |out| HELP[kind].target().call(m, [std::ptr::from_ref(&province) as usize, out]))?;
    if !main.is_empty() {
        choice.tooltip = main;
    }
    choice.delayed = delayed;
    let caption = game_string::localized(m, title.as_ptr() as usize)?;
    let (main, delayed) = read_help(m, |out| game_string::with_string(m, &caption, |s| MOD_HELP.target().call(m, [out, province, number, s])))?;
    choice.modifier = main;
    choice.modifier_delayed = delayed;
    Ok(())
}
fn duration(m: &Memory, months: i32) -> GResult<GameText> {
    text(game_string::localized_with(m, c"TIME_MONTHS".as_ptr() as usize, &[(c"MONTHS", months.to_string().as_bytes())])?)
}
// Repeat the country's integer rounding before and after conversion.
// The new state faith contributes the full weight of the province.
fn unity_change(sum: i32, total: i32, weight: i32, factor: i32) -> i32 {
    if total <= 0 {
        return 0;
    }
    let weight = i64::from(weight);
    let ratio = |n: i64| (n * 1000 / i64::from(total)).clamp(0, 1000);
    let current = i64::from(sum);
    (ratio(current + weight - weight * i64::from(factor) / 1000) - ratio(current)) as i32
}
fn unity(m: &Memory, c: Country, p: Province) -> GResult<i32> {
    let Some(religion) = p.religion(m)? else { return Ok(0) };
    let flags = p.hidden(m)?;
    if (p.colony_size(m)? > 0 && flags & Province::CITY_BIT == 0) || flags & Province::TRADE_COMPANY_BIT != 0 {
        return Ok(0);
    }
    let mut weight = 0i32;
    let mut factor = 0i32;
    WEIGHT.target().call(m, [p.addr(), std::ptr::from_mut(&mut weight) as usize])?;
    FACTOR.target().call(m, [c.addr(), std::ptr::from_mut(&mut factor) as usize, p.addr(), religion.addr()])?;
    Ok(unity_change(m.i32(c.addr() + UNITY_SUM)?, c.unity_weight(m)?, weight, factor))
}
pub(super) fn province(m: &Memory, c: Country, local: Country, p: Province, action: &Action, choice: &mut Choice) -> GResult<()> {
    match action {
        Action::Develop(kind) => development(m, p, *kind as usize, choice)?,
        Action::Culture(_) => {
            let months = CULTURE_TIME.target().call(m, [c.addr(), p.addr(), 0])? as i32;
            choice.label = text(months.to_string())?;
            choice.delayed = duration(m, months)?;
        }
        Action::Core => {
            let months = CORE_TIME.target().call(m, [c.addr(), p.addr()])? as i32;
            choice.delayed = if months == 0 { text(game_string::localized(m, c"CORING_IS_INSTANT".as_ptr() as usize)?)? } else { duration(m, months)? };
            if COUNTS.target().call(m, [p.addr(), c.tag(m)?.0 as usize])? as u8 != 0 {
                let mut factor = 0i32;
                EXTENSION.target().call(m, [c.addr(), std::ptr::from_mut(&mut factor) as usize])?;
                let d = crate::domain::development(m, p)?;
                choice.gain = (i64::from(d.tax + d.production + d.manpower) * i64::from(factor) / 1000) as i32;
            }
        }
        Action::Missionary(_) => {
            let mut months = 0i32;
            let (_, why) = game_string::written(m, |out| MONTHS.target().call(m, [c.addr(), std::ptr::from_mut(&mut months) as usize, p.addr(), out, 0]))?;
            choice.gain = months;
            let cost = format!("{:.2}", f64::from(choice.cost) / 1000.);
            let price = game_string::localized_with(m, c"CONFIRMMISSION_MAINTENANCE_COST".as_ptr() as usize, &[(c"COST", cost.as_bytes())])?;
            let mut daily = 0i32;
            PROGRESS
                .target()
                .call(m, [c.addr(), std::ptr::from_mut(&mut daily) as usize, p.addr(), c.addr() + crate::domain::internal::missionaries::UPKEEP_FACTOR])?;
            choice.improvement_value = daily * 30;
            choice.modifier = text(format!("{:.1}%", f64::from(daily) * 0.03))?;
            let delta = format!("{:+.1}%", f64::from(unity(m, local, p)?) / 10.);
            let increase = game_string::localized_with(m, c"UNITY_INCREASE".as_ptr() as usize, &[(c"VAL", delta.as_bytes())])?;
            choice.delayed = text([price.as_slice(), b"\n", &increase, b"\n", &why].concat())?;
            if months > 0 {
                choice.label = text((months / 1000).to_string())?
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn unity_changes_only_by_the_missing_contribution() {
    assert_eq!(unity_change(75000, 100000, 10000, 250), 75);
    assert_eq!(unity_change(75000, 100000, 10000, 1000), 0);
    assert_eq!(unity_change(99999, 100000, 10000, 0), 1);
    assert_eq!(unity_change(0, 0, 0, 0), 0);
}
