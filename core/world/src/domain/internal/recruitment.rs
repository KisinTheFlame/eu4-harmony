//! Military orders built from the technology list and the three royal checks.
use super::*;
use crate::commands::{type_name, write, Block};
use eu4_harmony_core_native::{containers, objects::UnitType, points::GameFunction};
const RULER: GameFunction<2> = GameFunction::at(0x307600);
const HEIR: GameFunction<4> = GameFunction::at(0x307910);
const CONSORT: GameFunction<1> = GameFunction::at(0x307810);
const UNIT_GROUP: usize = 0x2450;
const KNOWN: usize = 0xd0;
const NEXT: usize = 8;
const GROUP: usize = 0x14;
const UNIVERSAL: i32 = 0x165;
const LEVEL: usize = 0x4c;
const CONDITIONS: usize = 0x88;
const COUNT: usize = 0x94;
const CHECK: usize = 0x30;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(RULER,"48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 0f","Can make the ruler a general"),
        Point::keep(HEIR,"48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55","Can make the heir a general"),
        Point::keep(CONSORT,"48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48","Can make the consort a general"),
        Point::keep(0x307789,"c7 40 44 5a 29 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 81 4e 9b 01 48 89 07 48 89 4f 50 48 89 57 58","Convert the ruler to a general"),
        Point::keep(0x308389,"c7 40 44 5a 29 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 81 42 9b 01 48 89 07 48 89 4f 50 89 57 58 c7 47 5c 01 00 00 00","Convert the heir to a general"),
        Point::keep(0x144aa98,"c7 40 44 5a 29 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 72 1b 87 00 48 89 06 48 89 4e 50 44 89 76 58 c7 46 5c 02 00 00 00","Convert the consort to a general"),
        Point::keep(0xfba890,"48 8b 99 40 24 00 00 48 8b 9b d0 00 00 00","Units unlocked by technology").uses(&[crate::Country::TECHNOLOGY,KNOWN]),
        Point::keep(0xfba757,"8b b1 50 24 00 00","Current military unit group").uses(&[UNIT_GROUP]),
        Point::keep(0xfba8b1,"4c 8b 33 48 8b 5b 08 41 8b 85 88 0a 00 00 41 39 46 10 0f 85 e8 03 00 00 41 8b 46 14 3d 65 01 00 00 74 08 3b c6 0f 85 d5 03 00 00 41 83 be 94 00 00 00 00","Filter units by kind, group and trigger").uses(&[NEXT,UnitType::KIND,GROUP,UNIVERSAL as usize,COUNT]),
        Point::keep(0xfba9e9,"49 8b be 88 00 00 00 49 63 86 94 00 00 00","Unit selection triggers").uses(&[CONDITIONS,COUNT]),
        Point::keep(0xfbaa00,"48 8b 0f 48 8b 01 48 8d 54 24 70 ff 50 30 84 c0","Test a unit trigger with the country scope").uses(&[CHECK]),
        Point::keep(0xfbab7f,"45 8b 7e 4c","Unit technology level").uses(&[LEVEL]),
        Point::keep(0xfae1b4,"c7 43 44 58 29 00 00 48 c7 43 48 ff ff 00 00 48 89 13 48 89 4b 58 48 89 43 50","Unit selection command"),
    ]
}
fn token(m: &Memory, n: u32) -> GResult<String> {
    Ok(type_name(m, n).ok_or_else(|| format!("no command token {n:#x}"))?)
}

pub(super) fn royal(m: &Memory, ctx: &Ctx) -> GResult<[Choice; 3]> {
    let kind = token(m, 0xe1)?;
    let role = token(m, 0x2840)?;
    let c = ctx.country.addr();
    let make = |index: u8, key: &str, allowed: usize| {
        Choice::new(
            localized(m, key)?,
            GameText::empty(),
            (allowed as u8 != 0).then(|| write("convert_ruler", Block::new().tag("country", ctx.player.letters()).word(&kind, 0).word(&role, index))),
        )
    };
    Ok([
        make(0, "MAKE_RULER_GENERAL", RULER.call(m, [c, 0])?)?,
        make(1, "MAKE_HEIR_GENERAL", HEIR.call(m, [c, 0, 0, 0])?)?,
        make(2, "MAKE_CONSORT_GENERAL", CONSORT.call(m, [c])?)?,
    ])
}

pub(super) fn holds(m: &Memory, actor: Tag, conditions: usize) -> GResult<bool> {
    let count = containers::bounded(m.i32(conditions + COUNT - CONDITIONS)?, containers::MOST)?;
    if count == 0 {
        return Ok(true);
    }
    let mut scope = crate::conditions::Scope::new(m, actor, 0)?;
    let start = m.ptr(conditions)?;
    for i in 0..count {
        let trigger = m.ptr(start + i * 8)?;
        if trigger == 0 || m.call(m.vslot(trigger, CHECK)?, &[trigger, scope.address()])? as u8 == 0 {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn choices(m: &Memory, ctx: &Ctx, technology: usize) -> GResult<[Box<[Entry]>; 3]> {
    let command = token(m, 0x2958)?;
    let field = token(m, 0x28a6)?;
    let mut out: [Vec<Entry>; 3] = Default::default();
    let group = m.i32(ctx.country.addr() + UNIT_GROUP)?;
    let mut node = m.ptr(technology + KNOWN)?;
    for index in 0..containers::MOST {
        if node == 0 {
            return Ok(out.map(Vec::into_boxed_slice));
        }
        let at = m.ptr(node)?;
        node = m.ptr(node + NEXT)?;
        let Some(unit) = UnitType::from_addr(at) else { continue };
        let kind = unit.kind(m)? as usize;
        let Some(list) = out.get_mut(kind) else { continue };
        let required = m.i32(at + GROUP)?;
        if (required != UNIVERSAL && required != group) || !holds(m, ctx.player, at + CONDITIONS)? {
            continue;
        }
        let key = unit.name().key(m)?;
        let current = ctx.country.unit_types().get(m, kind)? == Some(unit);
        let level = m.i32(at + LEVEL)?;
        let order = (!current).then(|| write(&command, Block::new().tag("country", ctx.player.letters()).quoted(&field, &key)));
        let choice = Choice::new(localized(m, &key)?, localized(m, &format!("{key}DESCR"))?, order)?;
        list.push(Entry { id: index as u64, choice, frame: level, values: Box::new([number(level)?]) });
    }
    Err("invalid unlocked unit list".to_owned().into())
}
