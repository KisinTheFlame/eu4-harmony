//! Query the selected unit through the same action methods as the unit panel.
//! The provider has no window. Its last word is only tested for presence by
//! the shared eligibility check. Never invoke the click methods on this object.
use super::*;
use Action::*;
pub(super) const SETTINGS_CLASS: usize = 0x1c4e538;
pub(super) fn allow_attach(m: &Memory, u: Unit) -> GResult<bool> {
    let provider = [m.at(tooltips::UNIT_PROVIDER), u.addr(), 1];
    let mut source = [m.at(0x1d888a0usize), provider.as_ptr() as usize, 0];
    let raw = source.as_mut_ptr() as usize;
    Ok(m.call(m.vslot(raw, 0x30)?, &[raw])? as u8 != 0)
}
use crate::domain::development::DLC_CONDOTTIERI;
static WAITING: CheckedCall<1> = CheckedCall::direct(0x1454914, "e8 17 ad 4b ff", "Fleet waiting for repairs before exploration");
static OBSOLETE: CheckedCall<3> = CheckedCall::direct(0x14542ab, "e8 f0 15 ef fe", "Check for obsolete ships");
pub(super) static AVAILABLE: CheckedCall<3> = CheckedCall::direct(0x1451fa1, "e8 4a 7f 4c ff", "Fleet mission eligibility");
static MISSION_HELP: CheckedCall<3> = CheckedCall::direct(0x14543d4, "e8 67 5e 4c ff", "Fleet mission help");
static REPAIR: CheckedCall<2> = CheckedCall::direct(0x14522c4, "e8 e7 08 4c ff", "Repair threshold");
static AGGRESSION: CheckedCall<2> = CheckedCall::direct(0x14522ff, "e8 3c 09 4c ff", "Fleet aggressiveness");
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1453bcb, "c7 45 c0 01 00 00 01", "Unit tooltip flags"),
        WAITING.point(),
        OBSOLETE.point(),
        AVAILABLE.point(),
        MISSION_HELP.point(),
        REPAIR.point(),
        AGGRESSION.point(),
        Point::keep(0x147a360, "48 8d 05 f9 ec 90 00", "Raid action").uses(&[0x1d89060]),
        Point::keep(0x1481a42, "48 8d 05 67 a1 89 00", "Raid command").uses(&[0x1d1bbb0]),
        Point::keep(0x1481a33, "c7 40 44 b5 33 00 00", "Raid command token").uses(&[0x33b5]),
        Point::keep(0x147a36e, "48 8d 05 3b ed 90 00", "Mothball action").uses(&[0x1d890b0]),
        Point::keep(0x147a379, "48 8d 05 c0 e9 90 00", "Consolidate action").uses(&[0x1d88d40]),
        Point::keep(0x147a388, "48 8d 05 51 ea 90 00", "Upgrade action").uses(&[0x1d88de0]),
        Point::keep(0x147a393, "48 8d 05 16 e8 90 00", "HomeAtWar action").uses(&[0x1d88bb0]),
        Point::keep(0x148626a, "48 8d 05 5f 66 89 00", "HomeAtWar command").uses(&[0x1d1c8d0]),
        Point::keep(0x148625b, "c7 40 44 b4 2f 00 00", "HomeAtWar command token").uses(&[0x2fb4]),
        Point::keep(0x147a39e, "48 8d 05 fb e8 90 00", "AutoTransport action").uses(&[0x1d88ca0]),
        Point::keep(0x147a3a9, "48 8d 05 a0 e8 90 00", "ForeignArmies action").uses(&[0x1d88c50]),
        Point::keep(0x1486af5, "48 8d 05 24 5f 89 00", "ForeignArmies command").uses(&[0x1d1ca20]),
        Point::keep(0x1486ae6, "c7 40 44 75 30 00 00", "ForeignArmies command token").uses(&[0x3075]),
        Point::keep(0x147a3b7, "48 8d 05 32 ee 90 00", "DetachSpecial action").uses(&[0x1d891f0]),
        Point::keep(0x147a3c5, "48 8d 05 84 ed 90 00", "March action").uses(&[0x1d89150]),
        Point::keep(0x147a3d3, "48 8d 05 f6 ea 90 00", "Scorch action").uses(&[0x1d88ed0]),
        Point::keep(0x147a3e1, "48 8d 05 98 ea 90 00", "Attack action").uses(&[0x1d88e80]),
        Point::keep(0x147a3ef, "48 8d 05 ca e6 90 00", "Burn action").uses(&[0x1d88ac0]),
        Point::keep(0x147a3fd, "48 8d 05 6c e6 90 00", "Seize action").uses(&[0x1d88a70]),
        Point::keep(0x147a40b, "48 8d 05 8e ed 90 00", "Rebel action").uses(&[0x1d891a0]),
        Point::keep(0x147a419, "48 8d 05 20 ee 90 00", "Carpet action").uses(&[0x1d89240]),
        Point::keep(0x147a427, "48 8d 05 32 e7 90 00", "LandExplore action").uses(&[0x1d88b60]),
        Point::keep(0x14858d6, "48 8d 05 53 6d 89 00", "LandExplore command").uses(&[0x1d1c630]),
        Point::keep(0x14858c7, "c7 40 44 56 31 00 00", "LandExplore command token").uses(&[0x3156]),
        Point::keep(0x147a435, "48 8d 05 d4 e6 90 00", "SupplyDepot action").uses(&[0x1d88b10]),
        Point::keep(0x1485bc4, "48 8d 0d 2d 63 89 00", "SupplyDepot command").uses(&[0x1d1bef8]),
        Point::keep(0x1485bec, "c7 43 44 f3 36 00 00", "SupplyDepot command token").uses(&[0x36f3]),
        Point::keep(0x147a443, "48 8d 05 b6 e7 90 00", "RefillGarrison action").uses(&[0x1d88c00]),
        Point::keep(0x14860e4, "48 8d 0d f5 63 89 00", "RefillGarrison command").uses(&[0x1d1c4e0]),
        Point::keep(0x148610c, "c7 43 44 f7 36 00 00", "RefillGarrison command token").uses(&[0x36f7]),
        Point::keep(0x147a451, "48 8d 05 88 ee 90 00", "Drill action").uses(&[0x1d892e0]),
        Point::keep(0x147a45f, "48 8d 05 3a e4 90 00", "AllowAttach action").uses(&[0x1d888a0]),
        Point::keep(0x1486e2a, "48 8d 05 f7 59 89 00", "AllowAttach command").uses(&[0x1d1c828]),
        Point::keep(0x1486e1b, "c7 40 44 45 2f 00 00", "AllowAttach command token").uses(&[0x2f45]),
        Point::keep(0x147a482, "48 8d 05 67 e4 90 00", "GotoSiege action").uses(&[0x1d888f0]),
        Point::keep(0x145302a, "48 8d 0d 3f 9b 8c 00", "DetachObsolete command").uses(&[0x1d1cb70]),
        Point::keep(0x1453060, "c7 47 44 66 2a 00 00", "DetachObsolete command token").uses(&[0x2a66]),
        Point::keep(0x14532fa, "48 8d 0d 47 8d 8c 00", "Evade command").uses(&[0x1d1c048]),
        Point::keep(0x145331b, "c7 43 44 e9 33 00 00", "Evade command token").uses(&[0x33e9]),
        Point::keep(0x14536db, "48 8d 0d 6e 87 8c 00", "Settings command").uses(&[0x1d1be50]),
        Point::keep(0x145370a, "c7 46 44 18 34 00 00", "Settings command token").uses(&[0x3418]),
        Point::keep(0x147d85c, "ff 50 10 48 85", "Check for a selection context").uses(&[0x10]),
        Point::keep(0x147d893, "ff 50 10 48 8b 05 db 25 ec 00 80 b8 66 1e 00 00", "Load the application after the context check").uses(&[0x10]),
        Point::keep(0x147d97d, "ff 50 40", "Unit action title").uses(&[0x40]),
        Point::keep(0x147d9c6, "ff 50 48", "Unit action description").uses(&[0x48]),
        Point::keep(0x147da20, "48 ff 60 38", "Append unit action conditions").uses(&[0x38]),
        Point::keep(0x1486e83, "ff 50 20", "Unit action visibility").uses(&[0x20]),
        Point::keep(0x148826c, "ff 50 30", "Unit action state").uses(&[0x30]),
        Point::keep(0x147a49b, "c6 41 30 00", "Consolidation option").uses(&[0x30]),
        Point::keep(0x1486e34, "48 89 72 50", "Command unit").uses(&[0x50]),
        Point::keep(0x1486e3c, "48 89 42 58", "Command unit identity").uses(&[0x58]),
        Point::keep(0x14858ec, "41 89 50 60", "Exploration origin").uses(&[0x60]),
        Point::keep(0x14858f3, "41 c7 40 64 01 00 00 00", "Exploration type").uses(&[0x64]),
        Point::keep(0x14858fb, "41 c6 40 68 36", "Exploration reason").uses(&[0x68]),
        Point::keep(0x1452037, "48 8d 0d fe de ee 00", "Evade mission switch").uses(&[DLC_CONDOTTIERI]),
        Point::keep(0x145229c, "48 8d b8 58 02 00 00", "Fleet mission settings").uses(&[Unit::FLEET_SETTINGS]),
        Point::keep(0x1452330, "83 7f 10 04", "Fleet repair threshold").uses(&[0x10]),
        Point::keep(0x1452378, "83 7f 14 01", "Fleet aggressiveness").uses(&[0x14]),
        Point::keep(0x1453739, "48 8d 05 f8 ad 7f 00", "Mission settings in a fleet order").uses(&[SETTINGS_CLASS]),
        Point::keep(0x1453752, "89 5e 70 89 7e 74", "Fleet repair and aggressiveness order").uses(&[0x70, 0x74]),
    ]
}

#[repr(C)]
struct Order {
    class: usize,
    marker: u64,
    flags: u64,
    name: [usize; 4],
    stamp: i32,
    zero: [u8; 8],
    token: u32,
    sender: u64,
    unit: usize,
    id: u64,
    options: [u64; 3],
}

fn order(m: &Memory, u: Unit, id: MapUnitId, action: Action, active: bool) -> GResult<Option<Command>> {
    let (class, token): (usize, u32) = match action {
        Raid => (0x1d1bbb0, 0x33b5),
        HomeAtWar => (0x1d1c8d0, 0x2fb4),
        ForeignArmies => (0x1d1ca20, 0x3075),
        LandExplore => (0x1d1c630, 0x3156),
        SupplyDepot => (0x1d1bef8, 0x36f3),
        RefillGarrison => (0x1d1c4e0, 0x36f7),
        AllowAttach => (0x1d1c828, 0x2f45),
        DetachObsolete => (0x1d1cb70, 0x2a66),
        Evade => (0x1d1c048, 0x33e9),
        Adjust { .. } => (0x1d1be50, 0x3418),

        _ => return Ok(None),
    };
    let mut options = [0; 3];
    match action {
        LandExplore => {
            let Some(p) = u.location(m)? else { return Ok(None) };
            options = [(1u64 << 32) | u64::from(p.id(m)? as u32), 54, 0];
        }
        Adjust { repair, aggression, .. } => options = [m.at(SETTINGS_CLASS) as u64, 0x165, (aggression as u64) << 32 | repair as u64],
        _ => {}
    }
    let mut order = Order {
        class: m.at(class),
        marker: 0x165,
        flags: 0,
        name: game_string::empty(),
        stamp: -1,
        zero: [0; 8],
        token,
        sender: 0xffff,
        unit: u.addr(),
        id: id.id,
        options,
    };
    let written = crate::commands::text(m, std::ptr::from_mut(&mut order) as usize).map_err(|e| e.message)?;
    Ok(Some(Command {
        created: None,
        transfer: Box::default(),
        areas: Box::default(),
        targets: Box::new([id]),
        action,
        previous: active as u64,
        written: text(written.into_bytes())?,
    }))
}
pub(super) fn choices(m: &Memory, owner: Country, u: Unit, id: MapUnitId, entries: &mut Vec<Choice>) -> GResult<()> {
    let provider = [m.at(tooltips::UNIT_PROVIDER), u.addr(), 1];
    let naval = id.kind == MapUnitKind::Navy;
    for (action, class) in [
        (Raid, 0x1d89060usize),
        (Mothball, 0x1d890b0),
        (Consolidate { keep: false }, 0x1d88d40),
        (Upgrade, 0x1d88de0),
        (HomeAtWar, 0x1d88bb0),
        (AutoTransport, 0x1d88ca0),
        (ForeignArmies, 0x1d88c50),
        (DetachSpecial, 0x1d891f0),
        (March, 0x1d89150),
        (Scorch, 0x1d88ed0),
        (Attack, 0x1d88e80),
        (Burn, 0x1d88ac0),
        (Seize, 0x1d88a70),
        (Rebel, 0x1d891a0),
        (Carpet, 0x1d89240),
        (LandExplore, 0x1d88b60),
        (SupplyDepot, 0x1d88b10),
        (RefillGarrison, 0x1d88c00),
        (Drill, 0x1d892e0),
        (AllowAttach, 0x1d888a0),
        (GotoSiege, 0x1d888f0),
    ] {
        let existing = entries.iter().position(|v| v.action == action);
        if naval && matches!(action, March | DetachSpecial | Rebel | Carpet) {
            continue;
        }
        let mut source = [m.at(class), provider.as_ptr() as usize, 0];
        let raw = source.as_mut_ptr() as usize;
        if m.call(m.vslot(raw, 0x20)?, &[raw])? as u8 == 0 {
            if let Some(index) = existing {
                entries.remove(index);
            }
            continue;
        }
        let active = m.call(m.vslot(raw, 0x30)?, &[raw])? as u8 != 0;
        let help = text(game_string::written(m, |out| m.call(m.vslot(raw, 0x40)?, &[raw, out]))?.1)?;
        let enabled = m.call(m.vslot(raw, 0x38)?, &[raw, 0])? as u8 != 0;
        let (_, delayed) = game_string::written(m, |out| {
            m.call(m.vslot(raw, 0x48)?, &[raw, out])?;
            m.call(m.vslot(raw, 0x38)?, &[raw, out])
        })?;
        let delayed = text(delayed)?;
        if let Some(index) = existing {
            let old = &mut entries[index];
            old.help = help;
            old.delayed = delayed;
            old.active = active;
            old.enabled = enabled && old.command.is_some();
            if !enabled {
                old.command = None;
                old.confirm = None;
            }
        } else {
            let command = if enabled { order(m, u, id, action, active)? } else { None };
            entries.push(Choice { action, active, enabled, help, delayed, command, confirm: None });
        }
    }
    for (action, key) in [(Next, c"NEXT_UNIT"), (Previous, c"PREV_UNIT")] {
        entries.push(Choice {
            action,
            active: false,
            enabled: true,
            help: text(tooltips::localized(m, key)?)?,
            delayed: GameText::empty(),
            command: None,
            confirm: None,
        });
    }
    if naval {
        fleet(m, owner, u, id, entries)?;
    }
    Ok(())
}

pub(super) fn mission_help(m: &Memory, mode: usize, at: usize) -> GResult<Tip> {
    super::super::display::native_tip(m, |first| MISSION_HELP.target().call(m, [mode, at, first]))
}

fn fleet(m: &Memory, owner: Country, u: Unit, id: MapUnitId, entries: &mut Vec<Choice>) -> GResult<()> {
    let at = u.addr();
    let (ok, mut reason) = game_string::written(m, |out| OBSOLETE.target().call(m, [owner.addr(), at, out]))?;
    let enabled = ok as u8 != 0;
    if enabled {
        reason = tooltips::localized(m, c"DETACH_OBSOLETE_SHIPS")?;
    }
    entries.push(Choice {
        action: DetachObsolete,
        active: false,
        enabled,
        help: text(tooltips::localized(m, c"DETACH_OBSOLETE_SHIPS_TITLE")?)?,
        delayed: text(reason)?,
        command: if enabled { order(m, u, id, DetachObsolete, false)? } else { None },
        confirm: None,
    });
    let task = movement::task_kind(m, u)?;
    for (action, mode, key) in [(Patrol, 4, c"UNIT_DISABLE_PATROL_NEW"), (Evade, 6, c"STOP_EVADE_MISSION")] {
        if action == Evade && movement::SETTING.call(m, [m.at(DLC_CONDOTTIERI)])? as u8 == 0 {
            continue;
        }
        let active = task == Some(mode);
        let enabled = active || AVAILABLE.target().call(m, [mode as usize, at, 0])? as u8 != 0;
        let tip = if active { Tip::from(text(tooltips::localized(m, key)?)?) } else { mission_help(m, mode as usize, at)? };
        let command = if !enabled {
            None
        } else if !active && action == Evade {
            order(m, u, id, action, false)?
        } else {
            let unit = Block::new().id("unit", id.id);
            let written = if active { write("stop_unit_mission", unit.word("reason", 54)) } else { write("patrol", unit) };
            Some(Command {
                created: None,
                transfer: Box::default(),
                action,
                areas: Box::default(),
                targets: Box::new([id]),
                previous: active as u64,
                written: text(written.into_bytes())?,
            })
        };
        entries.push(Choice { action, active, enabled, help: tip.main, delayed: tip.delayed, command, confirm: None });
    }
    let settings = at + Unit::FLEET_SETTINGS;
    let repair = m.i32(settings + 0x10)?;
    let aggression = m.i32(settings + 0x14)?;
    let mut settings_help = Vec::new();
    let aggression_desc = match aggression {
        0 => c"MISSION_SETTINGS_AGGRESSIVENESS_DESC_CAUTIOUS",
        1 => c"MISSION_SETTINGS_AGGRESSIVENESS_DESC_BOLD",
        _ => c"MISSION_SETTINGS_AGGRESSIVENESS_DESC",
    };
    for (action, format, key, label) in
        [(Repair, &REPAIR, c"MISSION_SETTINGS_REPAIR_DESC", c"REPAIR_THRESHOLD"), (Aggression, &AGGRESSION, aggression_desc, c"AGGRESSIVENESS")]
    {
        let help = text(game_string::written(m, |out| format.target().call(m, [settings, out]))?.1)?;
        settings_help.extend(b"\n\xa7Y");
        settings_help.extend(tooltips::localized(m, label)?);
        settings_help.extend(b"\xa7! ");
        settings_help.extend(help.as_bytes());
        entries.push(Choice { action, active: false, enabled: true, help, delayed: text(tooltips::localized(m, key)?)?, command: None, confirm: None });
    }
    for (index, (r, a)) in [(repair + 1, aggression), (repair - 1, aggression), (repair, aggression + 1), (repair, aggression - 1)].into_iter().enumerate() {
        let action = Adjust { index, repair: r, aggression: a };
        let enabled = (0..=4).contains(&r) && (0..=1).contains(&a);
        let command = if enabled { order(m, u, id, action, false)? } else { None };
        entries.push(Choice { action, enabled, active: false, command, help: GameText::empty(), delayed: GameText::empty(), confirm: None });
    }
    settings_help.push(b'\n');
    settings_help.extend(tooltips::localized(m, c"MISSION_SETTINGS_DESC")?);
    let title = [b"\xa7Y".as_slice(), &tooltips::localized(m, c"MISSION_SETTINGS")?, b"\xa7!"].concat();
    let mission = u.task(m)?;
    let mut current = Vec::new();
    if mission != 0 && task.is_some_and(|kind| kind != 0) {
        let fleet = m.call(m.vslot(at, 0x70)?, &[at])?;
        current = game_string::written(m, |out| {
            let label = game_string::localized(m, c"CURRENT_MISSION".as_ptr() as usize)?;
            game_string::append_checked(m, out, &[b"\xa7Y".as_slice(), &label, b"\xa7!\n"].concat())?;
            m.call(m.vslot(mission, 0x98)?, &[mission, fleet, out])
        })?
        .1;
        if task == Some(5) && WAITING.target().call(m, [fleet])? as u8 != 0 {
            if let Some(location) = u.location(m)? {
                if location.owner(m)?.valid() && location.port(m)? != 0 {
                    current.extend(game_string::read(m, m.at(crate::domain::internal::missionaries::PROGRESS_SEPARATOR))?);
                    current.extend(tooltips::localized(m, c"WAITING_FOR_SAILORS_BEFORE_EXPLORATION")?);
                }
            }
        }
    }
    for (action, main, delayed) in [(FleetMenu, tooltips::localized(m, c"SELECT_EXPLORE_MISSION")?, current), (Settings, title, settings_help)] {
        entries.push(Choice { action, enabled: true, active: false, command: None, help: text(main)?, delayed: text(delayed)?, confirm: None });
    }
    Ok(())
}
#[test]
fn unit_order_layout() {
    assert_eq!(std::mem::offset_of!(Order, unit), 0x50);
    assert_eq!(std::mem::offset_of!(Order, options), 0x60);
}
