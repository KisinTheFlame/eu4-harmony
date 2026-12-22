//! Next-level buildings and units. Keep the installed database read-only:
//! calling its lazy getter during publication could construct the database.
use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::objects::{Building, PtrList, PtrVec, UnitType};

const BUILDINGS: usize = 0x1e5390;
const BUILDING_FLAGS: usize = 0x100;
const UNITS: usize = 0xc8;
const GROUP: usize = 0x14;
const COUNTRY_GROUP: usize = 0x2450;
const UNIVERSAL: i32 = 0x165;
const TRIGGER: usize = 0x80;
const COUNT: usize = 0x14;
static INDEX: CheckedCall<1> = CheckedCall::direct(0x100aeda, "e8 41 fa 08 ff", "Building definitions by index");
static PRIMITIVE: CheckedCall<1> = CheckedCall::direct(0x100ec33, "e8 78 e6 3f ff", "Primitive countries lack naval unlocks");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(BUILDINGS, "48 89 5c 24 10 57 48 83 ec 20 48 8b 05 e7 66 24 02", "Read the installed building database without lazy initialization"),
        INDEX.point(),
        PRIMITIVE.point(),
        Point::keep(0xb72e10usize, "48 8b 81 00 01 00 00 48 63 52 14 80 3c 02 00", "Buildings unlocked by a technology")
            .uses(&[BUILDING_FLAGS, Building::INDEX]),
        Point::keep(0x8b0e0usize, "48 8d 81 c8 00 00 00 c3", "Units unlocked by a technology").uses(&[UNITS]),
        Point::keep(0x98610usize, "8b 41 14 c3", "Unit group").uses(&[GROUP]),
        Point::keep(0x9a2d0usize, "8b 81 50 24 00 00 c3", "Country unit group").uses(&[COUNTRY_GROUP]),
        Point::keep(0x100ea79usize, "3d 65 01 00 00", "Units for all groups").uses(&[UNIVERSAL as usize]),
        Point::keep(0xcf4d0usize, "48 8d 81 80 00 00 00 c3", "Unit availability trigger").uses(&[TRIGGER]),
        Point::keep(0x100eaa2usize, "83 78 14 00", "Unit availability trigger count").uses(&[COUNT]),
        Point::keep(0x100eaf9usize, "48 63 47 10", "Unit kind in technology unlocks").uses(&[UnitType::KIND]),
        Point::keep(0x100215fusize, "8d 57 01 48 8b c8", "One-based unit unlock frame"),
    ]
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingUnlock {
    pub index: i32,
    pub name: GameText,
    pub sprite: GameText,
}
pub(super) fn buildings(m: &Memory, level: usize) -> GResult<Vec<BuildingUnlock>> {
    let mut result = Vec::new();
    let flags = m.ptr(level + BUILDING_FLAGS)?;
    if flags == 0 {
        return Ok(result);
    }
    // Decode the RIP-relative load in the checked getter prologue.
    let end = m.at(BUILDINGS) + 17;
    let db = m.ptr(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    if db == 0 {
        return Ok(result);
    }
    let index = INDEX.target().call(m, [db])?;
    let definitions = PtrVec::<Building>::from_addr(index).ok_or_else(|| "missing building index".to_string())?.slots(m, 10000)?;
    for (slot, def) in definitions.into_iter().enumerate().skip(1) {
        let Some(def) = def else { continue };
        if def.index(m)? as usize != slot || m.u8(flags + slot)? == 0 {
            continue;
        }
        let key = def.name().key(m)?;
        result.push(BuildingUnlock { index: slot as i32, name: loc(m, &format!("building_{key}"))?, sprite: text(format!("GFX_{key}"))? });
    }
    Ok(result)
}
pub(super) fn current(m: &Memory, c: Country) -> GResult<Vec<GameText>> {
    (0..Country::UNIT_KINDS)
        .map(|i| match c.unit_types().get(m, i)? {
            None => Ok(GameText::empty()),
            Some(unit) => loc(m, &unit.name().key(m)?),
        })
        .collect()
}
fn allowed(group: i32, country: i32, kind: usize, primitive: bool) -> bool {
    (group == UNIVERSAL || group == country) && kind < Country::UNIT_KINDS && !(primitive && (3..=5).contains(&kind))
}
pub(super) fn units(m: &Memory, c: Country, actor: Tag, level: usize) -> GResult<Vec<GameText>> {
    let mut names: [Vec<GameText>; Country::UNIT_KINDS] = std::array::from_fn(|_| Vec::new());
    let units = PtrList::<UnitType>::from_addr(level + UNITS).ok_or_else(|| "missing technology unit list".to_string())?.read(m, 4096)?;
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let country = m.i32(c.addr() + COUNTRY_GROUP)?;
    let primitive = PRIMITIVE.target().call(m, [c.addr()])? & 255 != 0;
    for unit in units {
        let kind = unit.kind(m)? as usize;
        if !allowed(m.i32(unit.addr() + GROUP)?, country, kind, primitive) {
            continue;
        }
        let trigger = unit.addr() + TRIGGER;
        if m.i32(trigger + COUNT)? > 0 && !crate::conditions::holds(m, trigger, actor, 0)? {
            continue;
        }
        names[kind].push(loc(m, &unit.name().key(m)?)?);
    }
    names.iter().map(|v| lines(&v.iter().collect::<Vec<_>>())).collect()
}

#[test]
fn primitive_countries_still_unlock_transports_and_land_units() {
    assert!(allowed(UNIVERSAL, 3, 0, true));
    assert!(!allowed(4, 3, 0, false));
    for kind in 0..7 {
        assert!(allowed(3, 3, kind, false));
        assert_eq!(allowed(3, 3, kind, true), kind < 3 || kind == 6);
    }
    assert!(!allowed(3, 3, 7, false));
}
