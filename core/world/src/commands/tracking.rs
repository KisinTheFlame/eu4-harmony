//! Simulation-thread command construction, raw session admission, and exact
//! per-command lifecycle tracking (ADR publish-game-data-for-interface-reads,
//! docs/game/scripts/commands.md, "Following a local command through the queue").
//!
//! Keeps [`crate::game`] main-thread only while offering scoped `&Memory`
//! construction for written commands (`read` + `came_back`, skipping `refused`'s
//! pre-check) and native `click_custom_button` commands (`0x998d0`, whose native
//! constructor consumes its input game string). Accepted commands transfer
//! ownership to `CSession::Post` (`0x14ca2d0`); refused commands are destroyed
//! locally (`+0x0` with flag `1`).
//!
//! Tracking associates each [`CommandTicket`] privately across the three native
//! command instances:
//! 1. the original sender invocation into `CLocalCommandHandler::Post` (`0x1580370`),
//! 2. the successful push (`0x1580ff0` returning to `0x1580a38`) of the incoming
//!    command to the intended local handler (reporting [`CommandSubmission::Posted`]
//!    only after push succeeds),
//! 3. the transfer clone (`0x15801c0` at `0x15802eb`) into the execution list and
//!    through `CSession::Update`'s batch (`0x14ca870`): postponement (`0x14caa20`),
//!    hot-join discard (`0x14caae9`), check verdict (`0x14cab33`), execution
//!    (`0x14caf49`), and object destruction (`0x1580c5c`, `0x1580214`, `0x14cab1f`,
//!    `0x14cb13d`).
//!
//! Every native pointer association stays private to native execution and is
//! removed on destruction. Nested sends receive independent frames and never
//! replay an outer active item.

mod admission;
pub use admission::*;
mod ownership;
pub use ownership::*;
mod state;
pub use state::*;

use super::{read_verified, Object, QuestionId, Refused, Written, DESTROY, FREE, SESSION_EXECUTES, SESSION_EXECUTES_AFTER};
pub use crate::scripted_name::{AsScriptedName, ScriptedControlName, MAX_SCRIPTED_NAME_LEN};
use crate::{fail, Fail, GResult, Status, Tag};
use eu4_harmony_core_native::{
    game_heap, game_string,
    hooks::Call,
    memory::Memory,
    mid_hook,
    objects::{Application, GameSession},
    points::{GameFunction, Point},
    probes::{self, Boundary},
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

/// `(session, command) -> bool`: raw `CSession::Post` (`0x14ca2d0`). Takes
/// ownership of `command` only when it returns nonzero; leaves a refused
/// command alive for the caller to destroy.
pub const SESSION_POST_RAW: GameFunction<2> = GameFunction::at(0x14ca2d0);
/// `(command, from_tag, game_string_name, target_tag, province_id) -> command`:
/// constructs `CClickCustomButtonCommand` (`0x998d0`), destroying `game_string_name`
/// via `0x95660` before returning.
pub const MAKE_CLICK_CUSTOM_BUTTON: GameFunction<5> = GameFunction::at(0x998d0);
/// Allocation size of `CClickCustomButtonCommand` (`0x149aed9`).
pub const CLICK_CUSTOM_BUTTON_SIZE: usize = 0x88;
// The allocator receives the checked frame (one) plus this displacement.
const COLONY_ORDER_BASE: usize = 0x5f;
const CLIENT_SIZE: usize = 0xb8;
static CREATE_CLIENT: crate::domain::CheckedCall<7> = crate::domain::CheckedCall::direct(0x1365278, "e8 33 e5 f4 fe", "Create a client state");
const CITY_SIZE: usize = 0xa0;
static CREATE_CITY: crate::domain::CheckedCall<5> = crate::domain::CheckedCall::direct(0x136515c, "e8 0f f1 f4 fe", "Create a trading city");
static CONTROL_COLONY: crate::domain::CheckedCall<6> =
    crate::domain::CheckedCall::direct(0xf66bf3, "e8 18 07 31 ff", "construct the released colony's controller command");

/// `CSession` command handler pointer (`+0x58`).
const SESSION_HANDLER: usize = 0x58;
/// `CSession` batch command vector begin pointer (`+0x140`).
const SESSION_BATCH_BEGIN: usize = 0x140;
/// `CSession` setup-command gate tested before postponing (`+0x7d6`).
const SESSION_ALLOWS_SETUP_CMD: usize = 0x7d6;

/// `CLocalCommandHandler` vtable (`0x1d96178`), execution list head (`+0xc8`), node item (`+0x0`), and next (`+0x10`).
pub const LOCAL_HANDLER_VTABLE: usize = 0x1d96178;
const HANDLER_EXEC_HEAD: usize = 0xc8;
const EXEC_NODE_ITEM: usize = 0x0;
const EXEC_NODE_NEXT: usize = 0x10;
/// `CLocalCommandHandler` concurrent queue subobject (`+0x110`) and queue pointer (`+0x118`).
const HANDLER_QUEUE_OBJ: usize = 0x110;
const HANDLER_INCOMING_QUEUE: usize = 0x118;

/// Reader stream base vtable restored right after `0x1580ff0` returns (`0x1580a39`).
const READER_STREAM_BASE_VTABLE: usize = 0x1dbf7d0;

/// Local handler methods observed or invoked for lifecycle cleanup.
const SESSION_DESTROY: usize = 0x14c99c0;
const LOCAL_HANDLER_STOP_REASON: usize = 0xbb8;
const LOCAL_STOP: GameFunction<2> = GameFunction::at(0x1574fb0);
const LOCAL_TRANSFER: GameFunction<2> = GameFunction::at(0x15801c0);
const LOCAL_CLEAR_EXEC_LIST: GameFunction<1> = GameFunction::at(0x1580cd0);
const LOCAL_DESTROY_QUEUE: usize = 0x1580e70;
const CLEAR_COMMAND_VECTOR: GameFunction<1> = GameFunction::at(0x2761b0);

/// Resume targets inside `0x1580370`, `0x15801c0`, and `0x14ca870`.
const LOCAL_POST_EPILOGUE: usize = 0x1580c9b;
const LOCAL_POST_ENTER_AT: usize = 0x1580395;
const LOCAL_POST_ENTER_RESUME: usize = 0x158039d;
const LOCAL_POST_PUSHED_AT: usize = 0x1580a38;
const LOCAL_POST_PUSHED_RESUME: usize = 0x1580a40;
const LOCAL_POST_DESTROYED_AT: usize = 0x1580c5c;
const LOCAL_POST_DESTROYED_RESUME: usize = 0x1580c65;

const LOCAL_TRANSFER_LOOP_AT: usize = 0x1580214;
const LOCAL_TRANSFER_LOOP_RESUME: usize = 0x158021b;
const LOCAL_TRANSFER_CLONED_AT: usize = 0x15802eb;
const LOCAL_TRANSFER_CLONED_RESUME: usize = 0x15802f0;

const SESSION_BATCH_POSTPONE_AT: usize = 0x14caa20;
const SESSION_BATCH_HOTJOIN_CHECK: usize = 0x14caa2d;
const SESSION_BATCH_HOTJOIN_DISCARD_AT: usize = 0x14caae9;
const SESSION_BATCH_REMOVE_AT: usize = 0x14caaf0;
const SESSION_BATCH_DROPPED_DESTROYED_AT: usize = 0x14cab1f;
const SESSION_BATCH_CHECKED_AT: usize = 0x14cab33;
const SESSION_BATCH_CHECK_FAILED_LOG: usize = 0x14cab3b;
const SESSION_BATCH_EXECUTED_AT: usize = 0x14caf49;
const SESSION_BATCH_SKIP_LAMBDA_DESTROY: usize = 0x14caf65;
const SESSION_BATCH_EXECUTED_DESTROYED_AT: usize = 0x14cb13d;
const SESSION_BATCH_CALLBACK_AT: usize = 0x14cb143;
const SESSION_BATCH_NEXT_AT: usize = 0x14cb158;

// Bound traversal of a damaged list independently of the number of tracked commands.
const MAX_EXEC_LIST_SCAN_NODES: usize = 1 << 20;

const LEADERSHIP_CLASS: usize = 0x1c53138;
const THIRD_COUNTRY: usize = 0x60;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xeda8eb, "48 89 50 60", "replaced rival in the third country field").uses(&[THIRD_COUNTRY]),
        Point::keep(0x1492d42, "48 8d 15 ef 03 7c 00", "war leadership command class").uses(&[LEADERSHIP_CLASS]),
        Point::keep(0x2af6f0, "48 c7 41 30 0f 00 00 00 48 8d 05 a1", "construct AI preferences command"),
        CREATE_CITY.point(),
        CREATE_CLIENT.point(),
        Point::keep(0x136522d, "b9 b8 00 00 00", "Client state command allocation").uses(&[CLIENT_SIZE]),
        Point::keep(0x136512a, "b9 a0 00 00 00", "Trading city command allocation").uses(&[CITY_SIZE]),
        CONTROL_COLONY.point(),
        Point::keep(0xf66bad, "41 8d 4e 5f e8 1e c7 ac 00", "controller command size for checkbox frame one").uses(&[COLONY_ORDER_BASE]),
        Point::keep(
            0xf66bd5,
            "c6 44 24 28 00 44 88 74 24 20 45 33 c9 44 8b 80 8c 00 00 00 48 8b 96 d0 01 00 00 48 8b cb",
            "transfer control to the local sender with the achievement flag",
        )
        .uses(&[GameSession::SENDER]),
        Point::keep(SESSION_POST_RAW, "48 89 5c 24 08 57 48 83 ec 20 48 83 79 58 00 48 8b da 48 8b f9 74 66", "post a command from a raw pointer")
            .uses(&[SESSION_HANDLER]),
        Point::keep(MAKE_CLICK_CUSTOM_BUTTON, "48 89 5c 24 10 4c 89 44 24 18 48 89 4c 24 08 55 56 57 48 83 ec 60", "construct a click_custom_button command"),
        Point::keep(0x149aed9usize, "b9 88 00 00 00", "click_custom_button size").uses(&[CLICK_CUSTOM_BUTTON_SIZE]),
        Point::keep(0xd5a9d0, "48 8d 0d b1 1b fc 00", "load perform_action vtable").uses(&[0x1d1c588]),
        Point::keep(0xd5aa06, "c7 43 44 53 37 00 00", "set perform_action token"),
        Point::keep(LOCAL_POST, "48 85 d2 0f 84 34 09 00 00 48 89 54 24 10", "post an owned local command"),
        Point::mid_hook(LOCAL_POST_ENTER_AT, "48 8b da 4c 8b f9 33 f6", "track local command post entry", &LOCAL_POST_ENTER),
        Point::keep(LOCAL_POST_EPILOGUE, "48 81 c4 b0 0b 00 00 41 5f 41 5e 41 5d 41 5c 5f 5e 5b c3", "local command post epilogue"),
        Point::keep(LOCAL_POST_ENTER_RESUME, "89 b4 24 08 0c 00 00", "after local command post entry"),
        Point::mid_hook_after_call(LOCAL_POST_PUSHED_AT, "90 48 8d 05 90 ed 83 00", "track local command queue push", &LOCAL_POST_PUSHED)
            .uses(&[READER_STREAM_BASE_VTABLE]),
        Point::keep(LOCAL_POST_PUSHED_RESUME, "48 89 84 24 00 05 00 00", "after local command queue push"),
        Point::mid_hook_after_call(
            LOCAL_POST_DESTROYED_AT,
            "90 48 8b 8c 24 38 01 00 00",
            "retire posted command association after destruction",
            &LOCAL_POST_DESTROYED,
        ),
        Point::keep(LOCAL_POST_DESTROYED_RESUME, "48 85 c9 74 31", "after posted command destruction"),
        Point::observe(SESSION_DESTROY, "48 89 5c 24 10 48 89 6c 24 18 56 57 41 56 48 83 ec 40", "destroy session", 1, Some(before_session_destroy), None),
        Point::method(LOCAL_HANDLER_VTABLE, 0x0, 0x15800d0, "local command handler vtable"),
        Point::method(LOCAL_HANDLER_VTABLE, 0x18, LOCAL_STOP.rva(), "local command handler stop"),
        Point::method(LOCAL_HANDLER_VTABLE, 0x38, LOCAL_TRANSFER.rva(), "local command handler transfer"),
        Point::method(LOCAL_HANDLER_VTABLE, 0x58, LOCAL_CLEAR_EXEC_LIST.rva(), "local command handler clear execution list"),
        Point::keep(0x80ff1ausize, "ba b8 0b 00 00 48 8b 88 70 03 00 00 48 8b 49 58 48 8b 01 ff 50 18", "stop session command handler on leave").uses(&[
            LOCAL_HANDLER_STOP_REASON,
            Application::SESSION,
            SESSION_HANDLER,
        ]),
        Point::keep(LOCAL_STOP, "48 8b 41 70 c7 40 48 00 00 00 00 c3", "reset session state from local command handler"),
        Point::keep(0x14c9a13usize, "48 8d 8f 40 01 00 00 e8 91 c7 da fe", "session destructor clears batch command vector").uses(&[SESSION_BATCH_BEGIN]),
        Point::keep(CLEAR_COMMAND_VECTOR, "40 57 48 83 ec 20 48 8b f9 48 8b 09 48 8b 47 08 48 2b c1", "clear command pointer vector"),
        Point::observe(
            LOCAL_TRANSFER,
            "48 89 5c 24 18 55 57 41 56 48 83 ec 40 48 8b e9",
            "local command queue transfer",
            1,
            Some(before_local_transfer),
            Some(after_local_transfer),
        ),
        Point::mid_hook(LOCAL_TRANSFER_LOOP_AT, "48 8b 9d 18 01 00 00", "retire incoming command after transfer destruction", &LOCAL_TRANSFER_LOOP)
            .uses(&[HANDLER_INCOMING_QUEUE]),
        Point::keep(LOCAL_TRANSFER_LOOP_RESUME, "4c 89 74 24 60", "after local transfer queue load"),
        Point::mid_hook(LOCAL_TRANSFER_CLONED_AT, "b9 20 00 00 00", "associate transferred execution clone", &LOCAL_TRANSFER_CLONED),
        Point::keep(LOCAL_TRANSFER_CLONED_RESUME, "48 8b b5 d0 00 00 00", "after execution clone id copy"),
        Point::mid_hook(SESSION_BATCH_POSTPONE_AT, "80 bf d6 07 00 00 00", "track postponed session command", &SESSION_BATCH_POSTPONE)
            .uses(&[SESSION_ALLOWS_SETUP_CMD]),
        Point::keep(SESSION_BATCH_HOTJOIN_CHECK, "48 8b 06 48 8b ce ff 50 58", "session command hot-join check"),
        Point::mid_hook_after_call(
            SESSION_BATCH_HOTJOIN_DISCARD_AT,
            "48 8b 87 40 01 00 00",
            "mark command discarded during hot-join",
            &SESSION_BATCH_HOTJOIN_DISCARD,
        )
        .uses(&[SESSION_BATCH_BEGIN]),
        Point::keep(SESSION_BATCH_REMOVE_AT, "49 63 d4 48 8d 0c d0", "remove discarded command from session vector"),
        Point::mid_hook_after_call(
            SESSION_BATCH_DROPPED_DESTROYED_AT,
            "41 ff cc 41 ff cd",
            "settle dropped command after destruction",
            &SESSION_BATCH_DROPPED_DESTROYED,
        ),
        Point::keep(0x14cab25usize, "e9 2e 06 00 00", "jump to next command after drop"),
        Point::mid_hook_after_call(SESSION_BATCH_CHECKED_AT, "84 c0 0f 85 9d 03 00 00", "track session command check verdict", &SESSION_BATCH_CHECKED),
        Point::keep(SESSION_BATCH_CHECK_FAILED_LOG, "48 8b 06 48 8b ce ff 50 50", "log invalid session command"),
        Point::mid_hook_after_call(SESSION_BATCH_EXECUTED_AT, "90 48 8b 4d 88 48 85 c9", "mark session command executed", &SESSION_BATCH_EXECUTED),
        Point::keep(0x14caf51usize, "74 12", "skip null command lambda destroy"),
        Point::mid_hook_after_call(
            SESSION_BATCH_EXECUTED_DESTROYED_AT,
            "41 ff cc 41 ff cd",
            "settle executed command after destruction",
            &SESSION_BATCH_EXECUTED_DESTROYED,
        ),
        Point::keep(SESSION_BATCH_CALLBACK_AT, "48 8b 87 38 08 00 00 48 85 c0 74 09", "session processing after command execution"),
        Point::keep(SESSION_BATCH_NEXT_AT, "41 ff c4 45 3b e5 7d 0f", "next command in session batch"),
        Point::observe(
            LOCAL_CLEAR_EXEC_LIST,
            "48 89 5c 24 10 56 48 83 ec 20 48 8d b1 c8 00 00 00",
            "clear local handler execution list",
            1,
            Some(before_clear_exec_list),
            Some(after_clear_exec_list),
        )
        .uses(&[HANDLER_EXEC_HEAD]),
        Point::keep(0x1580176usize, "48 8d 8b 10 01 00 00", "local handler incoming queue subobject").uses(&[HANDLER_QUEUE_OBJ]),
        Point::observe(
            LOCAL_DESTROY_QUEUE,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48 89 7c 24 20 41 56",
            "destroy local handler incoming queue",
            1,
            None,
            Some(after_destroy_queue),
        ),
    ]
}

pub use eu4_harmony_core_domain::scripted_gui::{ClickCustomButton, ScriptedProvince};

static BEFORE_UNTRACKED_POST: OnceLock<fn(&Memory) -> bool> = OnceLock::new();

pub fn set_before_untracked_post(f: fn(&Memory) -> bool) {
    let _ = BEFORE_UNTRACKED_POST.set(f);
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct LocalHandlerId(usize);

impl LocalHandlerId {
    pub fn addr(self) -> usize {
        self.0
    }
}

type PerformAction = fn(&Memory, usize) -> bool;
static PERFORM_ACTION: OnceLock<PerformAction> = OnceLock::new();

pub fn set_perform_action_interceptor(f: PerformAction) {
    let _ = PERFORM_ACTION.set(f);
}

static DEFER_LOCAL_POST: OnceLock<fn(OwnedNativeCommand) -> bool> = OnceLock::new();

pub fn set_defer_untracked_local_post(f: fn(OwnedNativeCommand) -> bool) {
    let _ = DEFER_LOCAL_POST.set(f);
}

/// Check before claiming a question. The local handler can defer a command,
/// but by then the sender would already have consumed the question.
pub fn before_untracked_post(m: &Memory) -> bool {
    BEFORE_UNTRACKED_POST.get().is_none_or(|ready| ready(m))
}

const LOCAL_POST: GameFunction<2> = GameFunction::at(0x1580370);

/// The handler owns the original until it serializes and destroys it.
/// While deferred we retain that ownership across simulation dispatch.
pub struct OwnedNativeCommand {
    pub handler: LocalHandlerId,
    raw_cmd: usize,
}

impl OwnedNativeCommand {
    /// # Safety
    /// The caller must transfer sole ownership of a live local command.
    pub unsafe fn from_raw(handler: LocalHandlerId, raw_cmd: usize) -> Self {
        Self { handler, raw_cmd }
    }

    pub fn take(mut self) -> usize {
        std::mem::take(&mut self.raw_cmd)
    }
}

impl Drop for OwnedNativeCommand {
    fn drop(&mut self) {
        if self.raw_cmd != 0 {
            // Virtual destruction uses absolute addresses only.
            drop(NativeCommand { m: &Memory { base: 0 }, raw: self.raw_cmd });
        }
    }
}

/// # Safety
/// Transfer a live original exactly once to its current local handler.
pub unsafe fn replay_deferred_local_post(m: &Memory, handler: usize, raw: usize) {
    let post: unsafe extern "C" fn(usize, usize) = unsafe { std::mem::transmute(m.at(LOCAL_POST.rva())) };
    unsafe { post(handler, raw) };
}

pub fn session_has_pending_commands(m: &Memory, session: GameSession) -> bool {
    let Ok(handler) = m.ptr(session.addr() + SESSION_HANDLER) else { return false };
    if handler < 0x10000 {
        return false;
    }
    with_tracker(|t| t.pending_handler_pushes.get(&handler).copied().unwrap_or(0) > 0)
        || (m.ptr(handler).ok() == Some(m.at(LOCAL_HANDLER_VTABLE)) && m.ptr(handler + HANDLER_EXEC_HEAD).unwrap_or(0) != 0)
}

// Both window senders inline session admission. Follow just the object the constructor
// returned, so a nested send (including a flushed ordered prefix) cannot
// stand in for the player's answer.
#[derive(Clone, Copy)]
struct ChoicePost {
    pending: QuestionId,
    original: Option<usize>,
    pushed: bool,
}

thread_local! {
    static CHOICE: Cell<Option<ChoicePost>> = const { Cell::new(None) };
}

pub(super) fn after_make_option(call: &mut Call) {
    if call.caller() == call.memory().at(0x10bc4e8usize) || call.caller() == call.memory().at(0x10bc799usize) {
        choice_constructed(QuestionId::new(call.arg(4) as i32), call.result());
    }
}

pub(super) fn choice_constructed(pending: QuestionId, original: Option<usize>) {
    if let Some(mut choice) = CHOICE.get() {
        if choice.pending == pending {
            choice.original = original.filter(|&cmd| cmd != 0);
            CHOICE.set(Some(choice));
        }
    }
}

/// Observe the native event window sender without changing its ownership.
/// A failed return after a push must still keep the claim.
pub(super) fn observe_event_choice(
    claim: super::EventClaim,
    pending: QuestionId,
    choose: impl FnOnce() -> eu4_harmony_core_base::Result<usize>,
) -> GResult<()> {
    struct Restore {
        previous: Option<ChoicePost>,
        depth: usize,
    }
    impl Drop for Restore {
        fn drop(&mut self) {
            CHOICE.set(self.previous);
            HANDLER_POST_STACK.with_borrow_mut(|stack| stack.truncate(self.depth));
        }
    }
    let _restore =
        Restore { previous: CHOICE.replace(Some(ChoicePost { pending, original: None, pushed: false })), depth: HANDLER_POST_STACK.with_borrow(Vec::len) };
    let result = choose();
    if CHOICE.get().is_some_and(|choice| choice.pushed) {
        claim.posted();
        if let Err(error) = result {
            log!("commands: event answer cleanup failed after posting question {}: {error}", pending.get());
        }
        Ok(())
    } else {
        result?;
        fail(Status::Rejected, "event answer was not queued")
    }
}

/// Drains unexecuted local commands from `app`'s singleton `CSession`
/// (`app + 0x370`) before tearing down a session's world, optionally resetting
/// the session's running state (`+0x48 = 0`) when returning to the main menu.
///
/// Vanilla only stops and replaces `CSession` in `0x80fee0` for multiplayer
/// (`idler + 0x19f1 != 0`), because leaving single-player restarts `eu4.exe`.
/// Without draining on in-process return (and before an in-game load's world
/// reset), AI or player commands queued in `CLocalCommandHandler` during the
/// outgoing session survive into the returned main menu's `0x20f810` update
/// (when `world + 0x1e00` points at `CFrontend` instead of `CInGameIdler`) or
/// into the newly loaded session.
pub fn purge_local_session_commands(m: &Memory, app: Application, stop_session: bool) -> eu4_harmony_core_base::Result<()> {
    let Some(session) = app.session(m)? else {
        return Ok(());
    };
    let handler = m.ptr(session.addr() + SESSION_HANDLER)?;
    if handler != 0 && m.ptr(handler)? == m.at(LOCAL_HANDLER_VTABLE) {
        LOCAL_TRANSFER.call(m, [handler, 0])?;
        LOCAL_CLEAR_EXEC_LIST.call(m, [handler])?;
        if stop_session {
            LOCAL_STOP.call(m, [handler, LOCAL_HANDLER_STOP_REASON])?;
        }
    }
    CLEAR_COMMAND_VECTOR.call(m, [session.addr() + SESSION_BATCH_BEGIN])?;
    Ok(())
}

/// Consumes this session's already settled receipts followed by its newly
/// revoked commands. Other sessions retain their FIFO positions.
pub fn revoke_session_tickets(session: GameSession) -> Vec<CommandReceipt> {
    with_tracker(|tracker| {
        let mut receipts = Vec::new();
        tracker.receipt_fifo.retain(|ticket| {
            let std::collections::btree_map::Entry::Occupied(entry) = tracker.settled.entry(*ticket) else {
                return false;
            };
            if entry.get().session != session.addr() {
                return true;
            }
            receipts.push(entry.remove().receipt);
            false
        });
        tracker.revoke_into(Some(session.addr()), &mut receipts);
        receipts
    })
}

// The session frees postponed commands directly from its batch, bypassing
// the local handler's execution-list cleanup.
fn before_session_destroy(call: &mut Call) {
    let session = call.arg(0);
    with_tracker(|tracker| {
        let doomed: Vec<_> = tracker
            .active
            .iter_mut()
            .filter_map(|(&ticket, entry)| {
                if entry.session != session {
                    return None;
                }
                entry.trace.exec_destroyed = entry.trace.exec_cmd != 0;
                Some(ticket)
            })
            .collect();
        for ticket in doomed {
            tracker.settle_ticket(ticket, CommandOutcome::Revoked);
        }
        tracker.orig_to_ticket.retain(|_, ticket| tracker.active.contains_key(ticket));
        tracker.incoming_to_ticket.retain(|_, (ticket, _)| tracker.active.contains_key(ticket));
        tracker.exec_to_ticket.retain(|_, assoc| tracker.active.contains_key(&assoc.ticket));
    });
}

pub(crate) fn reset_command_tracking_on_world_reset() -> Vec<CommandReceipt> {
    let receipts = with_tracker(|tracker| {
        let mut receipts = tracker.drain(usize::MAX);
        tracker.revoke_into(None, &mut receipts);
        let mut pending_handler_pushes = std::mem::take(&mut tracker.pending_handler_pushes);
        pending_handler_pushes.retain(|_, &mut count| count > 0);
        pending_handler_pushes.shrink_to_fit();
        *tracker = Tracker { pending_handler_pushes, ..Tracker::default() };
        receipts
    });
    fn release<T>(stack: &mut Vec<T>) {
        stack.clear();
        stack.shrink_to_fit();
    }
    ADMISSION_STACK.with_borrow_mut(release);
    HANDLER_POST_STACK.with_borrow_mut(release);
    TRANSFER_DESTROYED_STACK.with_borrow_mut(release);
    CLEARING_EXEC_STACK.with_borrow_mut(release);
    receipts
}

fn on_local_post_enter(handler: usize, orig_cmd: usize) -> bool {
    #[cfg(not(test))]
    let m = eu4_harmony_core_native::hooked_memory();
    #[cfg(test)]
    let m = Memory { base: 0 };
    enter_local_post(&m, handler, orig_cmd)
}

fn enter_local_post(m: &Memory, handler: usize, orig_cmd: usize) -> bool {
    let matched = ADMISSION_STACK.with(|stack| {
        let mut s = stack.borrow_mut();
        match s.last_mut() {
            Some(top) if !top.claimed_by_handler && top.orig_cmd == orig_cmd => {
                top.claimed_by_handler = true;
                Some((top.ticket, top.expected_handler))
            }
            _ => None,
        }
    });
    // This check precedes both tracked admission and untracked deferral.
    if PERFORM_ACTION.get().is_some_and(|intercept| intercept(m, orig_cmd)) {
        drop(NativeCommand { m, raw: orig_cmd });
        return false;
    }
    let frame = match matched {
        Some((ticket, expected_handler)) if handler == expected_handler => {
            with_tracker(|tracker| {
                tracker.orig_to_ticket.insert(orig_cmd, ticket);
                if let Some(entry) = tracker.active.get_mut(&ticket) {
                    entry.trace.orig_cmd = orig_cmd;
                }
            });
            HandlerPostFrame { ticket: Some(ticket), expected_handler, orig_cmd }
        }
        Some((_, expected_handler)) => HandlerPostFrame { ticket: None, expected_handler, orig_cmd },
        None => {
            if !before_untracked_post(m) {
                // Returning Refused skips the native destructor. Ownership is ours even on refusal.
                let owned = unsafe { OwnedNativeCommand::from_raw(LocalHandlerId(handler), orig_cmd) };
                if !DEFER_LOCAL_POST.get().is_some_and(|defer| defer(owned)) {
                    log_once!("commands: cannot defer a local command while the queue is full or the world is unavailable");
                }
                return false;
            }
            HandlerPostFrame { ticket: None, expected_handler: handler, orig_cmd }
        }
    };
    HANDLER_POST_STACK.with(|stack| stack.borrow_mut().push(frame));
    true
}

fn observe_choice_push(post: HandlerPostFrame, receiving_handler: usize) {
    if let Some(mut choice) = CHOICE.get() {
        if choice.original == Some(post.orig_cmd) && post.expected_handler == receiving_handler {
            choice.pushed = true;
            CHOICE.set(Some(choice));
        }
    }
}

#[cfg(feature = "testing")]
pub fn simulate_local_post(session: usize, cmd: usize) {
    if simulate_local_push(session, cmd) {
        simulate_local_transfer(session);
    }
}

#[cfg(feature = "testing")]
pub fn simulate_local_transfer(session: usize) {
    let handler = (Memory { base: 0 }).ptr(session + SESSION_HANDLER).unwrap();
    with_tracker(|tracker| tracker.pending_handler_pushes.remove(&handler));
}

#[cfg(any(test, feature = "testing"))]
pub fn simulate_local_push(session: usize, cmd: usize) -> bool {
    let handler = (Memory { base: 0 }).ptr(session + SESSION_HANDLER).unwrap();
    if enter_local_post(&Memory { base: 0 }, handler, cmd) {
        on_local_post_pushed(handler, cmd);
        on_local_post_destroyed(cmd);
        return true;
    }
    false
}

#[cfg(feature = "testing")]
pub fn simulate_event_choice_push(pending: QuestionId) {
    choice_constructed(pending, Some(1));
    observe_choice_push(HandlerPostFrame { ticket: None, expected_handler: 2, orig_cmd: 1 }, 2);
}

fn before_local_transfer(_call: &mut Call) {
    TRANSFER_DESTROYED_STACK.with(|stack| stack.borrow_mut().push(0));
}

fn after_local_transfer(call: &mut Call) {
    let leftover = TRANSFER_DESTROYED_STACK.with_borrow_mut(|stack| stack.pop().unwrap_or(0));
    with_tracker(|tracker| {
        tracker.pending_handler_pushes.remove(&call.arg(0));
        tracker.retire_incoming(leftover);
    });
}

fn before_clear_exec_list(call: &mut Call) {
    let target_tracked = with_tracker(|t| t.exec_to_ticket.len());
    if target_tracked == 0 {
        CLEARING_EXEC_STACK.with_borrow_mut(|stack| stack.push(Vec::new()));
        return;
    }
    let handler = call.arg(0);
    let m = call.memory();
    let mut doomed = Vec::new();
    if handler != 0 {
        with_tracker(|tracker| {
            let mut node = m.ptr(handler + HANDLER_EXEC_HEAD).unwrap_or(0);
            for _ in 0..MAX_EXEC_LIST_SCAN_NODES {
                if node == 0 {
                    break;
                }
                if let Ok(cmd) = m.ptr(node + EXEC_NODE_ITEM) {
                    if tracker.exec_to_ticket.contains_key(&cmd) {
                        doomed.push(cmd);
                        if doomed.len() >= target_tracked {
                            break;
                        }
                    }
                }
                node = m.ptr(node + EXEC_NODE_NEXT).unwrap_or(0);
            }
        });
    }
    CLEARING_EXEC_STACK.with(|stack| stack.borrow_mut().push(doomed));
}

fn after_clear_exec_list(_call: &mut Call) {
    let doomed = CLEARING_EXEC_STACK.with(|stack| stack.borrow_mut().pop()).unwrap_or_default();
    if doomed.is_empty() {
        return;
    }
    with_tracker(|tracker| {
        for cmd in doomed {
            if let Some(assoc) = tracker.exec_to_ticket.remove(&cmd) {
                tracker.retire_exec(assoc.ticket, CommandOutcome::Revoked);
            }
        }
    });
}

fn after_destroy_queue(call: &mut Call) {
    let queue_obj = call.arg(0);
    if queue_obj < HANDLER_QUEUE_OBJ {
        return;
    }
    let handler = queue_obj - HANDLER_QUEUE_OBJ;
    with_tracker(|tracker| {
        tracker.pending_handler_pushes.remove(&handler);
        let mut tickets = Vec::new();
        tracker.incoming_to_ticket.retain(|_, &mut (ticket, h)| {
            if h == handler {
                tickets.push(ticket);
                false
            } else {
                true
            }
        });
        for ticket in tickets {
            if let Some(entry) = tracker.active.get_mut(&ticket) {
                entry.trace.incoming_destroyed = true;
            }
            tracker.settle_ticket(ticket, CommandOutcome::Revoked);
        }
    });
}

// ---------- Declarative mid-hooks ----------

mid_hook! {
    LOCAL_POST_ENTER(ctx) -> Continue = LOCAL_POST_ENTER_RESUME, Refused = LOCAL_POST_EPILOGUE => {
        probes::thread_boundary(Boundary::MainSessionPost);
        let handler = ctx.rcx;
        let orig_cmd = ctx.rdx;
        if !on_local_post_enter(handler, orig_cmd) {
            return Exit::Refused;
        }
        ctx.rbx = orig_cmd;
        ctx.r15 = handler;
        ctx.set_esi(0);
        Exit::Continue
    }
}

mid_hook! {
    LOCAL_POST_PUSHED(ctx) -> Continue = LOCAL_POST_PUSHED_RESUME => {
        on_local_post_pushed(ctx.r13, ctx.rbx);
        let m = eu4_harmony_core_native::hooked_memory();
        ctx.rax = m.at(READER_STREAM_BASE_VTABLE);
        Exit::Continue
    }
}

mid_hook! {
    LOCAL_POST_DESTROYED(ctx) -> Continue = LOCAL_POST_DESTROYED_RESUME => {
        let m = eu4_harmony_core_native::hooked_memory();
        let orig_cmd = m.ptr(ctx.stack_addr(0xbf8)).unwrap_or(0);
        on_local_post_destroyed(orig_cmd);
        ctx.rcx = m.ptr(ctx.stack_addr(0x138)).unwrap_or(0);
        Exit::Continue
    }
}

mid_hook! {
    LOCAL_TRANSFER_LOOP(ctx) -> Continue = LOCAL_TRANSFER_LOOP_RESUME => {
        retire_destroyed_incoming();
        let m = eu4_harmony_core_native::hooked_memory();
        ctx.rbx = m.ptr(ctx.rbp + HANDLER_INCOMING_QUEUE).unwrap_or(0);
        Exit::Continue
    }
}

mid_hook! {
    LOCAL_TRANSFER_CLONED(ctx) -> Continue = LOCAL_TRANSFER_CLONED_RESUME => {
        on_transfer_cloned(ctx.rbp, ctx.rdi, ctx.rbx);
        ctx.set_ecx(0x20);
        Exit::Continue
    }
}

mid_hook! {
    SESSION_BATCH_POSTPONE(ctx) -> Postponed = SESSION_BATCH_NEXT_AT, Check = SESSION_BATCH_HOTJOIN_CHECK => {
        let m = eu4_harmony_core_native::hooked_memory();
        if m.u8(ctx.rdi + SESSION_ALLOWS_SETUP_CMD).unwrap_or(0) == 0 {
            on_batch_postponed(ctx.rsi);
            Exit::Postponed
        } else {
            Exit::Check
        }
    }
}

mid_hook! {
    SESSION_BATCH_HOTJOIN_DISCARD(ctx) -> Remove = SESSION_BATCH_REMOVE_AT => {
        let m = eu4_harmony_core_native::hooked_memory();
        ctx.rax = m.ptr(ctx.rdi + SESSION_BATCH_BEGIN).unwrap_or(0);
        on_batch_marked_terminal(ctx.rsi, CommandOutcome::Discarded);
        Exit::Remove
    }
}

mid_hook! {
    SESSION_BATCH_DROPPED_DESTROYED(ctx) -> Next = SESSION_BATCH_NEXT_AT => {
        on_batch_command_destroyed(ctx.rsi, CommandOutcome::Rejected);
        ctx.set_r12d(ctx.r12d().wrapping_sub(1));
        ctx.set_r13d(ctx.r13d().wrapping_sub(1));
        Exit::Next
    }
}

mid_hook! {
    SESSION_BATCH_CHECKED(ctx) -> Passed = SESSION_EXECUTES, Failed = SESSION_BATCH_CHECK_FAILED_LOG => {
        if (ctx.rax & 0xff) != 0 {
            Exit::Passed
        } else {
            on_batch_marked_terminal(ctx.rsi, CommandOutcome::Rejected);
            Exit::Failed
        }
    }
}

mid_hook! {
    SESSION_BATCH_EXECUTED(ctx) -> DestroyLambda = SESSION_EXECUTES_AFTER, SkipDestroy = SESSION_BATCH_SKIP_LAMBDA_DESTROY => {
        on_batch_marked_terminal(ctx.rsi, CommandOutcome::Executed);
        let m = eu4_harmony_core_native::hooked_memory();
        let lambda = m.ptr(ctx.frame_addr(-0x78)).unwrap_or(0);
        ctx.rcx = lambda;
        if lambda == 0 {
            Exit::SkipDestroy
        } else {
            Exit::DestroyLambda
        }
    }
}

mid_hook! {
    SESSION_BATCH_EXECUTED_DESTROYED(ctx) -> Callback = SESSION_BATCH_CALLBACK_AT => {
        on_batch_command_destroyed(ctx.rsi, CommandOutcome::Executed);
        ctx.set_r12d(ctx.r12d().wrapping_sub(1));
        ctx.set_r13d(ctx.r13d().wrapping_sub(1));
        Exit::Callback
    }
}

/// Tracker and claim tests share the same world reset.
#[cfg(test)]
pub(super) static TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(super) use tests::{assert_posted_and_executed, assert_posted_and_settled, assert_posted_in_order};

#[cfg(test)]
mod tests;
