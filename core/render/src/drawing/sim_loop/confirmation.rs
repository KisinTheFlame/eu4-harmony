//! Resolve native pointers only at construction. Bind each dialog to its
//! own captured orders until the native function object is destroyed.
use super::*;
use commands::movement::{self, MAX_GROUP, MAX_UNITS};
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::{containers, objects::Unit, replace_hook};
use std::collections::BTreeMap;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0xad0ba0, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "scope mission confirmations to one move", 3, Some(|_| begin_move()), Some(|_| end_move())),
        Point::keep(0xad0d77, "48 8d 05 aa 1c 21 01 48 89 03 48 8d 4b 08", "mission callback vtable and embedded array").uses(&[0x1ce2a28, 8]),
        Point::observe(0xad1770, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "bind mission orders to the new callback", 2, Some(|c| bind(&c.memory(), c.arg(0), c.arg(1))), None),
        Point::observe(0xad1ab0, "48 89 5c 24 10 57 48 83 ec 20 48 8b f9 b9 20 00 00 00", "copy mission orders with the callback", 1, None, Some(|c| {
            if let Some(dst) = c.result() { clone_callback(FuncObjAddr(c.arg(0)), FuncObjAddr(dst)); }
        })),
        Point::observe(0xad1a20, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 0f b6 da", "forget destroyed mission callbacks", 2, Some(|c| destroy(FuncObjAddr(c.arg(0)))), None),
        Point::replace_hook(0xad1a70, "48 89 5c 24 08 57 48 83 ec 20 48 8b 59 10 48 63 79 1c", "submit one complete mission confirmation", &CONFIRM_BATCH),
        Point::observe(0xd423b0, "48 89 5c 24 10 44 88 4c 24 20 4c 89 44 24 18", "capture stable unit and province identities for mission-cancel move confirmation", 4, None, Some(after_confirm_built)),
        Point::keep(0xd427ac, "41 8b 46 14 48 63 f8 48 c1 e7 06 49 03 7e 08 ff c0 41 89 46 14", "append a 64-byte mission confirmation").uses(&[8, 0x14]),
        Point::replace_hook(0xd5a520, "40 53 55 56 57 41 55 41 57 48 83 ec 28 48 63 41 2c", "confirm cancelling army missions before moving", &CONFIRM_MISSION_CANCEL_MOVE).uses(&[0x2c]),
        Point::keep(0xd5a548, "4c 8b 71 20", "mission confirmation army array").uses(&[0x20]),
        Point::keep(0xd5a567, "49 8b 47 08", "mission confirmation country").uses(&[8]),
        Point::keep(0xd5a986, "4d 8b 47 10", "mission confirmation moving unit").uses(&[0x10]),
        Point::keep(0xd5a9b7, "49 8b 4f 30 48 8b d8 41 0f b6 57 38", "mission confirmation destination and shift").uses(&[0x30, 0x38]),
        Point::keep(0xd5a7db, "48 8b 81 a0 5b 00 00 48 8b 88 28 02 00 00", "rebel hunt window").uses(&[0x5ba0, 0x228]),
        Point::keep(0xd5a907, "48 8b 81 a0 5b 00 00 48 8b 88 30 02 00 00 48 85 c9 74 20 48 8b 49 08 48 85 c9 74 17 44 38 a9 f5 00 00 00 74 0e 48 8b 41 30 48 83 c1 30 ff 90 90 00 00 00", "hide an open mission window after cancellation").uses(&[0x5ba0, 0x230, 8, 0xf5, 0x30, 0x90]),
    ]
}

replace_hook! {
    CONFIRM_MISSION_CANCEL_MOVE(_ctx) => {
        if super::super::panels::uses_ordered_inputs() { Replace::Return } else { Replace::Original }
    }
}

replace_hook! {
    CONFIRM_BATCH(ctx) => {
        if !super::super::panels::uses_ordered_inputs() { return Replace::Original; }
        if submit(FuncObjAddr(ctx.rcx)).is_none() {
            eu4_harmony_core_base::log_once!("drawing: refused mission confirmation");
        }
        Replace::Return
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct FuncObjAddr(pub(super) usize);

#[derive(Clone)]
struct CapturedBatch {
    context: WorldContext,
    entries: Vec<MissionMoveConfirmation>,
    consumed: bool,
}

const MAX_CONFIRMATIONS: usize = 256;
static CAPTURED_FUNCS: Mutex<BTreeMap<FuncObjAddr, CapturedBatch>> = Mutex::new(BTreeMap::new());
thread_local! {
    static STAGING: RefCell<Option<Vec<MissionMoveConfirmation>>> = const { RefCell::new(None) };
}

pub(super) fn begin_move() {
    STAGING.replace(super::super::panels::uses_ordered_inputs().then(Vec::new));
}

fn end_move() {
    STAGING.replace(None);
}

pub(in crate::drawing) fn reset() {
    end_move();
    CAPTURED_FUNCS.lock().unwrap().clear();
}

fn insert(table: &mut BTreeMap<FuncObjAddr, CapturedBatch>, addr: FuncObjAddr, batch: CapturedBatch) {
    if table.len() >= MAX_CONFIRMATIONS && !table.contains_key(&addr) {
        eu4_harmony_core_base::log_once!("drawing: refused another live mission callback at capacity");
        return;
    }
    table.insert(addr, batch);
}

pub(super) fn clone_callback(src: FuncObjAddr, dst: FuncObjAddr) {
    let mut table = CAPTURED_FUNCS.lock().unwrap();
    if let Some(batch) = table.get(&src).cloned() {
        insert(&mut table, dst, batch);
    }
}

pub(super) fn destroy(addr: FuncObjAddr) {
    CAPTURED_FUNCS.lock().unwrap().remove(&addr);
}

pub(super) fn bind(m: &Memory, dst_array: usize, src_array: usize) {
    let addr = FuncObjAddr(dst_array.wrapping_sub(8));
    if m.ptr(addr.0).ok() != Some(m.at(0x1ce2a28usize)) {
        return;
    }
    let Some(entries) = STAGING.with_borrow_mut(|s| s.as_mut().map(std::mem::take)) else { return };
    // Never submit a partial order if one of the native identities could not be captured.
    if entries.is_empty() || m.i32(src_array + 0x14).ok() != Some(entries.len() as i32) {
        return;
    }
    let Some(context) = WORLD_EXECUTOR.active_context() else { return };
    insert(&mut CAPTURED_FUNCS.lock().unwrap(), addr, CapturedBatch { context, entries, consumed: false });
}

fn after_confirm_built(call: &mut Call) {
    // Both return paths set only AL. The upper bytes can still hold a pointer.
    if call.result_as::<u8>() == Some(0) {
        let _ = capture(&call.memory(), call.arg(1));
    }
}

pub(super) fn capture(m: &Memory, array: usize) -> Option<()> {
    let n = STAGING.with_borrow(|s| s.as_ref().map(Vec::len))?;
    let count = containers::bounded(m.i32(array + 0x14).ok()?, MAX_ORDERED_INPUTS).ok()?;
    if count != n + 1 {
        return None;
    }
    let data = m.ptr(array + 8).ok()?;
    if data == 0 {
        return None;
    }
    let callback = data.checked_add(n * 0x40)?;
    let actor = Tag(m.u64(callback + 8).ok()?);
    let moving_unit = movement::identity(m, Unit::from_addr(m.ptr(callback + 0x10).ok()?)?).ok()??;
    let destination = ProvinceId::new(m.u32(m.ptr(callback + 0x30).ok()?.checked_add(game::Province::ID)?).ok()?)?;
    let shift = m.u8(callback + 0x38).ok()? != 0;
    let count = containers::bounded(m.i32(callback + 0x2c).ok()?, MAX_GROUP).ok()?;
    let array = m.ptr(callback + 0x20).ok()?;
    if count != 0 && array == 0 {
        return None;
    }
    let armies = (0..count)
        .map(|i| {
            let unit = Unit::from_addr(m.ptr(array.checked_add(i * 8)?).ok()?)?;
            let army = movement::identity(m, unit).ok()??;
            if army.kind != MapUnitKind::Army {
                return None;
            }
            Some((army, movement::current_mission(m, unit).ok()??))
        })
        .collect::<Option<_>>()?;
    STAGING.with_borrow_mut(|s| {
        s.as_mut()?.push(MissionMoveConfirmation { actor, moving_unit, armies, destination, shift });
        Some(())
    })
}

pub(super) fn submit(addr: FuncObjAddr) -> Option<Vec<Ticket>> {
    // Never lock the executor while holding the callback table during a viewer switch.
    let active = WORLD_EXECUTOR.active_context();
    let (ctx, entries) = {
        let mut table = CAPTURED_FUNCS.lock().unwrap();
        let batch = table.get_mut(&addr)?;
        if batch.consumed || !active.is_some_and(|active| active.root().same_context(&batch.context.root())) {
            return None;
        }
        batch.consumed = true;
        (batch.context, std::mem::take(&mut batch.entries))
    };
    let binding = WORLD_EXECUTOR.next_binding_lifetime();
    let inputs = entries
        .into_iter()
        .map(|request| {
            let payload = InputPayload::Command { command: OrderedCommand::ConfirmMissionCancelMove(request), binding };
            OrderedInput::new(WORLD_EXECUTOR.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)
        })
        .collect();
    WORLD_EXECUTOR.submit_batch(inputs).ok()
}

fn resolve(m: &Memory, ctx: &game::World, request: MissionMoveConfirmation) -> Option<Vec<OrderedCommand>> {
    let MissionMoveConfirmation { actor, moving_unit, armies, destination, shift } = request;
    if !actor.normal() || actor != ctx.player.own() || actor != ctx.player.seen_as() {
        return None;
    }
    let provinces = game::province_array(m, ctx.world).ok()?;
    let province = provinces.get(destination.get() as usize)?;
    if province.id(m).ok()? as u32 != destination.get() {
        return None;
    }
    let country = game::country(m, ctx, actor).ok()?;
    let live = containers::items(m, country.addr() + Country::UNITS, MAX_UNITS).ok()?;
    let lookup = |id: MapUnitId| {
        live.iter().find_map(|&addr| {
            let u = Unit::from_addr(addr)?;
            (u.id(m).ok()? == id.id && movement::identity(m, u).ok()?? == id && u.owner(m).ok()? == actor).then_some(u)
        })
    };
    let moving = lookup(moving_unit)?;
    let unit = moving_unit;
    let mut orders = Vec::new();
    for &(army, kind) in &armies {
        if army.kind != MapUnitKind::Army || movement::current_mission(m, lookup(army)?).ok()? != Some(kind) {
            return None;
        }
        orders.push(OrderedCommand::CancelUnitMission { actor, army, kind });
    }
    orders.push(OrderedCommand::MoveUnits { actor, destination, order: UnitMove::Direct { unit, shift, force_transport: false } });
    if unit.kind == MapUnitKind::Navy {
        for addr in containers::items(m, moving.addr() + Unit::ABOARD, MAX_GROUP).ok()? {
            let cargo = Unit::from_addr(addr)?;
            if let Some(army) = movement::identity(m, cargo).ok()? {
                orders.push(OrderedCommand::MoveUnits { actor, destination, order: UnitMove::Unload { fleet: unit, army, shift } });
            }
        }
    }
    Some(orders)
}

pub(super) fn execute_confirmation(
    m: &Memory,
    ctx: Option<&game::World>,
    request: MissionMoveConfirmation,
    ticket: Ticket,
    batch: &mut MovementBatch,
    root: PublicationRoot,
) -> OrderedInputReport {
    use OrderedInputReport::*;
    let refused = RefusedBeforePost { ticket, outcome: TicketOutcome::Rejected };
    let Some(ctx) = ctx else { return refused };
    let Some(orders) = resolve(m, ctx, request) else { return refused };
    if TRACKED_TICKETS.lock().unwrap().len() + orders.len() > commands::MAX_TRACKED_TICKETS {
        return refused;
    }
    let group = std::sync::Arc::new(Mutex::new(TicketOutcome::Executed));
    let mut prompt = None;
    let mut posted = false;
    let mut moved = false;
    for command in orders {
        let cancellation = matches!(command, OrderedCommand::CancelUnitMission { .. });
        if let OrderedCommand::CancelUnitMission { actor, army, kind } = command {
            if batch.cancellation_posted(actor, army, kind) {
                continue;
            }
        }
        let mut tracked = TrackedBusTicket::new(ticket);
        tracked.group = Some(group.clone());
        match post_command(m, ctx, command, &mut tracked, batch) {
            Some(CommandResult::Posted(cmd)) => {
                TRACKED_TICKETS.lock().unwrap().insert(cmd, tracked);
                posted = true;
                moved |= !cancellation;
            }
            Some(CommandResult::Transport(transport, army)) => {
                if let Ok(value) = transport.prompt(m, ctx, vec![army]) {
                    prompt = Some(value);
                    moved = true;
                }
            }
            _ if cancellation => break,
            _ => {}
        }
    }
    if let Some(prompt) = prompt {
        let writeback = SimulationWriteback { root: Some(root), kind: WritebackKind::AutoTransportPrompt { ticket, prompt } };
        return MovementPrompt { ticket, writeback, posted };
    }
    if !posted {
        if moved {
            return Settled { ticket, outcome: TicketOutcome::Executed };
        }
        return refused;
    }
    if !moved {
        *group.lock().unwrap() = TicketOutcome::Rejected;
    }
    CommandPosted { ticket, postponements: 0, settled: None }
}

pub(super) fn queue_hide(panel: ArmyMissionKind) {
    if panel == ArmyMissionKind::Drilling {
        return;
    }
    let kind = WritebackKind::HideMissionStatusPanel(panel);
    SIM_WRITEBACK_SINK.with_borrow_mut(|slot| {
        let Some(sink) = slot.as_mut() else { return };
        if sink.entries.len() < sink.limit && !sink.entries.iter().any(|entry| entry.kind == kind) {
            sink.entries.push(SimulationWriteback { root: sink.root, kind });
        }
    });
}

pub(in crate::drawing) fn hide_mission_window(m: &Memory, idler: usize, kind: ArmyMissionKind) -> Option<()> {
    let offset = match kind {
        ArmyMissionKind::RebelHunt => 0x228,
        ArmyMissionKind::CarpetSiege => 0x230,
        ArmyMissionKind::Drilling => return None,
    };
    let ptr = |addr| m.ptr(addr).ok().filter(|&p| p != 0);
    let panel = ptr(idler + 0x5ba0)?;
    let window = ptr(ptr(panel + offset)? + 8)?;
    if m.u8(window + 0xf5).ok()? != 0 {
        let receiver = window + 0x30;
        m.call(m.vslot(receiver, 0x90).ok()?, &[receiver]).ok()?;
    }
    Some(())
}
