//! Movement under exclusive world ownership. Never call the right-click
//! receiver here: it reads keys, plays sounds and opens questions.
use super::{tracking::CommandStorage, NativeCommand};
use crate::{
    domain::{self, MapUnitId, MapUnitKind, ProvinceId},
    Country, GResult, Province, Tag, World,
};
use eu4_harmony_core_native::{
    containers, game_heap,
    memory::Memory,
    objects::{
        army_rva::FIND_ID,
        campaign::{
            classes,
            functions::{NO, ROUTE_QUERY},
            globals,
        },
        list, ProvinceGeometry, RouteOptions, Unit,
    },
    points::{GameFunction, Point},
};
use std::collections::HashSet;
mod mission;
mod prompts;
pub(crate) use mission::{can_stop_fleet, task_kind, ArmyArray, HUNT_SETTING};
pub use mission::{current_mission, ArmyMissionKind, MissionCancelKind, MissionCancelOrder, MissionCancelPrompt, MAY_DRILL};
#[cfg(any(test, feature = "testing"))]
pub use prompts::prompt_test_functions;

const RETREAT_SIZE: usize = 0x60;
const RETREAT_TYPE: usize = 0x2b34;
const RETREAT_VTABLE: usize = 0x1d1c438;
const RETREAT_SLOT: usize = 0xb0;
const PREVIOUS_PROVINCE: usize = 0xf0;
const EXPLORATION_SLOT: usize = 0x108;
const SUPPRESS_PROMPTS: usize = 0x7483;
const CHECK_RETREAT: GameFunction<1> = GameFunction::at(0xd6bb30);
const KNOWN_TARGET: GameFunction<2> = GameFunction::at(0xa0a0f0);
const EXPLORATION_RULE: GameFunction<1> = GameFunction::at(0x748fb0);
const EXPLORE_ROUTE: GameFunction<3> = GameFunction::at(0xd41e80);
const CANCEL_SIZE: usize = 0x68;
const CANCEL_VTABLE: usize = 0x1d1da88;
const CANCEL_TYPE: usize = 0x28b2;
const COMMAND_UNIT: usize = 0x50;
const COMMAND_ID: usize = 0x58;
const CANCEL_FLAGS: usize = 0x60;
const CANCEL_CHECK_RVA: usize = 0xd5e450;
const CHECK_CANCEL: GameFunction<1> = GameFunction::at(CANCEL_CHECK_RVA);
const TRANSPORT_ROUTE: usize = 4;
const TRANSPORT_COST: usize = 5;
const USE_PATH: usize = 9;
const MOVE_SIZE: usize = 0xa0;
const TRANSPORT_SIZE: usize = 0x88;
const MANAGER: usize = 0x140;
pub(crate) const AUTO: usize = 0x233ff94;
pub const MAX_GROUP: usize = MAX_ORDERED_INPUTS;
pub const MAX_UNITS: usize = 50_000;
const MOVE: GameFunction<7> = GameFunction::at(0xd5cd20);
const CHECK_MOVE: GameFunction<1> = GameFunction::at(0xd5dee0);
const TRANSPORT: GameFunction<5> = GameFunction::at(0xd6c1a0);
const BLOCKED: GameFunction<2> = GameFunction::at(0xd42850);
static MAY_SPLIT: domain::CheckedCall<2> = domain::CheckedCall::new(domain::Rva(0x1d1bc0), "e8 fb 23 b9 00", "transport planner may split the army");
const NEIGHBOR: GameFunction<2> = GameFunction::at(0xa1d2d0);
const CAN_MOVE: GameFunction<2> = GameFunction::at(0xd446c0);
const NEXT: GameFunction<1> = GameFunction::at(0xd51170);
pub(crate) const END: GameFunction<1> = GameFunction::at(0xd511a0);
pub(crate) const SETTING: GameFunction<1> = GameFunction::at(0xcfc70);
const CAN_EXPLORE: GameFunction<2> = GameFunction::at(0xd59fd0);
const UNLOAD: GameFunction<2> = GameFunction::at(0x90aee0);
const LAND: GameFunction<3> = GameFunction::at(0xd45910);
const CAN_TRANSPORT: GameFunction<4> = GameFunction::at(0xd45a70);
pub const TRANSPORTS: GameFunction<3> = GameFunction::at(0x342170);
pub const SHIP_ROOM: GameFunction<1> = GameFunction::at(0xae1a40);
pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0xd42a3cusize, "e8 0f fe ff ff 84 c0 0f 84 c8 01 00 00", "check movement before retreat or cancellation"),
        Point::keep(0xd42c11usize, "4c 39 a6 c0 00 00 00 0f 84 a4 00 00 00 48 8b 06 48 8b ce ff 90 b0 00 00 00 84 c0 0f 84 90 00 00 00 b9 60 00 00 00 e8 98 06 cf 00 48 8b d8 48 89 85 60 03 00 00", "test combat retreat and allocate its command").uses(&[Unit::BATTLE, RETREAT_SLOT, RETREAT_SIZE]),
        Point::keep(0xd42c46usize, "c7 40 08 65 01 00 00 44 88 60 10 4c 89 60 18 4c 89 60 28 48 c7 40 30 0f 00 00 00 44 88 60 18 49 c7 c6 ff ff ff ff 44 89 70 38 44 89 60 3c 66 44 89 60 40 c7 40 44 34 2b 00 00 48 c7 40 48 ff ff 00 00", "initialize combat retreat command").uses(&[0x08, 0x165, 0x10, 0x18, 0x28, 0x30, 0xf, 0x38, 0x3c, 0x40, 0x44, RETREAT_TYPE, 0x48, 0xffff]),
        Point::keep(0xd42c88usize, "48 8d 05 a9 97 fd 00 48 89 03 48 89 73 50 48 8b 46 20 48 89 43 58", "combat retreat target").uses(&[RETREAT_VTABLE, COMMAND_UNIT, Unit::ID, COMMAND_ID]),
        Point::keep(0xd42c9eusize, "48 8b 03 48 8b 50 40 48 8d 05 84 8e 02 00 48 8b cb 48 3b d0 0f 85 cc 00 00 00 e8 73 8e 02 00 e9 c4 00 00 00", "check retreat then join the cancel post").uses(const { &[super::CHECK, CHECK_RETREAT.rva()] }),
        Point::keep(CHECK_RETREAT, "48 83 ec 28 4c 8b d9 48 83 c1 58 e8 f0 3b 76 00 33 c9 48 85 c0", "check retreat by unit identity").uses(&[COMMAND_ID]),
        Point::method(RETREAT_VTABLE, super::CHECK, CHECK_RETREAT.rva(), "combat retreat check method"),
        Point::method(RETREAT_VTABLE, super::DESTROY, 0x98940, "destroy combat retreat"),
        Point::method(classes::ARMY, RETREAT_SLOT, 0xd4cbc0, "army retreat eligibility"),
        Point::method(classes::FLEET, RETREAT_SLOT, NO, "fleets do not issue army retreats"),
        Point::method(classes::FLEET, Unit::CAN_ENTER, 0x909c00, "fleet port access"),
        Point::method(classes::FLEET, EXPLORATION_SLOT, 0x9126b0, "fleet exploration eligibility"),
        Point::method(classes::ARMY, EXPLORATION_SLOT, NO, "armies do not explore by sea"),
        Point::keep(0xd42db9usize, "48 8b 06 48 8b ce ff 90 88 00 00 00 84 c0 74 74", "identify a fleet in combat").uses(&[0x88]),
        Point::keep(0xd42dc9usize, "48 8b 9e f0 00 00 00 48 85 db 74 68 48 8b 43 28 f6 80 28 02 00 00 08 74 5b", "check previous province for land").uses(&[PREVIOUS_PROVINCE, Province::GEOMETRY, ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND as usize]),
        Point::keep(0xd42df7usize, "48 8b 06 4c 8b 90 20 01 00 00 4c 89 64 24 40 44 88 64 24 38 4c 89 64 24 30 48 8b 44 24 60 48 89 44 24 28 44 88 64 24 20 45 33 c9 45 33 c0 48 8b d3 48 8b ce 41 ff d2 84 c0 4c 0f 45 eb 4c 89 6d 28 4c 89 6c 24 70", "redirect to an accessible port").uses(&[Unit::CAN_ENTER]),
        Point::keep(0xd42e47usize, "0f bf 86 d4 00 00 00 3b 05 50 aa 5f 01", "skip exploration for rebels").uses(&[globals::SPECIAL_COUNTRIES[0]]),
        Point::keep(0xd42e9cusize, "48 8b 96 d0 00 00 00 49 8b cd e8 45 72 cc ff 84 c0 75 1c 44 88 64 24 59 48 8b 06 48 8b ce ff 90 08 01 00 00 84 c0 74 0c", "test target knowledge and exploration").uses(&[Unit::OWNER, EXPLORATION_SLOT]),
        Point::keep(KNOWN_TARGET, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "province knowledge exception"),
        Point::keep(EXPLORATION_RULE, "40 57 48 83 ec 20 80 3d a7 6f bf 01 00 48 8b f9 74 09", "exploration rule"),
        Point::keep(0xd437adusize, "48 8b 0d c4 c6 5f 01 e8 f7 57 a0 ff", "check exploration rule before moving into unknown territory"),
        Point::keep(0xd4387fusize, "4c 8d 44 24 70 48 8b d7 48 8b ce e8 f1 e5 ff ff 4c 8b 6c 24 70 4c 89 6d 28", "replace destination with exploration waypoint"),
        Point::keep(EXPLORE_ROUTE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55 41 54 41 55", "find reachable exploration waypoint"),
        Point::keep(0xd43adfusize, "41 80 b9 83 74 00 00 00", "suppress automatic transport prompts").uses(&[SUPPRESS_PROMPTS]),
        Point::keep(0xd43b32usize, "80 b8 02 02 00 00 00", "skip locked armies in transport selection").uses(&[Unit::MOVEMENT_LOCKED]),
        Point::keep(0x1d1a9ausize, "4c 8b 77 28 48 8b 47 30 49 2b c6 48 c1 f8 03 83 f8 01 0f 85 1e 02 00 00", "split oversized armies with one fleet"),
        Point::keep(0xd42cc2usize,
            "4c 3b be e8 00 00 00 0f 85 dd 00 00 00 40 84 ff 74 0d 44 39 a6 10 01 00 00 0f 85 cb 00 00 00 48 8b 06 48 8b ce ff 90 18 01 00 00 84 c0 0f 85 b7 00 00 00",
            "cancel at current province unless appending or locked").uses(&[Unit::LOCATION, Unit::PATH + list::COUNT, Unit::LOCKED_IN_MOVE_SLOT]),
        Point::keep(0xd42cf5usize, "b9 68 00 00 00 e8 d5 05 cf 00 48 8b d8 48 89 85 60 03 00 00", "allocate cancel movement").uses(&[CANCEL_SIZE]),
        Point::keep(0xd42d09usize,
            "c7 40 08 65 01 00 00 44 88 60 10 4c 89 60 18 4c 89 60 28 48 c7 40 30 0f 00 00 00 44 88 60 18 49 c7 c6 ff ff ff ff 44 89 70 38 44 89 60 3c 66 44 89 60 40 c7 40 44 b2 28 00 00 48 c7 40 48 ff ff 00 00",
            "initialize cancel movement command and empty string").uses(&[0x08, 0x165, 0x10, 0x18, 0x28, 0x30, 0xf, 0x38, 0x3c, 0x40, 0x44, CANCEL_TYPE, 0x48, 0xffff]),
        Point::keep(0xd42d4busize, "48 8d 05 36 ad fd 00 48 89 03 48 89 73 50 48 8b 46 20 48 89 43 58 66 c7 43 60 01 01",
            "cancel movement target and flags").uses(&[CANCEL_VTABLE, COMMAND_UNIT, Unit::ID, COMMAND_ID, CANCEL_FLAGS, 0x101]),
        Point::keep(0xd42d67usize, "48 8b 03 48 8b 50 40 48 8d 05 db b6 01 00 48 8b cb 48 3b d0 75 07 e8 ce b6 01 00 eb 02 ff d2 88 85 60 03 00 00 48 8b 8e 40 01 00 00 48 8b 01 ff 90 80 00 00 00 48 8b d3 48 8b c8 e8 29 75 78 00",
            "check then post cancel movement").uses(&[super::CHECK, CANCEL_CHECK_RVA, MANAGER, 0x80]),
        Point::method(CANCEL_VTABLE, super::DESTROY, 0x99880, "destroy cancel movement"),
        Point::method(CANCEL_VTABLE, super::CHECK, CHECK_CANCEL.rva(), "cancel movement check method"),
        Point::keep(CHECK_CANCEL, "48 89 5c 24 08 57 48 83 ec 50 4c 8b d9 48 83 c1 58", "check cancel movement").uses(&[COMMAND_ID]),
        Point::method(0x1d1d3f8, super::CHECK, CHECK_MOVE.rva(), "move check method"),
        Point::keep(0xd43a31usize, "ff 52 40 88 85 60 03 00 00 48 8b 8e 40 01 00 00 48 8b 11 ff 92 80 00 00 00 48 8b d3 48 8b c8 e8 7b 68 78 00",
            "check then post move").uses(&[super::CHECK, MANAGER, 0x80]),
        Point::keep(0xd443ddusize, "ff 52 40 88 85 60 03 00 00 48 8b 8e 40 01 00 00 48 8b 11 ff 92 80 00 00 00 48 8b d7 48 8b c8 e8 cf 5e 78 00",
            "check then post unloading move").uses(&[super::CHECK, MANAGER, 0x80]),
        Point::keep(0xd4287dusize, "40 38 b9 03 02 00 00 0f 85 3e 01 00 00 40 38 b9 04 02 00 00", "movement retreat flags").uses(&[Unit::RETREATING, Unit::RETREATING + 1]),
        Point::keep(0x96fc7cusize, "80 7d 04 00", "transport route option").uses(&[TRANSPORT_ROUTE]),
        Point::keep(0x96c21busize, "80 7d 05 00", "transport cost option").uses(&[TRANSPORT_COST]),
        Point::keep(0x96fd09usize, "44 0f b6 4d 09", "use current path in route search").uses(&[USE_PATH]),
        Point::keep(0x96c58dusize, "41 80 7d 08 00", "single hop option").uses(&[RouteOptions::ONE_HOP]),
        Point::keep(0x96fc88usize, "44 8b 45 0c", "route limit").uses(&[RouteOptions::LIMIT]),
        Point::keep(0x96fcdcusize, "48 8b 45 14", "route country").uses(&[RouteOptions::TAG]),
        Point::keep(ROUTE_QUERY, "4c 89 4c 24 20 48 89 54 24 10 48 89 4c 24 08 55", "route query"),
        Point::keep(SHIP_ROOM, "48 89 5c 24 18 48 89 74 24 20 55 57 41 54 41 56 41 57 48 8d 6c 24 c9 48 81 ec e0 00 00 00", "regiments a ship carries"),
        Point::keep(TRANSPORTS, "48 8b c4 4c 89 40 18 48 89 50 10 53 55 56 57 41 54 41 55 41 56 41 57", "fleets that may carry an army"),
        Point::keep(MOVE, "48 89 5c 24 10 44 89 44 24 18 48 89 4c 24 08", "construct a unit move"),
        Point::keep(CHECK_MOVE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18", "validate the constructed move"),
        Point::keep(TRANSPORT, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "construct confirmed transport"),
        Point::keep(BLOCKED, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20", "reject an unavailable movement"),
        MAY_SPLIT.point(),
        Point::keep(NEIGHBOR, "48 8b 41 28 44 8b ca 4c 8b 90 80 01 00 00", "province neighbor test").uses(&[Province::GEOMETRY]),
        Point::keep(0xd439ceusize, "e8 fd 98 cd ff", "neighbor fallback after route search"),
        Point::keep(0xd43996usize, "48 83 b8 18 02 00 00 00", "only force transport for an army ashore").uses(&[Unit::FLEET]),
        Point::keep(0xd439a0usize, "48 8b 86 40 01 00 00 48 8b 48 68 48 8b 01 ff 50 48 0f b6 db 84 c0 b8 01 00 00 00 0f 45 d8", "read the force transport modifier").uses(&[MANAGER]),
        Point::keep(0xd439eausize, "84 db 75 76", "forced transport bypasses direct movement"),
        Point::keep(0xd43a74usize, "e8 f7 1f 00 00", "test transport eligibility"),
        Point::keep(CAN_MOVE, "48 89 5c 24 08 57 48 83 ec 20", "unit may move to province"),
        Point::keep(NEXT, "83 b9 10 01 00 00 00 7e 16 48 8b 81 00 01 00 00 48 8b 0d 51 ed 5e 01 48 63 10", "next path province").uses(&[Unit::PATH + list::COUNT, Unit::PATH + list::HEAD, list::ITEM]),
        Point::keep(END, "83 b9 10 01 00 00 00 7e 16 48 8b 81 08 01 00 00", "last path province").uses(&[Unit::PATH + list::COUNT, Unit::PATH + list::TAIL]),
        Point::keep(SETTING, "48 83 ec 28 80 39 00 74 09 80 3d 56 02 27 02 00", "automatic transport setting"),
        Point::keep(CAN_EXPLORE, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "fleet can explore"),
        Point::keep(0xad0a90usize, "48 89 5c 24 08 57 48 83 ec 20 80 7a 08 00", "selection rejects already-selected objects").uses(&[Unit::SELECTED]),
        Point::keep(UNLOAD, "48 89 5c 24 10 57 48 83 ec 30", "fleet may unload"),
        Point::keep(LAND, "48 89 5c 24 08 48 89 74 24 18 55 57", "army landing step"),
        Point::keep(CAN_TRANSPORT, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18", "transport route precheck"),
        Point::keep(
            0xd437d0usize,
            "4c 3b be e8 00 00 00 75 23 40 84 ff 75 1e 48 8b 06 48 8b ce ff 90 18 01 00 00 84 c0 74 0e 41 b4 01 41 0f b6 fc 44 88 a5 70 03 00 00",
            "keep locked first step on return",
        )
        .uses(&[Unit::LOCATION, Unit::LOCKED_IN_MOVE_SLOT]),
        Point::keep(0xd43a07usize, "41 80 f1 01 44 88 64 24 30 c6 44 24 28 01 88 5c 24 20", "move flags for replace and append"),
        Point::keep(0xd439eeusize, "b9 a0 00 00 00", "move allocation").uses(&[MOVE_SIZE]),
        Point::keep(0xe15042usize, "b9 88 00 00 00", "transport allocation").uses(&[TRANSPORT_SIZE]),
        Point::keep(0xd42a23usize, "4c 39 a1 40 01 00 00", "unit manager before movement").uses(&[MANAGER]),
        Point::keep(0xd4396dusize, "48 8d 0d 20 c6 5f 01 e8 f7 c2 38 ff", "automatic transport setting test").uses(&[AUTO]),
        Point::keep(0xd438a8usize, "66 c7 85 a0 00 00 00 01 01", "ordinary movement route flags"),
        Point::keep(0xd43cd7usize, "66 c7 85 e4 00 00 00 01 01", "transport search flags"),
        Point::keep(0xd43c7fusize, "c7 85 e6 00 00 00 00 00 00 01", "transport search through sea"),
        Point::keep(0xd43cfdusize, "4c 8b 82 e8 00 00 00 48 8d 4c 24 60 e8 12 88 c2 ff", "check the sea route from the army's current province").uses(&[Unit::LOCATION]),
        Point::keep(0xd43d57usize, "43 f6 84 1a 59 09 00 00 10", "transport path discovery").uses(&[Province::FOGGED, Province::UNDISCOVERED_BIT as usize]),
        Point::keep(0xd43a23usize, "e8 f8 92 01 00", "ordinary movement constructor call"),
        Point::keep(0xd443bb, "c6 44 24 28 00 c6 44 24 20 00 45 8b 45 20 48 8b d7 48 8b c8 e8 4c 89 01 00", "construct unload unit move command"),
        Point::keep(0xe15076usize, "e8 25 71 f5 ff", "accepted transport constructor call"),
    ];
    points.extend(mission::points());
    points.push(prompts::UNIT_LIST.point());
    points
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmedTransport {
    armies: Box<[MapUnitId]>,
    fleets: Box<[MapUnitId]>,
    pub force: bool,
    pub shift: bool,
}
impl ConfirmedTransport {
    pub fn new(armies: &[MapUnitId], fleets: &[MapUnitId], force: bool, shift: bool) -> Option<Self> {
        Self::valid_groups(armies, fleets).then(|| Self { armies: armies.into(), fleets: fleets.into(), force, shift })
    }
    fn valid_groups(armies: &[MapUnitId], fleets: &[MapUnitId]) -> bool {
        let mut seen = HashSet::new();
        [(armies, MapUnitKind::Army), (fleets, MapUnitKind::Navy)]
            .into_iter()
            .all(|(group, kind)| !group.is_empty() && group.len() <= MAX_GROUP && group.iter().all(|u| u.kind == kind && seen.insert(u.id)))
    }
    pub fn armies(&self) -> &[MapUnitId] {
        &self.armies
    }
    pub fn fleets(&self) -> &[MapUnitId] {
        &self.fleets
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoTransportPrompt {
    pub text: domain::ConfirmPrompt,
    pub actor: Tag,
    pub destination: ProvinceId,
    pub shift: bool,
    pub force: bool,
    pub armies: Box<[MapUnitId]>,
    pub candidate_fleets: Box<[MapUnitId]>,
}

impl AutoTransportPrompt {
    pub fn variable_bytes(&self) -> usize {
        self.text.bytes() + (self.armies.len() + self.candidate_fleets.len()) * std::mem::size_of::<MapUnitId>()
    }
}

pub enum MoveOutcome<'m> {
    Command(NativeCommand<'m>),
    Transport(TransportGroup, MapUnitId),
    MissionCancel(MissionCancelPrompt),
}

/// A confirmed move and its cancellations must fit in the ordered input queue.
pub const MAX_ORDERED_INPUTS: usize = 256;

/// One command per ticket. Expand a group or a fleet's cargo at submission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnitMove {
    /// Capture the modifier at input time. Only AutoTransport can authorize a transport command.
    Direct {
        unit: MapUnitId,
        shift: bool,
        force_transport: bool,
    },
    Unload {
        fleet: MapUnitId,
        army: MapUnitId,
        shift: bool,
    },
    AutoTransport(ConfirmedTransport),
}

pub fn identity(m: &Memory, u: Unit) -> GResult<Option<MapUnitId>> {
    let class = m.ptr(u.addr())?;
    let kind = if class == m.at(classes::ARMY) {
        MapUnitKind::Army
    } else if class == m.at(classes::FLEET) {
        MapUnitKind::Navy
    } else {
        return Ok(None);
    };
    Ok(Some(MapUnitId { kind, id: u.id(m)? }))
}
pub fn retreating(m: &Memory, u: Unit) -> GResult<bool> {
    Ok(m.u8(u.addr() + Unit::RETREATING)? != 0 || m.u8(u.addr() + Unit::RETREATING + 1)? != 0)
}
pub fn locked(m: &Memory, u: Unit) -> GResult<bool> {
    Ok(m.call(m.vslot(u.addr(), Unit::LOCKED_IN_MOVE_SLOT)?, &[u.addr()])? & 255 != 0)
}
pub fn transport_room(m: &Memory, fleet: Unit) -> GResult<u32> {
    Ok(inspect_transport(m, fleet, |_, _| Ok(()))?.room)
}

pub struct TransportInspection {
    pub room: u32,
    pub complete: bool,
}

/// Report armies in cargo order. An oversized army still occupies room
/// even though it cannot be included in a landing order.
pub fn inspect_transport(m: &Memory, fleet: Unit, mut aboard: impl FnMut(MapUnitId, Unit) -> GResult<()>) -> GResult<TransportInspection> {
    let mut complete = true;
    let mut room = 0i64;
    for ship in containers::pointers(m, fleet.addr() + Unit::REGIMENTS, MAX_UNITS)? {
        room += i64::from(SHIP_ROOM.call(m, [ship])? as i32);
    }
    let mut node = m.ptr(fleet.addr() + Unit::ABOARD + list::HEAD)?;
    let mut seen = HashSet::new();
    while node != 0 {
        if seen.len() == MAX_UNITS || !seen.insert(node) {
            // Unseen cargo may occupy all remaining room. Confirmation
            // must never rely on the capacity of a partial list.
            log_once!("Truncating fleet cargo after {} nodes", seen.len());
            return Ok(TransportInspection { room: 0, complete: false });
        }
        let current = node;
        node = m.ptr(current + list::NEXT)?;
        if m.u8(current + list::REMOVED)? != 0 {
            continue;
        }
        let item = m.ptr(current + list::ITEM)?;
        let Some(army) = Unit::from_addr(item) else { continue };
        let Some(id) = identity(m, army)? else { continue };
        if id.kind != MapUnitKind::Army || army.fleet(m)? != Some(fleet) {
            continue;
        }
        // Even cargo too large to select still occupies room. Reading
        // the vector length alone never walks or allocates its entries.
        let count = army.regiments().len(m, usize::MAX)?;
        room = room.saturating_sub(count as i64);
        if count > MAX_UNITS {
            complete = false;
            log_once!("movement: skipping cargo with more than {MAX_UNITS} regiments");
        } else if count != 0 {
            aboard(id, army)?;
        }
    }
    Ok(TransportInspection { room: room.clamp(0, u32::MAX as i64) as u32, complete })
}

// Count removed nodes toward the same prefix as inspect_transport.
// An unseen tail prevents a capacity estimate but cannot undo a match.
fn aboard_prefix(m: &Memory, fleet: Unit, army: Unit, limit: usize) -> GResult<bool> {
    let mut node = m.ptr(fleet.addr() + Unit::ABOARD + list::HEAD)?;
    for _ in 0..limit {
        if node == 0 {
            break;
        }
        if m.u8(node + list::REMOVED)? == 0 && m.ptr(node + list::ITEM)? == army.addr() {
            return Ok(true);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(false)
}

fn resolve(m: &Memory, actor: Tag, id: MapUnitId) -> GResult<Unit> {
    let holder = FIND_ID.call(m, [std::ptr::from_ref(&id.id) as usize])?;
    let u = holder.checked_sub(Unit::ID_HOLDER).and_then(Unit::from_addr).ok_or_else(|| "unit no longer exists".to_string())?;
    if identity(m, u)? != Some(id) || u.regiments().len(m, MAX_UNITS)? == 0 || u.owner(m)? != actor || m.ptr(u.addr() + MANAGER)? == 0 || retreating(m, u)? {
        return Err("unit cannot accept movement".to_string().into());
    }
    let location = u.location(m)?.ok_or_else(|| "unit has no location".to_string())?;
    if domain::visibility(m, location, Some(actor))? != domain::ProvinceVisibility::Visible {
        return Err("unit location is no longer visible".to_string().into());
    }
    Ok(u)
}

fn landing_army(m: &Memory, actor: Tag, f: Unit, to: Province, id: MapUnitId) -> GResult<Unit> {
    let u = resolve(m, actor, id)?;
    if id.kind != MapUnitKind::Army
        || u.fleet(m)? != Some(f)
        || !aboard_prefix(m, f, u, MAX_UNITS)?
        || LAND.call(m, [u.addr(), to.addr(), m.ptr(u.addr() + Unit::LOCATION)?])? & 255 == 0
    {
        return Err("cannot unload this army".to_string().into());
    }
    Ok(u)
}

fn goal(m: &Memory, ctx: &World, destination: ProvinceId) -> GResult<Province> {
    let p = crate::province_array(m, ctx.world)?.get(destination.get() as usize).ok_or_else(|| "missing destination".to_string())?;
    if p.id(m)? as u32 != destination.get() {
        return Err("destination changed".to_string().into());
    }
    Ok(p)
}
fn origin(m: &Memory, u: Unit, shift: bool) -> GResult<usize> {
    let p = if shift {
        END.call(m, [u.addr()])?
    } else if locked(m, u)? {
        NEXT.call(m, [u.addr()])?
    } else {
        0
    };
    if p != 0 {
        Ok(p)
    } else {
        Ok(m.ptr(u.addr() + Unit::LOCATION)?)
    }
}

/// The query can leave a partial list even when its call fails. Walk the raw
/// links on drop so a failure decoding the items cannot strand the allocation.
/// Never free a node belonging to the unit or follow a cycle twice.
struct TemporaryPath<'m> {
    memory: &'m Memory,
    header: [usize; list::SIZE / size_of::<usize>()],
    protected: HashSet<usize>,
}

impl Drop for TemporaryPath<'_> {
    fn drop(&mut self) {
        let mut node = self.header[0];
        for _ in 0..containers::MOST {
            if node == 0 || !self.protected.insert(node) {
                break;
            }
            let Ok(next) = self.memory.ptr(node + list::NEXT) else { break };
            if let Err(error) = game_heap::delete(self.memory, node, list::NODE_SIZE) {
                log!("commands: failed to free path node: {error}");
            }
            node = next;
        }
    }
}

fn route(m: &Memory, ctx: &World, u: Unit, from: usize, to: Province, transport: bool) -> GResult<bool> {
    let mut policy = m.at(globals::ROUTE_POLICY);
    let mut options = [0u64; RouteOptions::SIZE / 8];
    let opt = options.as_mut_ptr() as usize;
    if transport {
        m.write(opt + TRANSPORT_ROUTE, &[1])?;
        m.write(opt + TRANSPORT_COST, &[1])?;
    } else {
        m.write(opt + RouteOptions::ONE_HOP, &[1])?;
    }
    m.write(opt + USE_PATH, &[1])?;
    m.write(opt + RouteOptions::LIMIT, &(-1i32).to_le_bytes())?;
    m.write(opt + RouteOptions::TAG, &RouteOptions::NO_TAG.to_le_bytes())?;
    let live_nodes = || containers::chain(m, m.ptr(u.addr() + Unit::PATH)?, list::NEXT, crate::MAX_PROVINCES);
    let before = live_nodes()?;
    let mut path = TemporaryPath { memory: m, header: Default::default(), protected: before.iter().copied().collect() };
    let h = path.header.as_mut_ptr() as usize;
    let result = ROUTE_QUERY.call(m, [std::ptr::from_mut(&mut policy) as usize, u.addr(), from, to.addr(), h, opt, 0, 0]);
    // If the live chain is unreadable, even the first temporary node may belong to the unit.
    let after = live_nodes().inspect_err(|_| path.header[0] = 0)?;
    path.protected.extend(&after);
    let nodes = containers::nodes(m, h, crate::MAX_PROVINCES)?;
    if nodes.iter().any(|n| path.protected.contains(&n.at)) {
        return Err("route shares live nodes".to_string().into());
    }
    let goal_id = to.id(m)? as u32;
    if before != after {
        return Err("unit path changed during route search".to_string().into());
    }
    if result? & 255 == 0 || (if from == to.addr() { !nodes.is_empty() } else { nodes.last().is_none_or(|n| n.item as u32 != goal_id) }) {
        return Ok(false);
    }
    if transport {
        let provinces = crate::province_array(m, ctx.world)?;
        for n in &nodes {
            let Some(p) = provinces.get(n.item as u32 as usize) else { return Ok(false) };
            if !land(m, p)? && p.fogged(m)? & Province::UNDISCOVERED_BIT != 0 && !domain::discovered(m, p, u.owner(m)?)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
// The combat redirect precedes discovery and route selection. The receiver
// still uses the original click for cancellation and the transport precheck.
fn combat_target(m: &Memory, unit: Unit, clicked: Province) -> GResult<Province> {
    if let Some(port) = Province::from_addr(m.ptr(unit.addr() + PREVIOUS_PROVINCE)?) {
        if land(m, port)?
            && m.call(m.vslot(unit.addr(), Unit::CAN_ENTER)?, &[unit.addr(), port.addr(), 0, 0, 0, RouteOptions::NO_TAG as usize, 0, 0, 0])? & 255 != 0
        {
            return Ok(port);
        }
    }
    Ok(clicked)
}

fn direct_route(m: &Memory, ctx: &World, unit: Unit, from: usize, to: &mut Province, explore: bool) -> GResult<bool> {
    let found = if explore {
        let mut target = to.addr();
        let result = EXPLORE_ROUTE.call(m, [unit.addr(), from, std::ptr::from_mut(&mut target) as usize])?;
        *to = Province::from_addr(target).ok_or_else(|| "missing exploration target".to_string())?;
        result & 255 != 0
    } else {
        route(m, ctx, unit, from, *to, false)?
    };
    Ok((found || NEIGHBOR.call(m, [m.ptr(unit.addr() + Unit::LOCATION)?, to.id(m)? as usize])? & 255 != 0)
        && CAN_MOVE.call(m, [unit.addr(), to.addr()])? & 255 != 0)
}

fn transport_route(m: &Memory, unit: Unit, from: usize, to: Province) -> GResult<bool> {
    Ok(CAN_TRANSPORT.call(m, [unit.addr(), to.addr(), from, 0])? & 255 != 0 && unit.battle(m)?.is_none())
}

fn sea_route_discovered(m: &Memory, ctx: &World, army: Unit, to: Province) -> GResult<bool> {
    // The embarkation move replaces the army's path even when Shift was held.
    route(m, ctx, army, m.ptr(army.addr() + Unit::LOCATION)?, to, true)
}

fn land(m: &Memory, p: Province) -> GResult<bool> {
    Ok(m.u8(m.ptr(p.addr() + Province::GEOMETRY)? + ProvinceGeometry::TERRAIN)? & ProvinceGeometry::LAND != 0)
}
fn available_fleets(m: &Memory, c: Country, army: Unit) -> GResult<Vec<usize>> {
    let mut vector = [0usize; 3];
    let called = TRANSPORTS.call(m, [c.addr(), vector.as_mut_ptr() as usize, army.addr()]);
    let result = called.and_then(|_| containers::pointers(m, vector.as_ptr() as usize, MAX_UNITS));
    game_heap::free_vector(m, vector)?;
    Ok(result?)
}

fn pointer_vector(values: &[usize]) -> [usize; 3] {
    let range = values.as_ptr_range();
    [range.start as usize, range.end as usize, range.end as usize]
}
// Count each confirmed fleet once, even if it appears in every army's candidate list.
// With one fleet the native planner can split an oversized army at embarkation.
fn check_capacity(m: &Memory, armies: &[usize], fleet_count: usize, room: u64, mut may_split: impl FnMut(usize) -> GResult<bool>) -> GResult<()> {
    let mut required = 0;
    for &address in armies {
        let army = Unit::from_addr(address).ok_or_else(|| "missing transport army".to_string())?;
        let size = army.regiments().len(m, MAX_UNITS)? as u64;
        if size == 0 {
            return Err("empty transport army".to_string().into());
        }
        if fleet_count == 1 && room > 0 {
            // The planner compares each army to the same fleet separately.
            if size > room && !may_split(address)? {
                return Err("army cannot split for transport".to_string().into());
            }
        } else {
            required += size;
        }
    }
    if required > room {
        return Err("insufficient room for the confirmed armies".to_string().into());
    }
    Ok(())
}

struct TransportRoute {
    actor: Tag,
    to: Province,
    shift: bool,
    force: bool,
}

impl TransportRoute {
    fn army(&self, m: &Memory, ctx: &World, id: MapUnitId, cancellation_posted: &impl Fn(MapUnitId, ArmyMissionKind) -> bool) -> GResult<Unit> {
        let u = resolve(m, self.actor, id)?;
        if id.kind != MapUnitKind::Army
            || u.movement_locked(m)?
            || u.fleet(m)?.is_some()
            || mission::confirmation(m, u, id)?.is_some_and(|c| !c.covered_by(cancellation_posted))
            || !matches!(movement(m, ctx, u, id.kind, self.to, self.shift, self.force)?, Movement::Transport)
        {
            return Err("army cannot use automatic transport".to_string().into());
        }
        Ok(u)
    }
}

fn auto_transport<'m>(
    m: &'m Memory,
    ctx: &World,
    actor: Tag,
    to: Province,
    order: &ConfirmedTransport,
    cancellation_posted: &impl Fn(MapUnitId, ArmyMissionKind) -> bool,
) -> GResult<NativeCommand<'m>> {
    if !ConfirmedTransport::valid_groups(&order.armies, &order.fleets) {
        return Err("invalid transport selection".to_string().into());
    }
    if SETTING.call(m, [m.at(AUTO)])? & 255 == 0 || !land(m, to)? {
        return Err("automatic transport unavailable".to_string().into());
    }
    let country = crate::country(m, ctx, actor)?;
    let route = TransportRoute { actor, to, shift: order.shift, force: order.force };
    let first = route.army(m, ctx, order.armies[0], cancellation_posted)?;
    let mut armies = vec![first.addr()];
    for &id in &order.armies[1..] {
        armies.push(route.army(m, ctx, id, cancellation_posted)?.addr());
    }
    let mut fleets = Vec::new();
    let mut explorer = false;
    let mut room = 0u64;
    for &id in &order.fleets {
        let f = resolve(m, actor, id)?;
        let free = transport_room(m, f)?;
        if free == 0 {
            return Err("transport fleet unavailable".to_string().into());
        }
        room += u64::from(free);
        explorer |= CAN_EXPLORE.call(m, [f.addr(), 0])? & 255 != 0;
        fleets.push(f.addr());
    }
    // The native search stops accumulating fleets based on this army's
    // size. Repeating it for each smaller sibling could discard a fleet.
    let available = available_fleets(m, country, first)?;
    if fleets.iter().any(|f| !available.contains(f)) {
        return Err("confirmed fleet no longer eligible".to_string().into());
    }
    if !explorer && !sea_route_discovered(m, ctx, first, to)? {
        return Err("undiscovered transport route".to_string().into());
    }
    check_capacity(m, &armies, fleets.len(), room, |army| Ok(MAY_SPLIT.target().call(m, [army, 0])? & 255 != 0))?;
    let a = pointer_vector(&armies);
    let f = pointer_vector(&fleets);
    let allocation = CommandStorage::allocate(m, TRANSPORT_SIZE)?;
    let address = TRANSPORT.call(m, [allocation.raw, a.as_ptr() as usize, f.as_ptr() as usize, to.id(m)? as usize, order.force as usize])?;
    allocation.constructed(address)
}
fn unit_command(m: &Memory, unit: Unit, retreat: bool) -> GResult<NativeCommand<'_>> {
    if retreat {
        construct_unit_command::<RETREAT_SIZE>(m, unit, RETREAT_VTABLE, RETREAT_TYPE, CHECK_RETREAT, |_| {})
    } else {
        construct_unit_command::<CANCEL_SIZE>(m, unit, CANCEL_VTABLE, CANCEL_TYPE, CHECK_CANCEL, |bytes| {
            bytes[CANCEL_FLAGS..CANCEL_FLAGS + 2].copy_from_slice(&0x0101u16.to_le_bytes());
        })
    }
}

// The inline constructors share the same command header and unit identity.
// Zero initialization covers inactive flags, empty arrays and padding.
fn construct_unit_command<const N: usize>(
    m: &Memory,
    unit: Unit,
    vtable: usize,
    kind: usize,
    check: GameFunction<1>,
    payload: impl FnOnce(&mut [u8; N]),
) -> GResult<NativeCommand<'_>> {
    let mut bytes = [0u8; N];
    bytes[..8].copy_from_slice(&m.at(vtable).to_le_bytes());
    bytes[0x08..0x0c].copy_from_slice(&0x165u32.to_le_bytes());
    bytes[0x30..0x38].copy_from_slice(&15u64.to_le_bytes());
    bytes[0x38..0x3c].copy_from_slice(&(-1i32).to_le_bytes());
    bytes[0x44..0x48].copy_from_slice(&(kind as u32).to_le_bytes());
    bytes[0x48..COMMAND_UNIT].copy_from_slice(&0xffffu64.to_le_bytes());
    bytes[COMMAND_UNIT..COMMAND_ID].copy_from_slice(&unit.addr().to_le_bytes());
    bytes[COMMAND_ID..CANCEL_FLAGS].copy_from_slice(&unit.id(m)?.to_le_bytes());
    payload(&mut bytes);
    let allocation = CommandStorage::allocate(m, N)?;
    let raw = allocation.raw;
    m.write(raw, &bytes)?;
    let cmd = allocation.constructed(raw)?;
    check.call(m, [cmd.raw])?;
    Ok(cmd)
}

enum Movement {
    Retreat,
    Cancel,
    Direct { to: Province, append: bool, keep_next: bool },
    Unload { to: Province, append: bool, keep_next: bool },
    Transport,
}

// All input forms recheck the same branches before constructing anything.
// In particular, a cargo ticket must never post a second fleet command.
fn movement(m: &Memory, ctx: &World, unit: Unit, kind: MapUnitKind, clicked: Province, shift: bool, force: bool) -> GResult<Movement> {
    if BLOCKED.call(m, [unit.addr(), clicked.addr()])? & 255 != 0 {
        return Err("movement blocked".to_string().into());
    }
    let combat = unit.battle(m)?.is_some();
    if combat && m.call(m.vslot(unit.addr(), RETREAT_SLOT)?, &[unit.addr()])? & 255 != 0 {
        return Ok(Movement::Retreat);
    }
    let same = unit.location(m)? == Some(clicked);
    if same && (!shift || m.i32(unit.addr() + Unit::PATH + list::COUNT)? == 0) && !locked(m, unit)? {
        return Ok(Movement::Cancel);
    }
    let fleet = kind == MapUnitKind::Navy;
    let mut to = if combat && fleet { combat_target(m, unit, clicked)? } else { clicked };
    let actor = unit.owner(m)?;
    let explore = i32::from(actor.index()) != m.i32(m.at(globals::SPECIAL_COUNTRIES[0]))?
        && !domain::discovered(m, to, actor)?
        && KNOWN_TARGET.call(m, [to.addr(), actor.0 as usize])? & 255 == 0;
    if (fleet && !domain::discovered(m, clicked, actor)? && EXPLORATION_RULE.call(m, [ctx.world.addr()])? & 255 != 0)
        || (explore && m.call(m.vslot(unit.addr(), EXPLORATION_SLOT)?, &[unit.addr()])? & 255 == 0)
    {
        return Err("cannot explore this destination".to_string().into());
    }
    let keep_next = !shift && same;
    let append = shift || keep_next;
    let from = origin(m, unit, append)?;
    let direct = direct_route(m, ctx, unit, from, &mut to, explore)?;
    let ashore = !fleet && unit.fleet(m)?.is_none();
    let auto_transport = ashore && SETTING.call(m, [m.at(AUTO)])? & 255 != 0;
    let forced = force && auto_transport;
    if direct && !forced {
        return Ok(Movement::Direct { to, append, keep_next });
    }
    if auto_transport && transport_route(m, unit, from, clicked)? {
        return Ok(Movement::Transport);
    }
    if fleet && m.i32(unit.addr() + Unit::ABOARD + list::COUNT)? > 0 && UNLOAD.call(m, [unit.addr(), to.addr()])? & 255 != 0 {
        return Ok(Movement::Unload { to, append, keep_next });
    }
    Err("destination is not reachable".to_string().into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct TransportGroup {
    actor: Tag,
    destination: ProvinceId,
    shift: bool,
    force: bool,
}

impl TransportGroup {
    /// Each army passed its mission and movement checks at its own position
    /// in the input queue. Search for fleets once, using the first army.
    pub fn prompt(self, m: &Memory, ctx: &World, armies: Vec<MapUnitId>) -> GResult<AutoTransportPrompt> {
        let Self { actor, destination, shift, force } = self;
        if ctx.player.own() != actor || armies.is_empty() || armies.len() > MAX_GROUP || m.u8(ctx.world.addr() + SUPPRESS_PROMPTS)? != 0 {
            return Err("automatic transport unavailable".to_string().into());
        }
        let army = resolve(m, actor, armies[0])?;
        let to = goal(m, ctx, destination)?;
        let fleets = available_fleets(m, crate::country(m, ctx, actor)?, army)?;
        if fleets.is_empty() || fleets.len() > MAX_GROUP {
            return Err("no eligible transport group".to_string().into());
        }
        let mut candidate_fleets = Vec::with_capacity(fleets.len());
        let mut explorer = false;
        for &address in &fleets {
            let fleet = Unit::from_addr(address).ok_or_else(|| "missing transport fleet".to_string())?;
            let candidate = identity(m, fleet)?.filter(|u| u.kind == MapUnitKind::Navy).ok_or_else(|| "invalid transport fleet".to_string())?;
            candidate_fleets.push(candidate);
            explorer |= CAN_EXPLORE.call(m, [address, 0])? & 255 != 0;
        }
        if !explorer && !sea_route_discovered(m, ctx, army, to)? {
            return Err("undiscovered transport route".to_string().into());
        }
        let text = prompts::transport(m, actor, &armies, &fleets, to)?;
        Ok(AutoTransportPrompt {
            text,
            actor,
            destination,
            shift,
            force,
            armies: armies.into_boxed_slice(),
            candidate_fleets: candidate_fleets.into_boxed_slice(),
        })
    }
}

struct MovePlan {
    unit: Unit,
    to: Province,
    append: bool,
    keep_next: bool,
    unload: bool,
}

impl<'m> NativeCommand<'m> {
    pub fn move_units(
        m: &'m Memory,
        ctx: &World,
        actor: Tag,
        destination: ProvinceId,
        order: &UnitMove,
        cancellation_posted: impl Fn(MapUnitId, ArmyMissionKind) -> bool,
        submitted_armies: &[MapUnitId],
    ) -> GResult<MoveOutcome<'m>> {
        if !actor.normal() || ctx.player.own() != actor {
            return Err("movement requires the player's army or fleet".to_string().into());
        }
        let clicked = goal(m, ctx, destination)?;
        let MovePlan { unit, to, append, keep_next, unload } = match order {
            UnitMove::AutoTransport(group) => return auto_transport(m, ctx, actor, clicked, group, &cancellation_posted).map(MoveOutcome::Command),
            UnitMove::Unload { fleet, army, shift } => {
                if fleet.kind != MapUnitKind::Navy || army.kind != MapUnitKind::Army {
                    return Err("invalid unload selection".to_string().into());
                }
                let f = resolve(m, actor, *fleet)?;
                let Movement::Unload { to, append, keep_next } = movement(m, ctx, f, fleet.kind, clicked, *shift, false)? else {
                    return Err("fleet movement takes precedence".to_string().into());
                };
                let landing = |id| landing_army(m, actor, f, to, id);
                let u = landing(*army)?;
                if let Some(cancel) = mission::confirmation(m, f, *fleet)?.filter(|c| !c.covered_by(&cancellation_posted)) {
                    let armies = submitted_armies.iter().copied().filter(|id| id == army || landing(*id).is_ok()).collect::<Vec<_>>();
                    let order = MissionCancelOrder::Unload { fleet: *fleet, armies: armies.into_boxed_slice(), shift: *shift };
                    return cancel.prompt(m, f, actor, destination, order).map(MoveOutcome::MissionCancel);
                }
                MovePlan { unit: u, to, append, keep_next, unload: true }
            }
            UnitMove::Direct { unit, shift, force_transport } => {
                let u = resolve(m, actor, *unit)?;
                // The selection checks missions before movement. Only a submitted,
                // eligible landing can take over the fleet's confirmation.
                let route = || movement(m, ctx, u, unit.kind, clicked, *shift, *force_transport);
                if let Some(cancel) = mission::confirmation(m, u, *unit)?.filter(|c| !c.covered_by(&cancellation_posted)) {
                    if unit.kind == MapUnitKind::Navy
                        && !submitted_armies.is_empty()
                        && matches!(route(), Ok(Movement::Unload { to, .. }) if submitted_armies.iter().any(|&id| landing_army(m, actor, u, to, id).is_ok()))
                    {
                        return Err("unloading requires an army ticket".to_string().into());
                    }
                    let order = MissionCancelOrder::Direct { unit: *unit, shift: *shift, force_transport: *force_transport };
                    return cancel.prompt(m, u, actor, destination, order).map(MoveOutcome::MissionCancel);
                }
                match route()? {
                    Movement::Retreat => return unit_command(m, u, true).map(MoveOutcome::Command),
                    Movement::Cancel => return unit_command(m, u, false).map(MoveOutcome::Command),
                    Movement::Direct { to, append, keep_next } => MovePlan { unit: u, to, append, keep_next, unload: false },
                    Movement::Transport => {
                        if unit.kind != MapUnitKind::Army || u.fleet(m)?.is_some() || u.movement_locked(m)? {
                            return Err("army cannot use automatic transport".to_string().into());
                        }
                        let group = TransportGroup { actor, destination, shift: *shift, force: *force_transport };
                        return Ok(MoveOutcome::Transport(group, *unit));
                    }
                    Movement::Unload { .. } => return Err("unloading requires an army ticket".to_string().into()),
                }
            }
        };
        let allocation = CommandStorage::allocate(m, MOVE_SIZE)?;
        let p = MOVE.call(
            m,
            [
                allocation.raw,
                unit.addr(),
                to.id(m)? as usize,
                usize::from(!append),
                0, // At 0xd43a15 BL is always zero. Forced transport never constructs this command.
                usize::from(!unload),
                usize::from(keep_next),
            ],
        )?;
        let cmd = allocation.constructed(p)?;
        // The receiver saves AL for its caller. Both verdicts go to the session.
        CHECK_MOVE.call(m, [cmd.raw])?;
        Ok(MoveOutcome::Command(cmd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{player::Player, CountryTable, NativeWorld};
    use eu4_harmony_core_native::{
        objects::Map,
        test_image::{Image, Object},
    };
    use std::cell::{Cell, RefCell};

    thread_local! {
        static FLEET: Cell<usize> = const { Cell::new(0) };
        static TARGET: Cell<usize> = const { Cell::new(0) };
        static ORIGIN: Cell<usize> = const { Cell::new(0) };
        static UNIT: Cell<usize> = const { Cell::new(0) };
        static STORAGE: Cell<usize> = const { Cell::new(0) };
        static SIZE: Cell<usize> = const { Cell::new(0) };
        static SAFE: Cell<usize> = const { Cell::new(usize::MAX) };
        static CHECKED: Cell<usize> = const { Cell::new(0) };
        static FREED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }
    extern "C" fn find(id: usize) -> usize {
        let address = if (Memory { base: 0 }).u64(id).unwrap() == 2 { FLEET.get() } else { UNIT.get() };
        address + Unit::ID_HOLDER
    }
    extern "C" fn allocate(size: usize) -> usize {
        SIZE.set(size);
        STORAGE.get()
    }
    extern "C" fn check(cmd: usize) -> usize {
        CHECKED.set(cmd);
        0
    }
    extern "C" fn no_load(_: usize, _: usize, _: usize) -> usize {
        0
    }
    extern "C" fn unblocked(_: usize, _: usize) -> usize {
        0
    }
    extern "C" fn no(_: usize) -> usize {
        0
    }
    extern "C" fn allowed(_: usize, _: usize) -> usize {
        1
    }
    extern "C" fn empty_route(_: usize, _: usize, _: usize, _: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
        1
    }
    extern "C" fn construct(raw: usize, _: usize, target: usize, _: usize, safe: usize, _: usize, _: usize) -> usize {
        TARGET.set(target);
        SAFE.set(safe);
        raw
    }
    extern "C" fn free(node: usize, _: usize) -> usize {
        FREED.with_borrow_mut(|v| v.push(node));
        0
    }

    const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
    const SELECTED: MapUnitId = MapUnitId { kind: MapUnitKind::Navy, id: 0x1234_5678_1234_5678 };
    fn with_unit(test: impl FnOnce(&Image, &World, &Object, &Object)) {
        let image = Image::new();
        for rva in prompt_test_functions() {
            image.function(rva, no as *const ());
        }
        let m = image.memory();
        let actor = ACTOR;
        let id = SELECTED;
        let provinces = Object::new(Province::SIZE * 5)
            .i32(Province::SIZE + Province::ID, 1)
            .i32(2 * Province::SIZE + Province::ID, 2)
            .i32(3 * Province::SIZE + Province::ID, 3)
            .i32(4 * Province::SIZE + Province::ID, 4)
            .points_to(4 * Province::SIZE + Province::GEOMETRY, Object::new(0x240))
            .points_to(Province::SIZE + Province::GEOMETRY, Object::new(0x240).u8(ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND));
        let first = provinces.at() as u64;
        let map = Object::new(0x800).u64(Map::PROVINCES, first).u64(Map::PROVINCES + 8, first + (5 * Province::SIZE) as u64);
        let world = Object::new(SUPPRESS_PROMPTS + 8)
            .u64(NativeWorld::PROVINCES, first)
            .points_to(8, Object::new(Country::UNITS + list::SIZE).u64(Country::TAG, actor.0));
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            countries: CountryTable::from_addr(world.at()).unwrap(),
            date: 0,
            player: Player::Plays(actor),
        };
        let unit = Object::new(0x300)
            .vector(Unit::REGIMENTS, &[1])
            .u64(0, m.at(classes::FLEET) as u64)
            .u64(Unit::ID, id.id)
            .u64(Unit::OWNER, actor.0)
            .u64(Unit::LOCATION, first + Province::SIZE as u64)
            .u64(MANAGER, world.at() as u64);
        UNIT.set(unit.at());
        image
            .u64(globals::MAP, map.at() as u64)
            .u64(classes::FLEET + Unit::LOCKED_IN_MOVE_SLOT, no as *const () as usize as u64)
            .i32(globals::SPECIAL_COUNTRIES[0], 7)
            .u64(classes::FLEET + RETREAT_SLOT, no as *const () as usize as u64)
            .function(mission::LOAD.rva(), no_load as *const ())
            .function(CHECK_RETREAT.rva(), check as *const ())
            .function(NEIGHBOR.rva(), allowed as *const ())
            .function(FIND_ID.rva(), find as *const ())
            .function(game_heap::NEW.rva(), allocate as *const ())
            .function(CHECK_CANCEL.rva(), check as *const ())
            .function(CHECK_MOVE.rva(), check as *const ())
            .function(END.rva(), no as *const ())
            .function(BLOCKED.rva(), unblocked as *const ())
            .function(CAN_MOVE.rva(), allowed as *const ())
            .function(ROUTE_QUERY.rva(), empty_route as *const ())
            .function(MOVE.rva(), construct as *const ());
        SIZE.set(0);
        test(&image, &ctx, &unit, &provinces);
    }

    extern "C" fn yes(_: usize) -> usize {
        1
    }

    #[test]
    fn movement_rechecks_visibility_at_the_current_location() {
        with_unit(|image, _, _, provinces| {
            let m = image.memory();
            assert!(resolve(m, ACTOR, SELECTED).is_ok());
            provinces.set(Province::SIZE + Province::FOGGED, &[Province::FOGGED_BIT]);
            provinces.set(Province::SIZE + Province::HIDDEN, &[Province::HIDDEN_BIT]);
            assert!(resolve(m, ACTOR, SELECTED).is_err());
        });
    }

    #[test]
    fn blocked_precedes_same_province_cancel_and_combat_retreat() {
        with_unit(|image, ctx, unit, _| {
            let m = image.memory();
            let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
            unit.set(0, &m.at(classes::ARMY).to_le_bytes());
            image
                .u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, no as *const () as usize as u64)
                .u64(classes::ARMY + RETREAT_SLOT, yes as *const () as usize as u64)
                .function(BLOCKED.rva(), allowed as *const ());
            let order = UnitMove::Direct { unit: army, shift: false, force_transport: false };
            let run = || NativeCommand::move_units(m, ctx, ACTOR, ProvinceId::new(1).unwrap(), &order, |_, _| false, &[]);
            let storage = Object::new(CANCEL_SIZE);
            STORAGE.set(storage.at());
            assert_eq!(run().err().unwrap().message, "movement blocked");
            unit.set(Unit::BATTLE, &unit.at().to_le_bytes());
            assert_eq!(run().err().unwrap().message, "movement blocked");
            assert_eq!(SIZE.get(), 0);
            image.function(BLOCKED.rva(), unblocked as *const ());
            let MoveOutcome::Command(cmd) = run().unwrap() else { panic!() };
            assert_eq!(SIZE.get(), 0x60);
            assert_eq!(CHECKED.get(), cmd.raw);
            assert_eq!(m.ptr(cmd.raw).unwrap(), m.at(RETREAT_VTABLE));
            assert_eq!(m.u32(cmd.raw + 0x44).unwrap(), 0x2b34);
            assert_eq!(m.ptr(cmd.raw + 0x50).unwrap(), unit.at());
            assert_eq!(m.u64(cmd.raw + 0x58).unwrap(), army.id);
            super::super::tracking::assert_posted_and_executed(image, cmd);
        });
    }

    #[test]
    fn combat_port_and_exploration_waypoint_reach_the_move_constructor() {
        extern "C" fn rewrite(_: usize, from: usize, out: usize) -> usize {
            (Memory { base: 0 }).write(out, &from.to_le_bytes()).unwrap();
            1
        }
        with_unit(|image, ctx, unit, provinces| {
            let m = image.memory();
            let storage = Object::new(MOVE_SIZE);
            STORAGE.set(storage.at());
            let port = provinces.at() + Province::SIZE;
            unit.set(Unit::BATTLE, &unit.at().to_le_bytes());
            unit.set(PREVIOUS_PROVINCE, &port.to_le_bytes());
            image.u64(classes::FLEET + Unit::CAN_ENTER, allowed as *const () as usize as u64);
            let run = || {
                let order = UnitMove::Direct { unit: SELECTED, shift: false, force_transport: false };
                let MoveOutcome::Command(cmd) = NativeCommand::move_units(m, ctx, ACTOR, ProvinceId::new(2).unwrap(), &order, |_, _| false, &[]).unwrap()
                else {
                    panic!()
                };
                super::super::tracking::assert_posted_and_executed(image, cmd);
                TARGET.get()
            };
            assert_eq!(run(), 1);
            image.u64(classes::FLEET + Unit::CAN_ENTER, unblocked as *const () as usize as u64);
            assert_eq!(run(), 2);
            unit.set(Unit::BATTLE, &0usize.to_le_bytes());
            let bits = Object::new(4);
            let clicked = 2 * Province::SIZE;
            provinces.set(clicked + Province::FOGGED, &[Province::UNDISCOVERED_BIT]);
            provinces.set(clicked + Province::DISCOVERED_BY, &bits.at().to_le_bytes());
            for (offset, value) in [(domain::WORD_CAPACITY, 1i32), (domain::WORD_COUNT, 1), (domain::BIT_COUNT, 2)] {
                provinces.set(clicked + domain::DISCOVERY + offset, &value.to_le_bytes());
            }
            image
                .function(KNOWN_TARGET.rva(), unblocked as *const ())
                .function(EXPLORATION_RULE.rva(), no as *const ())
                .u64(classes::FLEET + EXPLORATION_SLOT, yes as *const () as usize as u64)
                .function(EXPLORE_ROUTE.rva(), rewrite as *const ());
            assert_eq!(run(), 1);
        });
    }

    #[test]
    fn confirmed_missions_post_before_the_move_while_the_old_task_is_still_active() {
        extern "C" fn kind(task: usize) -> usize {
            (Memory { base: 0 }).u32(task + 8).unwrap() as usize
        }
        for (code, mission, check_rva, vtable, command_type, size) in [
            (0xf, ArmyMissionKind::Drilling, 0xd674b0, 0x1d1c780usize, 0x370a, 0x68),
            (0xd, ArmyMissionKind::RebelHunt, 0xd66bd0, 0x1d1ccc0, 0x2aa1, 0x80),
            (0xe, ArmyMissionKind::CarpetSiege, 0xd6cec0, 0x1d1bda8, 0x3bd7, 0x70),
        ] {
            with_unit(|image, ctx, unit, _| {
                let m = image.memory();
                let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
                unit.set(0, &m.at(classes::ARMY).to_le_bytes());
                image
                    .function(check_rva, check as *const ())
                    .function(SETTING.rva(), no as *const ())
                    .u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, no as *const () as usize as u64);
                let task = Object::new(16).points_to(0, Object::new(0x58).u64(0x50, kind as *const () as usize as u64));
                let cancel = || NativeCommand::cancel_unit_mission(m, ctx, ACTOR, army, mission);
                assert!(cancel().is_err());
                unit.set(Unit::TASK, &task.at().to_le_bytes());
                assert!(cancel().is_err());
                assert_eq!(SIZE.get(), 0);
                task.set(8, &u32::to_le_bytes(code));
                assert!(cancel().is_err(), "army absent from country list");
                let node = Object::new(list::NODE_SIZE).u64(list::ITEM, unit.at() as u64);
                m.write(crate::country(m, ctx, ACTOR).unwrap().addr() + Country::UNITS, &node.at().to_le_bytes()).unwrap();
                if mission == ArmyMissionKind::Drilling {
                    image.function(MAY_DRILL.rva(), no_load as *const ());
                    assert!(cancel().is_err(), "drilling is unavailable");
                    image.function(MAY_DRILL.rva(), yes as *const ());
                }
                let storage = Object::new(size);
                storage.set(0, &vec![0xff; size]);
                STORAGE.set(storage.at());
                let cancel = cancel().unwrap();
                assert_eq!(CHECKED.get(), cancel.raw);
                assert_eq!(SIZE.get(), size);
                assert_eq!(m.ptr(cancel.raw).unwrap(), m.at(vtable));
                assert_eq!(m.u32(cancel.raw + 0x44).unwrap(), command_type);
                assert_eq!(m.ptr(cancel.raw + 0x50).unwrap(), unit.at());
                assert_eq!(m.u64(cancel.raw + 0x58).unwrap(), army.id);
                if mission == ArmyMissionKind::RebelHunt {
                    assert_eq!(m.ptr(cancel.raw + 0x60).unwrap(), m.at(0x1c3a638usize));
                    assert_eq!(m.u64(cancel.raw + 0x68).unwrap(), 0);
                    assert_eq!(m.u64(cancel.raw + 0x70).unwrap(), 0);
                    assert_eq!(m.u8(cancel.raw + 0x78).unwrap(), 0x35);
                } else {
                    assert_eq!(m.u8(cancel.raw + 0x60).unwrap(), 0x35);
                    if mission == ArmyMissionKind::CarpetSiege {
                        assert_eq!(m.u64(cancel.raw + 0x64).unwrap(), 0);
                    }
                }
                let movement = Object::new(MOVE_SIZE);
                STORAGE.set(movement.at());
                let order = UnitMove::Direct { unit: army, shift: false, force_transport: false };
                let MoveOutcome::Command(cmd) =
                    NativeCommand::move_units(m, ctx, ACTOR, ProvinceId::new(2).unwrap(), &order, |id, kind| id == army && kind == mission, &[]).unwrap()
                else {
                    panic!()
                };
                assert_eq!(CHECKED.get(), cmd.raw);
                assert_eq!(SIZE.get(), MOVE_SIZE);
                assert_eq!(TARGET.get(), 2);
                super::super::tracking::assert_posted_in_order(image, [cancel, cmd]);
            });
        }
    }

    #[test]
    fn unload_accepts_the_last_visible_army_even_when_cargo_continues() {
        let m = Memory { base: 0 };
        let army = Object::new(8);
        let unit = Unit::from_addr(army.at()).unwrap();
        let fleet = Object::new(Unit::ABOARD + list::SIZE).list(Unit::ABOARD, vec![(Object::new(8), true), (army, false), (Object::new(8), false)]);
        let fleet = Unit::from_addr(fleet.at()).unwrap();
        assert!(!aboard_prefix(&m, fleet, unit, 1).unwrap());
        assert!(aboard_prefix(&m, fleet, unit, 2).unwrap());
    }

    #[test]
    fn unload_rejects_an_empty_army_before_testing_its_landing() {
        with_transport(|image, ctx, unit, _| {
            let m = image.memory();
            let fleet = FLEET.get();
            unit.set(Unit::FLEET, &fleet.to_le_bytes());
            let node = Object::new(list::NODE_SIZE).u64(list::ITEM, unit.at() as u64);
            m.write(fleet + Unit::ABOARD, &node.at().to_le_bytes()).unwrap();
            m.write(fleet + Unit::ABOARD + list::COUNT, &1i32.to_le_bytes()).unwrap();
            image.function(CAN_MOVE.rva(), unblocked as *const ()).function(UNLOAD.rva(), allowed as *const ());
            let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
            let order = UnitMove::Unload { fleet: MapUnitId { kind: MapUnitKind::Navy, id: 2 }, army, shift: false };
            unit.set(Unit::REGIMENTS, &[0; 24]);
            let result = NativeCommand::move_units(m, ctx, ACTOR, ProvinceId::new(1).unwrap(), &order, |_, _| false, &[]);
            assert_eq!(result.err().unwrap().message, "unit cannot accept movement");
            assert_eq!(SIZE.get(), 0);
        });
    }

    #[test]
    fn unload_ticket_rechecks_the_fleet_route_before_the_army() {
        with_unit(|image, ctx, _, _| {
            let army = MapUnitId { kind: MapUnitKind::Army, id: 3 };
            let order = UnitMove::Unload { fleet: SELECTED, army, shift: false };
            let result = NativeCommand::move_units(image.memory(), ctx, ACTOR, ProvinceId::new(2).unwrap(), &order, |_, _| false, &[]);
            assert_eq!(result.err().unwrap().message, "fleet movement takes precedence");
            assert_eq!(SIZE.get(), 0);
        });
    }

    #[test]
    fn current_province_cancels_unless_appending_and_both_zero_checks_still_post() {
        with_unit(|image, ctx, unit, _| {
            let m = image.memory();
            let step = Object::new(list::NODE_SIZE).i32(list::ITEM, 1);
            for (shift, count, expected) in [(false, 1i32, CANCEL_SIZE), (true, 0, CANCEL_SIZE), (true, 1, MOVE_SIZE)] {
                unit.set(Unit::PATH, &(if count == 0 { 0 } else { step.at() }).to_le_bytes());
                unit.set(Unit::PATH + list::COUNT, &count.to_le_bytes());
                let storage = Object::new(expected);
                STORAGE.set(storage.at());
                CHECKED.set(0);
                let order = UnitMove::Direct { unit: SELECTED, shift, force_transport: false };
                let MoveOutcome::Command(cmd) = NativeCommand::move_units(m, ctx, ACTOR, ProvinceId::new(1).unwrap(), &order, |_, _| false, &[]).unwrap()
                else {
                    panic!()
                };
                assert_eq!(SIZE.get(), expected);
                assert_eq!(CHECKED.get(), storage.at());
                if expected == MOVE_SIZE {
                    assert_eq!(SAFE.get(), 0);
                } else {
                    assert_eq!(m.ptr(cmd.raw).unwrap(), m.at(CANCEL_VTABLE));
                    assert_eq!(m.u32(cmd.raw + 8).unwrap(), 0x165);
                    assert_eq!(m.u64(cmd.raw + 0x30).unwrap(), 15);
                    assert_eq!(m.i32(cmd.raw + 0x38).unwrap(), -1);
                    assert_eq!(m.u32(cmd.raw + 0x44).unwrap(), 0x28b2);
                    assert_eq!(m.u64(cmd.raw + 0x48).unwrap(), 0xffff);
                    assert_eq!(m.ptr(cmd.raw + 0x50).unwrap(), unit.at());
                    assert_eq!(m.u64(cmd.raw + 0x58).unwrap(), SELECTED.id);
                    assert_eq!(m.u16(cmd.raw + 0x60).unwrap(), 0x101);
                }
                super::super::tracking::assert_posted_and_executed(image, cmd);
            }
        });
    }

    fn with_transport(test: impl FnOnce(&Image, &World, &Object, &Object)) {
        extern "C" fn can_transport(_: usize, _: usize, from: usize, _: usize) -> usize {
            ORIGIN.set(from);
            1
        }
        extern "C" fn end(_: usize) -> usize {
            TARGET.get()
        }
        extern "C" fn candidates(_: usize, out: usize, _: usize) -> usize {
            let m = Memory { base: 0 };
            FLEET.with(|fleet| {
                let start = fleet.as_ptr() as usize;
                for (i, ptr) in [start, start + 8, start + 8].into_iter().enumerate() {
                    m.write(out + i * 8, &ptr.to_le_bytes()).unwrap();
                }
            });
            out
        }
        extern "C" fn transport(raw: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
            raw
        }
        with_unit(|image, ctx, unit, provinces| {
            let m = image.memory();
            let fleet = Object::new(0x300)
                .u64(0, m.at(classes::FLEET) as u64)
                .u64(Unit::ID, 2)
                .u64(Unit::OWNER, ACTOR.0)
                .u64(MANAGER, unit.at() as u64)
                .u64(Unit::LOCATION, provinces.at() as u64)
                .vector(Unit::REGIMENTS, &[1]);
            FLEET.set(fleet.at());
            image
                .function(SETTING.rva(), yes as *const ())
                .function(CAN_TRANSPORT.rva(), can_transport as *const ())
                .function(TRANSPORTS.rva(), candidates as *const ())
                .function(game_heap::DELETE.rva(), unblocked as *const ())
                .function(END.rva(), end as *const ())
                .function(SHIP_ROOM.rva(), yes as *const ())
                .function(CAN_EXPLORE.rva(), allowed as *const ())
                .function(TRANSPORT.rva(), transport as *const ());
            unit.set(0, &m.at(classes::ARMY).to_le_bytes());
            unit.set(Unit::LOCATION, &(provinces.at() + 2 * Province::SIZE).to_le_bytes());
            image.u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, no as *const () as usize as u64);
            test(image, ctx, unit, provinces);
        });
    }

    #[test]
    fn adjacent_sea_without_a_fleet_still_posts_the_checked_move() {
        extern "C" fn no_route(_: usize, _: usize, _: usize, _: usize, _: usize, _: usize, _: usize, _: usize) -> usize {
            0
        }
        with_unit(|image, ctx, unit, _| {
            let m = image.memory();
            unit.set(0, &m.at(classes::ARMY).to_le_bytes());
            image
                .u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, no as *const () as usize as u64)
                .function(ROUTE_QUERY.rva(), no_route as *const ())
                .function(SETTING.rva(), no as *const ());
            let storage = Object::new(MOVE_SIZE);
            STORAGE.set(storage.at());
            let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
            let order = UnitMove::Direct { unit: army, shift: false, force_transport: false };
            let MoveOutcome::Command(cmd) = NativeCommand::move_units(m, ctx, ACTOR, ProvinceId::new(4).unwrap(), &order, |_, _| false, &[]).unwrap() else {
                panic!()
            };
            assert_eq!(TARGET.get(), 4);
            assert_eq!(CHECKED.get(), storage.at());
            super::super::tracking::assert_posted_and_settled(image, cmd, super::super::tracking::CommandOutcome::Rejected);
        });
    }

    #[test]
    fn disabled_automatic_transport_rejects_an_unreachable_destination() {
        with_transport(|image, ctx, _, _| {
            image.function(SETTING.rva(), no as *const ()).function(NEIGHBOR.rva(), unblocked as *const ());
            let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
            ORIGIN.set(0);
            for force_transport in [false, true] {
                let order = UnitMove::Direct { unit: army, shift: false, force_transport };
                let result = NativeCommand::move_units(image.memory(), ctx, ACTOR, ProvinceId::new(1).unwrap(), &order, |_, _| false, &[]);
                assert_eq!(result.err().unwrap().message, "destination is not reachable");
                assert_eq!(ORIGIN.get(), 0);
                assert_eq!(SIZE.get(), 0);
            }
        });
    }

    #[test]
    fn shift_checks_transport_from_the_path_end_but_sea_discovery_from_the_current_province() {
        thread_local! {
            static SEA_STEP: Cell<usize> = const { Cell::new(0) };
            static SEA_ORIGIN: Cell<usize> = const { Cell::new(0) };
        }
        extern "C" fn sea_route(_: usize, _: usize, from: usize, _: usize, header: usize, options: usize, _: usize, _: usize) -> usize {
            let m = Memory { base: 0 };
            if m.u8(options + TRANSPORT_ROUTE).unwrap() == 0 {
                return 0;
            }
            SEA_ORIGIN.set(from);
            m.write(header + list::HEAD, &SEA_STEP.get().to_le_bytes()).unwrap();
            1
        }
        with_transport(|image, ctx, unit, provinces| {
            let m = image.memory();
            image
                .function(NEIGHBOR.rva(), unblocked as *const ())
                .function(CAN_EXPLORE.rva(), unblocked as *const ())
                .function(ROUTE_QUERY.rva(), sea_route as *const ());
            let step = Object::new(list::NODE_SIZE).i32(list::ITEM, 3);
            unit.set(Unit::PATH, &step.at().to_le_bytes());
            unit.set(Unit::PATH + list::TAIL, &step.at().to_le_bytes());
            unit.set(Unit::PATH + list::COUNT, &1i32.to_le_bytes());
            let path_end = provinces.at() + 3 * Province::SIZE;
            let current = m.ptr(unit.at() + Unit::LOCATION).unwrap();
            assert_ne!(current, path_end);
            TARGET.set(path_end);
            let sea = Object::new(list::NODE_SIZE).i32(list::ITEM, 4).points_to(list::NEXT, Object::new(list::NODE_SIZE).i32(list::ITEM, 1));
            SEA_STEP.set(sea.at());
            let dest = ProvinceId::new(1).unwrap();
            let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
            let order = UnitMove::Direct { unit: army, shift: true, force_transport: false };
            let MoveOutcome::Transport(group, id) = NativeCommand::move_units(m, ctx, ACTOR, dest, &order, |_, _| false, &[]).unwrap() else { panic!() };
            let prompt = group.prompt(m, ctx, vec![id]).unwrap();
            assert!(prompt.shift);
            assert_eq!(ORIGIN.take(), path_end);
            assert_eq!(SEA_ORIGIN.take(), current);
            let confirmed = ConfirmedTransport::new(&prompt.armies, &prompt.candidate_fleets, prompt.force, prompt.shift).unwrap();
            let storage = Object::new(TRANSPORT_SIZE);
            STORAGE.set(storage.at());
            let MoveOutcome::Command(cmd) = NativeCommand::move_units(m, ctx, ACTOR, dest, &UnitMove::AutoTransport(confirmed), |_, _| false, &[]).unwrap()
            else {
                panic!()
            };
            assert_eq!(ORIGIN.take(), path_end);
            assert_eq!(SEA_ORIGIN.take(), current);
            super::super::tracking::assert_posted_and_executed(image, cmd);
        });
    }

    #[test]
    fn forced_transport_prompts_then_rechecks_the_shifted_origin_on_confirmation() {
        with_transport(|image, ctx, _, provinces| {
            let m = image.memory();
            let dest = ProvinceId::new(1).unwrap();
            let army = MapUnitId { kind: MapUnitKind::Army, ..SELECTED };
            let order = UnitMove::Direct { unit: army, shift: true, force_transport: true };
            TARGET.set(provinces.at() + Province::SIZE);
            let MoveOutcome::Transport(group, id) = NativeCommand::move_units(m, ctx, ACTOR, dest, &order, |_, _| false, &[]).unwrap() else { panic!() };
            let prompt = group.prompt(m, ctx, vec![id]).unwrap();
            assert_eq!(SIZE.get(), 0);
            assert_eq!(prompt.actor, ACTOR);
            assert_eq!(prompt.destination, dest);
            assert!(prompt.force && prompt.shift);
            assert_eq!(&*prompt.armies, &[army]);
            assert_eq!(&*prompt.candidate_fleets, &[MapUnitId { kind: MapUnitKind::Navy, id: 2 }]);
            let confirmed = ConfirmedTransport::new(&prompt.armies, &prompt.candidate_fleets, prompt.force, prompt.shift).unwrap();
            ORIGIN.set(0);
            let storage = Object::new(TRANSPORT_SIZE);
            STORAGE.set(storage.at());
            let MoveOutcome::Command(cmd) = NativeCommand::move_units(m, ctx, ACTOR, dest, &UnitMove::AutoTransport(confirmed), |_, _| false, &[]).unwrap()
            else {
                panic!()
            };
            assert_eq!(ORIGIN.get(), TARGET.get());
            assert_eq!(SIZE.get(), TRANSPORT_SIZE);
            super::super::tracking::assert_posted_and_executed(image, cmd);
        });
    }

    #[test]
    fn post_query_live_path_read_failure_disarms_node_deletion() {
        extern "C" fn change_path(_: usize, unit: usize, _: usize, _: usize, header: usize, _: usize, _: usize, _: usize) -> usize {
            let m = Memory { base: 0 };
            let node = STORAGE.get().to_le_bytes();
            m.write(header, &node).unwrap();
            m.write(unit + Unit::PATH, &node).unwrap();
            1
        }
        let image = Image::new();
        image.function(ROUTE_QUERY.rva(), change_path as *const ()).function(game_heap::DELETE.rva(), free as *const ());
        let node = Object::new(list::NODE_SIZE);
        node.set(list::NEXT, &node.at().to_le_bytes());
        STORAGE.set(node.at());
        let unit = Object::new(0x300);
        let province = Object::new(64).i32(Province::ID, 1);
        let ctx = World {
            world: NativeWorld::from_addr(unit.at()).unwrap(),
            countries: CountryTable::from_addr(unit.at()).unwrap(),
            date: 0,
            player: Player::Plays(Tag(0)),
        };
        let result = route(image.memory(), &ctx, Unit::from_addr(unit.at()).unwrap(), province.at(), Province::from_addr(province.at()).unwrap(), false);
        assert!(result.unwrap_err().message.contains("chain"));
        assert!(FREED.take().is_empty());
    }

    #[test]
    fn confirmed_armies_share_room_and_only_the_native_split_can_exceed_it() {
        let image = Image::new();
        let m = image.memory();
        let a = Object::new(0x50).vector(Unit::REGIMENTS, &[1, 2, 3]);
        let b = Object::new(0x50).vector(Unit::REGIMENTS, &[4, 5]);
        let armies = [a.at(), b.at()];
        assert!(check_capacity(m, &armies, 2, 5, |_| unreachable!()).is_ok());
        assert!(check_capacity(m, &armies, 2, 4, |_| unreachable!()).is_err());
        assert!(check_capacity(m, &armies, 1, 3, |_| unreachable!()).is_ok());
        let mut split = Vec::new();
        assert!(check_capacity(m, &armies, 1, 1, |army| {
            split.push(army);
            Ok(true)
        })
        .is_ok());
        assert_eq!(split, armies);
        assert!(check_capacity(m, &armies, 1, 1, |army| Ok(army != b.at())).is_err());
        assert!(check_capacity(m, &[a.at()], 1, 2, |_| Ok(false)).is_err());
        assert!(check_capacity(m, &[a.at()], 1, 2, |army| Ok(army == a.at())).is_ok());
        assert!(check_capacity(m, &[a.at()], 1, 0, |_| unreachable!()).is_err());
    }

    #[test]
    fn malformed_temporary_path_releases_each_owned_node_once_on_error() {
        let image = Image::new();
        image.function(game_heap::DELETE.rva(), free as *const ());
        let m = image.memory();
        let a = Object::new(list::NODE_SIZE);
        let b = Object::new(list::NODE_SIZE).u64(list::NEXT, a.at() as u64);
        a.set(list::NEXT, &b.at().to_le_bytes());
        let read = || -> GResult<()> {
            let mut path = TemporaryPath { memory: m, header: Default::default(), protected: HashSet::new() };
            path.header[0] = a.at();
            containers::nodes(m, path.header.as_ptr() as usize, crate::MAX_PROVINCES)?;
            Ok(())
        };
        assert!(read().is_err());
        assert_eq!(FREED.take(), [a.at(), b.at()]);
    }

    #[test]
    fn confirmation_cannot_substitute_a_fleet_for_an_army_or_repeat_an_id() {
        let a = MapUnitId { kind: MapUnitKind::Army, id: 1 };
        let f = MapUnitId { kind: MapUnitKind::Navy, id: 2 };
        assert!(ConfirmedTransport::new(&[a], &[f], true, false).is_some());
        assert!(ConfirmedTransport::new(&[a, a], &[f], true, false).is_none());
        assert!(ConfirmedTransport::new(&[f], &[a], true, false).is_none());
        assert!(ConfirmedTransport::new(&[a], &[], false, false).is_none());
    }
}
