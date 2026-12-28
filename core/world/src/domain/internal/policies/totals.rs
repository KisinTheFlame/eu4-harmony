//! The policy modifier list has a hover method of its own (0xfc8d40).
//! Each icon describes the total and sources of one modifier across all slots.
use super::{localized, text, Choice, Entry};
use crate::{
    domain::{development, CheckedCall},
    modifiers, GResult, Tag,
};
use eu4_harmony_core_native::{
    containers, game_string,
    memory::Memory,
    objects::{ModifierType, StructVec, ValVec},
    points::{GameFunction, Point},
};
use std::ffi::CString;

const SIZE: usize = 0x150;
const INDEXES: usize = 0xc8;
const EFFECTIVE_INDEX: usize = 0x10;
const BOOLEAN: u8 = 0x40;
const POSITIVE: u8 = 2;
const NEW: GameFunction<1> = GameFunction::at(0x11ea20);
const BUILD: GameFunction<1> = GameFunction::at(0x8ef210);
const DESTROY: GameFunction<2> = GameFunction::at(0x11e950);
static ADD: CheckedCall<2> = CheckedCall::direct(0xfcc9b4, "e8 67 da 91 ff", "Add a policy to the modifier total");
static HIDDEN: CheckedCall<2> = CheckedCall::direct(0xfccc9d, "e8 ae e1 91 ff", "Policy modifier visibility");
static NAME: CheckedCall<3> = CheckedCall::direct(0xfc8dc4, "e8 57 1f 92 ff", "Policy modifier name");
static AMOUNT: CheckedCall<6> = CheckedCall::direct(0xfcd4b8, "e8 b3 97 91 ff", "Policy modifier amount");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(NEW, "48 c7 41 30 0f 00 00 00 48 8d 05 71 95 b1 01 33", "Create a policy modifier set"),
        Point::keep(BUILD, "40 55 53 56 57 41 54 41 55 41 56 41 57 48 8b ec", "Build policy modifier indexes and icons"),
        Point::keep(DESTROY, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 8b da", "Release policy modifier storage"),
        Point::keep(0x11e9a8, "ba 50 01 00 00", "Policy modifier set size").uses(&[SIZE]),
        Point::keep(0x11e98f, "48 8d 8f c8 00 00 00 e8 45 5a f7 ff", "Policy modifier indexes").uses(&[INDEXES]),
        Point::keep(0xfccd04, "4a 8b 4c 06 40 48 85 c9 74 0f 48 8b 01 ff 50 10", "Effective policy modifier type")
            .uses(&[ModifierType::PROVIDER, EFFECTIVE_INDEX]),
        Point::keep(0xfccd2a, "f6 43 5c 40", "Yes or no policy modifier").uses(&[ModifierType::FLAGS, BOOLEAN as usize]),
        Point::keep(0xfccdc8, "f6 43 5c 02", "Policy modifier polarity").uses(&[ModifierType::FLAGS, POSITIVE as usize]),
        ADD.point(),
        HIDDEN.point(),
        NAME.point(),
        AMOUNT.point(),
    ]
}

fn rows(m: &Memory, tag: Tag, at: usize, active: &[usize]) -> GResult<Box<[Entry]>> {
    for &policy in active {
        ADD.target().call(m, [at, policy])?;
    }
    BUILD.call(m, [at])?;
    let indexes = ValVec::<u32>::from_addr(at + INDEXES).ok_or_else(|| "missing policy modifier indexes".to_string())?.read(m, containers::MOST)?;
    let table = StructVec::<ModifierType>::from_addr(m.at(ModifierType::TYPES)).ok_or_else(|| "missing modifier types".to_string())?;
    let definition =
        |index| -> GResult<ModifierType> { table.get(m, index, containers::MOST)?.ok_or_else(|| "invalid policy modifier type".to_string().into()) };
    let mut rows = Vec::new();
    for (position, index) in indexes.into_iter().enumerate() {
        let index = index as usize;
        let def = definition(index)?;
        if HIDDEN.target().call(m, [def.addr(), tag.0 as usize])? as u8 != 0 {
            continue;
        }
        let provider = def.provider(m)?;
        let kind = if provider == 0 {
            def.index(m)? as usize
        } else {
            m.call(m.vslot(provider, EFFECTIVE_INDEX)?, &[provider, def.index(m)? as usize])? as u32 as usize
        };
        let flags = definition(kind)?.flags(m)?;
        let value = if flags & BOOLEAN != 0 {
            let raw = modifiers::value(m, at, index as i32)?;
            if raw == 0 {
                continue;
            }
            let label = localized(m, if raw > 0 { "LEDGER_YES" } else { "LEDGER_NO" })?;
            let color = if (raw > 0) == (flags & POSITIVE != 0) { b"\xa7G" } else { b"\xa7R" };
            text([color.as_slice(), label.as_bytes(), b"\xa7!"].concat())?
        } else {
            let scale = 1000i32;
            let mut base = 0i32;
            text(game_string::written(m, |out| AMOUNT.target().call(m, [at, out, index, (&raw const scale) as usize, (&raw mut base) as usize, 0]))?.1)?
        };
        let key = CString::new(game_string::written(m, |out| NAME.target().call(m, [def.addr(), out, tag.0 as usize]))?.1).map_err(|e| e.to_string())?;
        let name = game_string::localized(m, key.as_ptr() as usize)?;
        let title = text([value.as_bytes(), b"\n", &name].concat())?;
        let detail = development::institutions::scaled_sources(m, at, index, false)?;
        let icon = development::texture(m, at, position)?;
        let choice = Choice { title, detail, command: None, confirm: None };
        rows.push((name, Entry { id: index as u64, values: Box::new([value, icon]), choice, frame: 1 }));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(rows.into_iter().map(|(_, item)| item).collect())
}

pub(in crate::domain::internal) fn capture(m: &Memory, tag: Tag, active: &[usize]) -> GResult<Box<[Entry]>> {
    if active.is_empty() {
        return Ok(Box::default());
    }
    let mut storage = [0u64; SIZE / 8];
    let at = storage.as_mut_ptr() as usize;
    NEW.call(m, [at])?;
    let result = rows(m, tag, at, active);
    DESTROY.call(m, [at, 0])?;
    result
}
