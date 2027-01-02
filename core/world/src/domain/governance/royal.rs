//! Court hover text depends on the person's role as well as the country.
use super::*;
use crate::domain::CheckedCall;
use crate::{
    domain::{
        dialogs::hover::topbar::{describe, with_tooltip_aggregate},
        MONARCHY, REFORMS,
    },
    modifiers,
};
use eu4_harmony_core_native::objects::Person as NativePerson;
use eu4_harmony_core_native::objects::RouteOptions;

static MONARCH: CheckedCall<3> = CheckedCall::direct(0xed94f9, "e8 f2 2d b7 ff", "Monarch tooltip");
static SKILL_EFFECTS: CheckedCall<3> = CheckedCall::direct(0xed93e1, "e8 2a e3 fe ff", "Modifiers from a family member's skill");
static SHORT_NAME: CheckedCall<2> = CheckedCall::direct(0xecff23, "e8 08 b3 b7 ff", "Personality holder's short name");
static PERSONALITY_DETAILS: CheckedCall<4> = CheckedCall::direct(0xed005d, "e8 fe 49 be ff", "Personality details");
static SPECIAL_HEIR: CheckedCall<1> = CheckedCall::direct(0xed8a1c, "e8 9f 3a 8d ff", "Government-specific heir");
static SUCCESSION: CheckedCall<2> = CheckedCall::direct(0xed8a2c, "e8 8f 20 50 ff", "Government succession summary");
static DETAILS: CheckedCall<2> = CheckedCall::direct(0xed8a5e, "e8 cd 1c 50 ff", "Government succession details");
static PERCENT: CheckedCall<5> = CheckedCall::direct(0xed8b75, "e8 16 33 5e 00", "Heir chance percentage");
static SOURCES: CheckedCall<6> = CheckedCall::direct(0xed8c3c, "e8 5f 12 a1 ff", "Heir chance sources");
const HEIR_CHANCE: usize = 0x9b;
const MEMBER_TIP: usize = 0xa0;
const DESCRIPTION: usize = 0x88;
const SLOTS: usize = 0x80;
pub(super) const PERSONALITIES_ALLOWED: usize = 0x60;
pub(super) const PERSONALITY_EXCLUSION: usize = 0x78;
const ACCESSION: usize = 0x2434;
const EXPERIENCE: usize = 0x233e1dc;
const INTERVAL: usize = 0x233e1e0;
pub(super) const ADULT: usize = 0x233e294;
static MONTH: CheckedCall<1> = CheckedCall::direct(0xed0581, "e8 0a 3b 27 ff", "Month of the court date");
pub(super) const NAME: usize = 0x40;

pub(super) fn points() -> Vec<Point> {
    vec![
        MONARCH.point(),
        MONTH.point(),
        Point::keep(0xed2755, "ff 50 60 84 c0 75 0b 48 83 7e 78 00", "Personality eligibility").uses(&[PERSONALITIES_ALLOWED, PERSONALITY_EXCLUSION]),
        Point::keep(0xed29ec, "ff 90 80 00 00 00", "Number of court personality slots").uses(&[SLOTS]),
        Point::keep(0xed0560, "0f af 0d 79 dc 46 01 03 0d 6f dc 46 01", "Years to gain each additional personality").uses(&[INTERVAL, EXPERIENCE]),
        Point::keep(0xed05aa, "8b 8a 34 24 00 00", "Accession date for personality progress").uses(&[ACCESSION]),
        Point::keep(0xed061a, "69 1d 70 dc 46 01 e8 03 00 00", "Age of first personality").uses(&[ADULT]),
        SKILL_EFFECTS.point(),
        SHORT_NAME.point(),
        PERSONALITY_DETAILS.point(),
        SPECIAL_HEIR.point(),
        SUCCESSION.point(),
        DETAILS.point(),
        PERCENT.point(),
        SOURCES.point(),
        Point::keep(0xed8c31usize, "41 b8 9b 00 00 00", "Chance of a new heir").uses(&[HEIR_CHANCE]),
        Point::keep(0xed8cb3usize, "ff 90 a0 00 00 00", "Heir or consort tooltip").uses(&[MEMBER_TIP]),
        Point::keep(0xecfde9usize, "ff 50 40", "Personality name").uses(&[NAME]),
        Point::keep(0xecffd7usize, "ff 90 88 00 00 00", "Personality description").uses(&[DESCRIPTION]),
    ]
}

pub(super) fn skill(m: &Memory, c: &Ctx, role: usize, index: usize, value: i32) -> GResult<Tip> {
    let key = ["ADM", "DIP", "MIL"][index];
    let main = loc(m, [c"COURT_ADM", c"COURT_DIP", c"COURT_MIL"][index], &[(c"VALUE", value.to_string().as_bytes())])?;
    let at = SKILL_EFFECTS.target().call(m, [c.country.addr(), role, index])?;
    let effects = describe(m, at, Tag(RouteOptions::NO_TAG))?;
    let delayed = if effects.is_empty() {
        GameText::empty()
    } else {
        let title = local(m, &format!("{}_{key}_EFFECT", ["RULER", "HEIR", "CONSORT"][role]))?;
        text([title.as_bytes(), b"\n", &effects].concat())?
    };
    Ok(Tip::new(main, delayed))
}

pub(super) fn slots(m: &Memory, c: &Ctx, p: NativePerson, role: usize, age: i32, values: &[usize]) -> GResult<Box<[court::Personality]>> {
    let person = p.addr();
    if m.call(m.vslot(person, PERSONALITIES_ALLOWED)?, &[person])? as u8 == 0 && m.ptr(person + PERSONALITY_EXCLUSION)? != 0 {
        return Ok(Box::default());
    }
    let count = eu4_harmony_core_native::containers::bounded(m.call(m.vslot(person, SLOTS)?, &[person])? as i32, 256)?;
    let mut slots = Vec::with_capacity(count);
    for i in 0..count {
        if let Some(&at) = values.get(i).filter(|&&at| at != 0) {
            slots.push(court::Personality { tip: personality(m, c, person, role, at)?, texture: advisor_tips::texture(m, at, 0)?, progress: None });
            continue;
        }
        let (target, elapsed) = if i == 0 {
            (m.i32(m.at(ADULT))?, i64::from(age) * 1000)
        } else {
            let target = m.i32(m.at(EXPERIENCE))? + (i as i32 - 1) * m.i32(m.at(INTERVAL))?;
            let month = MONTH.target();
            let current = month.call(m, [&raw const c.date as usize])? as i32;
            let start = month.call(m, [c.country.addr() + ACCESSION])? as i32;
            (target, i64::from(current - start) * 1000 / 12)
        };
        use crate::economy::{localized, Value::Integer};
        let remaining = (target - (elapsed / 1000) as i32).max(0);
        let left = localized(m, c"PERSONALITY_YEARS_LEFT", [(c"YEARS", Integer(remaining))])?;
        let explanation =
            if i == 0 { local(m, "PERSONALITY_NO_ADULT")? } else { localized(m, c"PERSONALITY_NO_EXPERIENCE", [(c"YEARS", Integer(target.max(0)))])? };
        let tip = text([left.as_bytes(), explanation.as_bytes()].concat())?.into();
        // The chart rounds after truncating the ratio to thousandths.
        let ratio = elapsed.checked_div(i64::from(target)).unwrap_or(0).clamp(0, 1000);
        slots.push(court::Personality { tip, texture: GameText::empty(), progress: Some(((ratio + 5) / 10) as i32) });
    }
    Ok(slots.into_boxed_slice())
}

fn personality(m: &Memory, c: &Ctx, person: usize, role: usize, at: usize) -> GResult<Tip> {
    let name = game_string::read(m, m.call(m.vslot(at, NAME)?, &[at])?)?;
    let mut main = [&b"\xa7Y"[..], &name, b"\xa7!\n"].concat();
    if role != 0 {
        let (_, short) = game_string::written(m, |out| SHORT_NAME.target().call(m, [person, out]))?;
        main.extend(loc(m, c"WILL_APPLY_WHEN_RULER", &[(c"NAME", &short)])?.as_bytes());
    }
    main.extend(describe(m, at, Tag(RouteOptions::NO_TAG))?);
    let (_, mut delayed) = game_string::written(m, |out| m.call(m.vslot(at, DESCRIPTION)?, &[at, out, c.player.0 as usize, 0]))?;
    delayed.push(b'\n');
    delayed.extend(game_string::written(m, |out| PERSONALITY_DETAILS.target().call(m, [at, out, 0, 1]))?.1);
    Ok(Tip::new(text(main)?, text(delayed)?))
}

fn no_heir(m: &Memory, c: &Ctx) -> GResult<Tip> {
    let set = modifiers::values(m, c.country.addr())?;
    let value = modifiers::value(m, set, HEIR_CHANCE as i32)?;
    let (_, percent) = game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const value as usize, 1, 1, 1]))?;
    let mut main = local(m, "NO_HEIR_DESC")?.as_bytes().to_vec();
    let newline = |s: &mut Vec<u8>| {
        if !s.is_empty() && !s.ends_with(b"\n") {
            s.push(b'\n')
        }
    };
    newline(&mut main);
    main.extend(loc(m, c"HEIR_CHANCE_TOOLTIP", &[(c"CHANCE", &percent)])?.as_bytes());
    newline(&mut main);
    let scale = 1000i32;
    let (_, why) = game_string::written(m, |out| SOURCES.target().call(m, [set, out, HEIR_CHANCE, &raw const scale as usize, 0, 0]))?;
    let delayed = if why.is_empty() { GameText::empty() } else { loc(m, c"HEIR_WHY_TT", &[(c"WHY", &why)])? };
    Ok(Tip::new(text(main)?, delayed))
}

pub(super) fn family(m: &Memory, c: &Ctx, people: [Option<NativePerson>; 3], family: &[Option<Person>; 3]) -> GResult<[Tip; 3]> {
    let reforms = REFORMS.target().call(m, [c.country.addr()])?;
    let monarchy = MONARCHY.target().call(m, [reforms])? as u8 != 0;
    let mut tips = std::array::from_fn(|_| Tip::default());
    for (role, tip) in tips.iter_mut().enumerate() {
        if role == 1 && SPECIAL_HEIR.target().call(m, [reforms])? as u8 != 0 {
            let main = game_string::written(m, |out| SUCCESSION.target().call(m, [c.country.addr(), out]))?.1;
            let delayed = game_string::written(m, |out| DETAILS.target().call(m, [c.country.addr(), out]))?.1;
            *tip = Tip::new(text(main)?, text(delayed)?);
        } else if let Some(person) = people[role].filter(|_| family[role].is_some()) {
            let at = person.addr();
            let (main, delayed) = with_tooltip_aggregate(m, |out| {
                let args = [at, out, c.player.0 as usize];
                if role == 0 {
                    MONARCH.target().call(m, args)?;
                } else {
                    m.call(m.vslot(at, MEMBER_TIP)?, &args)?;
                }
                Ok(())
            })?;
            *tip = Tip::new(text(main)?, text(delayed)?);
        } else if monarchy {
            *tip = match role {
                1 => no_heir(m, c)?,
                2 => Tip::new(local(m, "NO_QUEEN_DESC")?, local(m, "NO_QUEEN_DESC_DELAYED")?),
                _ => Tip::default(),
            }
        }
    }
    Ok(tips)
}
