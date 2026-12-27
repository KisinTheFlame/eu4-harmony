//! Values shared by the handling dialog, its actions and their tooltips.
use super::*;
use crate::{
    scripted_gui::{EXPAND_BRACKETED_TEXT, MAKE_SCOPE_FORMATTER},
    Province,
};
use eu4_harmony_core_native::objects::{Regiment, Unit};

const HOME: usize = 0x28;
const SIEGE: usize = 0x218;
const SIEGE_START: usize = SIEGE + 0x10;
const SIEGE_END: usize = SIEGE + 0x18;
const FORMATTER_STRING: usize = 8;
const FORMATTER_KIND: usize = 0x28;
const FORMATTER_FACTION: usize = 0x60;
const FACTION_KIND: u32 = 6;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf9be89, "49 8b 47 28 8b 48 20", "The faction's home province").uses(&[HOME, Province::ID]),
        Point::keep(0xf9cb10, "48 8b 81 30 02 00 00 48 2b 81 28 02 00 00", "Siege effects on the rebel type").uses(&[SIEGE_END, SIEGE_START]),
        Point::keep(0xf9ccf8, "48 8b 87 18 02 00 00 48 8b 58 58", "Describe a rebel siege victory").uses(&[SIEGE, tooltip::EFFECT_LINES]),
        Point::keep(0xf9cc2e, "48 89 45 78", "Siege FROM is the province owner").uses(&[0x60 + scope::FROM]),
        Point::keep(0xf9ccc5, "48 89 45 70", "Siege ROOT is the province").uses(&[0x60 + scope::ROOT]),
        Point::keep(0xf9cdc7, "ba 03 00 00 00 41 0f 45 d5", "Tint a siege icon without effects"),
        Point::keep(0xf9b488, "48 8d 8d d0 02 00 00 e8 4c f8 25 ff", "Construct the rebel goal formatter").uses(const { &[MAKE_SCOPE_FORMATTER.rva()] }),
        Point::keep(0xf9b4da, "b8 06 00 00 00 89 85 80 06 00 00 89 85 f8 02 00 00 4c 89 bd 30 03 00 00", "Expand the goal in the faction context").uses(&[
            FACTION_KIND as usize,
            0x2d0 + FORMATTER_KIND,
            0x2d0 + FORMATTER_FACTION,
        ]),
        Point::keep(0xf9b554, "e8 f7 d7 bd ff", "Expand bracketed expressions in the rebel goal").uses(const { &[EXPAND_BRACKETED_TEXT.rva()] }),
        Point::keep(0xf9d0c5, "48 8d 8d d8 02 00 00 e8 8f 85 0f ff", "Release the rebel goal formatter string").uses(&[0x2d0 + FORMATTER_STRING]),
        Point::keep(0xa9d428, "48 85 c0 74 40 48 8d 70 f0", "Resolve an active rebel army from its ID holder"),
        Point::keep(0xf9ce5a, "4d 8b 5a 30 49 8b c3 49 3b c3 72 13 49 3b 42 38", "Regiments of an active rebel army")
            .uses(&[Unit::REGIMENTS, Unit::REGIMENTS + 8]),
        Point::keep(0xf9ce73, "41 03 49 28", "Surviving rebel soldiers").uses(&[Regiment::STRENGTH]),
    ]
}

// Both the row and the dialog localize the resolved goal again, then expand
// it with the faction in the formatter's kind-6 slot.
pub(super) fn goal(m: &Memory, f: RebelFaction, resolved: Vec<u8>) -> GResult<GameText> {
    let key = CString::new(resolved).map_err(|e| e.to_string())?;
    let mut storage = [0u128; 0x340 / 16];
    let formatter = storage.as_mut_ptr() as usize;
    MAKE_SCOPE_FORMATTER.call(m, [formatter])?;
    let result = game_string::with_output(m, |raw| -> eu4_harmony_core_base::Result<_> {
        m.write(formatter + FORMATTER_KIND, &FACTION_KIND.to_ne_bytes())?;
        m.write(formatter + FORMATTER_FACTION, &f.addr().to_ne_bytes())?;
        game_string::localize_into(m, raw, key.as_ptr() as usize, 0, 0)?;
        game_string::written(m, |out| EXPAND_BRACKETED_TEXT.call(m, [formatter, out, raw]))
    });
    game_string::destroy_checked(m, formatter + FORMATTER_STRING)?;
    text(result?.1)
}

// Strip provinces lost by this faction's country, then append its home
// province once, even when it has dropped out of the supporting list.
pub(super) fn targets(m: &Memory, ctx: &Ctx, f: RebelFaction, ids: &[i32]) -> GResult<Vec<Province>> {
    let map = crate::province_array(m, ctx.world)?;
    let owner = f.owner(m)?;
    let mut provinces = Vec::with_capacity(ids.len() + 1);
    for &id in ids {
        let p = map.get(id as usize).ok_or_else(|| "invalid supporting province".to_owned())?;
        if p.owner(m)?.index() == owner.index() {
            provinces.push(p);
        }
    }
    if let Some(home) = Province::from_addr(m.ptr(f.addr() + HOME)?) {
        if let Some(p) = map.get(home.id(m)? as usize).filter(|p| !provinces.contains(p)) {
            provinces.push(p);
        }
    }
    Ok(provinces)
}

pub(super) fn siege(m: &Memory, kind: RebelFactionType, f: RebelFaction, first: Option<Province>) -> GResult<GameText> {
    let start = m.ptr(kind.addr() + SIEGE_START)?;
    let end = m.ptr(kind.addr() + SIEGE_END)?;
    if start == 0 || end.saturating_sub(start) < size_of::<usize>() {
        return Ok(GameText::empty());
    }
    let Some(p) = first else { return Ok(GameText::empty()) };
    let id = p.id(m)? as u32;
    let empty = Tag(RouteOptions::NO_TAG);
    let mut root = Scope::new(m, empty, id)?;
    let mut from = Scope::new(m, p.owner(m)?, 0)?;
    let mut current = Scope::seeded(m, empty, id, DecisionSeed(f.seed(m)? as i32))?;
    let at = current.address();
    m.write(at + scope::REBEL_FACTION, &f.id(m)?.to_ne_bytes())?;
    m.write(at + scope::ROOT, &root.address().to_ne_bytes())?;
    m.write(at + scope::FROM, &from.address().to_ne_bytes())?;
    tooltip::effect_lines(m, kind.addr() + SIEGE, at)
}

pub(super) fn effect_tip(m: &Memory, heading: &str, effects: &GameText) -> GResult<Tip> {
    Ok(text([localized(m, heading)?.as_bytes(), b"\n", effects.as_bytes()].concat())?.into())
}

pub(super) fn split(effects: &GameText) -> GResult<Box<[GameText]>> {
    effects.as_bytes().split(|&b| b == b'\n').map(|line| text(line.to_vec())).collect()
}

pub(super) fn army_description(m: &Memory, f: RebelFaction, estimate: &GameText) -> GResult<GameText> {
    use crate::economy::{localized, Value::Text};
    if !f.active_revolt(m)? {
        return localized(m, c"REBELSIZE", [(c"SIZE", Text(estimate.as_bytes()))]);
    }
    let mut strength = 0i32;
    for node in containers::chain(m, m.ptr(f.armies_addr())?, list::NEXT, 4096)? {
        let holder = army_rva::FIND_ID.call(m, [node])?;
        let Some(unit) = holder.checked_sub(Unit::ID_HOLDER).and_then(Unit::from_addr) else { continue };
        for regiment in unit.regiments().read(m, containers::MOST)? {
            strength = strength.wrapping_add(regiment.strength(m)?);
        }
    }
    let at = &raw const strength as usize;
    let (_, size) = game_string::written(m, |out| SOLDIERS.target().call(m, [out, at, at]))?;
    localized(m, c"ACTIVE_REBELSIZE", [(c"SIZE", Text(&size))])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_targets_follow_the_faction_list_then_its_home_once() {
        use crate::{Country, CountryTable};
        use eu4_harmony_core_native::{
            objects::{campaign::globals, Map},
            test_image::{Image, Object},
        };
        let owner = Tag(0x0100_0001_0041_5246);
        let image = Image::new();
        let array = Object::new(4 * Province::SIZE);
        for id in 1..4 {
            array.set(id * Province::SIZE + Province::ID, &(id as i32).to_ne_bytes());
            array.set(id * Province::SIZE + Province::OWNER, &owner.0.to_ne_bytes());
        }
        let first = array.at();
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, (first + 4 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, first as u64);
        let ctx = Ctx {
            player: owner,
            world: NativeWorld::from_addr(world.at()).unwrap(),
            country: Country::from_addr(1).unwrap(),
            countries: CountryTable::from_addr(1).unwrap(),
            date: 0,
        };
        let faction = Object::new(RebelFaction::OWNER + 8).u64(RebelFaction::OWNER, owner.0).u64(HOME, (first + 2 * Province::SIZE) as u64);
        let m = image.memory();
        let f = RebelFaction::from_addr(faction.at()).unwrap();
        let list = |ids: &[i32]| targets(m, &ctx, f, ids).unwrap().into_iter().map(|p| p.id(m).unwrap()).collect::<Vec<_>>();
        assert_eq!(list(&[3, 2, 1]), [3, 2, 1]);
        array.set(Province::SIZE + Province::OWNER, &0u64.to_ne_bytes());
        array.set(2 * Province::SIZE + Province::OWNER, &0u64.to_ne_bytes());
        assert_eq!(list(&[2, 1, 3]), [3, 2]);
        assert_eq!(list(&[]), [2]);
    }

    #[test]
    fn demands_preserve_indentation_empty_lines_and_game_text() {
        let rows = split(&text(b"\xa7YFirst\xa7!\n\n  Second".to_vec()).unwrap()).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].as_bytes(), b"\xa7YFirst\xa7!");
        assert!(rows[1].is_empty());
        assert_eq!(rows[2].as_bytes(), b"  Second");
    }
}
