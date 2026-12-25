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

/// Bounded capacity for in-flight tickets plus unconsumed terminal receipts.
pub const MAX_TRACKED_TICKETS: usize = 4096;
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

/// Optional province target for scripted GUI evaluation and button clicks.
///
/// Vanilla represents an absent province target as `-1` and a targeted province
/// as a non-negative province ID (`0x149bd50`, `0x149af80`, `0x149ae80`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptedProvince(Option<u32>);

impl ScriptedProvince {
    /// No province target (`-1` at the native ABI boundary).
    pub const NONE: Self = Self(None);

    /// Wraps a non-negative province ID; values above `i32::MAX as u32` are
    /// rejected as `None` because the game tests signed non-negativity.
    pub const fn some(id: u32) -> Self {
        if id <= i32::MAX as u32 {
            Self(Some(id))
        } else {
            Self(None)
        }
    }

    /// Converts a raw signed province argument from game memory (`< 0` means none).
    pub const fn from_raw(province_id: i32) -> Self {
        if province_id >= 0 {
            Self(Some(province_id as u32))
        } else {
            Self(None)
        }
    }

    /// The targeted province ID, if any.
    pub const fn id(self) -> Option<u32> {
        self.0
    }

    /// Raw signed integer passed to native scripted GUI functions (`-1` when absent).
    pub const fn to_raw(self) -> i32 {
        match self.0 {
            Some(id) => id as i32,
            None => -1,
        }
    }
}

/// Payload of a native `click_custom_button` command (`0x998d0`, size `0x88`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClickCustomButton {
    /// Player / acting country (`FROM`, stored at command `+0x80`), distinct
    /// from the session sender stamped at `+0x38`.
    pub from: Tag,
    /// Exact scripted button definition name (stored at command `+0x60`).
    pub button_name: ScriptedControlName,
    /// Optional target country (`+0x54`).
    pub target_country: Tag,
    /// Optional province ID (`+0x50`, `-1` when absent).
    pub province: ScriptedProvince,
}

impl ClickCustomButton {
    fn key(&self) -> (u64, &ScriptedControlName, u64, ScriptedProvince) {
        (self.from.0, &self.button_name, self.target_country.0, self.province)
    }
}

impl Ord for ClickCustomButton {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

impl PartialOrd for ClickCustomButton {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::hash::Hash for ClickCustomButton {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.key().hash(state);
    }
}

impl ClickCustomButton {
    /// Builds a `click_custom_button` payload following `0x149ae80`: copies
    /// `from` into `target_country` only when neither a valid `target_country`
    /// nor a non-negative `province` is present.
    pub fn for_host(from: Tag, button_name: impl Into<ScriptedControlName>, target_country: Tag, province: ScriptedProvince) -> Self {
        let effective_target = if !target_country.valid() && province.id().is_none() { from } else { target_country };
        Self { from, button_name: button_name.into(), target_country: effective_target, province }
    }

    /// Builds a `click_custom_button` payload keeping `target_country` and
    /// `province` exactly as supplied without applying the `from` fallback.
    pub fn exact(from: Tag, button_name: impl Into<ScriptedControlName>, target_country: Tag, province: ScriptedProvince) -> Self {
        Self { from, button_name: button_name.into(), target_country, province }
    }
}

/// Scoped linear ownership of an unposted native `CCommand*` on the game's heap.
///
/// Dropping a `NativeCommand` destroys it locally through its virtual deleting
/// destructor (`vtable[+0x0](cmd, 1)`). Passing it to [`post_session_command`]
/// transfers ownership to `CSession::Post` (`0x14ca2d0`) on admission and
/// destroys it locally on refusal.
#[must_use = "an unposted NativeCommand is destroyed locally on drop; pass it to post_session_command"]
pub struct NativeCommand<'m> {
    pub(super) m: &'m Memory,
    pub(super) raw: usize,
}

/// Until construction succeeds only the storage belongs to us. After that
/// the virtual deleting destructor owns all nested command data as well.
pub(super) struct CommandStorage<'m> {
    m: &'m Memory,
    pub(super) raw: usize,
    size: usize,
}

impl<'m> CommandStorage<'m> {
    pub(super) fn allocate(m: &'m Memory, size: usize) -> GResult<Self> {
        let raw = game_heap::new(m, size)?;
        if raw == 0 {
            return fail(Status::Unavailable, "cannot allocate game command");
        }
        Ok(Self { m, raw, size })
    }

    pub(super) fn constructed(mut self, address: usize) -> GResult<NativeCommand<'m>> {
        if address != self.raw {
            return fail(Status::Unavailable, "unexpected command constructor result");
        }
        Ok(NativeCommand { m: self.m, raw: std::mem::take(&mut self.raw) })
    }
}

impl Drop for CommandStorage<'_> {
    fn drop(&mut self) {
        if self.raw != 0 {
            if let Err(error) = game_heap::delete(self.m, self.raw, self.size) {
                log!("commands: failed to free command storage: {error}");
            }
        }
    }
}

impl<'m> NativeCommand<'m> {
    pub(crate) fn post_untracked(mut self, session: GameSession) -> eu4_harmony_core_base::Result<usize> {
        probes::thread_boundary(Boundary::MainSessionPost);
        let result = SESSION_POST_RAW.call(self.m, [session.addr(), self.raw])?;
        if result as u8 != 0 {
            self.relinquish();
        }
        Ok(result)
    }

    /// The game constructs this command inline with the opposing leader as its second tag.
    pub(crate) fn assume_leadership(m: &'m Memory, actor: Tag, opponent: Tag) -> GResult<Self> {
        Self::two_countries(m, LEADERSHIP_CLASS, 0x35b6, actor, opponent)
    }

    /// These inline constructors use the same command header. The caller
    /// supplies the countries in the order read by that command's class.
    pub(crate) fn two_countries(m: &'m Memory, class: usize, opcode: u32, first: Tag, second: Tag) -> GResult<Self> {
        Self::country_command(m, class, opcode, first, second, None)
    }

    pub(crate) fn three_countries(m: &'m Memory, class: usize, opcode: u32, first: Tag, second: Tag, third: Tag) -> GResult<Self> {
        Self::country_command(m, class, opcode, first, second, Some(third))
    }

    fn country_command(m: &'m Memory, class: usize, opcode: u32, first: Tag, second: Tag, third: Option<Tag>) -> GResult<Self> {
        let size = THIRD_COUNTRY + usize::from(third.is_some()) * size_of::<u64>();
        let storage = CommandStorage::allocate(m, size)?;
        let at = storage.raw;
        let mut bytes = [0u8; THIRD_COUNTRY + size_of::<u64>()];
        bytes[..8].copy_from_slice(&m.at(class).to_le_bytes());
        bytes[8..12].copy_from_slice(&0x165u32.to_le_bytes());
        bytes[0x30] = 15;
        bytes[0x38..0x3c].fill(255);
        bytes[0x44..0x48].copy_from_slice(&opcode.to_le_bytes());
        bytes[0x48..0x4a].fill(255);
        bytes[0x50..0x58].copy_from_slice(&first.0.to_le_bytes());
        bytes[0x58..THIRD_COUNTRY].copy_from_slice(&second.0.to_le_bytes());
        if let Some(tag) = third {
            bytes[THIRD_COUNTRY..].copy_from_slice(&tag.0.to_le_bytes());
        }
        m.write(at, &bytes[..size])?;
        storage.constructed(at)
    }

    /// Playing as a released colony posts a distinct command after release.
    pub fn control_colony(m: &'m Memory, session: GameSession, colony: Tag) -> GResult<Self> {
        let sender = session.sender(m)?;
        let storage = CommandStorage::allocate(m, COLONY_ORDER_BASE + 1)?;
        let cmd = CONTROL_COLONY.target().call(m, [storage.raw, colony.0 as usize, sender as usize, 0, 1, 0])?;
        storage.constructed(cmd)
    }

    pub(crate) fn create_client_state(
        m: &'m Memory,
        actor: Tag,
        province: crate::Province,
        name: &[u8],
        government: u32,
        local_dynasty: bool,
    ) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, CLIENT_SIZE)?;
        let provinces = [province.addr()];
        let first = provinces.as_ptr() as usize;
        let end = first + size_of_val(&provinces);
        let vector = [first, end, end];
        let cmd = game_string::with_string(m, name, |s| {
            CREATE_CLIENT.target().call(m, [storage.raw, actor.0 as usize, vector.as_ptr() as usize, s, s, government as usize, local_dynasty as usize])
        })?;
        storage.constructed(cmd)
    }

    pub(crate) fn trading_city(m: &'m Memory, actor: Tag, province: crate::Province, name: &[u8]) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, CITY_SIZE)?;
        let cmd = game_string::with_string(m, name, |s| CREATE_CITY.target().call(m, [storage.raw, actor.0 as usize, province.addr(), s, s]))?;
        storage.constructed(cmd)
    }

    pub fn ai_preferences(m: &'m Memory, actor: Tag, preferences: &[u8; 0x54]) -> GResult<Self> {
        let storage = CommandStorage::allocate(m, 0xb0)?;
        let cmd = GameFunction::<3>::at(0x2af6f0).call(m, [storage.raw, actor.0 as usize, preferences.as_ptr() as usize])?;
        storage.constructed(cmd)
    }
    /// Constructs a native `CCommand*` from its written form through the game's
    /// factory and text reader, verifying every given field round-trips via
    /// `came_back` while skipping `refused`'s extra `+0x40` check.
    pub fn from_written(m: &'m Memory, written: &str) -> Result<Self, Refused> {
        let given = Written::parse(written).map_err(Refused::Unread)?;
        read_verified(m, written, &given)
    }

    /// Constructs a native `CClickCustomButtonCommand` (`0x998d0`, `0x88` bytes)
    /// on the game's heap. The native constructor consumes and destroys its
    /// temporary `std::string` argument via `0x95660`.
    pub fn click_custom_button(m: &'m Memory, click: &ClickCustomButton) -> GResult<Self> {
        click.button_name.validate()?;
        let name_bytes = click.button_name.as_bytes();
        let block = CommandStorage::allocate(m, CLICK_CUSTOM_BUTTON_SIZE)?;
        let mut temp_name = Object::<{ game_string::OBJECT }>::new();
        temp_name.set(game_string::CAPACITY, &(game_string::INLINE as u64).to_le_bytes());
        let name_at = temp_name.at();
        let populated = if name_bytes.len() <= game_string::INLINE {
            unsafe { game_string::set_inline(name_at as *mut u8, name_bytes) };
            Ok(())
        } else {
            game_string::append_checked(m, name_at, name_bytes)
        };
        if let Err(e) = populated {
            let _ = game_string::destroy_checked(m, name_at);
            return Err(e.into());
        }
        // `0x998d0` copies `name_at` into `block + 0x60` and calls `0x95660(name_at)`
        // before returning, consuming the temporary string.
        let raw = MAKE_CLICK_CUSTOM_BUTTON
            .call(m, [block.raw, click.from.0 as usize, name_at, click.target_country.0 as usize, click.province.to_raw() as u32 as usize])?;
        block.constructed(raw)
    }

    /// Destroys this command locally via `vtable[+0x0](cmd, 1)`.
    pub fn destroy_locally(mut self) -> GResult<()> {
        self.destroy_owned()
    }

    fn destroy_owned(&mut self) -> GResult<()> {
        if self.raw != 0 {
            // Drop can retry a failed lookup. Once the destructor starts it
            // may free the command even if the call subsequently faults.
            let destructor = self.m.vslot(self.raw, DESTROY)?;
            let raw = std::mem::take(&mut self.raw);
            self.m.call(destructor, &[raw, FREE])?;
        }
        Ok(())
    }

    fn relinquish(&mut self) {
        self.raw = 0;
    }
}

impl Drop for NativeCommand<'_> {
    fn drop(&mut self) {
        if let Err(e) = self.destroy_owned() {
            log!("commands: failed to destroy unposted native command: {}", e.message);
        }
    }
}

/// Unique handle identifying one command admitted and pushed to the local
/// handler's incoming queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandTicket(u64);

impl CommandTicket {
    /// Numeric identifier of this ticket (nonzero, monotonically increasing).
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Immediate admission verdict of [`post_session_command`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandSubmission {
    /// Admitted by `CSession::Post` and pushed into the session's local handler
    /// incoming queue (`0x1580ff0` completed).
    Posted(CommandTicket),
    /// Refused by `CSession::Post` (`0x14ca2d0` returned `0`) and destroyed locally.
    Refused,
    /// Accepted by `CSession::Post` without pushing an incoming command to the
    /// session's local handler (for example when the factory produced none).
    Unqueued,
}

/// Unique terminal outcome reached by a [`CommandTicket`] upon final removal and
/// destruction of its native command instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandOutcome {
    /// Passed its session check, executed (`0x14caf49`), and was destroyed (`0x14cb13d`).
    Executed,
    /// Failed its session check (`+0x40` at `0x14cab33`), was removed, and destroyed (`0x14cab1f`).
    Rejected,
    /// Discarded during an ongoing hot-join (`0x14caae9`), removed, and destroyed (`0x14cab1f`).
    Discarded,
    /// Cleared or destroyed before reaching a session batch outcome (handler teardown or world reset).
    Revoked,
}

/// Current lifecycle stage of a tracked [`CommandTicket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketStatus {
    /// Pushed to the local handler's incoming queue, awaiting transfer (`0x15801c0`).
    Queued,
    /// Cloned into the execution list (`0x15802eb`), awaiting a session check pass.
    Transferred { postponements: u32 },
    /// Reached its unique terminal outcome and had all native pointer associations removed.
    Settled { outcome: CommandOutcome, postponements: u32 },
}

/// FIFO terminal receipt emitted once per [`CommandTicket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandReceipt {
    pub ticket: CommandTicket,
    pub outcome: CommandOutcome,
    pub postponements: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracedCommandReceipt {
    pub receipt: CommandReceipt,
    pub trace: CommandObjectTrace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandObjectTrace {
    pub orig_cmd: usize,
    pub incoming_cmd: usize,
    pub exec_cmd: usize,
    pub orig_destroyed: bool,
    pub incoming_destroyed: bool,
    pub exec_destroyed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveStage {
    Admitting,
    Queued,
    Transferred,
}

#[derive(Clone, Copy, Debug)]
struct ActiveEntry {
    trace: CommandObjectTrace,
    session: usize,
    stage: ActiveStage,
    postponements: u32,
}

#[derive(Clone, Copy, Debug)]
struct ExecAssoc {
    ticket: CommandTicket,
    pending_terminal: Option<CommandOutcome>,
}

struct SettledEntry {
    trace: CommandObjectTrace,
    session: usize,
    receipt: CommandReceipt,
}

#[derive(Default)]
struct Tracker {
    pending_handler_pushes: HashMap<usize, u64>,
    active: BTreeMap<CommandTicket, ActiveEntry>,
    settled: BTreeMap<CommandTicket, SettledEntry>,
    receipt_fifo: VecDeque<CommandTicket>,
    orig_to_ticket: HashMap<usize, CommandTicket>,
    incoming_to_ticket: HashMap<usize, (CommandTicket, usize)>,
    exec_to_ticket: HashMap<usize, ExecAssoc>,
}

impl Tracker {
    fn used_capacity(&self) -> usize {
        self.active.len() + self.settled.len()
    }

    fn settle_ticket(&mut self, ticket: CommandTicket, outcome: CommandOutcome) {
        let Some(entry) = self.active.remove(&ticket) else {
            return;
        };
        if entry.stage == ActiveStage::Admitting || self.settled.contains_key(&ticket) {
            return;
        }
        let receipt = CommandReceipt { ticket, outcome, postponements: entry.postponements };
        self.settled.insert(ticket, SettledEntry { session: entry.session, receipt, trace: entry.trace });
        self.receipt_fifo.push_back(receipt.ticket);
    }

    // The caller owns the receipts. Only native teardown queues them.
    fn revoke_into(&mut self, session: Option<usize>, receipts: &mut Vec<CommandReceipt>) {
        self.active.retain(|&ticket, entry| {
            if entry.stage == ActiveStage::Admitting || session.is_some_and(|s| entry.session != s) {
                return true;
            }
            receipts.push(CommandReceipt { ticket, outcome: CommandOutcome::Revoked, postponements: entry.postponements });
            false
        });
        self.orig_to_ticket.retain(|_, ticket| self.active.contains_key(ticket));
        self.incoming_to_ticket.retain(|_, (ticket, _)| self.active.contains_key(ticket));
        self.exec_to_ticket.retain(|_, assoc| self.active.contains_key(&assoc.ticket));
    }

    fn drain(&mut self, max: usize) -> Vec<CommandReceipt> {
        self.receipt_fifo.drain(..max.min(self.receipt_fifo.len())).filter_map(|ticket| self.settled.remove(&ticket).map(|entry| entry.receipt)).collect()
    }

    fn retire_incoming(&mut self, cmd: usize) {
        if let Some((ticket, _)) = self.incoming_to_ticket.remove(&cmd) {
            if let Some(entry) = self.active.get_mut(&ticket) {
                entry.trace.incoming_destroyed = true;
            }
        }
    }

    fn retire_exec(&mut self, ticket: CommandTicket, outcome: CommandOutcome) {
        if let Some(entry) = self.active.get_mut(&ticket) {
            entry.trace.exec_destroyed = true;
        }
        self.settle_ticket(ticket, outcome);
    }

    fn abort_unposted(&mut self, ticket: CommandTicket, orig_cmd: usize) {
        self.orig_to_ticket.remove(&orig_cmd);
        self.active.remove(&ticket);
    }
}

static BEFORE_UNTRACKED_POST: OnceLock<fn(&Memory) -> bool> = OnceLock::new();
static EXECUTED_COMMANDS_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn set_before_untracked_post(f: fn(&Memory) -> bool) {
    let _ = BEFORE_UNTRACKED_POST.set(f);
}

pub fn executed_commands_seq() -> u64 {
    EXECUTED_COMMANDS_SEQ.load(Ordering::Relaxed)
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

pub fn ticket_object_trace(ticket: CommandTicket) -> Option<CommandObjectTrace> {
    with_tracker(|t| t.active.get(&ticket).map(|e| e.trace).or_else(|| t.settled.get(&ticket).map(|e| e.trace)))
}

pub fn take_settled_traced_receipts() -> Vec<TracedCommandReceipt> {
    with_tracker(|t| {
        t.receipt_fifo
            .drain(..)
            .filter_map(|ticket| t.settled.remove(&ticket))
            .map(|entry| TracedCommandReceipt { receipt: entry.receipt, trace: entry.trace })
            .collect()
    })
}

static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);
static TRACKER: Mutex<Option<Tracker>> = Mutex::new(None);

fn with_tracker<R>(f: impl FnOnce(&mut Tracker) -> R) -> R {
    let mut guard = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Tracker::default))
}

#[derive(Clone, Copy, Debug)]
struct PendingAdmission {
    ticket: CommandTicket,
    expected_handler: usize,
    orig_cmd: usize,
    claimed_by_handler: bool,
}

#[derive(Clone, Copy, Debug)]
struct HandlerPostFrame {
    ticket: Option<CommandTicket>,
    expected_handler: usize,
    orig_cmd: usize,
}

thread_local! {
    static ADMISSION_STACK: RefCell<Vec<PendingAdmission>> = const { RefCell::new(Vec::new()) };
    static HANDLER_POST_STACK: RefCell<Vec<HandlerPostFrame>> = const { RefCell::new(Vec::new()) };
    static TRANSFER_DESTROYED_STACK: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static CLEARING_EXEC_STACK: RefCell<Vec<Vec<usize>>> = const { RefCell::new(Vec::new()) };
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

struct AdmissionGuard {
    admission_depth: usize,
    post_depth: usize,
    orig_cmd: usize,
}

impl Drop for AdmissionGuard {
    fn drop(&mut self) {
        ADMISSION_STACK.with(|stack| stack.borrow_mut().truncate(self.admission_depth));
        HANDLER_POST_STACK.with(|stack| stack.borrow_mut().truncate(self.post_depth));
        with_tracker(|tracker| {
            tracker.orig_to_ticket.remove(&self.orig_cmd);
        });
    }
}

/// Submits an owned [`NativeCommand`] to `session` through `CSession::Post`
/// (`0x14ca2d0`) on the simulation thread (under exclusive world ownership).
///
/// - Transfers ownership to the session when `0x14ca2d0` admits the command.
/// - Destroys `command` locally when `0x14ca2d0` refuses it or when tracking
///   capacity (`MAX_TRACKED_TICKETS`) is full.
/// - Reports [`CommandSubmission::Posted`] **only** when `0x1580ff0` pushed an
///   incoming object into `session`'s local handler queue.
pub fn post_session_command(m: &Memory, session: GameSession, command: NativeCommand<'_>) -> GResult<CommandSubmission> {
    let session_addr = session.addr();
    let expected_handler = m.ptr(session_addr + SESSION_HANDLER)?;
    if expected_handler == 0 {
        command.destroy_locally()?;
        return Ok(CommandSubmission::Refused);
    }

    let ticket = CommandTicket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed));
    let reserved = with_tracker(|tracker| {
        if tracker.used_capacity() >= MAX_TRACKED_TICKETS {
            return false;
        }
        tracker
            .active
            .insert(ticket, ActiveEntry { trace: CommandObjectTrace::default(), session: session_addr, stage: ActiveStage::Admitting, postponements: 0 });
        true
    });
    if !reserved {
        command.destroy_locally()?;
        return fail(Status::NotReady, "command tracking capacity exhausted");
    }

    post_reserved_command(m, session_addr, expected_handler, ticket, command)
}

#[derive(Debug)]
pub struct BatchCommandError {
    /// Completed submissions in order, including any tickets the caller must follow.
    pub committed: Vec<CommandSubmission>,
    /// Failure preparing the batch or posting the next command.
    pub error: Fail,
}

impl BatchCommandError {
    fn before_post(error: impl Into<Fail>) -> Self {
        Self { committed: Vec::new(), error: error.into() }
    }
}

/// Submits a batch of owned [`NativeCommand`]s (such as the up-to-four economy
/// slider commit commands) to `session` in order, reserving tracking capacity
/// for the entire batch upfront so a capacity limit refuses and locally destroys
/// the whole batch rather than admitting a partial prefix.
pub fn post_session_command_batch(m: &Memory, session: GameSession, commands: Vec<NativeCommand<'_>>) -> Result<Vec<CommandSubmission>, BatchCommandError> {
    if commands.is_empty() {
        return Ok(Vec::new());
    }
    let session_addr = session.addr();
    let expected_handler = m.ptr(session_addr + SESSION_HANDLER).map_err(BatchCommandError::before_post)?;
    if expected_handler == 0 {
        let count = commands.len();
        for cmd in commands {
            cmd.destroy_locally().map_err(BatchCommandError::before_post)?;
        }
        return Ok(vec![CommandSubmission::Refused; count]);
    }

    let tickets: Option<Vec<CommandTicket>> = with_tracker(|tracker| {
        if tracker.used_capacity().saturating_add(commands.len()) > MAX_TRACKED_TICKETS {
            return None;
        }
        let mut reserved = Vec::with_capacity(commands.len());
        for _ in 0..commands.len() {
            let ticket = CommandTicket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed));
            tracker
                .active
                .insert(ticket, ActiveEntry { trace: CommandObjectTrace::default(), session: session_addr, stage: ActiveStage::Admitting, postponements: 0 });
            reserved.push(ticket);
        }
        Some(reserved)
    });
    let Some(tickets) = tickets else {
        for cmd in commands {
            cmd.destroy_locally().map_err(BatchCommandError::before_post)?;
        }
        return Err(BatchCommandError::before_post(Fail::new(Status::NotReady, "command tracking capacity exhausted")));
    };

    let mut submissions = Vec::with_capacity(commands.len());
    let mut iter = tickets.into_iter().zip(commands);
    while let Some((ticket, cmd)) = iter.next() {
        match post_reserved_command(m, session_addr, expected_handler, ticket, cmd) {
            Ok(sub) => submissions.push(sub),
            Err(err) => {
                for (rem_ticket, rem_cmd) in iter {
                    with_tracker(|tracker| {
                        tracker.active.remove(&rem_ticket);
                    });
                    let _ = rem_cmd.destroy_locally();
                }
                return Err(BatchCommandError { committed: submissions, error: err });
            }
        }
    }
    Ok(submissions)
}

fn post_reserved_command(
    m: &Memory,
    session_addr: usize,
    expected_handler: usize,
    ticket: CommandTicket,
    mut command: NativeCommand<'_>,
) -> GResult<CommandSubmission> {
    let orig_cmd = command.raw;
    let admission_depth = ADMISSION_STACK.with(|stack| {
        let mut s = stack.borrow_mut();
        let depth = s.len();
        s.push(PendingAdmission { ticket, expected_handler, orig_cmd, claimed_by_handler: false });
        depth
    });
    let post_depth = HANDLER_POST_STACK.with(|stack| stack.borrow().len());
    let _guard = AdmissionGuard { admission_depth, post_depth, orig_cmd };

    probes::thread_boundary(Boundary::MainSessionPost);
    let call_res = SESSION_POST_RAW.call(m, [session_addr, orig_cmd]);
    // The queue owns its incoming object as soon as the push returns.
    // Even a fault destroying the original cannot undo that push.
    let posted = with_tracker(|tracker| {
        if tracker.active.get(&ticket).is_some_and(|entry| entry.stage != ActiveStage::Admitting) || tracker.settled.contains_key(&ticket) {
            return true;
        }
        tracker.abort_unposted(ticket, orig_cmd);
        false
    });
    if posted {
        command.relinquish();
        if let Err(error) = call_res {
            log!("commands: session cleanup failed after posting ticket {}: {error}", ticket.get());
        }
        return Ok(CommandSubmission::Posted(ticket));
    }
    match call_res {
        Ok(ret) if (ret & 0xff) != 0 => {
            command.relinquish();
            Ok(CommandSubmission::Unqueued)
        }
        result => {
            // Handler entry transfers ownership of the original, even if a
            // different handler received it or the session call then faulted.
            let claimed = ADMISSION_STACK.with_borrow(|stack| stack.get(admission_depth).is_some_and(|frame| frame.claimed_by_handler));
            if claimed {
                command.relinquish();
            }
            result?;
            command.destroy_locally()?;
            Ok(CommandSubmission::Refused)
        }
    }
}

/// Parses, round-trip verifies (`read` + `came_back`, skipping `refused`'s pre-check),
/// and submits a written command to `session` through [`post_session_command`].
pub fn submit_written_command(m: &Memory, session: GameSession, written: &str) -> Result<CommandSubmission, Refused> {
    let command = NativeCommand::from_written(m, written)?;
    post_session_command(m, session, command).map_err(Refused::Game)
}

/// Constructs a native `click_custom_button` command (`0x998d0`) and submits it
/// to `session` through [`post_session_command`].
pub fn submit_custom_button_click(m: &Memory, session: GameSession, click: &ClickCustomButton) -> GResult<CommandSubmission> {
    let command = NativeCommand::click_custom_button(m, click)?;
    post_session_command(m, session, command)
}

/// Non-destructively inspects the current stage of `ticket`, returning `None`
/// for an unknown or already-consumed ticket.
pub fn ticket_status(ticket: CommandTicket) -> Option<TicketStatus> {
    with_tracker(|tracker| {
        if let Some(entry) = tracker.active.get(&ticket) {
            return match entry.stage {
                ActiveStage::Admitting => None,
                ActiveStage::Queued => Some(TicketStatus::Queued),
                ActiveStage::Transferred => Some(TicketStatus::Transferred { postponements: entry.postponements }),
            };
        }
        tracker.settled.get(&ticket).map(|entry| TicketStatus::Settled { outcome: entry.receipt.outcome, postponements: entry.receipt.postponements })
    })
}

/// Consumes and returns the unique terminal receipt for `ticket` once it has
/// settled, releasing its tracking slot. Subsequent calls for the same ticket
/// return `None`.
pub fn take_ticket_outcome(ticket: CommandTicket) -> Option<CommandReceipt> {
    with_tracker(|tracker| {
        let receipt = tracker.settled.remove(&ticket)?.receipt;
        if let Some(pos) = tracker.receipt_fifo.iter().position(|&t| t == ticket) {
            tracker.receipt_fifo.remove(pos);
        }
        Some(receipt)
    })
}

/// Drains up to `max` settled command receipts in FIFO completion order,
/// releasing their tracking capacity.
pub fn drain_settled_receipts(max: usize) -> Vec<CommandReceipt> {
    with_tracker(|tracker| tracker.drain(max))
}

/// Drains all currently settled command receipts in FIFO completion order.
pub fn take_settled_receipts() -> Vec<CommandReceipt> {
    drain_settled_receipts(usize::MAX)
}

/// Revokes all posted commands still in flight and consumes their receipts.
/// Previously settled receipts stay queued. Native session, execution-list
/// and incoming-queue teardown instead enqueue revocations for
/// [`take_settled_receipts`] or [`take_ticket_outcome`].
pub fn revoke_pending_tickets() -> Vec<CommandReceipt> {
    with_tracker(|tracker| {
        let mut receipts = Vec::new();
        tracker.revoke_into(None, &mut receipts);
        receipts
    })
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

fn on_local_post_pushed(receiving_handler: usize, incoming_cmd: usize) {
    if incoming_cmd == 0 || receiving_handler == 0 {
        return;
    }
    let frame = HANDLER_POST_STACK.with(|stack| stack.borrow().last().copied());
    if let Some(post) = frame {
        observe_choice_push(post, receiving_handler);
    }
    with_tracker(|tracker| {
        *tracker.pending_handler_pushes.entry(receiving_handler).or_default() += 1;
        let Some(HandlerPostFrame { ticket: Some(ticket), expected_handler, orig_cmd }) = frame else {
            return;
        };
        if receiving_handler != expected_handler {
            return;
        }
        if tracker.orig_to_ticket.get(&orig_cmd).copied() != Some(ticket) {
            return;
        }
        if let Some(entry) = tracker.active.get_mut(&ticket) {
            if entry.stage == ActiveStage::Admitting {
                entry.stage = ActiveStage::Queued;
                entry.trace.incoming_cmd = incoming_cmd;
                tracker.incoming_to_ticket.insert(incoming_cmd, (ticket, receiving_handler));
            }
        }
    });
}

fn on_local_post_destroyed(orig_cmd: usize) {
    let popped = HANDLER_POST_STACK.with(|stack| stack.borrow_mut().pop());
    let key = if orig_cmd != 0 { orig_cmd } else { popped.map_or(0, |f| f.orig_cmd) };
    if key != 0 {
        with_tracker(|tracker| {
            if let Some(ticket) = tracker.orig_to_ticket.remove(&key) {
                if let Some(entry) = tracker.active.get_mut(&ticket) {
                    entry.trace.orig_destroyed = true;
                }
            }
        });
    }
}

fn retire_destroyed_incoming() {
    let destroyed = TRANSFER_DESTROYED_STACK.with(|stack| {
        let mut s = stack.borrow_mut();
        s.last_mut().map(|slot| std::mem::replace(slot, 0)).unwrap_or(0)
    });
    if destroyed != 0 {
        with_tracker(|tracker| {
            tracker.retire_incoming(destroyed);
        });
    }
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

fn on_transfer_cloned(handler: usize, incoming_cmd: usize, exec_cmd: usize) {
    retire_destroyed_incoming();
    if exec_cmd == 0 {
        return;
    }
    let mut reused = false;
    let tracked = with_tracker(|tracker| {
        // Even an untracked native command may reuse a freed clone's address.
        if let Some(stale) = tracker.exec_to_ticket.remove(&exec_cmd) {
            tracker.orig_to_ticket.retain(|_, ticket| *ticket != stale.ticket);
            tracker.incoming_to_ticket.retain(|_, (ticket, _)| *ticket != stale.ticket);
            tracker.settle_ticket(stale.ticket, CommandOutcome::Revoked);
            reused = true;
        }
        let Some(&(ticket, expected_handler)) = tracker.incoming_to_ticket.get(&incoming_cmd) else {
            return false;
        };
        if expected_handler != handler {
            return false;
        }
        if let Some(entry) = tracker.active.get_mut(&ticket) {
            entry.stage = ActiveStage::Transferred;
            entry.trace.exec_cmd = exec_cmd;
            tracker.exec_to_ticket.insert(exec_cmd, ExecAssoc { ticket, pending_terminal: None });
            return true;
        }
        false
    });
    if reused {
        static REPORTED: AtomicBool = AtomicBool::new(false);
        eu4_harmony_core_base::broken_invariant(&REPORTED, "execution clone reused a tracked command address");
    }
    if tracked {
        TRANSFER_DESTROYED_STACK.with(|stack| {
            let mut s = stack.borrow_mut();
            if let Some(slot) = s.last_mut() {
                *slot = incoming_cmd;
            } else {
                s.push(incoming_cmd);
            }
        });
    }
}

fn on_batch_postponed(exec_cmd: usize) {
    if exec_cmd == 0 {
        return;
    }
    with_tracker(|tracker| {
        let Some(assoc) = tracker.exec_to_ticket.get(&exec_cmd) else {
            return;
        };
        if let Some(entry) = tracker.active.get_mut(&assoc.ticket) {
            entry.postponements = entry.postponements.saturating_add(1);
        }
    });
}

fn on_batch_marked_terminal(exec_cmd: usize, outcome: CommandOutcome) {
    if outcome == CommandOutcome::Executed {
        EXECUTED_COMMANDS_SEQ.fetch_add(1, Ordering::Relaxed);
    }
    if exec_cmd == 0 {
        return;
    }
    with_tracker(|tracker| {
        if let Some(assoc) = tracker.exec_to_ticket.get_mut(&exec_cmd) {
            assoc.pending_terminal = Some(outcome);
        }
    });
}

fn on_batch_command_destroyed(exec_cmd: usize, fallback: CommandOutcome) {
    if exec_cmd == 0 {
        return;
    }
    with_tracker(|tracker| {
        let Some(assoc) = tracker.exec_to_ticket.remove(&exec_cmd) else {
            return;
        };
        tracker.retire_exec(assoc.ticket, assoc.pending_terminal.unwrap_or(fallback));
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
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        hooks::HookFrame,
        objects::campaign::tag,
        test_image::{Image, Object as TestObject},
    };
    use std::sync::atomic::AtomicUsize;

    fn reset_tracker_for_test() {
        with_tracker(|tracker| *tracker = Tracker::default());
        ADMISSION_STACK.with(|s| s.borrow_mut().clear());
        HANDLER_POST_STACK.with(|s| s.borrow_mut().clear());
        TRANSFER_DESTROYED_STACK.with(|s| s.borrow_mut().clear());
        CLEARING_EXEC_STACK.with(|s| s.borrow_mut().clear());
    }

    fn sample_tag(letters: &[u8; 3], index: i16, valid: bool) -> Tag {
        let mut bytes = [0u8; 8];
        bytes[..3].copy_from_slice(letters);
        let raw = u64::from_le_bytes(bytes) | (index as u16 as u64) << tag::INDEX | (u64::from(valid)) << tag::VALID;
        Tag(raw)
    }

    static DESTROYED_COUNT: AtomicUsize = AtomicUsize::new(0);
    static LAST_DESTROYED_CMD: AtomicUsize = AtomicUsize::new(0);

    unsafe extern "C" {
        fn eu4h_test_access_violation() -> usize;
    }

    extern "C" fn fake_cmd_destroy(cmd: usize, _flags: usize) -> usize {
        DESTROYED_COUNT.fetch_add(1, Ordering::SeqCst);
        LAST_DESTROYED_CMD.store(cmd, Ordering::SeqCst);
        0
    }

    #[derive(Clone, Copy)]
    enum FakePostMode {
        Refuse,
        AcceptWithoutPush,
        Push { incoming_cmd: usize },
    }

    thread_local! {
        static FAKE_POST_MODE: std::cell::Cell<FakePostMode> = const { std::cell::Cell::new(FakePostMode::Refuse) };
    }

    extern "C" fn fake_session_post_raw(session: usize, cmd: usize) -> usize {
        let handler = unsafe { *((session + SESSION_HANDLER) as *const usize) };
        match FAKE_POST_MODE.with(|m| m.get()) {
            FakePostMode::Refuse => 0,
            FakePostMode::AcceptWithoutPush => {
                on_local_post_enter(handler, cmd);
                fake_cmd_destroy(cmd, FREE);
                on_local_post_destroyed(cmd);
                1
            }
            FakePostMode::Push { incoming_cmd } => {
                on_local_post_enter(handler, cmd);
                on_local_post_pushed(handler, incoming_cmd);
                fake_cmd_destroy(cmd, FREE);
                on_local_post_destroyed(cmd);
                1
            }
        }
    }

    pub(in crate::commands) fn assert_posted_in_order(image: &Image, commands: [NativeCommand<'_>; 2]) {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
        let handler = TestObject::new(0x130);
        let session = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session.at()).unwrap();
        let mut tickets = Vec::new();
        for (index, cmd) in commands.into_iter().enumerate() {
            let incoming_cmd = 0x1001 + index;
            FAKE_POST_MODE.set(FakePostMode::Push { incoming_cmd });
            let raw = cmd.raw;
            let CommandSubmission::Posted(ticket) = post_session_command(image.memory(), session, cmd).unwrap() else { panic!() };
            let trace = ticket_object_trace(ticket).unwrap();
            assert_eq!(trace.orig_cmd, raw);
            assert_eq!(trace.incoming_cmd, incoming_cmd);
            tickets.push(ticket);
        }
        assert_ne!(tickets[0], tickets[1]);
        for ticket in tickets {
            assert_eq!(ticket_status(ticket), Some(TicketStatus::Queued));
        }
        reset_tracker_for_test();
    }

    pub(in crate::commands) fn assert_posted_and_executed(image: &Image, cmd: NativeCommand<'_>) {
        assert_posted_and_settled(image, cmd, CommandOutcome::Executed);
    }

    pub(in crate::commands) fn assert_posted_and_settled(image: &Image, cmd: NativeCommand<'_>, outcome: CommandOutcome) {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
        let m = image.memory();
        let handler = TestObject::new(0x130);
        let session = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let raw = cmd.raw;
        FAKE_POST_MODE.set(FakePostMode::Push { incoming_cmd: 0x1001 });
        let CommandSubmission::Posted(ticket) = post_session_command(m, GameSession::from_addr(session.at()).unwrap(), cmd).unwrap() else {
            panic!("missing movement ticket");
        };
        assert_eq!(ticket_status(ticket), Some(TicketStatus::Queued));
        let mut frame = HookFrame::new(&[handler.at()]);
        let mut transfer = Call::new(&mut frame, *m);
        before_local_transfer(&mut transfer);
        on_transfer_cloned(handler.at(), 0x1001, 0x2001);
        after_local_transfer(&mut transfer);
        on_batch_marked_terminal(0x2001, outcome);
        assert_eq!(ticket_status(ticket), Some(TicketStatus::Transferred { postponements: 0 }));
        on_batch_command_destroyed(0x2001, outcome);
        assert_eq!(
            ticket_object_trace(ticket),
            Some(CommandObjectTrace {
                orig_cmd: raw,
                incoming_cmd: 0x1001,
                exec_cmd: 0x2001,
                orig_destroyed: true,
                incoming_destroyed: true,
                exec_destroyed: true,
            })
        );
        assert_eq!(take_ticket_outcome(ticket).unwrap().outcome, outcome);
        assert!(take_ticket_outcome(ticket).is_none());
        assert!(take_settled_receipts().is_empty());
    }

    fn build_fake_cmd(vtable: &TestObject) -> TestObject {
        TestObject::new(CLICK_CUSTOM_BUTTON_SIZE).u64(0, vtable.at() as u64)
    }

    type TestFlush = fn(&Memory) -> bool;
    thread_local! {
        static TEST_FLUSH: Cell<Option<TestFlush>> = const { Cell::new(None) };
    }

    fn test_barrier(m: &Memory) -> bool {
        TEST_FLUSH.get().is_none_or(|flush| flush(m))
    }

    #[test]
    fn held_inputs_refuse_and_destroy_an_untracked_post_without_a_handler_frame() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        set_before_untracked_post(test_barrier);
        TEST_FLUSH.set(Some(|_| false));
        let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let cmd = build_fake_cmd(&vtable);
        DESTROYED_COUNT.store(0, Ordering::SeqCst);
        assert!(!on_local_post_enter(1, cmd.at()));
        TEST_FLUSH.set(None);
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), cmd.at());
        assert!(HANDLER_POST_STACK.with_borrow(Vec::is_empty));
        with_tracker(|t| assert!(t.pending_handler_pushes.is_empty()));
    }

    #[test]
    fn refused_and_unqueued_posts_never_report_posted_and_clean_up_locally() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        DESTROYED_COUNT.store(0, Ordering::SeqCst);

        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
        let m = image.memory();

        let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let handler = TestObject::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session_obj.at()).unwrap();

        // 1. Refused by `0x14ca2d0`: destroyed locally by `post_session_command`, not Posted.
        let cmd1 = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Refuse));
        let res1 = post_session_command(m, session, NativeCommand { m, raw: cmd1.at() }).unwrap();
        assert_eq!(res1, CommandSubmission::Refused);
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
        assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), cmd1.at());

        // 2. Admitted by `0x14ca2d0` but dropped before `0x1580ff0` push: Unqueued, not Posted.
        let cmd2 = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::AcceptWithoutPush));
        let res2 = post_session_command(m, session, NativeCommand { m, raw: cmd2.at() }).unwrap();
        assert_eq!(res2, CommandSubmission::Unqueued);
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 2);
        with_tracker(|t| {
            assert!(t.active.is_empty());
            assert!(t.orig_to_ticket.is_empty());
        });
    }

    #[test]
    fn a_failed_destructor_lookup_keeps_ownership_for_drop() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        DESTROYED_COUNT.store(0, Ordering::SeqCst);
        let image = Image::new();
        let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let object = TestObject::new(8);
        let mut command = NativeCommand { m: image.memory(), raw: object.at() };
        assert!(command.destroy_owned().is_err());
        assert_eq!(command.raw, object.at());
        object.set(0, &vtable.at().to_le_bytes());
        drop(command);
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn a_fault_after_handler_entry_does_not_destroy_the_original_twice() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        DESTROYED_COUNT.store(0, Ordering::SeqCst);
        extern "C" fn fault_after_handoff(_: usize, cmd: usize) -> usize {
            on_local_post_enter(1, cmd);
            fake_cmd_destroy(cmd, FREE);
            on_local_post_destroyed(cmd);
            unsafe { eu4h_test_access_violation() }
        }
        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fault_after_handoff as *const ());
        let m = image.memory();
        let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let object = build_fake_cmd(&vtable);
        for handler in [1, 2] {
            let session = TestObject::new(0x850).u64(SESSION_HANDLER, handler);
            let result = post_session_command(m, GameSession::from_addr(session.at()).unwrap(), NativeCommand { m, raw: object.at() });
            assert!(result.unwrap_err().message.contains("c0000005"));
            with_tracker(|tracker| assert!(tracker.active.is_empty() && tracker.orig_to_ticket.is_empty()));
        }
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn cleanup_fault_after_push_preserves_the_ticket_and_event_claim() {
        use crate::{commands::EventClaim, NativeWorld};
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        DESTROYED_COUNT.store(0, Ordering::SeqCst);
        extern "C" fn fault_after_push(_: usize, cmd: usize) -> usize {
            on_local_post_enter(1, cmd);
            on_local_post_pushed(1, 0x7001);
            fake_cmd_destroy(cmd, FREE);
            unsafe { eu4h_test_access_violation() }
        }
        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fault_after_push as *const ());
        let m = image.memory();
        let session = TestObject::new(0x60).u64(SESSION_HANDLER, 1);
        let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let object = build_fake_cmd(&vtable);
        let reserve = || EventClaim::reserve(NativeWorld::from_addr(1).unwrap(), QuestionId::new(22));
        let posted = reserve().unwrap().post_command(m, GameSession::from_addr(session.at()).unwrap(), NativeCommand { m, raw: object.at() }).unwrap();
        assert_eq!(ticket_status(posted.ticket), Some(TicketStatus::Queued));
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
        assert!(reserve().is_none());
        on_transfer_cloned(1, 0x7001, 0x7002);
        assert_eq!(ticket_object_trace(posted.ticket).unwrap().exec_cmd, 0x7002);
        drop(posted);
        reset_tracker_for_test();
    }

    #[test]
    fn only_the_window_answer_push_counts_even_when_cleanup_fails() {
        use crate::{
            commands::{retire_event, EventClaim},
            NativeWorld,
        };
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        let world = NativeWorld::from_addr(1).unwrap();
        let pending = QuestionId::new(22);
        let reserve = || EventClaim::reserve(world, pending);
        assert!(observe_event_choice(reserve().unwrap(), pending, || {
            choice_constructed(pending, Some(11));
            on_local_post_enter(1, 11);
            on_local_post_enter(1, 12);
            on_local_post_pushed(1, 13);
            on_local_post_destroyed(12);
            on_local_post_pushed(2, 14);
            on_local_post_destroyed(11);
            Ok(0)
        })
        .is_err());
        observe_event_choice(reserve().unwrap(), pending, || {
            choice_constructed(pending, Some(11));
            on_local_post_enter(1, 11);
            on_local_post_pushed(1, 13);
            Err("cleanup failed".into())
        })
        .unwrap();
        assert!(reserve().is_none());
        assert!(HANDLER_POST_STACK.with_borrow(Vec::is_empty));
        retire_event(world, pending);
        reset_tracker_for_test();
    }

    #[test]
    fn batch_fault_preserves_the_posted_prefix_and_destroys_the_suffix() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        DESTROYED_COUNT.store(0, Ordering::SeqCst);
        static POSTS: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn fault_on_second_post(session: usize, cmd: usize) -> usize {
            if POSTS.fetch_add(1, Ordering::SeqCst) == 1 {
                return unsafe { eu4h_test_access_violation() };
            }
            fake_session_post_raw(session, cmd)
        }
        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fault_on_second_post as *const ());
        let m = image.memory();
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, 1);
        let session = GameSession::from_addr(session_obj.at()).unwrap();
        let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let objects = [build_fake_cmd(&vtable), build_fake_cmd(&vtable), build_fake_cmd(&vtable)];
        let commands = objects.iter().map(|obj| NativeCommand { m, raw: obj.at() }).collect();
        FAKE_POST_MODE.set(FakePostMode::Push { incoming_cmd: 0x7001 });
        let err = post_session_command_batch(m, session, commands).unwrap_err();
        assert!(err.error.message.contains("c0000005"), "{err:?}");
        let first = with_tracker(|t| {
            assert_eq!(t.active.len(), 1);
            assert_eq!(t.incoming_to_ticket.len(), 1);
            assert!(t.orig_to_ticket.is_empty());
            t.incoming_to_ticket[&0x7001].0
        });
        assert_eq!(err.committed, vec![CommandSubmission::Posted(first)]);
        assert_eq!(ticket_status(first), Some(TicketStatus::Queued));
        assert_eq!(POSTS.load(Ordering::SeqCst), 2);
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 3);
        assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), objects[2].at());
        reset_tracker_for_test();
    }

    #[test]
    fn ticket_tracks_all_terminal_outcomes_and_removes_private_associations_on_destruction() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();

        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
        let m = image.memory();
        let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let handler = TestObject::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session_obj.at()).unwrap();

        // Case A: Postponed twice, then Executed.
        let cmd_a = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1001 }));
        let CommandSubmission::Posted(t_a) = post_session_command(m, session, NativeCommand { m, raw: cmd_a.at() }).unwrap() else {
            panic!("expected Posted");
        };
        assert_eq!(ticket_status(t_a), Some(TicketStatus::Queued));
        assert!(session_has_pending_commands(m, session));
        assert_eq!(
            ticket_object_trace(t_a),
            Some(CommandObjectTrace { orig_cmd: cmd_a.at(), incoming_cmd: 0x1001, orig_destroyed: true, ..Default::default() })
        );
        let mut dummy_frame = HookFrame::new(&[handler.at()]);
        let mut transfer_call = Call::new(&mut dummy_frame, *m);
        before_local_transfer(&mut transfer_call);
        on_transfer_cloned(handler.at(), 0x1001, 0x2001);
        retire_destroyed_incoming();
        after_local_transfer(&mut transfer_call);
        assert_eq!(ticket_status(t_a), Some(TicketStatus::Transferred { postponements: 0 }));
        assert!(!session_has_pending_commands(m, session));
        on_local_post_pushed(handler.at(), 0x1234);
        assert!(session_has_pending_commands(m, session));
        before_local_transfer(&mut transfer_call);
        after_local_transfer(&mut transfer_call);
        assert!(!session_has_pending_commands(m, session));
        handler.set(HANDLER_EXEC_HEAD, &0x2001usize.to_le_bytes());
        assert!(session_has_pending_commands(m, session));
        handler.set(HANDLER_EXEC_HEAD, &0usize.to_le_bytes());
        assert!(!session_has_pending_commands(m, session));
        with_tracker(|tr| assert!(!tr.incoming_to_ticket.contains_key(&0x1001)));

        on_batch_postponed(0x2001);
        on_batch_postponed(0x2001);
        assert_eq!(ticket_status(t_a), Some(TicketStatus::Transferred { postponements: 2 }));
        on_batch_marked_terminal(0x2001, CommandOutcome::Executed);
        // Not settled until destruction!
        assert_eq!(ticket_status(t_a), Some(TicketStatus::Transferred { postponements: 2 }));
        on_batch_command_destroyed(0x2001, CommandOutcome::Executed);
        assert_eq!(ticket_status(t_a), Some(TicketStatus::Settled { outcome: CommandOutcome::Executed, postponements: 2 }));
        assert_eq!(
            ticket_object_trace(t_a),
            Some(CommandObjectTrace {
                orig_cmd: cmd_a.at(),
                incoming_cmd: 0x1001,
                exec_cmd: 0x2001,
                orig_destroyed: true,
                incoming_destroyed: true,
                exec_destroyed: true
            })
        );
        with_tracker(|tr| assert!(!tr.exec_to_ticket.contains_key(&0x2001)));

        // Case B: Failed check -> Rejected.
        let cmd_b = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1002 }));
        let CommandSubmission::Posted(t_b) = post_session_command(m, session, NativeCommand { m, raw: cmd_b.at() }).unwrap() else {
            panic!("expected Posted");
        };
        on_transfer_cloned(handler.at(), 0x1002, 0x2002);
        retire_destroyed_incoming();
        on_batch_marked_terminal(0x2002, CommandOutcome::Rejected);
        on_batch_command_destroyed(0x2002, CommandOutcome::Rejected);

        // Case C: Hot-join discard -> Discarded.
        let cmd_c = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1003 }));
        let CommandSubmission::Posted(t_c) = post_session_command(m, session, NativeCommand { m, raw: cmd_c.at() }).unwrap() else {
            panic!("expected Posted");
        };
        on_transfer_cloned(handler.at(), 0x1003, 0x2003);
        retire_destroyed_incoming();
        on_batch_marked_terminal(0x2003, CommandOutcome::Discarded);
        on_batch_command_destroyed(0x2003, CommandOutcome::Discarded);

        // Case D: Queued command revoked on queue destruction -> Revoked.
        let cmd_d = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1004 }));
        let CommandSubmission::Posted(t_d) = post_session_command(m, session, NativeCommand { m, raw: cmd_d.at() }).unwrap() else {
            panic!("expected Posted");
        };
        let mut q_frame = HookFrame::new(&[handler.at() + HANDLER_QUEUE_OBJ]);
        let mut q_call = Call::new(&mut q_frame, *m);
        after_destroy_queue(&mut q_call);

        // Drain FIFO receipts and verify unique terminal outcomes.
        let traced = take_settled_traced_receipts();
        assert!(traced[0].trace.exec_destroyed);
        assert!(traced[3].trace.incoming_destroyed);
        assert!(!session_has_pending_commands(m, session));
        let receipts: Vec<_> = traced.into_iter().map(|entry| entry.receipt).collect();
        assert_eq!(
            receipts,
            vec![
                CommandReceipt { ticket: t_a, outcome: CommandOutcome::Executed, postponements: 2 },
                CommandReceipt { ticket: t_b, outcome: CommandOutcome::Rejected, postponements: 0 },
                CommandReceipt { ticket: t_c, outcome: CommandOutcome::Discarded, postponements: 0 },
                CommandReceipt { ticket: t_d, outcome: CommandOutcome::Revoked, postponements: 0 },
            ]
        );
        // Consumed once only.
        assert_eq!(take_ticket_outcome(t_a), None);
        assert!(take_settled_receipts().is_empty());
    }

    #[test]
    fn session_destruction_revokes_postponed_commands_before_clone_address_reuse() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
        let m = image.memory();
        let handler = TestObject::new(0x130);
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session_obj.at()).unwrap();
        let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let cmd = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1001 }));
        let CommandSubmission::Posted(ticket) = post_session_command(m, session, NativeCommand { m, raw: cmd.at() }).unwrap() else {
            panic!("expected a posted command");
        };
        on_transfer_cloned(handler.at(), 0x1001, 0x2001);
        retire_destroyed_incoming();
        on_batch_postponed(0x2001);
        let mut frame = HookFrame::new(&[session.addr()]);
        with_tracker(|t| {
            let admitting = CommandTicket(0);
            t.active.insert(
                admitting,
                ActiveEntry { trace: CommandObjectTrace::default(), session: session.addr(), stage: ActiveStage::Admitting, postponements: 0 },
            );
            t.orig_to_ticket.insert(cmd.at(), admitting);
        });
        before_session_destroy(&mut Call::new(&mut frame, *m));
        with_tracker(|t| assert!(t.orig_to_ticket.is_empty() && t.incoming_to_ticket.is_empty() && t.exec_to_ticket.is_empty()));
        assert_eq!(take_settled_receipts(), [CommandReceipt { ticket, outcome: CommandOutcome::Revoked, postponements: 1 }]);
        on_transfer_cloned(handler.at(), 0x1002, 0x2001);
        on_batch_marked_terminal(0x2001, CommandOutcome::Executed);
        on_batch_command_destroyed(0x2001, CommandOutcome::Executed);
        assert!(take_settled_receipts().is_empty());
        assert_eq!(take_ticket_outcome(ticket), None);
        assert_eq!(with_tracker(|t| t.used_capacity()), 0);
    }

    fn queued(session: usize, id: u64) -> CommandTicket {
        let ticket = CommandTicket(id);
        with_tracker(|t| {
            t.active.insert(ticket, ActiveEntry { trace: CommandObjectTrace::default(), session, stage: ActiveStage::Queued, postponements: 0 });
            t.incoming_to_ticket.insert(id as usize, (ticket, 1));
        });
        ticket
    }

    #[test]
    fn even_an_untracked_clone_revokes_a_stale_address_before_reporting_it() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        let ticket = queued(10, 1);
        on_transfer_cloned(1, 1, 42);
        retire_destroyed_incoming();
        with_tracker(|t| {
            t.orig_to_ticket.insert(11, ticket);
            t.incoming_to_ticket.insert(12, (ticket, 1));
        });
        // The testing build panics on a broken invariant.
        assert!(std::panic::catch_unwind(|| on_transfer_cloned(1, 2, 42)).is_err());
        with_tracker(|t| {
            assert!(t.orig_to_ticket.is_empty());
            assert!(t.incoming_to_ticket.is_empty());
            assert!(t.exec_to_ticket.is_empty());
        });
        on_batch_command_destroyed(42, CommandOutcome::Rejected);
        assert_eq!(take_ticket_outcome(ticket).unwrap().outcome, CommandOutcome::Revoked);
        assert!(take_settled_receipts().is_empty());
    }

    #[test]
    fn clearing_exec_list_finds_a_tracked_command_after_thousands_of_native_commands() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        let ticket = queued(10, 1);
        on_transfer_cloned(1, 1, 42);
        retire_destroyed_incoming();
        let image = Image::new();
        let mut nodes = vec![TestObject::new(0x20).u64(EXEC_NODE_ITEM, 42)];
        for i in 0..4200 {
            let next = nodes.last().unwrap().at() as u64;
            nodes.push(TestObject::new(0x20).u64(EXEC_NODE_ITEM, 100 + i).u64(EXEC_NODE_NEXT, next));
        }
        let handler = TestObject::new(0x130).u64(HANDLER_EXEC_HEAD, nodes.last().unwrap().at() as u64);
        let mut frame = HookFrame::new(&[handler.at()]);
        let mut call = Call::new(&mut frame, *image.memory());
        before_clear_exec_list(&mut call);
        after_clear_exec_list(&mut call);
        assert_eq!(take_ticket_outcome(ticket).unwrap().outcome, CommandOutcome::Revoked);
        with_tracker(|t| {
            assert_eq!(t.used_capacity(), 0);
            assert!(t.exec_to_ticket.is_empty());
        });
    }

    #[test]
    fn explicit_revocation_drains_once_and_preserves_unrelated_receipts() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        let session = GameSession::from_addr(0x1000).unwrap();
        let first = queued(session.addr(), 1);
        let other = queued(0x2000, 2);
        let last = queued(session.addr(), 3);
        with_tracker(|t| {
            t.settle_ticket(other, CommandOutcome::Executed);
            t.settle_ticket(first, CommandOutcome::Rejected);
        });
        assert_eq!(
            revoke_session_tickets(session),
            [
                CommandReceipt { ticket: first, outcome: CommandOutcome::Rejected, postponements: 0 },
                CommandReceipt { ticket: last, outcome: CommandOutcome::Revoked, postponements: 0 },
            ]
        );
        assert!(revoke_session_tickets(session).is_empty());
        assert_eq!(take_ticket_outcome(other).unwrap().outcome, CommandOutcome::Executed);
        let pending = queued(session.addr(), 4);
        assert_eq!(revoke_pending_tickets(), [CommandReceipt { ticket: pending, outcome: CommandOutcome::Revoked, postponements: 0 }]);
        assert!(revoke_pending_tickets().is_empty());
        assert!(take_settled_receipts().is_empty());
        assert_eq!(with_tracker(|t| t.used_capacity()), 0);
    }

    #[test]
    fn world_reset_consumes_fifo_then_pending_and_releases_inputs() {
        use crate::economy::{self, setup_pricing_world, ECON_TEST_LOCK};
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _economy = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        let (image, _holder, world, _) = setup_pricing_world();
        assert!(economy::initialize_economy_inputs(image.memory(), &world, economy::CountryPageSelection::OPEN_ECONOMY).unwrap().substitute_active);
        let a = queued(10, 1);
        let b = queued(10, 2);
        let c = queued(10, 3);
        with_tracker(|t| {
            t.settle_ticket(b, CommandOutcome::Executed);
            t.settle_ticket(a, CommandOutcome::Rejected);
        });
        on_transfer_cloned(1, 3, 42);
        on_batch_postponed(42);
        let handler = TestObject::new(0x130).u64(0, image.memory().at(LOCAL_HANDLER_VTABLE) as u64);
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session_obj.at()).unwrap();
        on_local_post_pushed(handler.at(), 0x9001);
        assert!(session_has_pending_commands(image.memory(), session));
        assert_eq!(
            crate::on_world_reset(),
            [
                CommandReceipt { ticket: b, outcome: CommandOutcome::Executed, postponements: 0 },
                CommandReceipt { ticket: a, outcome: CommandOutcome::Rejected, postponements: 0 },
                CommandReceipt { ticket: c, outcome: CommandOutcome::Revoked, postponements: 1 },
            ]
        );
        // Same-session world resets neither drain nor destroy the native local
        // handler's incoming queue, so pending push counts must survive until
        // transfer or queue destruction.
        assert!(session_has_pending_commands(image.memory(), session));
        let mut q_frame = HookFrame::new(&[handler.at() + HANDLER_QUEUE_OBJ]);
        let mut q_call = Call::new(&mut q_frame, *image.memory());
        after_destroy_queue(&mut q_call);
        assert!(!session_has_pending_commands(image.memory(), session));
        assert_eq!(economy::current_economy_snapshot(), economy::EconomyPriceSnapshot::default());
        assert_eq!(with_tracker(|t| t.used_capacity()), 0);
        assert_eq!(TRANSFER_DESTROYED_STACK.with_borrow(Vec::capacity), 0);
        assert!(crate::on_world_reset().is_empty());
    }

    #[test]
    fn nested_sends_receive_independent_associations_without_replaying_outer_active_item() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();

        let image = Image::new();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
        let m = image.memory();

        let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
        let handler = TestObject::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session_obj.at()).unwrap();

        let outer_cmd = build_fake_cmd(&vtable);
        let nested_cmd = build_fake_cmd(&vtable);

        // `fake_session_post_raw` uses `Memory { base: 0 }` for the nested call, so
        // also point `0` lookup by calling through the same `Image` helper:
        // let's test nested tracked `post_session_command` directly with `m`!
        on_local_post_enter(handler.at(), outer_cmd.at());
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x3302 }));
        let CommandSubmission::Posted(inner_ticket) = post_session_command(m, session, NativeCommand { m, raw: nested_cmd.at() }).unwrap() else {
            panic!("nested post should succeed");
        };
        HANDLER_POST_STACK.with(|s| s.borrow_mut().clear());

        // Now test full re-entrant outer + nested tracked & untracked sends via closure:
        reset_tracker_for_test();
        let outer_ticket = CommandTicket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed));
        with_tracker(|tr| {
            tr.active.insert(
                outer_ticket,
                ActiveEntry { trace: CommandObjectTrace::default(), session: session_obj.at(), stage: ActiveStage::Admitting, postponements: 0 },
            );
        });
        ADMISSION_STACK.with(|s| {
            s.borrow_mut().push(PendingAdmission { ticket: outer_ticket, expected_handler: handler.at(), orig_cmd: outer_cmd.at(), claimed_by_handler: false });
        });
        on_local_post_enter(handler.at(), outer_cmd.at());
        // Untracked native send nested inside outer `0x1580370`: must not steal `outer_ticket`.
        set_before_untracked_post(test_barrier);
        let untracked = build_fake_cmd(&vtable);
        assert!(on_local_post_enter(handler.at(), untracked.at()));
        on_local_post_pushed(handler.at(), 0xbeef_2222);
        on_local_post_destroyed(untracked.at());
        assert_eq!(HANDLER_POST_STACK.with_borrow(Vec::len), 1);
        assert_eq!(ticket_status(outer_ticket), None, "untracked nested push must not mark outer ticket Posted");

        // Tracked nested send inside outer `0x1580370`:
        let nested_cmd2 = build_fake_cmd(&vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x4402 }));
        let CommandSubmission::Posted(nested_ticket2) = post_session_command(m, session, NativeCommand { m, raw: nested_cmd2.at() }).unwrap() else {
            panic!("expected nested Posted");
        };
        assert_ne!(outer_ticket, nested_ticket2);
        assert_ne!(inner_ticket, nested_ticket2);
        assert_eq!(ticket_status(nested_ticket2), Some(TicketStatus::Queued));
        assert_eq!(ticket_status(outer_ticket), None, "outer ticket still awaiting its own push");

        // Outer push finally happens:
        on_local_post_pushed(handler.at(), 0x4401);
        on_local_post_destroyed(outer_cmd.at());
        ADMISSION_STACK.with(|s| s.borrow_mut().pop());
        assert_eq!(ticket_status(outer_ticket), Some(TicketStatus::Queued));

        // Settle both independently:
        on_transfer_cloned(handler.at(), 0x4402, 0x5502);
        retire_destroyed_incoming();
        on_transfer_cloned(handler.at(), 0x4401, 0x5501);
        retire_destroyed_incoming();
        on_batch_marked_terminal(0x5502, CommandOutcome::Executed);
        on_batch_command_destroyed(0x5502, CommandOutcome::Executed);
        on_batch_marked_terminal(0x5501, CommandOutcome::Rejected);
        on_batch_command_destroyed(0x5501, CommandOutcome::Rejected);

        assert_eq!(take_ticket_outcome(nested_ticket2), Some(CommandReceipt { ticket: nested_ticket2, outcome: CommandOutcome::Executed, postponements: 0 }));
        assert_eq!(take_ticket_outcome(outer_ticket), Some(CommandReceipt { ticket: outer_ticket, outcome: CommandOutcome::Rejected, postponements: 0 }));
    }

    #[test]
    fn invalid_click_names_are_rejected_before_allocating_on_the_game_heap() {
        static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn count_new(_size: usize) -> usize {
            ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
            0
        }
        let image = Image::new();
        image.function(game_heap::NEW.rva(), count_new as *const ());
        let from = sample_tag(b"FRA", 1, true);
        for name in [Vec::new(), b"bad\0name".to_vec(), vec![b'x'; MAX_SCRIPTED_NAME_LEN + 1]] {
            let click = ClickCustomButton::for_host(from, name, from, ScriptedProvince::NONE);
            let err = NativeCommand::click_custom_button(image.memory(), &click).err().unwrap();
            assert_eq!(err.status, Status::InvalidArgument);
        }
        assert_eq!(ALLOCATIONS.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn click_custom_button_constructor_consumes_its_string_and_applies_target_fallback() {
        let _guard = crate::economy::ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        static CONSUMED_STRINGS: AtomicUsize = AtomicUsize::new(0);
        static CAPTURED_NAME_LEN: AtomicUsize = AtomicUsize::new(0);
        static CAPTURED_PROVINCE: AtomicUsize = AtomicUsize::new(0);
        static CAPTURED_TARGET: AtomicU64 = AtomicU64::new(0);

        extern "C" fn fake_new(size: usize) -> usize {
            assert_eq!(size, CLICK_CUSTOM_BUTTON_SIZE);
            Box::into_raw(vec![0u64; size / 8].into_boxed_slice()) as *mut u64 as usize
        }
        extern "C" fn fake_delete(ptr: usize, size: usize) -> usize {
            let words = size / 8;
            unsafe { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr as *mut u64, words))) };
            0
        }
        extern "C" fn fake_str_append(s: usize, bytes: usize, count: usize) -> usize {
            let cur = unsafe { game_string::text(s as *const u8) };
            let extra = unsafe { std::slice::from_raw_parts(bytes as *const u8, count) };
            let mut combined = Vec::with_capacity(cur.len() + extra.len());
            combined.extend_from_slice(cur);
            combined.extend_from_slice(extra);
            unsafe {
                let cap = *((s + game_string::CAPACITY) as *const usize);
                if cap > game_string::INLINE {
                    let old_ptr = *(s as *const *mut u8);
                    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(old_ptr, cap + 1)));
                }
                if combined.len() <= game_string::INLINE {
                    *((s + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
                    game_string::set_inline(s as *mut u8, &combined);
                } else {
                    let new_cap = combined.len();
                    let mut buf = vec![0u8; new_cap + 1].into_boxed_slice();
                    buf[..new_cap].copy_from_slice(&combined);
                    let raw = Box::into_raw(buf) as *mut u8;
                    *(s as *mut *mut u8) = raw;
                    *((s + 0x10) as *mut usize) = new_cap;
                    *((s + game_string::CAPACITY) as *mut usize) = new_cap;
                }
            }
            s
        }
        extern "C" fn fake_str_destroy(s: usize) -> usize {
            CONSUMED_STRINGS.fetch_add(1, Ordering::SeqCst);
            unsafe {
                let cap = *((s + game_string::CAPACITY) as *const usize);
                if cap > game_string::INLINE {
                    let ptr = *(s as *const *mut u8);
                    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, cap + 1)));
                }
                *((s + game_string::CAPACITY) as *mut usize) = game_string::INLINE;
                game_string::truncate(s as *mut u8, 0);
            }
            0
        }
        extern "C" fn fake_make_click(cmd: usize, from: usize, name_str: usize, target: usize, province: usize) -> usize {
            let text = unsafe { game_string::text(name_str as *const u8) };
            if text.len() == 4 {
                assert_eq!(text, b"caf\xe9");
            }
            CAPTURED_NAME_LEN.store(text.len(), Ordering::SeqCst);
            CAPTURED_TARGET.store(target as u64, Ordering::SeqCst);
            CAPTURED_PROVINCE.store(province as u32 as usize, Ordering::SeqCst);
            // Native `0x998d0` destroys `name_str` before returning.
            fake_str_destroy(name_str);
            let _ = from;
            cmd
        }
        extern "C" fn fake_click_dtor(cmd: usize, flags: usize) -> usize {
            if (flags & 1) != 0 {
                fake_delete(cmd, CLICK_CUSTOM_BUTTON_SIZE);
            }
            0
        }

        let fra = sample_tag(b"FRA", 12, true);
        let eng = sample_tag(b"ENG", 19, true);
        let none = sample_tag(b"---", 0, false);

        // Fallback rule: `from` becomes `target_country` ONLY when both target_country and province are absent.
        let p_fallback = ClickCustomButton::for_host(fra, "btn_short", none, ScriptedProvince::NONE);
        assert_eq!(p_fallback.target_country, fra);
        assert_eq!(p_fallback.province.to_raw(), -1);

        let p_country = ClickCustomButton::for_host(fra, "btn_short", eng, ScriptedProvince::NONE);
        assert_eq!(p_country.target_country, eng);

        let p_prov = ClickCustomButton::for_host(fra, "btn_short", none, ScriptedProvince::some(183));
        assert_eq!(p_prov.target_country, none);
        assert_eq!(p_prov.province.to_raw(), 183);

        let image = Image::new();
        game_string::APPEND.slot().store(fake_str_append as *const () as usize, Ordering::SeqCst);
        image
            .function(game_heap::NEW.rva(), fake_new as *const ())
            .function(game_heap::DELETE.rva(), fake_delete as *const ())
            .function(game_string::DESTROY_AT.rva(), fake_str_destroy as *const ())
            .function(MAKE_CLICK_CUSTOM_BUTTON.rva(), fake_make_click as *const ());
        let m = image.memory();

        CONSUMED_STRINGS.store(0, Ordering::SeqCst);
        let native_cmd = NativeCommand::click_custom_button(m, &p_prov).unwrap();
        let vtable = TestObject::new(0x60).u64(DESTROY, fake_click_dtor as *const () as usize as u64);
        unsafe { *(native_cmd.raw as *mut usize) = vtable.at() };

        assert_eq!(CONSUMED_STRINGS.load(Ordering::SeqCst), 1, "native 0x998d0 consumes its string once");
        assert_eq!(CAPTURED_NAME_LEN.load(Ordering::SeqCst), "btn_short".len());
        assert_eq!(CAPTURED_TARGET.load(Ordering::SeqCst), none.0);
        assert_eq!(CAPTURED_PROVINCE.load(Ordering::SeqCst) as i32, 183);
        native_cmd.destroy_locally().unwrap();

        // Also test a > 15-byte heap-allocated button name (`append_checked` path):
        let long_name = "select_current_branch_batch_1_missions";
        let p_long = ClickCustomButton::for_host(fra, long_name, none, ScriptedProvince::NONE);
        let native_long = NativeCommand::click_custom_button(m, &p_long).unwrap();
        unsafe { *(native_long.raw as *mut usize) = vtable.at() };
        assert_eq!(CONSUMED_STRINGS.load(Ordering::SeqCst), 2);
        assert_eq!(CAPTURED_NAME_LEN.load(Ordering::SeqCst), long_name.len());
        assert_eq!(CAPTURED_TARGET.load(Ordering::SeqCst), fra.0);
        native_long.destroy_locally().unwrap();

        let raw = ClickCustomButton::exact(fra, b"caf\xe9", eng, ScriptedProvince::NONE);
        let native = NativeCommand::click_custom_button(m, &raw).unwrap();
        unsafe { *(native.raw as *mut usize) = vtable.at() };
        assert_eq!(CAPTURED_NAME_LEN.load(Ordering::SeqCst), 4);
        native.destroy_locally().unwrap();
    }

    #[test]
    fn from_written_verifies_round_trip_without_invoking_command_pre_check_and_mid_hooks_settle_cleanly() {
        use super::super::{
            CHECK, END_READER, MAKE, READER, READER_TOKEN, READ_BLOCK, READ_TOKEN, TEXT_TOKENIZER_DESTROY, TOKENIZER, TOKENS_LAST, TOKENS_READY, TOKEN_NAMES,
            TYPE, WRITE_BLOCK, WRITE_KEY,
        };
        use eu4_harmony_core_native::objects::MemoryStream;

        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        reset_tracker_for_test();
        DESTROYED_COUNT.store(0, Ordering::SeqCst);

        static CHECK_CALLS: AtomicUsize = AtomicUsize::new(0);
        thread_local! {
            static WRITE_BACK_TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
            static CURRENT_CMD_PTR: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        }

        extern "C" fn forbidden_pre_check(_cmd: usize) -> usize {
            CHECK_CALLS.fetch_add(1, Ordering::SeqCst);
            0
        }
        extern "C" fn fake_cmd_type(_cmd: usize) -> usize {
            1
        }
        extern "C" fn fake_noop() -> usize {
            0
        }
        extern "C" fn fake_read_token(reader: usize) -> usize {
            unsafe { *((reader + READER_TOKEN) as *mut u32) = 1 };
            0
        }
        extern "C" fn fake_make_cmd(_factory: usize, _reader: usize, token: usize) -> usize {
            if token == 1 {
                CURRENT_CMD_PTR.with(|c| c.get())
            } else {
                0
            }
        }
        extern "C" fn fake_write_key(_writer: usize, _token: usize) -> usize {
            0
        }
        extern "C" fn fake_write_block(_cmd: usize, writer: usize) -> usize {
            let stream = unsafe { *((writer + 0x10) as *const usize) };
            let vec_ptr = unsafe { *((stream + MemoryStream::GROWING) as *const *mut [usize; 3]) };
            WRITE_BACK_TEXT.with(|b| {
                let data = b.borrow();
                // Leave `[0, 0, 0]` when empty; point `[start, end, 0]` so `free_vector` sees capacity 0?
                // `free_vector` checks `vector[0] != 0` and frees `(vector[0], vector[2] - vector[0])`,
                // so allocate via `fake_heap_new`!
                let buf = Box::into_raw(data.clone().into_boxed_slice()) as *mut u8 as usize;
                unsafe { *vec_ptr = [buf, buf + data.len(), buf + data.len()] };
            });
            0
        }
        extern "C" fn fake_heap_delete(ptr: usize, size: usize) -> usize {
            unsafe { drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr as *mut u8, size))) };
            0
        }

        let cmd_vtable = TestObject::new(0x60)
            .u64(DESTROY, fake_cmd_destroy as *const () as usize as u64)
            .u64(WRITE_BLOCK, fake_write_block as *const () as usize as u64)
            .u64(READ_BLOCK, fake_noop as *const () as usize as u64)
            .u64(CHECK, forbidden_pre_check as *const () as usize as u64)
            .u64(TYPE, fake_cmd_type as *const () as usize as u64);
        let cmd_instance = build_fake_cmd(&cmd_vtable);
        CURRENT_CMD_PTR.with(|c| c.set(cmd_instance.at()));

        let image = Image::new();
        image
            .u64(TOKENS_READY, 1)
            .i32(TOKENS_LAST, 4)
            .u64(TOKEN_NAMES, 0)
            .function(TOKENIZER.rva(), fake_noop as *const ())
            .function(TEXT_TOKENIZER_DESTROY.rva(), fake_noop as *const ())
            .function(READER.rva(), fake_noop as *const ())
            .function(END_READER.rva(), fake_noop as *const ())
            .function(READ_TOKEN.rva(), fake_read_token as *const ())
            .function(MAKE.rva(), fake_make_cmd as *const ())
            .function(WRITE_KEY.rva(), fake_write_key as *const ())
            .function(game_heap::DELETE.rva(), fake_heap_delete as *const ());
        let m = image.memory();

        // 1. Round-trip passes (`read` + `came_back`) WITHOUT calling `+0x40` `CHECK`!
        CHECK_CALLS.store(0, Ordering::SeqCst);
        WRITE_BACK_TEXT.with(|b| *b.borrow_mut() = br#"go_bankrupt={ tickstamp=0 country="FRA" }"#.to_vec());
        let valid_cmd = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).expect("round-trip must pass");
        assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 0, "NativeCommand::from_written must skip pre-check");
        // Prevent `Drop` from freeing our stack `TestObject` check counter unexpectedly before checking:
        valid_cmd.destroy_locally().unwrap();
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);

        // 2. Round-trip mismatch destroys locally and returns `Refused::Unread`:
        WRITE_BACK_TEXT.with(|b| *b.borrow_mut() = br#"go_bankrupt={ country="HAB" }"#.to_vec());
        let err = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).err().expect("mismatch must fail");
        assert!(matches!(err, Refused::Unread(_)));
        assert_eq!(CHECK_CALLS.load(Ordering::SeqCst), 0);
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 2, "mismatched command must be destroyed locally");

        image.function(WRITE_KEY.rva(), eu4h_test_access_violation as *const ());
        let err = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).err().unwrap();
        assert!(matches!(err, Refused::Game(_)));
        assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 3);
        assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), cmd_instance.at());

        // A completed command must already have an owner if reader or
        // tokenizer cleanup fails before the factory result can be returned.
        for (index, cleanup) in [END_READER.rva(), TEXT_TOKENIZER_DESTROY.rva()].into_iter().enumerate() {
            image.function(cleanup, eu4h_test_access_violation as *const ());
            let err = NativeCommand::from_written(m, r#"go_bankrupt={ country="FRA" }"#).err().unwrap();
            assert!(matches!(err, Refused::Game(_)));
            assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 4 + index);
            image.function(cleanup, fake_noop as *const ());
        }

        // 3. Exercise the `LOCAL_CLEAR_EXEC_LIST` observer:
        let handler = TestObject::new(0x130);
        let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
        let session = GameSession::from_addr(session_obj.at()).unwrap();
        image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());

        let cmd_live = build_fake_cmd(&cmd_vtable);
        FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x7001 }));
        let CommandSubmission::Posted(t_exec_cleared) = post_session_command(m, session, NativeCommand { m, raw: cmd_live.at() }).unwrap() else {
            panic!("expected Posted");
        };
        on_transfer_cloned(handler.at(), 0x7001, 0x8001);
        retire_destroyed_incoming();

        // Link `0x8001` into `handler + 0xc8` and simulate `0x1580cd0` clearing it:
        let exec_node = TestObject::new(0x20).u64(EXEC_NODE_ITEM, 0x8001).u64(EXEC_NODE_NEXT, 0);
        let handler_with_list = TestObject::new(0x130).u64(HANDLER_EXEC_HEAD, exec_node.at() as u64);
        let mut clear_frame = HookFrame::new(&[handler_with_list.at()]);
        let mut clear_call = Call::new(&mut clear_frame, *m);
        before_clear_exec_list(&mut clear_call);
        after_clear_exec_list(&mut clear_call);
        assert_eq!(take_ticket_outcome(t_exec_cleared), Some(CommandReceipt { ticket: t_exec_cleared, outcome: CommandOutcome::Revoked, postponements: 0 }));
    }

    #[test]
    fn purge_local_session_commands_drains_local_queues_and_stops_only_on_return() {
        use eu4_harmony_core_base::called_by_game;
        static CALLS: Mutex<Vec<(&'static str, usize, usize)>> = Mutex::new(Vec::new());

        #[called_by_game]
        unsafe extern "C" fn fake_transfer(handler: usize, flag: usize) -> usize {
            CALLS.lock().unwrap().push(("transfer", handler, flag));
            0
        }
        #[called_by_game]
        unsafe extern "C" fn fake_clear_exec(handler: usize) -> usize {
            CALLS.lock().unwrap().push(("clear_exec", handler, 0));
            0
        }
        #[called_by_game]
        unsafe extern "C" fn fake_stop(handler: usize, reason: usize) -> usize {
            CALLS.lock().unwrap().push(("stop", handler, reason));
            0
        }
        #[called_by_game]
        unsafe extern "C" fn fake_clear_batch(vec_at: usize) -> usize {
            CALLS.lock().unwrap().push(("clear_batch", vec_at, 0));
            0
        }

        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let image = Image::new();
        image
            .function(LOCAL_TRANSFER.rva(), fake_transfer as *const ())
            .function(LOCAL_CLEAR_EXEC_LIST.rva(), fake_clear_exec as *const ())
            .function(LOCAL_STOP.rva(), fake_stop as *const ())
            .function(CLEAR_COMMAND_VECTOR.rva(), fake_clear_batch as *const ());
        let m = image.memory();

        let handler = TestObject::new(0x20).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let session = TestObject::new(SESSION_BATCH_BEGIN + 0x20).u64(SESSION_HANDLER, handler.at() as u64);
        let app_obj = TestObject::new(Application::SESSION + 8).u64(Application::SESSION, session.at() as u64);
        let app = Application::from_addr(app_obj.at()).unwrap();

        CALLS.lock().unwrap().clear();
        purge_local_session_commands(m, app, false).unwrap();
        assert_eq!(
            *CALLS.lock().unwrap(),
            vec![("transfer", handler.at(), 0), ("clear_exec", handler.at(), 0), ("clear_batch", session.at() + SESSION_BATCH_BEGIN, 0)]
        );

        CALLS.lock().unwrap().clear();
        purge_local_session_commands(m, app, true).unwrap();
        assert_eq!(
            *CALLS.lock().unwrap(),
            vec![
                ("transfer", handler.at(), 0),
                ("clear_exec", handler.at(), 0),
                ("stop", handler.at(), LOCAL_HANDLER_STOP_REASON),
                ("clear_batch", session.at() + SESSION_BATCH_BEGIN, 0),
            ]
        );
    }
}
