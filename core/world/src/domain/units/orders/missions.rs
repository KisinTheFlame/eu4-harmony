//! Mission targets belong to a single displayed army or fleet.
use super::*;
use eu4_harmony_core_native::{containers, game_heap, objects::Map};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Mission {
    Templates(MapUnitId),
    Retreat,
    Fleet,
    Trade,
    Privateer,
    Pirates,
    Hunt,
    Blockade,
    Intercept,
    Explore,
    Coast,
    Suppress,
    Siege,
}
use Mission::*;

const SUPPRESSION: usize = 0x1c7920;
static REGIONS: CheckedCall<2> = CheckedCall::direct(0x147552c, "e8 ff 85 4a ff", "Fleet mission regions");
static EXPLORE: CheckedCall<4> = CheckedCall::direct(0x10c14f5, "e8 66 67 86 ff", "Exploration targets");
pub(super) fn points() -> Vec<Point> {
    vec![
        REGIONS.point(),
        EXPLORE.point(),
        Point::keep(SUPPRESSION, "c7 43 44 a1 2a 00 00", "Rebel suppression order"),
        Point::keep(0x1cc41f, "41 8b 47 10", "Area index").uses(&[0x10]),
        Point::keep(0x1cc55e, "4d 8d 4f 68", "Area display name").uses(&[0x68]),
        Point::keep(0x1c6a29, "48 8b 80 08 05 00 00", "Area definitions").uses(&[0x508]),
        Point::keep(0x1cc4b3, "c7 43 44 cf 3a 00 00", "Autonomous siege").uses(&[0x3acf]),
        Point::keep(0xd6667d, "ba 83 33 00 00", "Mission area array").uses(&[0x3383]),
        Point::keep(0x1c795e, "c6 43 78 0b", "Mission order reason").uses(&[11]),
        Point::keep(0xd6de5b, "4c 8b 80 f0 04 00 00", "Map regions").uses(&[0x4f0]),
        Point::keep(0x927f3d, "48 83 c2 30", "Region name").uses(&[0x30]),
        Point::keep(0x10c2846, "c7 40 44 56 31 00 00", "Exploration order").uses(&[0x3156]),
        Point::keep(0xd67a5c, "ba be 2d 00 00", "Exploration type").uses(&[0x2dbe]),
        Point::keep(0xd67aa5, "ba 43 28 00 00", "Exploration region").uses(&[0x2843]),
    ]
}
fn token(m: &Memory, n: u32) -> GResult<String> {
    crate::commands::type_name(m, n).ok_or_else(|| format!("missing mission token {n}").into())
}
fn destinations(m: &Memory, u: Unit, c: Country, menu: Mission) -> GResult<Vec<(Mission, i32)>> {
    let mut first = [0usize; 3];
    let mut second = [0usize; 3];
    let result = (|| -> GResult<_> {
        let mut out = vec![];
        let a = first.as_mut_ptr() as usize;
        if matches!(menu, Explore | Coast) {
            EXPLORE.target().call(m, [c.addr(), u.addr(), a, second.as_mut_ptr() as usize])?;
        } else {
            REGIONS.target().call(m, [u.addr(), a])?;
        }
        for (v, kind) in [(&first, if menu == Explore { Coast } else { menu }), (&second, Explore)] {
            for ptr in containers::entries(m, v.as_ptr() as usize, 4, 4096)? {
                out.push((kind, m.i32(ptr)?));
            }
        }
        Ok(out)
    })();
    let one = game_heap::free_vector(m, first);
    let two = game_heap::free_vector(m, second);
    one?;
    two?;
    result
}
fn area_order(order: &str, field: &str, id: u64, areas: &[i32]) -> String {
    write(order, Block::new().id("unit", id).block(field, areas.iter().fold(Block::new(), |b, v| b.value(*v))).word("reason", 11))
}
pub(crate) fn choices(m: &Memory, ctx: &World, u: Unit, id: MapUnitId, menu: Option<Mission>, areas: &[i32], out: &mut Vec<Choice>) -> GResult<()> {
    let Some(menu) = menu else { return Ok(()) };
    if matches!(menu, Templates(_)) {
        return Ok(());
    }
    if matches!(menu, Suppress | Siege) != (id.kind == MapUnitKind::Army) || areas.len() > MAX_SELECTED {
        return Ok(());
    }
    if u.battle(m)?.is_some() || movement::retreating(m, u)? || (id.kind == MapUnitKind::Navy && u.mothballed(m)?) {
        return Ok(());
    }
    let Some(location) = u.location(m)? else { return Ok(()) };
    let start = location.id(m)?;
    let player = u.owner(m)?;
    let country = crate::country(m, ctx, player)?;
    let Some(map) = Map::current(m)? else { return Ok(()) };
    let mut add = |action, help, active, written: Option<String>| -> GResult<()> {
        let command = written
            .map(|s| -> GResult<_> {
                Ok(Command { created: None, action, previous: start as u64, targets: Box::new([id]), areas: areas.into(), written: text(s.into_bytes())? })
            })
            .transpose()?;
        out.push(Choice {
            confirm: None,
            action,
            active,
            enabled: !matches!(action, Action::Apply(_)) || command.is_some(),
            help: text(help)?,
            delayed: GameText::empty(),
            command,
        });
        Ok(())
    };
    match menu {
        Retreat => {}
        Fleet => {
            if u.task(m)? != 0 {
                let written = write("stop_unit_mission", Block::new().id("unit", id.id).word("reason", 54));
                add(Action::Target(Fleet, 0), game_string::localized(m, c"STOP_MISSION".as_ptr() as usize)?, false, Some(written))?;
            }
            for (mode, key) in [
                (Trade, c"SELECT_TRADENODE_PATROL"),
                (Privateer, c"START_PRIVATEER_MISSION"),
                (Pirates, c"START_PIRATEHUNT_MISSION"),
                (Explore, c"EXPLORE_MISSION_TT"),
                (Hunt, c"START_HUNT_MISSION"),
                (Blockade, c"BLOCKADE"),
                (Intercept, c"START_INTERCEPT_MISSION"),
            ] {
                add(Action::Pick(mode), game_string::localized(m, key.as_ptr() as usize)?, false, None)?;
            }
        }
        Suppress | Siege => {
            let mut known = std::collections::BTreeSet::new();
            let mut rows = vec![];
            for a in containers::pointers(m, map.addr() + 0x508, 4096)?.into_iter().filter(|&a| a != 0) {
                let index = m.i32(a + 0x10)?;
                if index >= 0 && known.insert(index) {
                    rows.push((game_string::read(m, a + 0x68)?, index))
                }
            }
            rows.sort();
            for (name, i) in rows {
                add(Action::Area(i), name, areas.contains(&i), None)?;
            }
            let key = if menu == Suppress { c"UNIT_ENABLE_REBEL_HUNT" } else { c"MANAGE_CARPET_SIEGE" };
            let current = movement::current_mission(m, u)?;
            let stopping = areas.is_empty()
                && matches!((menu, current), (Suppress, Some(movement::ArmyMissionKind::RebelHunt)) | (Siege, Some(movement::ArmyMissionKind::CarpetSiege)));
            if stopping {
                return add(Action::Stop(menu), game_string::localized(m, c"STOP_MISSION".as_ptr() as usize)?, true, Some(String::new()));
            }
            let written = if !areas.is_empty() && areas.iter().all(|i| known.remove(i)) {
                let n = if menu == Suppress { m.u32(m.at(SUPPRESSION) + 3)? } else { 0x3acf };
                Some(area_order(&token(m, n)?, &token(m, 0x3383)?, id.id, areas))
            } else {
                None
            };
            add(Action::Apply(menu), game_string::localized(m, key.as_ptr() as usize)?, false, written)?;
        }
        Trade | Privateer | Pirates => {
            let cmd = match menu {
                Trade => "trade_mission",
                Privateer => "privateer_mission",
                _ => "pirate_hunt",
            };
            let context = crate::Ctx { world: ctx.world, date: ctx.date, countries: ctx.countries, player, country };
            for (i, node) in crate::domain::foreign::trade::trade_nodes(m, &context)?.into_iter().enumerate() {
                let Some(def) = node.definition(m)? else { continue };
                let key = std::ffi::CString::new(def.key().read(m)?).map_err(|e| e.to_string())?;
                let index = i as i32 + 1;
                let written = write(cmd, Block::new().id("unit", id.id).word("index", index).word("start", start).word("replace", "yes"));
                add(Action::Target(menu, index), game_string::localized(m, key.as_ptr() as usize)?, false, Some(written))?;
            }
        }
        _ => {
            let regions = containers::pointers(m, map.addr() + 0x4f0, 4096)?;
            for (kind, index) in destinations(m, u, country, if menu == Coast { Explore } else { menu })? {
                let Some(&region) = regions.get(index as usize).filter(|&&r| r != 0) else { continue };
                let mut name = game_string::read(m, region + 0x30)?;
                let written = if matches!(kind, Coast | Explore) {
                    let mode = if kind == Coast { 3 } else { 2 };
                    let mut title = game_string::localized(m, if mode == 3 { c"COAST" } else { c"SEA" }.as_ptr() as usize)?;
                    title.push(b' ');
                    title.append(&mut name);
                    name = title;
                    write(&token(m, 0x3156)?, Block::new().id("unit", id.id).word(&token(m, 0x2dbe)?, mode).word(&token(m, 0x2843)?, index).word("reason", 54))
                } else {
                    let mode = match kind {
                        Hunt => 7,
                        Blockade => 8,
                        _ => 9,
                    };
                    write("naval_region_mission", Block::new().word("type", mode).id("unit", id.id).word("region", index))
                };
                add(Action::Target(kind, index), name, false, Some(written))?;
            }
        }
    }
    Ok(())
}
#[test]
fn selected_areas_keep_their_order() {
    let s = area_order("hunt", "areas", 12, &[15, 2]);
    assert!(s.contains("areas={ 15 2 }") && s.contains("reason=11"));
}
