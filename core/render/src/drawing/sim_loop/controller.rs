//! A local change of controller reads the session several times, then
//! refreshes the map and country pages. Only fog of war belongs to the world.
use super::*;
use eu4_harmony_core_native::hooked_memory;
use std::cell::Cell;
use std::sync::atomic::AtomicBool;

const CONTROLLER_NOTICE: usize = 0x1fc23b0;
const SUPPRESS_RECALCULATION: usize = 0x460;
static SUPPRESSED: AtomicBool = AtomicBool::new(false);
static FOG: domain::CheckedCall<0> = domain::CheckedCall::direct(0x763af0, "e8 eb 3a 0c 00", "refresh province visibility after a controller change");

#[derive(Clone, Copy)]
struct Change {
    pair: Session,
    colony: bool,
}

thread_local! {
    // Bound to one execution copy, through the calls to the world setter.
    static SWITCH: Cell<Option<Change>> = const { Cell::new(None) };
}

pub(super) fn sample(m: &Memory, idler: usize) {
    if idler != 0 {
        SUPPRESSED.store(m.u8(idler + SUPPRESS_RECALCULATION) != Ok(0), Ordering::Release);
    }
}

// Release, war and other actions ask the idler whether multiplayer rules
// apply. Ordered simulation is single-player and takes the game's false exit.
mid_hook! {
    RUIN_RULE(ctx) -> Native = 0x3ed4b0, SinglePlayer = 0x3ed50b => {
        if (on_sim() || super::super::on_sim_work()) && super::super::panels::pass::ordered_mode() {
            return Exit::SinglePlayer;
        }
        ctx.rcx = hooked_memory().ptr(ctx.rbx + World::MAP_MANAGER).unwrap_or(0);
        Exit::Native
    }
}

enum Controller {
    Native,
    Ordered(Change),
    Refused,
}

fn released(status: Option<native_commands::TicketStatus>, collected: bool, outcome: TicketOutcome) -> bool {
    use native_commands::{CommandOutcome, TicketStatus};
    match status {
        Some(TicketStatus::Settled { outcome, .. }) => outcome == CommandOutcome::Executed,
        None => collected && outcome == TicketOutcome::Executed,
        _ => false,
    }
}

fn controller(world: usize, command: usize) -> Controller {
    if !on_sim() && !super::super::on_sim_work() {
        return Controller::Native;
    }
    let session = current_sp_session().filter(|s| s.world == world);
    let tracked = TRACKED_TICKETS.lock().unwrap();
    for (&ticket, order) in tracked.iter() {
        let Some(release) = order.control_after else { continue };
        if !native_commands::ticket_object_trace(ticket).is_some_and(|trace| trace.exec_cmd == command) {
            continue;
        }
        // During one batch the release receipt is still in the native tracker.
        // Across batches the group remembers its outcome after collection.
        let Some(group) = &order.group else { return Controller::Refused };
        let mut outcome = group.lock().unwrap();
        if let Some(session) = session.filter(|_| released(native_commands::ticket_status(release), !tracked.contains_key(&release), *outcome)) {
            return Controller::Ordered(Change { pair: session, colony: true });
        }
        *outcome = TicketOutcome::Rejected;
        return Controller::Refused;
    }
    // Other single-player controller commands share the same native
    // execution path. They have no colony dialog or follow-up country page.
    match session {
        Some(pair) => Controller::Ordered(Change { pair, colony: false }),
        None => Controller::Refused,
    }
}

#[test]
fn country_control_waits_for_the_release_receipt() {
    use native_commands::{CommandOutcome, TicketStatus};
    let settled = |outcome| Some(TicketStatus::Settled { outcome, postponements: 0 });
    let ok = |status| released(status, false, TicketOutcome::Executed);
    assert!(ok(settled(CommandOutcome::Executed)));
    assert!(!ok(settled(CommandOutcome::Rejected)));
    assert!(!ok(Some(TicketStatus::Queued)));
    assert!(!ok(Some(TicketStatus::Transferred { postponements: 1 })));
    assert!(!ok(None));
    assert!(released(None, true, TicketOutcome::Executed));
    assert!(!released(None, true, TicketOutcome::Revoked));
}

// In the single-player controller path the nonvolatile RSI holds the session
// for the rest of this function. Other paths retain the game's idler.
mid_hook! {
    FIRST_SESSION(ctx) -> Native = 0x2777c8, Local = 0x2777d4, Skip = 0x278bc3 => {
        match controller(ctx.rax, ctx.rdi) {
            Controller::Native => {
                ctx.rsi = hooked_memory().ptr(ctx.rax + World::MAP_MANAGER).unwrap_or(0);
                Exit::Native
            }
            Controller::Ordered(change) => {
                SWITCH.set(Some(change));
                ctx.rsi = change.pair.session;
                ctx.rax = change.pair.session;
                Exit::Local
            }
            Controller::Refused => Exit::Skip,
        }
    }
}

fn local(receiver: usize) -> bool {
    SWITCH.get().is_some_and(|s| s.pair.session == receiver)
}

mid_hook! {
    LOCAL_PLAYER(ctx) -> Native = 0x2781df, Local = 0x2781e5 => {
        if local(ctx.rsi) {
            ctx.rax = ctx.rsi;
            return Exit::Local;
        }
        ctx.rax = hooked_memory().ptr(ctx.rsi).unwrap_or(0);
        ctx.rcx = ctx.rsi;
        Exit::Native
    }
}

mid_hook! {
    RECALCULATE(ctx) -> Native = 0x2788d5, Local = 0x2788eb, Skip = 0x27892c => {
        if local(ctx.rsi) {
            ctx.rax = ctx.rsi;
            return if SUPPRESSED.load(Ordering::Acquire) { Exit::Skip } else { Exit::Local };
        }
        ctx.rax = hooked_memory().ptr(ctx.rsi).unwrap_or(0);
        ctx.rcx = ctx.rsi;
        Exit::Native
    }
}

mid_hook! {
    TABS(ctx) -> Native = 0x278a9a, Local = 0x278bc3 => {
        if local(ctx.rsi) {
            SWITCH.set(None);
            return Exit::Local;
        }
        ctx.rax = hooked_memory().ptr(ctx.rsi).unwrap_or(0);
        ctx.rcx = ctx.rsi;
        Exit::Native
    }
}

mid_hook! {
    REFRESH(ctx) -> Native = 0x278809, Local = 0x278898 => {
        let m = hooked_memory();
        if local(ctx.rsi) {
            if let (Some(change), Some(context), Ok(tag)) = (SWITCH.get(), WORLD_EXECUTOR.active_context(), m.u64(ctx.r12)) {
                super::super::panels::map_prompts::colony::switching(context.root(), Tag(tag), change.colony);
            }
            if let Err(error) = FOG.target().call(&m, []) {
                log_once!("drawing: controller visibility unavailable: {error}");
            }
            ctx.rax = ctx.rsi;
            return Exit::Local;
        }
        ctx.rcx = m.at(CONTROLLER_NOTICE);
        Exit::Native
    }
}

// The controller setter tests the session's multiplayer flags before
// relinquishing the old country and assigning the new one.
macro_rules! setter {
    ($name:ident, $call:literal, $read:literal) => {
        mid_hook! {
            $name(ctx) -> Native = $call, Local = $read => {
                if let Some(session) = SWITCH.get().map(|s| s.pair).filter(|s| s.world == ctx.rsi) {
                    ctx.rax = session.session;
                    return Exit::Local;
                }
                ctx.rcx = hooked_memory().ptr(ctx.rsi + World::MAP_MANAGER).unwrap_or(0);
                Exit::Native
            }
        }
    };
}
setter!(OLD_COUNTRY, 0x76b699, 0x76b6a2);
setter!(NEW_COUNTRY, 0x76b8b3, 0x76b8bc);

pub(super) fn points() -> Vec<Point> {
    vec![
        FOG.point(),
        Point::mid_hook(0x3ed4a9, "48 8b 8b 00 1e 00 00", "skip the idler's multiplayer check during ordered simulation", &RUIN_RULE)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x3ed4b0, "e8 5b d5 2f 00 84 c0 74 52", "check whether the rule against nation ruining applies"),
        Point::keep(0x3ed50b, "48 8b 5c 24 30 32 c0 48 83 c4 20", "no multiplayer restriction on this action"),
        Point::keep(0x277590, "48 8b f9", "controller command execution copy"),
        Point::method(MAP_MANAGER, 0x148, 0x802500, "controller recalculation predicate"),
        Point::keep(0x802500, "0f b6 81 60 04 00 00 c3", "controller recalculation flag").uses(&[SUPPRESS_RECALCULATION]),
        Point::mid_hook(0x2777c1, "48 8b b0 00 1e 00 00", "use the active session for a controller change", &FIRST_SESSION).uses(&[World::MAP_MANAGER]),
        Point::keep(0x2777c8, "48 8b 06 48 8b ce ff 90 80 00 00 00", "controller session lookup"),
        Point::keep(0x2777d4, "41 8b 4c 24 18", "controller human sender"),
        Point::mid_hook(0x2781d9, "48 8b 06 48 8b ce", "compare the local controller sender", &LOCAL_PLAYER),
        Point::keep(0x2781df, "ff 90 80 00 00 00", "controller local session"),
        Point::keep(0x2781e5, "8b 88 8c 00 00 00", "local sender").uses(&[GameSession::SENDER]),
        Point::mid_hook(0x278802, "48 8d 0d a7 9b d4 01", "leave player display changes to the new publication", &REFRESH).uses(&[CONTROLLER_NOTICE]),
        Point::keep(0x278809, "e8 22 6f 25 01", "controller notice lookup"),
        Point::keep(0x278898, "8b 88 8c 00 00 00 3b 4f 58", "match the sender before assigning the world player").uses(&[GameSession::SENDER]),
        Point::keep(0x2788a3, "49 8b 14 24 49 8b cf e8 91 af 4e 00", "assign the new player's country tag"),
        Point::mid_hook(0x2788cf, "48 8b 06 48 8b ce", "use the published controller recalculation flag", &RECALCULATE),
        Point::keep(0x2788d5, "ff 90 48 01 00 00 84 c0 75 4d 48 8b 06 48 8b ce ff 90 80 00 00 00", "native recalculation predicate and session lookup"),
        Point::keep(0x2788eb, "80 b8 d7 07 00 00 00", "session recalculation condition"),
        Point::keep(0x27892c, "4c 8d 2d b5 5e 9d 01", "controller handover after recalculation"),
        Point::mid_hook(0x278a94, "48 8b 06 48 8b ce", "refresh tabs under GUI ownership", &TABS),
        Point::keep(0x278a9a, "ff 90 88 03 00 00", "controller in-game predicate"),
        Point::keep(0x278bc3, "48 81 c4 98 01 00 00", "controller command epilogue"),
        Point::mid_hook(0x76b692, "48 8b 8e 00 1e 00 00", "use the active session when relinquishing a country", &OLD_COUNTRY).uses(&[World::MAP_MANAGER]),
        Point::keep(0x76b699, "48 8b 01 ff 90 80 00 00 00", "old country session"),
        Point::keep(0x76b6a2, "80 78 54 00", "old country session flags"),
        Point::mid_hook(0x76b8ac, "48 8b 8e 00 1e 00 00", "use the active session when assigning a country", &NEW_COUNTRY).uses(&[World::MAP_MANAGER]),
        Point::keep(0x76b8b3, "48 8b 01 ff 90 80 00 00 00", "new country session"),
        Point::keep(0x76b8bc, "40 38 78 54", "new country session flags"),
    ]
}
