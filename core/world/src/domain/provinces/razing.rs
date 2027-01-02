//! The native wrapper reads the viewer twice. Pass the published actor to
//! both simulation queries and keep the two tooltip strings independent.
use super::*;
use crate::{
    domain::{development::institutions::scaled_sources, CheckedCall},
    economy::{
        localized,
        Value::{Integer, Text},
    },
    modifiers,
};
use eu4_harmony_core_native::objects::{campaign::globals::OPINION_MODIFIERS_GLOBAL, OpinionModifierType};

const LOSS: usize = 0x233f440;
const UNITY_RATE: usize = 0x233f474;
const OPINION: usize = 0xa28;
const POWER: usize = 0x16;
static MAY: CheckedCall<3> = CheckedCall::direct(0x137639d, "e8 ee 6b 68 ff", "Razing requirements");
static RESULT: CheckedCall<4> = CheckedCall::direct(0xa29a51, "e8 ca 0b 00 00", "Development and power after razing");
static CHANGE: CheckedCall<3> = CheckedCall::direct(0xa29e88, "e8 63 4b a9 00", "Opinion change from razing");

pub(super) fn points() -> Vec<Point> {
    vec![
        MAY.point(),
        RESULT.point(),
        CHANGE.point(),
        Point::keep(0xa29a33, "8b 05 07 5a 91 01", "Razing development loss").uses(&[LOSS]),
        Point::keep(0xa29b9e, "48 63 0d cf 58 91 01", "Unity per development").uses(&[UNITY_RATE]),
        Point::keep(0xa29e72, "48 8b 88 28 0a 00 00", "Razing opinion modifier").uses(&[OPINION]),
        Point::keep(0xa29e81, "8b 51 50", "Opinion change").uses(&[OpinionModifierType::OPINION_CHANGE]),
        Point::keep(0xa29f37, "c7 45 80 16 00 00 00", "Razing power modifier").uses(&[POWER]),
    ]
}

#[repr(C)]
#[derive(Default)]
struct Outcome {
    tax: i32,
    production: i32,
    manpower: i32,
    adm: i32,
    dip: i32,
    mil: i32,
    power: i32,
}

fn rewards(m: &Memory, ctx: &Ctx, p: Province, page: &Page, delayed: &mut Vec<u8>) -> GResult<()> {
    let loss = m.i32(m.at(LOSS))?;
    let mut result = Outcome::default();
    let actor = page.actor.0 as usize;
    RESULT.target().call(m, [&raw mut result as usize, p.addr(), actor, &raw const loss as usize])?;
    let total = prompts::total_development(m, p)?;
    let amount = total.wrapping_sub(result.tax).wrapping_sub(result.production).wrapping_sub(result.manpower) / 1000;
    let unity = (i64::from(total) * i64::from(m.i32(m.at(UNITY_RATE))?) / 1000) as i32;
    let (_, change) = game_string::written(m, |out| society::UNITY.target().call(m, [out, &raw const unity as usize, 0, 1, 0]))?;
    let mut max = 0i32;
    society::MAX_LOOT.target().call(m, [p.addr(), &raw mut max as usize, actor])?;
    let loot = (i64::from(max) * i64::from(p.loot_fraction(m)?) / 1000) as i32 / 1000;
    let name = p.geometry(m)?.ok_or_else(|| "missing province geometry".to_string())?.name().read(m)?;
    delayed.extend(
        localized(
            m,
            c"HORDE_RAZE_TOOLTIP_DELAYED",
            [
                (c"NAME", Text(&name)),
                (c"AMT", Integer(amount)),
                (c"ADM", Integer(result.adm)),
                (c"DIP", Integer(result.dip)),
                (c"MIL", Integer(result.mil)),
                (c"LOOT", Integer(loot)),
                (c"UNITY", Text(&change)),
            ],
        )?
        .as_bytes(),
    );
    let db = m.ptr(m.at(OPINION_MODIFIERS_GLOBAL))?;
    if db != 0 {
        if let Some(modifier) = OpinionModifierType::from_addr(m.ptr(db + OPINION)?) {
            let value = modifier.opinion_change(m)?;
            let (_, opinion) = game_string::written(m, |out| CHANGE.target().call(m, [out, value as usize, 1]))?;
            delayed.push(b'\n');
            delayed.extend(localized(m, c"HORDE_RAZE_TOOLTIP_DELAYED2", [(c"OPINION", Text(&opinion))])?.as_bytes());
        }
    }
    if result.power <= 0 {
        let sources = scaled_sources(m, modifiers::values(m, ctx.country.addr())?, POWER, false)?;
        delayed.push(b'\n');
        delayed.extend(localized(m, c"HORDE_RAZE_TOOLTIP_NO_POWER", [(c"MODIFIERDESC", Text(sources.as_bytes()))])?.as_bytes());
    }
    Ok(())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let actor = page.actor;
    let (may, mut delayed) = game_string::written(m, |out| MAY.target().call(m, [p.addr(), actor.0 as usize, out]))?;
    if may as u8 != 0 {
        rewards(m, ctx, p, page, &mut delayed)?;
    }
    let enabled = page.owner == actor && may as u8 != 0;
    let confirm = enabled.then(|| prompts::raze(m, &delayed)).transpose()?;
    page.offer(
        Action::Raze,
        Tip::new(text(game_string::localized(m, c"HORDE_RAZE_TOOLTIP_INSTANT".as_ptr() as usize)?)?, text(delayed)?),
        enabled.then(|| write("raze_province", Block::new().word("country", actor.index()).word("province", page.province.get()))),
        confirm,
    )
}
