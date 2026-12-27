//! The country and person reads of the military buttons in 0xb7caf0.
//! The dispatcher itself needs the interface and never runs here.
use super::{token, CONSORT, HEIR, RULER};
use crate::domain::internal::ChoiceExt;
use crate::{
    commands::{write, Block},
    domain::{
        internal::{forces, leaders, localized, naval_doctrines as navy, text, trim, Choice, Tip},
        CheckedCall, REFORMS,
    },
    modifiers, Ctx, GResult,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::Person,
    points::{GameFunction, Point},
};
use std::{
    ffi::CStr,
    ptr::{from_mut, from_ref},
};

const PIPS: GameFunction<4> = GameFunction::at(0x409390);
const ROYAL_SKILL: GameFunction<3> = GameFunction::at(0xa51370);
const RECRUIT_EFFECTS: GameFunction<3> = GameFunction::at(0xb814c0);
const REGULAR_SCALE: usize = 0x233f1f8;
const EXPLORATION_SCALE: usize = 0x233f1f4;
static COST_TEXT: CheckedCall<4> = CheckedCall::direct(0xb7ff1e, "e8 8d a6 62 ff", "Format the cost of a military leader");
static POWER_TEXT: CheckedCall<2> = CheckedCall::direct(0xb80b35, "e8 46 87 ec ff", "Power type in royal leader maintenance");
static MAY_LEAD: CheckedCall<1> = CheckedCall::direct(0xb80c91, "e8 8a c9 c2 ff", "Government permits ruler command");
static GOVERNMENTS: CheckedCall<0> = CheckedCall::direct(0xb80c9a, "e8 81 a9 c1 ff", "Government names for ruler command");
static GOVERNMENT: CheckedCall<2> = CheckedCall::direct(0xb80ca7, "e8 34 b8 c1 ff", "Select government names by country");
static GOVERNMENT_NAME: CheckedCall<2> = CheckedCall::direct(0xb80cb4, "e8 87 96 c1 ff", "Government name for ruler command");
static UNION: CheckedCall<2> = CheckedCall::direct(0xb80d07, "e8 04 6e 85 ff", "Ruler command under a personal union");
static COMMAND: CheckedCall<1> = CheckedCall::direct(0xb80d7f, "e8 fc b1 ec ff", "Ruler already has a command");
static FEMALE: CheckedCall<1> = CheckedCall::direct(0xb80df8, "e8 c3 fb 6f ff", "Ruler sex for command eligibility");
static REGENCY: CheckedCall<2> = CheckedCall::direct(0xb80e6f, "e8 0c b3 ec ff", "Ruler command during a regency");

pub(in crate::domain::internal) fn points() -> Vec<Point> {
    vec![
        Point::keep(PIPS, "48 89 54 24 10 55 53 56 57 41 54 41 55 41 56 41 57", "Leader skill range and modifiers"),
        Point::keep(ROYAL_SKILL, "48 89 5c 24 08 48 89 7c 24 10 48 8b 41 20", "Royal leader skill from tradition and military ability"),
        Point::keep(RECRUIT_EFFECTS, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56", "Append scripted recruitment effects"),
        Point::keep(0xb80028, "48 63 05 c9 f1 7b 01", "General and admiral tradition factor").uses(&[REGULAR_SCALE]),
        Point::keep(0xb806a9, "48 63 05 44 eb 7b 01", "Conquistador and explorer tradition factor").uses(&[EXPLORATION_SCALE]),
        COST_TEXT.point(),
        POWER_TEXT.point(),
        MAY_LEAD.point(),
        GOVERNMENTS.point(),
        GOVERNMENT.point(),
        GOVERNMENT_NAME.point(),
        UNION.point(),
        COMMAND.point(),
        FEMALE.point(),
        REGENCY.point(),
    ]
}

fn pips(m: &Memory, ctx: &Ctx, kind: usize, skill: i32) -> GResult<Vec<u8>> {
    let (_, bytes) = game_string::written(m, |out| PIPS.call(m, [ctx.country.addr(), out, kind, from_ref(&skill) as usize]))?;
    Ok(bytes)
}

fn ruler_refusal(m: &Memory, ctx: &Ctx) -> GResult<Tip> {
    let country = ctx.country.addr();
    let reforms = REFORMS.target().call(m, [country])?;
    if MAY_LEAD.target().call(m, [reforms])? as u8 == 0 {
        let names = GOVERNMENTS.target().call(m, [])?;
        let government = GOVERNMENT.target().call(m, [names, ctx.player.0 as usize])?;
        let name = game_string::read(m, GOVERNMENT_NAME.target().call(m, [government, 1])?)?;
        let message = game_string::localized_with(m, c"CONVRULER_NO_GOV".as_ptr() as usize, &[(c"NAME", &name)])?;
        return Ok(Tip::from(trim(m, &message)?));
    }
    let reason = if UNION.target().call(m, [country, 0])? as u8 != 0 {
        "CONVERT_RULER_NOT_POSSIBLE_4"
    } else {
        let Some(person) = ctx.country.ruler(m)? else { return Ok(Tip::default()) };
        if COMMAND.target().call(m, [person.addr()])? != 0 {
            "CONVERT_RULER_NOT_POSSIBLE"
        } else if FEMALE.target().call(m, [person.addr()])? as u8 != 0 {
            "CONVERT_RULER_NOT_POSSIBLE_2"
        } else if REGENCY.target().call(m, [person.addr(), 0])? as u8 != 0 {
            "CONVERT_RULER_NOT_POSSIBLE_3"
        } else {
            return Ok(Tip::default());
        }
    };
    Ok(Tip { main: localized(m, &format!("{reason}_IRO"))?, delayed: localized(m, &format!("{reason}_DRO"))? })
}

pub(in crate::domain) fn royal(m: &Memory, ctx: &Ctx) -> GResult<[Choice; 3]> {
    let kind = token(m, 0xe1)?;
    let role = token(m, 0x2840)?;
    let c = ctx.country.addr();
    let ruler = RULER.call(m, [c, 0])? as u8 != 0;
    let consort = CONSORT.call(m, [c])? as u8 != 0;
    let ((heir, delayed), main) = game_string::written(m, |out| game_string::written(m, |later| HEIR.call(m, [c, 0, out, later])))?;
    let (_, power) = game_string::written(m, |out| POWER_TEXT.target().call(m, [out, 2]))?;
    let maintenance = game_string::localized_with(m, c"NO_MIL_COST_MAINT".as_ptr() as usize, &[(c"TYPE", &power)])?;
    let make = |index: u8, tip: Tip, person: Option<Person>, allowed: bool| -> GResult<Choice> {
        let mut main = tip.main.into_bytes();
        let mut delayed = tip.delayed.into_bytes();
        if allowed {
            main.push(b'\n');
            main.extend_from_slice(&maintenance);
            if let Some(p) = person {
                if index == 1 || m.call(m.vslot(p.addr(), Person::PRESENT)?, &[p.addr()])? as u8 != 0 {
                    let mut skill = 0i32;
                    ROYAL_SKILL.call(m, [p.addr(), from_mut(&mut skill) as usize, 0])?;
                    delayed.extend(pips(m, ctx, 0, skill)?);
                }
            }
        }
        Choice::new(
            trim(m, &main)?,
            trim(m, &delayed)?,
            allowed.then(|| write("convert_ruler", Block::new().tag("country", ctx.player.letters()).word(&kind, 0).word(&role, index))),
        )
    };
    let convert = |who: &str| -> GResult<Tip> {
        let mut main = localized(m, &format!("CONVERT_{who}_IRO"))?.into_bytes();
        main.extend_from_slice(localized(m, &format!("CONVERT_{who}_DRO"))?.as_bytes());
        Ok(Tip::from(text(main)?))
    };
    Ok([
        make(0, if ruler { convert("RULER")? } else { ruler_refusal(m, ctx)? }, ctx.country.ruler(m)?, ruler)?,
        make(1, Tip::new(text(main)?, text(delayed)?), ctx.country.heir(m)?, heir as u8 != 0)?,
        make(2, if consort { convert("CONSORT")? } else { Tip::default() }, ctx.country.consort(m)?, consort)?,
    ])
}

fn hire(m: &Memory, ctx: &Ctx, kind: usize, title: &CStr, description: &str) -> GResult<Choice> {
    let c = ctx.country;
    let unavailable = |key: &CStr| -> GResult<Choice> { Choice::new(trim(m, &game_string::localized(m, key.as_ptr() as usize)?)?, Default::default(), None) };
    if kind >= 2 {
        if !modifiers::has(m, c.addr(), leaders::MAY_EXPLORE)? {
            return unavailable(c"RECRUIT_NO_IDEA");
        }
        if modifiers::has(m, c.addr(), leaders::NO_COLONIES)? {
            return unavailable(c"CAN_NOT_BUILD_COLONIES");
        }
    }
    let naval = matches!(kind, 1 | 3);
    let cost = leaders::POWER_COST.call(m, [ctx.player.0 as usize, leaders::LEADER_SPENDING + kind, 0, 0])? as i32;
    let format_cost = |key: &CStr| {
        game_string::written(m, |out| COST_TEXT.target().call(m, [out, key.as_ptr() as usize, c"COST".as_ptr() as usize, from_ref(&cost) as usize]))
            .map(|(_, bytes)| bytes)
    };
    let may = leaders::CAN_RECRUIT.call(m, [c.addr(), kind])? as u8 != 0;
    let points = if naval { c.power_dip(m)? } else { c.power_mil(m)? };
    // The dispatcher checks affordability only after the command check and
    // uses a distinct localisation key for explorers.
    if may && points < cost {
        let key = match kind {
            1 => c"RECRUIT_CANT_AFFORD_D",
            3 => c"RECRUIT_CANT_AFFORD_A",
            _ => c"RECRUIT_CANT_AFFORD_M",
        };
        return Choice::new(trim(m, &format_cost(key)?)?, Default::default(), None);
    }
    let mut main = Vec::new();
    if kind == 1 && navy::written(m, navy::FORCE_LIMIT, c.addr(), 0)? <= 0 {
        main.extend_from_slice(localized(m, "ADMIRAL_NO_NAVAL_FORCE_LIMIT")?.as_bytes());
        main.push(b'\n');
    }
    main.extend(format_cost(title)?);
    main.extend_from_slice(localized(m, description)?.as_bytes());
    main.push(b'\n');
    main.extend(game_string::written(m, |out| forces::MAINTENANCE.call(m, [c.addr(), out, kind]))?.1);
    let main = effects(m, ctx, kind, &main)?;
    let tradition = if naval { c.navy_tradition(m)? } else { c.army_tradition(m)? };
    let factor = m.i32(m.at(if kind < 2 { REGULAR_SCALE } else { EXPLORATION_SCALE }))?;
    let skill = (i64::from(tradition) * i64::from(factor) / 1000) as i32;
    Choice::new(trim(m, &main)?, trim(m, &pips(m, ctx, kind, skill)?)?, may.then(|| leaders::create_text(ctx.player.letters(), leaders::KINDS[kind])))
}

// The first parameter points to the dispatcher's captured pointer to
// the country tag. The callee owns its scope and effect vector.
pub(in crate::domain::internal) fn effects(m: &Memory, ctx: &Ctx, kind: usize, prefix: &[u8]) -> GResult<Vec<u8>> {
    let tag = from_ref(&ctx.player.0);
    Ok(game_string::with_string(m, prefix, |out| {
        RECRUIT_EFFECTS.call(m, [from_ref(&tag) as usize, kind, out])?;
        game_string::read(m, out)
    })?)
}

pub(in crate::domain) fn recruit(m: &Memory, ctx: &Ctx) -> GResult<[Choice; 4]> {
    Ok([
        hire(m, ctx, 0, c"RECRUIT_GENERAL_IRO", "RECRUIT_GENERAL_DRO")?,
        hire(m, ctx, 1, c"RECRUIT_ADMIRAL_IRO", "RECRUIT_ADMIRAL_DRO")?,
        hire(m, ctx, 2, c"RECRUIT_CONQUISTADOR_IRO", "RECRUIT_CONQUISTADOR_DRO")?,
        hire(m, ctx, 3, c"RECRUIT_EXPLORER_IRO", "RECRUIT_EXPLORER_DRO")?,
    ])
}
