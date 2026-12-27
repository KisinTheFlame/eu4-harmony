//! The world reads in 0xd423b0 and the mission commands in 0xd5a520.
//! The confirmation window and keyboard belong to the interface.
use super::*;
use crate::commands::{CHECK, DESTROY};
use eu4_harmony_core_native::objects::campaign::classes::POINTER_ARRAY as ARMY_ARRAY;

const TASK_KIND: usize = 0x50;
pub(crate) const HUNT_SETTING: usize = 0x233ff98;
const DRILL_VTABLE: usize = 0x1d1c780;
const HUNT_VTABLE: usize = 0x1d1ccc0;
const SIEGE_VTABLE: usize = 0x1d1bda8;
pub(super) const LOAD: GameFunction<3> = GameFunction::at(0xd42090);
/// (army, optional reason text, optional reason code).
pub const MAY_DRILL: GameFunction<3> = GameFunction::at(0xd40ce0);
const CHECK_DRILL: GameFunction<1> = GameFunction::at(0xd674b0);
const CHECK_HUNT: GameFunction<1> = GameFunction::at(0xd66bd0);
const CHECK_SIEGE: GameFunction<1> = GameFunction::at(0xd6cec0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::ARMY, 0x38, 0xd423b0, "army mission confirmation"),
        Point::method(classes::FLEET, 0x38, 0xd423b0, "fleet mission confirmation"),
        Point::keep(0xd4246busize, "48 8b 8e f8 01 00 00 48 85 c9 0f 84 c7 00 00 00 48 8b 01 ff 50 50 83 f8 0f", "drilling task").uses(&[Unit::TASK, TASK_KIND, 0xf]),
        Point::keep(0xd4249busize, "e8 40 e8 ff ff", "check drilling eligibility"),
        Point::keep(MAY_DRILL, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 d9 48 81 ec e0 00 00 00", "may drill"),
        Point::keep(0xd42556usize, "80 3d 3b da 5f 01 00", "rebel hunt confirmation setting").uses(&[HUNT_SETTING]),
        Point::keep(0xd425a6usize, "ff 50 50 83 f8 0d", "rebel hunt task").uses(&[TASK_KIND, 0xd]),
        Point::keep(0xd42673usize, "ff 50 50 83 f8 0e", "carpet siege task").uses(&[TASK_KIND, 0xe]),
        Point::keep(0xd42442usize, "4c 8d 3d ff 5e ef 00 4c 89 7d f7 33 ff 48 89 7d ff 48 89 7d 07", "initialize attached army array").uses(&[ARMY_ARRAY]),
        Point::keep(0xd42744usize, "e8 47 f9 ff ff", "collect attached drilling armies"),
        Point::keep(LOAD, "48 89 5c 24 18 48 89 6c 24 20 56 57 41 57 48 83 ec 20", "drilling armies that would board"),
        Point::keep(0xd421b6usize, "8b 45 14 8b 75 10", "army array count and capacity").uses(&[0x14, 0x10]),
        Point::keep(0xd42210usize, "48 8b 45 08 48 89 3c c8 48 ff c1 48 3b ca 7c f0 44 89 75 14", "append an army pointer").uses(&[8, 0x14]),
        Point::keep(0xd5a581usize, "48 8b 80 18 0d 00 00", "country unit list in mission cancellation").uses(&[Country::UNITS]),
        Point::keep(0xd5a5beusize, "ff 50 50 83 f8 0f 0f 85 f1 00 00 00 49 8b 37 8d 48 59 e8 ff 8c cd 00", "allocate drilling command (0x68 bytes)"),
        Point::keep(0xd5a6ceusize, "ff 50 50 83 f8 0d 0f 85 14 01 00 00 49 8b 37 8d 48 73 e8 ef 8b cd 00", "allocate rebel hunt command (0x80 bytes)"),
        Point::keep(0xd5a801usize, "ff 50 50 83 f8 0e 0f 85 2d 01 00 00 49 8b 37 8d 48 62 e8 bc 8a cd 00", "allocate carpet siege command (0x70 bytes)"),
        Point::keep(0xd5a60cusize, "c7 40 44 0a 37 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 5e 21 fc 00 48 89 03 48 89 7b 50 48 8b 47 20 48 89 43 58 c6 43 60 35", "stop drilling").uses(&[0x370a, DRILL_VTABLE, COMMAND_UNIT, Unit::ID, COMMAND_ID, 0x60, 0x35]),
        Point::keep(0xd5a71cusize, "c7 40 44 a1 2a 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 8e 25 fc 00 48 89 03 48 89 7b 50 48 8b 47 20 48 89 43 58 48 8d 05 f0 fe ed 00 48 89 43 60 4c 89 6b 68 4c 89 6b 70 c6 43 78 35", "stop rebel hunting with an empty province array").uses(&[0x2aa1, HUNT_VTABLE, COMMAND_UNIT, Unit::ID, COMMAND_ID, classes::PROVINCE_ARRAY, 0x60, 0x68, 0x70, 0x78, 0x35]),
        Point::keep(0xd5a854usize, "c7 40 44 d7 3b 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 3e 15 fc 00 48 89 03 48 89 7b 50 48 8b 47 20 48 89 43 58 49 8b c5 48 89 43 64 c6 43 60 35", "stop carpet siege").uses(&[0x3bd7, SIEGE_VTABLE, COMMAND_UNIT, Unit::ID, COMMAND_ID, 0x64, 0x60, 0x35]),
        Point::method(DRILL_VTABLE, DESTROY, 0x99880, "destroy drilling command"),
        Point::method(HUNT_VTABLE, DESTROY, 0xd661d0, "destroy rebel hunt command"),
        Point::method(SIEGE_VTABLE, DESTROY, 0x1c5640, "destroy carpet siege command"),
        Point::method(DRILL_VTABLE, CHECK, CHECK_DRILL.rva(), "drilling check method"),
        Point::method(HUNT_VTABLE, CHECK, CHECK_HUNT.rva(), "rebel hunt check method"),
        Point::method(SIEGE_VTABLE, CHECK, CHECK_SIEGE.rva(), "carpet siege check method"),
        Point::keep(CHECK_DRILL, "40 53 48 83 ec 20 4c 8b d9 48 83 c1 58 e8 6e 82 76 00", "check drilling"),
        Point::keep(CHECK_HUNT, "48 83 ec 28 4c 8b d9 48 83 c1 58 e8 50 8b 76 00", "check rebel hunt"),
        Point::keep(CHECK_SIEGE, "40 53 48 83 ec 20 4c 8b d9 48 83 c1 58 e8 5e 28 76 00", "check mission cancellation").uses(&[COMMAND_ID]),
        Point::keep(0x142fa06, "48 89 43 58", "Fleet identity for mission cancellation").uses(&[COMMAND_ID]),
        Point::keep(0x142fa1a, "c6 43 60 36", "Cancel the current fleet mission on user demand").uses(&[0x60, 54]),
        Point::keep(0x142fa23, "e8 98 d4 93 ff", "Check cancellation before choosing a naval mission"),
    ]
}

// The check resolves the ID at +0x58 into scratch space at +0x50. It
// neither dispatches on the command nor retains it after the call.
pub(crate) fn can_stop_fleet(m: &Memory, id: MapUnitId) -> GResult<bool> {
    if id.kind != MapUnitKind::Navy {
        return Ok(false);
    }
    let mut probe = [0u64; 0x70 / 8];
    probe[COMMAND_ID / 8] = id.id;
    Ok(CHECK_SIEGE.call(m, [probe.as_mut_ptr() as usize])? as u8 != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmyMissionKind {
    Drilling,
    RebelHunt,
    CarpetSiege,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MissionCancelKind {
    Drilling,
    RebelHunt,
    CarpetSiege,
    DrillingLoad,
}

impl MissionCancelKind {
    pub fn mission(self) -> ArmyMissionKind {
        match self {
            Self::Drilling | Self::DrillingLoad => ArmyMissionKind::Drilling,
            Self::RebelHunt => ArmyMissionKind::RebelHunt,
            Self::CarpetSiege => ArmyMissionKind::CarpetSiege,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MissionCancelOrder {
    Direct { unit: MapUnitId, shift: bool, force_transport: bool },
    Unload { fleet: MapUnitId, armies: Box<[MapUnitId]>, shift: bool },
}

impl MissionCancelOrder {
    pub fn moves(&self) -> impl Iterator<Item = UnitMove> + '_ {
        let units = match self {
            Self::Direct { unit, .. } => std::slice::from_ref(unit),
            Self::Unload { armies, .. } => armies.as_ref(),
        };
        units.iter().map(|&unit| match *self {
            Self::Direct { shift, force_transport, .. } => UnitMove::Direct { unit, shift, force_transport },
            Self::Unload { fleet, shift, .. } => UnitMove::Unload { fleet, army: unit, shift },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionCancelPrompt {
    pub text: domain::ConfirmPrompt,
    pub actor: Tag,
    pub destination: ProvinceId,
    pub order: MissionCancelOrder,
    pub kind: MissionCancelKind,
    pub cancel_armies: Box<[MapUnitId]>,
}

impl MissionCancelPrompt {
    pub fn variable_bytes(&self) -> usize {
        let cargo = match &self.order {
            MissionCancelOrder::Direct { .. } => 0,
            MissionCancelOrder::Unload { armies, .. } => size_of_val(&**armies),
        };
        self.text.bytes() + size_of_val(&*self.cancel_armies) + cargo
    }
}

pub(crate) fn task_kind(m: &Memory, army: Unit) -> GResult<Option<i32>> {
    let task = army.task(m)?;
    if task == 0 {
        return Ok(None);
    }
    Ok(Some(m.call(m.vslot(task, TASK_KIND)?, &[task])? as i32))
}

pub fn current_mission(m: &Memory, army: Unit) -> GResult<Option<ArmyMissionKind>> {
    Ok(match task_kind(m, army)?.unwrap_or_default() {
        0xf => Some(ArmyMissionKind::Drilling),
        0xd => Some(ArmyMissionKind::RebelHunt),
        0xe => Some(ArmyMissionKind::CarpetSiege),
        _ => None,
    })
}

// The game grows this CArray on its own heap, including on partial failure.
#[repr(C)]
pub(crate) struct ArmyArray<'m> {
    vtable: usize,
    data: usize,
    capacity: i32,
    len: i32,
    memory: &'m Memory,
}

impl<'m> ArmyArray<'m> {
    pub(crate) fn new(m: &'m Memory) -> Self {
        Self { vtable: m.at(ARMY_ARRAY), data: 0, capacity: 0, len: 0, memory: m }
    }
}

impl Drop for ArmyArray<'_> {
    fn drop(&mut self) {
        if self.data != 0 {
            let bytes = self.capacity.max(0) as usize * size_of::<usize>();
            if let Err(error) = game_heap::delete(self.memory, self.data, bytes) {
                log!("commands: failed to free attached armies: {error}");
            }
        }
    }
}

pub(super) struct Cancellation {
    pub kind: MissionCancelKind,
    pub armies: Box<[MapUnitId]>,
}

impl Cancellation {
    pub(super) fn covered_by(&self, posted: impl Fn(MapUnitId, ArmyMissionKind) -> bool) -> bool {
        self.armies.iter().all(|&army| posted(army, self.kind.mission()))
    }

    pub(super) fn prompt(self, m: &Memory, unit: Unit, actor: Tag, destination: ProvinceId, order: MissionCancelOrder) -> GResult<MissionCancelPrompt> {
        let moves = match &order {
            MissionCancelOrder::Direct { .. } => 1,
            MissionCancelOrder::Unload { armies, .. } => armies.len(),
        };
        if self.armies.is_empty() || moves == 0 || self.armies.len() + moves > MAX_ORDERED_INPUTS {
            return Err("mission confirmation cannot fit in one submission".to_string().into());
        }
        let text = prompts::mission(m, self.kind, unit)?;
        Ok(MissionCancelPrompt { text, actor, destination, order, kind: self.kind, cancel_armies: self.armies })
    }
}

pub(super) fn confirmation(m: &Memory, unit: Unit, id: MapUnitId) -> GResult<Option<Cancellation>> {
    use MissionCancelKind::*;
    if id.kind == MapUnitKind::Army {
        let kind = match current_mission(m, unit)? {
            Some(ArmyMissionKind::Drilling) if MAY_DRILL.call(m, [unit.addr(), 0, 0])? & 255 != 0 => Drilling,
            Some(ArmyMissionKind::RebelHunt) if SETTING.call(m, [m.at(HUNT_SETTING)])? & 255 != 0 => RebelHunt,
            Some(ArmyMissionKind::CarpetSiege) => CarpetSiege,
            _ => return Ok(None),
        };
        return Ok(Some(Cancellation { kind, armies: Box::new([id]) }));
    }
    let Some(location) = unit.location(m)? else { return Ok(None) };
    let mut array = ArmyArray::new(m);
    let header = std::ptr::from_mut(&mut array) as usize;
    if LOAD.call(m, [location.addr(), unit.addr(), header])? & 255 == 0 || array.len == 0 {
        return Ok(None);
    }
    if array.data == 0 || array.len > array.capacity {
        return Err("invalid attached army array".to_string().into());
    }
    let count = containers::bounded(array.len, MAX_ORDERED_INPUTS - 1)?;
    let mut armies = Vec::with_capacity(count);
    for i in 0..count {
        let army = Unit::from_addr(m.ptr(array.data + i * size_of::<usize>())?).ok_or_else(|| "missing attached army".to_string())?;
        let army_id = identity(m, army)?.filter(|u| u.kind == MapUnitKind::Army).ok_or_else(|| "invalid attached army".to_string())?;
        armies.push(army_id);
    }
    Ok(Some(Cancellation { kind: DrillingLoad, armies: armies.into_boxed_slice() }))
}

impl<'m> NativeCommand<'m> {
    pub fn cancel_unit_mission(m: &'m Memory, ctx: &World, actor: Tag, army: MapUnitId, kind: ArmyMissionKind) -> GResult<Self> {
        if !actor.normal() || ctx.player.own() != actor || army.kind != MapUnitKind::Army {
            return Err("mission cancellation requires the player's army".to_string().into());
        }
        let unit = resolve(m, actor, army)?;
        let country = crate::country(m, ctx, actor)?;
        if !containers::items(m, country.addr() + Country::UNITS, MAX_UNITS)?.contains(&unit.addr()) {
            return Err("army no longer in the player's unit list".to_string().into());
        }
        if current_mission(m, unit)? != Some(kind) || (kind == ArmyMissionKind::Drilling && MAY_DRILL.call(m, [unit.addr(), 0, 0])? & 255 == 0) {
            return Err("army mission changed".to_string().into());
        }
        match kind {
            ArmyMissionKind::Drilling => construct_unit_command::<0x68>(m, unit, DRILL_VTABLE, 0x370a, CHECK_DRILL, |bytes| bytes[0x60] = 0x35),
            ArmyMissionKind::RebelHunt => construct_unit_command::<0x80>(m, unit, HUNT_VTABLE, 0x2aa1, CHECK_HUNT, |bytes| {
                bytes[0x60..0x68].copy_from_slice(&m.at(classes::PROVINCE_ARRAY).to_le_bytes());
                bytes[0x78] = 0x35;
            }),
            ArmyMissionKind::CarpetSiege => construct_unit_command::<0x70>(m, unit, SIEGE_VTABLE, 0x3bd7, CHECK_SIEGE, |bytes| bytes[0x60] = 0x35),
        }
    }
}
