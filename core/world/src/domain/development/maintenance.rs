//! Maintenance rows in the economy page. The native refresh reads five
//! scrollbars. Use the settings that priced this publication for those reads.
use super::*;
use crate::{
    commands::movement::SETTING,
    domain::{internal::missionaries::UPKEEP, CheckedCall},
    economy::{
        format_thousandths, localized, slider_float_to_thousandths,
        Value::{Fixed, Float, Integer, Text},
        ARMY_UPKEEP_TERMS, COLONIAL_UPKEEP, FORMAT_MODIFIER_BREAKDOWN,
    },
    envoys::{self, Kind},
    modifiers,
};
use eu4_harmony_core_native::objects::{campaign::functions::SUBJECT_TYPE, Construction};

const COLONIES: usize = 0x2004;
const ASSIGNMENT: usize = 0x10;
const TASK_KIND: usize = 0x8;
const COLONIST_SETTING: usize = 0xeb4ec1;
const SETTLERS: usize = 0x30;
const SETTLER_INCREASE: usize = 0x7a;
const COLONIAL_SUBJECT: usize = 0x145;
const SUBJECT_FACTOR: usize = 0x233f560;
const GROWTH_PENALTY: usize = 0x233f528;
pub(in crate::domain) const GROWTH_YEARS: usize = 0x233e160;
pub(in crate::domain) const GROWTH_DATE: usize = 0xe00;
const GROWTH_BONUS: usize = 0x233f524;
const DESTINATION: usize = 0x38;
const PROVINCE_DATA: usize = 0x28;
const PROVINCE_NAME: usize = 0x10;
const ENVOY_NAME: usize = 0x20;
const CORRUPTION: usize = 0xb1;
const PER_DEV: usize = 0x233dc90;
pub(in crate::domain) use eu4_harmony_core_native::objects::gui::CRADLE_OF_CIVILIZATION as DRILLING;
const REINFORCE_COST: usize = 0x10a;
const LAND_COST: usize = 0x3a;
const NAVAL_COST: usize = 0x3b;

static YEARLY_CHANGE: CheckedCall<3> = CheckedCall::direct(0xeb630a, "e8 d1 74 53 ff", "Yearly corruption excluding current spending");
static ROOT_OUT: CheckedCall<3> = CheckedCall::direct(0xeb6326, "e8 85 73 53 ff", "Modifiers for proposed corruption spending");
static DESTROY_SET: CheckedCall<1> = CheckedCall::direct(0xeb6349, "e8 22 e0 1d ff", "Release temporary corruption modifiers");
static COLORED: CheckedCall<4> = CheckedCall::direct(0xeb6392, "e8 69 6e 60 00", "Color a corruption change");
static LAND_MORALE: CheckedCall<3> = CheckedCall::direct(0xeb6d58, "e8 93 9a 48 ff", "Army morale at proposed spending");
static NAVAL_MORALE: CheckedCall<3> = CheckedCall::direct(0xeb7360, "e8 db a0 48 ff", "Naval morale and repair speed at proposed spending");
static PERCENT: CheckedCall<5> = CheckedCall::direct(0xeb74e5, "e8 a6 49 60 00", "Light ship trade power penalty");
static NAVIES: CheckedCall<2> = CheckedCall::direct(0xeb70f5, "e8 66 43 49 ff", "Active fleet maintenance");
static MOTHBALLED: CheckedCall<2> = CheckedCall::direct(0xeb7102, "e8 a9 41 49 ff", "Mothballed fleet maintenance");
static OVER_LIMIT: CheckedCall<2> = CheckedCall::direct(0xeb7219, "e8 f2 43 49 ff", "Naval force limit surcharge");
static NAVAL_PRICE: CheckedCall<2> = CheckedCall::direct(0xeb713c, "e8 ef cc 84 00", "Fleet maintenance rounded to two decimals");

pub(super) fn points() -> Vec<Point> {
    vec![
        YEARLY_CHANGE.point(),
        ROOT_OUT.point(),
        DESTROY_SET.point(),
        COLORED.point(),
        LAND_MORALE.point(),
        NAVAL_MORALE.point(),
        PERCENT.point(),
        NAVIES.point(),
        MOTHBALLED.point(),
        OVER_LIMIT.point(),
        NAVAL_PRICE.point(),
        Point::keep(0xeb4e6eusize, "45 8b bc 24 04 20 00 00", "Colony count").uses(&[COLONIES]),
        Point::keep(0xeb4e98usize, "48 8b 48 10", "Colonist assignment").uses(&[ASSIGNMENT]),
        Point::keep(0xeb4ea1usize, "81 79 08 a2 38 00 00", "Colonist promoting settlement growth").uses(&[TASK_KIND, Construction::SETTLEMENT_GROWTH]),
        Point::keep(COLONIST_SETTING, "48 8d 0d d0 b0 48 01", "Settlement growth DLC setting"),
        Point::keep(0xeb4ff5usize, "8b 58 30", "Settlers from technology").uses(&[SETTLERS]),
        Point::keep(0xeb5030usize, "83 38 7a", "Global settler increase").uses(&[SETTLER_INCREASE]),
        Point::keep(0xeb50d5usize, "80 b8 45 01 00 00 00", "Subject uses colonial growth factor").uses(&[COLONIAL_SUBJECT]),
        Point::keep(0xeb50e1usize, "48 63 05 78 a4 48 01", "Colonial subject growth factor").uses(&[SUBJECT_FACTOR]),
        Point::keep(0xeb511fusize, "48 63 05 02 a4 48 01", "Settler loss below half maintenance").uses(&[GROWTH_PENALTY]),
        Point::keep(0xeb5140usize, "69 0d 16 90 48 01 38 22 00 00 41 03 8c 24 00 0e 00 00", "Settler bonus duration and start date")
            .uses(&[GROWTH_YEARS, GROWTH_DATE]),
        Point::keep(0xeb5161usize, "03 1d bd a3 48 01", "Settler bonus").uses(&[GROWTH_BONUS]),
        Point::keep(0xeb5e84usize, "48 8b 43 38 4c 8b 78 28 49 83 c7 10 49 8d 5e 20", "Missionary and destination names").uses(&[
            DESTINATION,
            PROVINCE_DATA,
            PROVINCE_NAME,
            ENVOY_NAME,
        ]),
        Point::keep(0xeb632cusize, "41 b8 b1 00 00 00", "Yearly corruption modifier").uses(&[CORRUPTION]),
        Point::keep(0xeb641fusize, "48 63 15 6a 78 48 01", "Corruption spending per development").uses(&[PER_DEV]),
        Point::keep(0xeb6b03usize, "48 8d 0d 1a 94 48 01", "Drilling DLC setting").uses(&[DRILLING]),
        Point::keep(0xeb6c92usize, "41 b8 0a 01 00 00", "Reinforcement cost modifier").uses(&[REINFORCE_COST]),
        Point::keep(0xeb6eb4usize, "41 b8 3a 00 00 00", "Army maintenance modifier").uses(&[LAND_COST]),
        Point::keep(0xeb7570usize, "41 b8 3b 00 00 00", "Fleet maintenance modifier").uses(&[NAVAL_COST]),
    ]
}

fn scale(value: i32, factor: i32) -> i32 {
    (i64::from(value) * i64::from(factor) / 1000) as i32
}

fn round(value: i32) -> i32 {
    let n = value.wrapping_add(5 * value.signum());
    n - n % 10
}

fn growth(m: &Memory, ctx: &World, c: Country, setting: f32) -> GResult<Vec<u8>> {
    let tech = c.technology(m)?.ok_or_else(|| "missing technology for settler growth".to_string())?;
    let bonus = modifiers::value(m, modifiers::values(m, c.addr())?, SETTLER_INCREASE as i32)?;
    let factor = slider_float_to_thousandths((setting - 0.5).max(0.0) * 2.0);
    let mut value = scale(m.i32(tech.addr() + SETTLERS)?.wrapping_add(bonus), factor);
    let subject = SUBJECT_TYPE.call(m, [c.addr()])?;
    if subject != 0 && m.u8(subject + COLONIAL_SUBJECT)? != 0 {
        value = scale(value, m.i32(m.at(SUBJECT_FACTOR))?);
    }
    let penalty = slider_float_to_thousandths((0.5 - setting).max(0.0) * -2.0);
    value = value.wrapping_add(scale(m.i32(m.at(GROWTH_PENALTY))?, penalty));
    let until = m.i32(c.addr() + GROWTH_DATE)?.wrapping_add(m.i32(m.at(GROWTH_YEARS))?.wrapping_mul(365 * 24));
    if ctx.date <= until {
        value = value.wrapping_add(m.i32(m.at(GROWTH_BONUS))?);
    }
    let color = if value > 0 {
        b'G'
    } else if value < 0 {
        b'R'
    } else {
        b'Y'
    };
    let mut output = vec![0xa7, color];
    if value < 0 {
        output.push(b'-');
    }
    output.extend((value.unsigned_abs() / 1000).to_string().bytes());
    output.extend(b"\xa7!");
    Ok(output)
}

fn colonies(m: &Memory, ctx: &World, c: Country, price: i32, setting: i32) -> GResult<Tip> {
    let colonies = m.i32(c.addr() + COLONIES)?;
    let colonists = envoys::published_entries(m, c, Kind::Colonist)?;
    let mut promoting = 0;
    for &colonist in &colonists {
        let assignment = m.ptr(colonist + ASSIGNMENT)?;
        if assignment != 0 && m.u32(assignment + TASK_KIND)? == Construction::SETTLEMENT_GROWTH as u32 {
            promoting += 1;
        }
    }
    // Follow the checked RIP-relative LEA for the setting shared with rebel hunting.
    let end = m.at(COLONIST_SETTING) + 7;
    let expanded = SETTING.call(m, [end.wrapping_add_signed(m.i32(end - 4)? as isize)])? & 255 != 0;
    if colonies <= 0 && promoting == 0 {
        return Ok(loc(m, if expanded { "NO_COLONIST_MAINT_IRO" } else { "NO_COLONIAL_MAINT_IRO" })?.into());
    }
    let mut main = Vec::new();
    if colonies > 0 {
        let level = setting as f32 / 1000.;
        let each = loc(m, if colonies == 1 { "COLONIES_EACH_SINGULAR" } else { "COLONIES_EACH_PLURAL" })?;
        main.extend_from_slice(
            localized(
                m,
                c"COLONIAL_MAINT_IRO",
                [
                    (c"NUM_COLONIES", Integer(colonies)),
                    (c"MAINTENANCE", Float(level)),
                    (c"GROWTH", Text(&growth(m, ctx, c, level)?)),
                    (c"COLONIES_EACH", Text(each.as_bytes())),
                ],
            )?
            .as_bytes(),
        );
    }
    if promoting > 0 {
        main.extend_from_slice(localized(m, c"COLONIAL_MAINT_SETTLEMENT_GROWTH", [(c"NUM", Integer(promoting))])?.as_bytes());
    }
    let key = if expanded { c"COLONIST_MAINT_COST" } else { c"COLONIAL_MAINT_COST" };
    main.extend_from_slice(localized(m, key, [(c"COST", Float(price as f32 / 1000.)), (c"FREE", Integer(colonists.len() as i32))])?.as_bytes());
    let mut ignored = 0i32;
    let (_, delayed) = game_string::written(m, |out| COLONIAL_UPKEEP.call(m, [c.addr(), &raw mut ignored as usize, out, &raw const setting as usize, 0]))?;
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn missionaries(m: &Memory, c: Country, price: i32, setting: i32) -> GResult<Tip> {
    let counts = envoys::published_count(m, c, Kind::Missionary)?;
    let away = counts.total - counts.free;
    if away == 0 {
        return Ok(loc(m, "NO_MISSIONARY_MAINT_IRO")?.into());
    }
    let percent = setting as f32 / 1000. * 100.;
    let mut chance = if percent < 34. {
        b"\xa7R"
    } else if percent < 67. {
        b"\xa7Y"
    } else {
        b"\xa7G"
    }
    .to_vec();
    chance.extend(format!("{percent:.0}").bytes());
    chance.extend(b"%\xa7W");
    let yearly = price.wrapping_mul(12);
    let inflation = slider_float_to_thousandths(c.inflation(m)? as f32 / 1000. / 100.);
    let each = loc(m, if away == 1 { "MISSIONARIES_EACH_SINGULAR" } else { "MISSIONARIES_EACH_PLURAL" })?;
    let main = localized(
        m,
        c"MISSIONARY_MAINT_IRO",
        [
            (c"NUM_MISSIONARIES", Integer(away as i32)),
            (c"COST", Fixed(yearly.wrapping_add(scale(yearly, inflation)))),
            (c"MISSIONARIES_EACH", Text(each.as_bytes())),
            (c"CHANCE", Text(&chance)),
        ],
    )?;
    let mut delayed = Vec::new();
    for envoy in envoys::published_entries(m, c, Kind::Missionary)? {
        let assignment = m.ptr(envoy + ASSIGNMENT)?;
        if assignment == 0 {
            continue;
        }
        let province = m.ptr(assignment + DESTINATION)?;
        let mut yearly = 0i32;
        UPKEEP.call(m, [c.addr(), &raw mut yearly as usize, province])?;
        let name = game_string::read(m, envoy + ENVOY_NAME)?;
        let destination = game_string::read(m, m.ptr(province + PROVINCE_DATA)? + PROVINCE_NAME)?;
        delayed.extend_from_slice(
            localized(
                m,
                c"MISSIONARY_MAINT_ENVOY_ENTRY",
                [(c"NAME", Text(&name)), (c"LOCATION", Text(&destination)), (c"COST", Fixed(scale(yearly, setting) / 12))],
            )?
            .as_bytes(),
        );
    }
    Ok(Tip::new(main, text(delayed)?))
}

fn corruption(m: &Memory, c: Country, price: i32, setting: i32) -> GResult<Tip> {
    let mut base = 0i32;
    YEARLY_CHANGE.target().call(m, [c.addr(), &raw mut base as usize, 1])?;
    // CModifierSet has pointers into its inline array. Keep it in place until destruction.
    let mut storage = [0u64; 0xc0 / 8];
    let set = storage.as_mut_ptr() as usize;
    ROOT_OUT.target().call(m, [c.addr(), set, &raw const setting as usize])?;
    let change = modifiers::value(m, set, CORRUPTION as i32);
    DESTROY_SET.target().call(m, [set])?;
    let change = change?;
    let colored = |n: i32, positive: usize| game_string::written(m, |out| COLORED.target().call(m, [out, &raw const n as usize, 2, positive]));
    let (_, total) = colored(base.wrapping_add(change), 0)?;
    let (_, reduction) = colored(change.wrapping_neg(), 1)?;
    let mut monthly = format_thousandths(price);
    monthly.pop();
    let per_dev = format_thousandths(scale(m.i32(m.at(PER_DEV))?, setting));
    Ok(format_text(
        m,
        c"CORRUPTION_SLIDER_TOOLTIP",
        &[(c"PERDEV", per_dev.as_bytes()), (c"COST", monthly.as_bytes()), (c"ROOTOUT", &reduction), (c"CHANGE", &total)],
    )?
    .into())
}

fn sources(m: &Memory, c: Country, index: usize, precision: usize) -> GResult<Vec<u8>> {
    let values = modifiers::values(m, c.addr())?;
    let scale = 1000i32;
    let (_, result) = game_string::written(m, |out| FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, index, &raw const scale as usize, precision, 0]))?;
    Ok(result)
}

fn consequences(m: &Memory, c: Country, price: i32, setting: i32, land: bool) -> GResult<GameText> {
    let mut delayed = localized(m, c"ARMY_MAINTENANCE_TOTAL", [(c"TOTAL", Fixed(round(price)))])?.into_bytes();
    delayed.extend(b"\n\n");
    delayed.extend_from_slice(loc(m, "CURRENT_EFFECTS")?.as_bytes());
    delayed.push(b'\n');
    let morale = if land { &LAND_MORALE } else { &NAVAL_MORALE };
    let (_, effect) = game_string::written(m, |out| morale.target().call(m, [c.addr(), out, &raw const setting as usize]))?;
    if effect.is_empty() {
        delayed.extend_from_slice(loc(m, if land { "LAND_MORALE" } else { "NAVAL_MORALE" })?.as_bytes());
        delayed.extend(b":\xa7Y +0.00\xa7!");
    } else {
        delayed.extend(effect);
    }
    if land {
        delayed.push(b'\n');
    } else {
        let penalty = scale(setting, 750) - 750;
        if penalty != 0 {
            let (_, value) = game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const penalty as usize, 2, 1, 1]))?;
            delayed.push(b'\n');
            delayed.extend_from_slice(format_text(m, c"ECOVIEW_MAINT_TP_PENALTY", &[(c"VAL", &value)])?.as_bytes());
        }
    }
    let modifiers = sources(m, c, if land { LAND_COST } else { NAVAL_COST }, 0)?;
    if !modifiers.is_empty() {
        delayed.extend_from_slice(if land { b"\n" } else { b"\n\n" });
        delayed.extend_from_slice(format_text(m, c"LAND_MAINT_IRO", &[(c"TXT", &modifiers)])?.as_bytes());
    }
    text(delayed)
}

fn over_limit(m: &Memory, main: &mut Vec<u8>, price: i32) -> GResult<()> {
    main.push(b'\n');
    main.extend_from_slice(localized(m, c"ARMY_MAINTENANCE_OVERFORCE", [(c"FORCE", Fixed(round(price)))])?.as_bytes());
    Ok(())
}

fn armies(m: &Memory, c: Country, price: i32, setting: i32) -> GResult<Tip> {
    // Five terms each for regular upkeep, reinforcement and costs over the force limit.
    let mut terms = [0i32; 15];
    ARMY_UPKEEP_TERMS.call(m, [c.addr(), terms.as_mut_ptr() as usize, &raw const setting as usize, 0, 0])?;
    let mut main =
        localized(m, c"ARMY_MAINTENANCE_NUM", [(c"A", Fixed(round(terms[0]))), (c"M", Fixed(round(terms[1]))), (c"MC", Fixed(round(terms[2])))])?.into_bytes();
    for (dlc, key, value) in [(budget::DLC_CONDOTTIERI, c"ARMY_MAINTENANCE_CONDOTTIERI_NUM", terms[3]), (DRILLING, c"ARMY_MAINTENANCE_DRILLING_NUM", terms[4])]
    {
        if SETTING.call(m, [m.at(dlc)])? & 255 != 0 {
            main.extend_from_slice(localized(m, key, [(c"A", Fixed(round(value)))])?.as_bytes());
        }
    }
    let excess = terms[10..].iter().copied().fold(0i32, i32::wrapping_add);
    if excess != 0 {
        over_limit(m, &mut main, excess)?;
    }
    let reinforcement = terms[5..10].iter().copied().fold(0i32, i32::wrapping_add);
    main.push(b'\n');
    main.extend_from_slice(localized(m, c"ARMY_MAINTENANCE_REINFORCE", [(c"REINFORCE", Fixed(round(reinforcement)))])?.as_bytes());
    main.push(b'\n');
    let modifiers = sources(m, c, REINFORCE_COST, 2)?;
    if !modifiers.is_empty() {
        main.extend_from_slice(loc(m, "REINFORCE_COST_MODIFIED_BY")?.as_bytes());
        main.extend(modifiers);
    }
    Ok(Tip::new(text(main)?, consequences(m, c, price, setting, true)?))
}

fn fleets(m: &Memory, c: Country, price: i32, setting: i32) -> GResult<Tip> {
    let read = |call: &CheckedCall<2>| -> GResult<i32> {
        let mut value = 0i32;
        call.target().call(m, [c.addr(), &raw mut value as usize])?;
        Ok(value)
    };
    let active = read(&NAVIES)?;
    let factor = 500 + setting / 2;
    let base = scale(active, factor);
    let (_, value) = game_string::written(m, |out| NAVAL_PRICE.target().call(m, [out, &raw const base as usize]))?;
    let mut main = loc(m, "NAVIES")?.into_bytes();
    main.extend(b": \xa7Y");
    main.extend(value);
    main.extend(b"\xa7!\xa4\n");
    let mothballed = read(&MOTHBALLED)? / 2;
    if mothballed > 0 {
        main.extend_from_slice(localized(m, c"NAVIES_MOTHBALLED", [(c"VALUE", Fixed(round(mothballed)))])?.as_bytes());
    }
    let extra = read(&OVER_LIMIT)?;
    if extra > 0 {
        over_limit(m, &mut main, scale(scale(active, extra), factor))?;
    }
    Ok(Tip::new(text(main)?, consequences(m, c, price, setting, false)?))
}

pub(super) fn tip(m: &Memory, ctx: &World, c: Country, key: &str, raw: i32, settings: EconomySliders) -> GResult<Tip> {
    match key {
        "COLONIESMAINTENANCE" => colonies(m, ctx, c, raw, settings.colonies.raw()),
        "MISSIONARIESMAINTENANCE" => missionaries(m, c, raw, settings.missionaries.raw()),
        "EXPENSE_CORRUPTION" => corruption(m, c, raw, settings.corruption.raw()),
        "ARMYMAINTENANCE" => armies(m, c, raw, settings.armies.raw()),
        "FLEETMAINTENANCE" => fleets(m, c, raw, settings.fleets.raw()),
        _ => Ok(Tip::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn naval_surcharges_scale_twice_before_rounding() {
        assert_eq!(scale(scale(1015, 333), 750), 252);
        assert_eq!(round(252), 250);
        assert_eq!(round(-255), -260);
    }
}
