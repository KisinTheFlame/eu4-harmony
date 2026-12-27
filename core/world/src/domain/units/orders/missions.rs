//! Mission targets belong to a single displayed army or fleet.
use super::*;
use eu4_harmony_core_native::{containers, game_heap, objects::Map};
pub(in crate::domain::units) mod regions;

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
    Circumnavigate,
    Suppress,
    Siege,
}
use Mission::*;

impl Command {
    pub fn matches_fleet_picker(&self, selection: &[MapUnitId], menu: Option<Mission>) -> bool {
        let Action::Target(kind, _) = self.action else { return false };
        let expected = if kind.exploration_type().is_some() { Explore } else { kind };
        (expected.selects_node() || expected.selects_region()) && menu == Some(expected) && self.targets.as_ref() == selection
    }
}

impl Mission {
    pub fn selects_node(self) -> bool {
        matches!(self, Trade | Privateer | Pirates)
    }

    pub fn selects_region(self) -> bool {
        matches!(self, Explore | Hunt | Blockade | Intercept)
    }

    pub fn fleet_type(self) -> Option<usize> {
        Some(match self {
            Fleet => 0,
            Trade => 1,
            Privateer => 2,
            Pirates => 3,
            Explore => 5,
            Hunt => 7,
            Blockade => 8,
            Intercept => 9,
            _ => return None,
        })
    }

    pub(super) fn available(self, m: &Memory, fleet: Unit) -> GResult<bool> {
        let Some(mode) = self.fleet_type() else { return Ok(false) };
        Ok(fleet.task(m)? != 0 && controls::AVAILABLE.target().call(m, [mode, fleet.addr(), 0])? as u8 != 0)
    }
}

const SUPPRESSION: usize = 0x1c7920;
static VISIBLE: CheckedCall<2> = CheckedCall::direct(0x142ecc5, "e8 76 b1 4e ff", "Missions shown for a fleet");
static REGIONS: CheckedCall<2> = CheckedCall::direct(0x147552c, "e8 ff 85 4a ff", "Fleet mission regions");
static EXPLORE: CheckedCall<4> = CheckedCall::direct(0x10c14f5, "e8 66 67 86 ff", "Exploration targets");
pub(super) fn points() -> Vec<Point> {
    vec![
        VISIBLE.point(),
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
    .into_iter()
    .chain(regions::points())
    .collect()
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
        if menu == Explore {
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

fn stop_order(m: &Memory, id: MapUnitId, task: i32, start: i32) -> GResult<Option<Command>> {
    if task == 0 || !movement::can_stop_fleet(m, id)? {
        return Ok(None);
    }
    let written = write("stop_unit_mission", Block::new().id("unit", id.id).word("reason", 54));
    Ok(Some(Command {
        created: None,
        transfer: Box::default(),
        action: Action::Target(Fleet, task),
        previous: start as u64,
        targets: Box::new([id]),
        areas: Box::default(),
        written: text(written.into_bytes())?,
    }))
}

pub(super) fn recheck_stop(m: &Memory, unit: Unit, id: MapUnitId) -> Option<Command> {
    if id.kind != MapUnitKind::Navy || unit.battle(m).ok()?.is_some() || movement::retreating(m, unit).ok()? || unit.mothballed(m).ok()? {
        return None;
    }
    let task = movement::task_kind(m, unit).ok()??;
    stop_order(m, id, task, unit.location(m).ok()??.id(m).ok()?).ok()?
}

pub(crate) fn choices(m: &Memory, u: Unit, id: MapUnitId, menu: Option<Mission>, areas: &[i32], out: &mut Vec<Choice>) -> GResult<()> {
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
    if menu == Fleet {
        let Some(task) = movement::task_kind(m, u)? else { return Ok(()) };
        let stop = stop_order(m, id, task, start)?;
        for mode in [Fleet, Trade, Privateer, Pirates, Explore, Hunt, Blockade, Intercept] {
            let Some(kind) = mode.fleet_type() else { continue };
            if VISIBLE.target().call(m, [kind, u.addr()])? as u8 == 0 {
                continue;
            }
            let enabled = mode.available(m, u)? && (mode != Fleet || stop.is_some());
            let tip = controls::mission_help(m, kind, u.addr())?;
            out.push(Choice {
                action: if mode == Fleet { Action::Target(Fleet, task) } else { Action::Pick(mode) },
                active: false,
                enabled,
                help: tip.main,
                delayed: tip.delayed,
                confirm: None,
                command: if enabled { stop.clone() } else { None },
            });
        }
        return Ok(());
    }
    let Some(map) = Map::current(m)? else { return Ok(()) };
    let mut add = |action, help, active, written: Option<String>| -> GResult<()> {
        let command = written
            .map(|s| -> GResult<_> {
                Ok(Command {
                    created: None,
                    transfer: Box::default(),
                    action,
                    previous: start as u64,
                    targets: Box::new([id]),
                    areas: areas.into(),
                    written: text(s.into_bytes())?,
                })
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
    if matches!(menu, Suppress | Siege) {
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
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_areas_keep_their_order() {
        let s = area_order("hunt", "areas", 12, &[15, 2]);
        assert!(s.contains("areas={ 15 2 }") && s.contains("reason=11"));
    }

    #[test]
    fn only_a_stoppable_mission_gets_a_preliminary_user_cancellation() {
        use eu4_harmony_core_native::test_image::Image;
        const FLEET: MapUnitId = MapUnitId { kind: MapUnitKind::Navy, id: (115 << 32) | 54 };
        extern "C" fn check(probe: usize) -> usize {
            usize::from((Memory { base: 0 }).u64(probe + 0x58) == Ok(FLEET.id))
        }
        let image = Image::new();
        image.function(0xd6cec0, check as *const ());
        let m = image.memory();
        assert!(stop_order(m, FLEET, 0, 12).unwrap().is_none());
        assert!(stop_order(m, MapUnitId { id: 99, ..FLEET }, 5, 12).unwrap().is_none());
        let command = stop_order(m, FLEET, 1, 12).unwrap().unwrap();
        assert_eq!(command.written.as_bytes(), b"stop_unit_mission={ unit={ id=115 type=54 } reason=54 }");
        assert_ne!(stop_order(m, FLEET, 2, 12).unwrap().unwrap(), command);
    }
}
