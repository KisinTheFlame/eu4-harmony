//! Buildings and units in technology history and next-level unlocks.
//! Keep the installed database read-only:
//! calling its lazy getter during publication could construct the database.
use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::objects::{Building, PtrList, PtrVec, UnitType};
use eu4_harmony_core_native::points::GameFunction;

const BUILDINGS: usize = 0x1e5390;
const BUILDING_FLAGS: usize = 0x100;
const UNITS: usize = 0xc8;
const HIDDEN: usize = 0x68;
const BUILDING_NAME: GameFunction<3> = GameFunction::at(0x1e0380);
const BUILDING_DETAILS: GameFunction<9> = GameFunction::at(0x1e5f40);
const BUILT: GameFunction<4> = GameFunction::at(0x1e1f60);
const REMOVED: GameFunction<4> = GameFunction::at(0x1e2920);
const STARTED: GameFunction<4> = GameFunction::at(0x1e2e30);
const DESCRIBE_MODIFIER: usize = 0x58;
const PREVIOUS: usize = 0x20;
const ON_BUILT: usize = 0x638;
const ON_REMOVED: usize = 0x6a8;
const ON_STARTED: usize = 0x6e0;
const ENABLED: GameFunction<2> = GameFunction::at(0xb72f20);
const ABILITY_NAME: GameFunction<3> = GameFunction::at(0xb72f60);
const ABILITIES: usize = 17;
const ABILITY_ICONS: usize = 0x1fd56e0;
const ABILITY_SHIFT: usize = 4;
static INDEX: CheckedCall<1> = CheckedCall::direct(0x100aeda, "e8 41 fa 08 ff", "Building definitions by index");
static PRIMITIVE: CheckedCall<1> = CheckedCall::direct(0x100ec33, "e8 78 e6 3f ff", "Primitive countries lack naval unlocks");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(BUILDINGS, "48 89 5c 24 10 57 48 83 ec 20 48 8b 05 e7 66 24 02", "Read the installed building database without lazy initialization"),
        INDEX.point(),
        PRIMITIVE.point(),
        Point::keep(0x100b3c0usize, "4c 8b 40 40", "Unit name for technology history").uses(&[UnitType::DISPLAY_NAME]),
        Point::keep(0x10103d9usize, "ff 50 68", "Current unit type is valid").uses(&[UnitType::VALID]),
        Point::keep(0x101044eusize, "4c 8b 40 60", "Current unit type statistics").uses(&[UnitType::STATS]),
        Point::keep(0x10104edusize, "4c 8b 40 58", "Current unit type description").uses(&[UnitType::DESCRIPTION]),
        Point::keep(0x2c6a20usize, "0f b6 41 68 c3", "Buildings omitted from technology history").uses(&[HIDDEN]),
        Point::keep(BUILDING_NAME, "40 53 48 83 ec 20 48 8b da 4d 85 c0 74 15 4d 8b", "Building name for a country's culture"),
        Point::keep(BUILDING_DETAILS, "44 88 4c 24 20 44 88 44 24 18 48 89 54 24 10 48", "Construction cost and time for technology unlocks"),
        Point::keep(0x1e5f9dusize, "38 9d 08 07 00 00 0f 84 96 0f 00 00", "Skip player lookup for building effects with argument eight clear"),
        Point::keep(0x1e6d19usize, "80 bd e8 06 00 00 00 0f 84 50 04 00 00", "Skip player lookup for construction checks with argument four clear"),
        Point::keep(BUILT, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8d", "Describe effects of completing a building"),
        Point::keep(REMOVED, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8d", "Describe effects of removing a building"),
        Point::keep(STARTED, "48 89 5c 24 10 48 89 74 24 18 55 57 41 56 48 8d", "Describe effects of starting construction"),
        Point::keep(0x1e5fa9usize, "4c 8d 69 70", "Building modifier").uses(&[Building::MODIFIERS]),
        Point::keep(0x1e63fbusize, "4c 8b 50 58", "Describe the building modifier").uses(&[DESCRIBE_MODIFIER]),
        Point::keep(0x1e6575usize, "49 8b 4f 20", "Building replaced by an upgrade").uses(&[PREVIOUS]),
        Point::keep(0x1e64bbusize, "49 8b 87 40 06 00 00 49 2b 87 38 06 00 00", "Construction completion effects").uses(&[ON_BUILT, ON_BUILT + 8]),
        Point::keep(0x1e6582usize, "48 8b 81 b0 06 00 00 48 2b 81 a8 06 00 00", "Building removal effects").uses(&[ON_REMOVED, ON_REMOVED + 8]),
        Point::keep(0x1e6637usize, "49 8b 87 e8 06 00 00 49 2b 87 e0 06 00 00", "Construction start effects").uses(&[ON_STARTED, ON_STARTED + 8]),
        Point::keep(ENABLED, "48 89 5c 24 08 57 48 83 ec 20 48 63 da 48 8b f9", "Technology enables an ability with the active DLC"),
        Point::keep(ABILITY_NAME, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 50 49", "Technology ability name"),
        Point::keep(0x100b2c6usize, "83 fb 11", "Technology ability count").uses(&[ABILITIES]),
        Point::keep(0x100585fusize, "48 8d 14 89 48 c1 e2 04 48 8d 05 72 fe fc 00", "Technology ability icon keys").uses(&[ABILITY_SHIFT, ABILITY_ICONS]),
        Point::keep(0xb72e10usize, "48 8b 81 00 01 00 00 48 63 52 14 80 3c 02 00", "Buildings unlocked by a technology")
            .uses(&[BUILDING_FLAGS, Building::INDEX]),
        Point::keep(0x8b0e0usize, "48 8d 81 c8 00 00 00 c3", "Units unlocked by a technology").uses(&[UNITS]),
        Point::keep(0x98610usize, "8b 41 14 c3", "Unit group").uses(&[UnitType::GROUP]),
        Point::keep(0x9a2d0usize, "8b 81 50 24 00 00 c3", "Country unit group").uses(&[Country::UNIT_GROUP]),
        Point::keep(0x100ea79usize, "3d 65 01 00 00", "Units for all groups").uses(&[UnitType::ALL_GROUPS as usize]),
        Point::keep(0xcf4d0usize, "48 8d 81 80 00 00 00 c3", "Unit availability trigger").uses(&[UnitType::TRIGGER]),
        Point::keep(0x100eaa2usize, "83 78 14 00", "Unit availability trigger count").uses(&[UnitType::CONDITION_COUNT - UnitType::TRIGGER]),
        Point::keep(0x100eaf9usize, "48 63 47 10", "Unit kind in technology unlocks").uses(&[UnitType::KIND]),
        Point::keep(0x100215fusize, "8d 57 01 48 8b c8", "One-based unit unlock frame"),
    ]
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildingUnlock {
    pub index: i32,
    pub tooltip: GameText,
    pub sprite: GameText,
}
pub(super) fn definitions(m: &Memory) -> GResult<Vec<Option<Building>>> {
    // Decode the RIP-relative load in the checked getter prologue.
    let end = m.at(BUILDINGS) + 17;
    let db = m.ptr(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    if db == 0 {
        return Ok(Vec::new());
    }
    let index = INDEX.target().call(m, [db])?;
    Ok(PtrVec::<Building>::from_addr(index).ok_or_else(|| "missing building index".to_string())?.slots(m, 10000)?)
}

fn building_tooltip(m: &Memory, def: Building, c: Country, name: &GameText) -> GResult<GameText> {
    let key = CString::new(name.as_bytes()).map_err(|_| "invalid building name".to_string())?;
    let heading = game_string::localized(m, key.as_ptr() as usize)?;
    let mut body = [b"\xa7Y".as_slice(), &heading, b"\xa7!\n"].concat();
    let mut append = |bytes: &[u8]| {
        body.extend_from_slice(bytes);
        if !body.ends_with(b"\n") {
            body.push(b'\n');
        }
    };
    // There is no province in the technology page. Describe the definition's
    // modifier and pass the viewed country to each effect explicitly.
    let modifier = def.modifiers().addr();
    let scale = 1000i32;
    let no_tag = usize::from_le_bytes(*b"---\0\0\0\0\0");
    let method = m.vslot(modifier, DESCRIBE_MODIFIER)?;
    append(&game_string::written(m, |out| m.call(method, &[modifier, out, 0, 0, 0, no_tag, 0, std::ptr::from_ref(&scale) as usize]))?.1);
    let actor = c.tag(m)?.0 as usize;
    let previous = m.ptr(def.addr() + PREVIOUS)?;
    for (base, offset, describe) in [(def.addr(), ON_BUILT, BUILT), (previous, ON_REMOVED, REMOVED), (def.addr(), ON_STARTED, STARTED)] {
        if base == 0 || m.ptr(base + offset + 8)?.saturating_sub(m.ptr(base + offset)?) < 8 {
            continue;
        }
        let effect = game_string::written(m, |out| describe.call(m, [base, out, 0, actor]))?.1;
        if !effect.is_empty() {
            if offset == ON_STARTED {
                append(loc(m, "ON_CONSTRUCTION_STARTED")?.as_bytes());
            }
            append(&effect);
        }
    }
    // Arguments four and eight keep both native player lookups unreachable.
    let details = game_string::written(m, |out| BUILDING_DETAILS.call(m, [def.addr(), out, 1, 0, 0, c.addr(), 0, 0, 0]))?.1;
    body.extend_from_slice(&details);
    text(body.strip_suffix(b"\n").unwrap_or(&body))
}

pub(super) fn buildings(m: &Memory, level: usize, c: Country, definitions: &[Option<Building>], history: bool) -> GResult<Vec<BuildingUnlock>> {
    let mut result = Vec::new();
    let flags = m.ptr(level + BUILDING_FLAGS)?;
    if flags == 0 {
        return Ok(result);
    }
    for def in definitions.iter().flatten() {
        let index = def.index(m)?;
        if index as usize >= definitions.len() || m.u8(flags + index as usize)? == 0 || history && m.u8(def.addr() + HIDDEN)? != 0 {
            continue;
        }
        let name = text(game_string::written(m, |out| BUILDING_NAME.call(m, [def.addr(), out, c.addr()]))?.1)?;
        let sprite = if history { GameText::empty() } else { text(format!("GFX_{}", def.name().key(m)?))? };
        let tooltip = if history { name } else { building_tooltip(m, *def, c, &name)? };
        result.push(BuildingUnlock { index, tooltip, sprite });
    }
    Ok(result)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ability {
    pub index: usize,
    pub name: GameText,
    pub sprite: GameText,
}

pub(super) fn abilities(m: &Memory, level: usize, next: bool) -> GResult<Vec<Ability>> {
    let mut result = Vec::new();
    for i in 0..ABILITIES {
        if ENABLED.call(m, [level, i])? as u8 != 0 {
            let name = text(game_string::written(m, |out| ABILITY_NAME.call(m, [level, out, i]))?.1)?;
            let sprite = if next {
                let key = game_string::key(m, m.at(ABILITY_ICONS) + ((5 * i) << ABILITY_SHIFT))?;
                loc(m, &key)?
            } else {
                GameText::empty()
            };
            result.push(Ability { index: i, name, sprite });
        }
    }
    Ok(result)
}

pub(in crate::domain) fn unit_text(m: &Memory, unit: UnitType, method: usize) -> GResult<GameText> {
    let target = m.vslot(unit.addr(), method)?;
    text(game_string::written(m, |out| m.call(target, &[unit.addr(), out]))?.1)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CurrentUnit {
    pub name: GameText,
    pub tooltip: Tip,
}

pub(super) fn current(m: &Memory, c: Country) -> GResult<Vec<CurrentUnit>> {
    let primitive = PRIMITIVE.target().call(m, [c.addr()])? as u8 != 0;
    (0..Country::UNIT_KINDS)
        .map(|i| {
            let Some(unit) = c.unit_types().get(m, i)? else { return Ok(CurrentUnit::default()) };
            if primitive && (3..=5).contains(&i) || m.call(m.vslot(unit.addr(), UnitType::VALID)?, &[unit.addr()])? as u8 == 0 {
                return Ok(CurrentUnit::default());
            }
            let name = unit_text(m, unit, UnitType::DISPLAY_NAME)?;
            let main = text([name.as_bytes(), b"\n", unit_text(m, unit, UnitType::STATS)?.as_bytes()].concat())?;
            Ok(CurrentUnit { name, tooltip: Tip::new(main, unit_text(m, unit, UnitType::DESCRIPTION)?) })
        })
        .collect()
}
fn allowed(group: i32, country: i32, kind: usize, primitive: bool) -> bool {
    (group == UnitType::ALL_GROUPS || group == country) && kind < Country::UNIT_KINDS && !(primitive && (3..=5).contains(&kind))
}
fn unit_types(m: &Memory, level: usize) -> GResult<Vec<UnitType>> {
    Ok(PtrList::<UnitType>::from_addr(level + UNITS).ok_or_else(|| "missing technology unit list".to_string())?.read(m, 4096)?)
}

impl technology::Category {
    pub(in crate::domain) fn building_level(&self, m: &Memory, index: usize) -> GResult<Option<i32>> {
        let levels = m.ptr(self.address + technology::CATEGORY_LEVELS)?;
        for number in 0..=self.last {
            let level = m.ptr(levels + number as usize * size_of::<usize>())?;
            if level != 0 {
                let flags = m.ptr(level + BUILDING_FLAGS)?;
                if flags != 0 && m.u8(flags + index)? != 0 {
                    return Ok(Some(number));
                }
            }
        }
        Ok(None)
    }

    pub(in crate::domain) fn unit_types(&self, m: &Memory, index: i32) -> GResult<Vec<UnitType>> {
        if !(0..=self.last).contains(&index) {
            return Err("invalid technology level".to_owned().into());
        }
        let levels = m.ptr(self.address + technology::CATEGORY_LEVELS)?;
        let level = m.ptr(levels + index as usize * 8)?;
        if level == 0 {
            return Err("missing technology definition".to_owned().into());
        }
        unit_types(m, level)
    }
}

pub(super) fn available_units(m: &Memory, c: Country, actor: Tag, level: usize, primitive: bool) -> GResult<[Vec<GameText>; Country::UNIT_KINDS]> {
    let mut names: [Vec<GameText>; Country::UNIT_KINDS] = std::array::from_fn(|_| Vec::new());
    let units = unit_types(m, level)?;
    if units.is_empty() {
        return Ok(names);
    }
    let country = c.unit_group(m)?;
    for unit in units {
        let kind = unit.kind(m)? as usize;
        if !allowed(unit.group(m)?, country, kind, primitive) {
            continue;
        }
        let trigger = unit.addr() + UnitType::TRIGGER;
        if unit.condition_count(m)? > 0 && !crate::conditions::holds(m, trigger, actor, 0)? {
            continue;
        }
        names[kind].push(unit_text(m, unit, UnitType::DISPLAY_NAME)?);
    }
    Ok(names)
}

pub(super) fn units(m: &Memory, c: Country, actor: Tag, level: usize) -> GResult<Vec<GameText>> {
    let primitive = PRIMITIVE.target().call(m, [c.addr()])? as u8 != 0;
    let names = available_units(m, c, actor, level, primitive)?;
    let mut result = Vec::new();
    for (kind, names) in names.iter().enumerate() {
        let mut joined = Vec::new();
        for name in names {
            joined.extend_from_slice(name.as_bytes());
            joined.push(b'\n');
        }
        if !names.is_empty() && kind < 3 {
            joined.extend_from_slice(effects::combat_changes(m, level, kind)?.as_bytes());
        }
        result.push(text(joined.strip_suffix(b"\n").unwrap_or(&joined))?);
    }
    Ok(result)
}

#[test]
fn primitive_countries_still_unlock_transports_and_land_units() {
    assert!(allowed(UnitType::ALL_GROUPS, 3, 0, true));
    assert!(!allowed(4, 3, 0, false));
    for kind in 0..7 {
        assert!(allowed(3, 3, kind, false));
        assert_eq!(allowed(3, 3, kind, true), kind < 3 || kind == 6);
    }
    assert!(!allowed(3, 3, 7, false));
}
