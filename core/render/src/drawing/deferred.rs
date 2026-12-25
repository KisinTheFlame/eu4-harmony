//! The GUI replays deferred interface calls in order. Mesh destruction
//! follows scene reconciliation, which can lag several simulation batches.
//! A world transition drains the old calls. Shutdown discards them.
use super::{drawing_on, idler_owners, on_sim_work, APP};
use eu4_harmony_core_base::{called_by_game, thread_id};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::mid_hook::Replace;
use eu4_harmony_core_native::objects::{
    campaign::{
        classes::MAP_MANAGER,
        functions::{SCOPE_COPY, SCOPE_DESTROY, SHOW_EVENT},
        globals::WORLD,
    },
    world::scope,
    Application, Camera, InGameIdler, World,
};
use eu4_harmony_core_native::points::{Function, GameFunction, Point};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicU32, AtomicU64, Ordering},
    Mutex,
};

/// Live native object pointers read once at replay start to drop deferred calls
/// targeting a superseded idler, interface, or graphical map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LiveTargets {
    idler: usize,
    interface: usize,
    map: usize,
}

/// Internal seam isolating native game calls and memory reads underneath
/// [`DeferredLog`].
trait ReplayTarget {
    fn live_targets(&self) -> LiveTargets;
    fn replay(&mut self, call: Deferred, live: LiveTargets, guard: &DoingGuard<'_, Deferred>) -> Replay;
    fn free_mesh(&mut self, mesh: usize, free: u32);
}

// Stop admitting new batches at the threshold. A running batch must always
// be able to record every destructor, including during reentrant replay.
const MAX_DEFERRED_MESHES: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct MeshStamp(u64);

struct RetiredMesh {
    stamp: MeshStamp,
    mesh: usize,
    free: u32,
}

struct Retirements {
    latest: MeshStamp,
    pending: Vec<RetiredMesh>,
}

impl Retirements {
    fn pressured(&self) -> bool {
        self.pending.len() >= MAX_DEFERRED_MESHES
    }
}

pub(super) fn mesh_backpressure() -> bool {
    DEFERRED.retirements().pressured()
}

pub(super) fn mesh_stamp() -> MeshStamp {
    DEFERRED.retirements().latest
}

impl DeferredLog {
    fn retirements(&self) -> std::sync::MutexGuard<'_, Retirements> {
        self.meshes.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Whether a mesh deletion (`0x153e560`) must be held back until after the
    /// next in-game marker update (`0x10a6d00`): true on simulation threads and
    /// reentrantly while [`Self::replay`] runs before `0x10a6d00`.
    fn should_defer_mesh(&self, free: u32, on_sim: bool, drawing_active: bool) -> bool {
        free & 1 != 0 && (on_sim || (drawing_active && self.is_doing()))
    }

    fn push_mesh_free(&self, mesh: usize, free: u32) {
        let mut queue = self.retirements();
        queue.latest.0 += 1;
        let stamp = queue.latest;
        queue.pending.push(RetiredMesh { stamp, mesh, free });
    }

    fn has_open_events(&self) -> bool {
        self.items
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|d| matches!(d, Deferred::ShowEvent { opens_window: true, pending_id, .. } if *pending_id != 0))
    }

    fn replay(&self, target: &mut impl ReplayTarget) -> Replay {
        let Some((deferred, doing)) = self.take_for_execution() else { return Replay::Other };
        let single = deferred.len() == 1;
        let last_flag_models = last_flag_model_indices(&deferred);
        let live = target.live_targets();
        for (idx, call) in doing.pending(deferred).enumerate() {
            if is_live_for_replay(&call, idx, &last_flag_models, live) {
                let outcome = target.replay(call, live, &doing);
                if single && doing.current() {
                    return outcome;
                }
            }
        }
        Replay::Invalidated
    }
    /// Releases every deferred mesh object queued since the previous release.
    fn release_meshes(&self, target: &mut impl ReplayTarget) {
        self.release_through(target, MeshStamp(u64::MAX));
    }

    fn release_through(&self, target: &mut impl ReplayTarget, through: MeshStamp) {
        let freed = {
            let mut queue = self.retirements();
            let end = queue.pending.partition_point(|item| item.stamp <= through);
            if end == 0 {
                return;
            }
            let newer = queue.pending.split_off(end);
            std::mem::replace(&mut queue.pending, newer)
        };
        for item in freed {
            target.free_mesh(item.mesh, item.free);
        }
    }

    /// Replays queued calls and releases all queued meshes together (for
    /// quiesce transitions where no subsequent `0x10a6d00` frame draw follows).
    fn drain_and_release_meshes(&self, target: &mut impl ReplayTarget, after_replay: impl FnOnce()) {
        self.revoke_replay();
        self.replay(target);
        after_replay();
        self.release_meshes(target);
    }

    /// Discards queued calls (dropping owned native buffers cleanly without
    /// replaying into tearing-down game objects) and releases queued meshes.
    fn discard_and_release_meshes(&self, target: &mut impl ReplayTarget) {
        self.revoke_replay();
        if let Some((taken, doing)) = self.take_for_execution() {
            // Drop owned buffers before clearing `doing`, matching `replay`.
            drop(taken);
            drop(doing);
        }
        self.release_meshes(target);
    }
}
fn is_live_for_replay(d: &Deferred, idx: usize, last_flag_models: &HashMap<(usize, usize), usize>, live: LiveTargets) -> bool {
    match *d {
        // These requests validate the receiver again immediately before dispatch.
        Deferred::Minimap(_) | Deferred::LedgerRefresh { .. } => true,
        Deferred::MapText { idler, .. } | Deferred::MapMode { idler, .. } => idler == live.idler,
        Deferred::OwnerTold { map, .. } | Deferred::PortModel { map, .. } => map == live.map,
        Deferred::ProvinceNames { map } => map != 0 && map == live.map,
        Deferred::DailyRefresh { interface }
        | Deferred::MonthlyRefresh { interface }
        | Deferred::SavePostUi { interface }
        | Deferred::MessageDispatch { interface, .. } => interface == live.interface,
        Deferred::FlagModel { entry, map, .. } => map == live.map && last_flag_models.get(&(entry, map)) == Some(&idx),
        Deferred::SaveErrorPopup { .. } => live.interface != 0,
        Deferred::ShowEvent { idler, .. } => idler == live.idler && idler == live.interface,
    }
}

/// Simulation producers and a single, reentrant main-thread consumer.
struct DeferredLog<T = Deferred> {
    meshes: Mutex<Retirements>,
    items: Mutex<Vec<T>>,
    count: AtomicU64,
    replay_thread: AtomicU32,
    generation: AtomicU64,
}

struct DoingGuard<'a, T> {
    queue: &'a DeferredLog<T>,
    generation: u64,
}

impl<T> DoingGuard<'_, T> {
    fn current(&self) -> bool {
        self.queue.generation() == self.generation
    }

    fn pending(&self, items: Vec<T>) -> impl Iterator<Item = T> + '_ {
        items.into_iter().take_while(|_| self.current())
    }
}

impl<T> Drop for DoingGuard<'_, T> {
    fn drop(&mut self) {
        if self.current() {
            self.queue.replay_thread.store(0, Ordering::Release);
        }
    }
}

/// Deferral rule for a hookable call while the simulation thread is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeferPolicy {
    /// Defer during the day; while replaying `done()`, run inline.
    DeferOnly,
    /// Defer only calls from a known simulation site.
    FromCaller { caller_matches: bool },
}

/// Decision for a hookable call that may be deferred until frame preparation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeferredAction {
    Defer,
    RunNow,
}

impl<T> DeferredLog<T> {
    const fn new() -> Self {
        Self {
            meshes: Mutex::new(Retirements { latest: MeshStamp(0), pending: Vec::new() }),
            items: Mutex::new(Vec::new()),
            count: AtomicU64::new(0),
            replay_thread: AtomicU32::new(0),
            generation: AtomicU64::new(0),
        }
    }

    fn is_doing(&self) -> bool {
        // A transition inside an interface pass can resume the
        // simulation before this thread returns from a replayed callback.
        let owner = self.replay_thread.load(Ordering::Acquire);
        owner != 0 && owner == thread_id()
    }

    fn decide(&self, on_sim: bool, active: bool, policy: DeferPolicy) -> DeferredAction {
        if !on_sim || !active {
            return DeferredAction::RunNow;
        }
        if self.is_doing() {
            return DeferredAction::RunNow;
        }
        match policy {
            DeferPolicy::DeferOnly | DeferPolicy::FromCaller { caller_matches: true } => DeferredAction::Defer,
            DeferPolicy::FromCaller { caller_matches: false } => DeferredAction::RunNow,
        }
    }

    fn push(&self, item: T) {
        self.items.lock().unwrap_or_else(|e| e.into_inner()).push(item);
        self.count.fetch_add(1, Ordering::Relaxed);
    }

    fn push_if_absent(&self, item: T, mut same: impl FnMut(&T) -> bool) {
        let mut items = self.items.lock().unwrap_or_else(|e| e.into_inner());
        if !items.iter().any(&mut same) {
            items.push(item);
            self.count.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn take_for_execution(&self) -> Option<(Vec<T>, DoingGuard<'_, T>)> {
        if self.is_doing() {
            return None;
        }
        let taken = std::mem::take(&mut *self.items.lock().unwrap_or_else(|e| e.into_inner()));
        if taken.is_empty() {
            return None;
        }
        self.replay_thread.store(thread_id(), Ordering::Release);
        Some((taken, DoingGuard { queue: self, generation: self.generation() }))
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// Only a world transition or shutdown invalidates the consumer's
    /// detached batch, even when the new world reuses its addresses.
    fn revoke_replay(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        self.replay_thread.store(0, Ordering::Release);
    }

    fn logged(&self) -> u64 {
        self.count.swap(0, Ordering::Relaxed)
    }
}

mod minimap;
mod mode;
pub use mode::displayed_map_mode;
pub(super) use mode::{apply_map_mode, PanelMode};

// Publication supplies these pages and the trade envoy rows.
macro_rules! command_refresh {
    ($name:ident,$from:ident,$to:ident,$native:literal,$done:literal) => {
        mid_hook! {
            $name(ctx) -> Native = $native, Done = $done => {
                let m = eu4_harmony_core_native::hooked_memory();
                if on_sim_work() && super::panels::uses_ordered_inputs() { return Exit::Done; }
                ctx.$to = m.ptr(ctx.$from + World::MAP_MANAGER).unwrap_or_default();
                Exit::Native
            }
        }
    };
}
command_refresh!(SEND_MERCHANT, rdx, rcx, 0x27437c, 0x2743b9);
command_refresh!(RECALL_MERCHANT, rcx, rcx, 0x274995, 0x2749d2);
command_refresh!(SUBJECT_UPDATE, rax, rbx, 0xaf3b14, 0xaf3b5c);
command_refresh!(REFORM_UPDATE, rax, rbx, 0x2c09f9, 0x2c0a0e);

const REFRESH_OWNER: usize = 0x139bff0;
const REFRESH_TABS: usize = 0x8217d0;
replace_hook! {
    TABS(_ctx) => {
        if on_sim_work() && super::panels::uses_ordered_inputs() {
            return Replace::Return;
        }
        Replace::Original
    }
}
replace_hook! {
    OWNER_CHANGE(_ctx) => {
        if on_sim_work() && super::panels::uses_ordered_inputs() {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::replace_hook(REFRESH_TABS, "48 89 5c 24 08 48 89 74 24 10", "Refresh country tabs", &TABS),
        Point::replace_hook(REFRESH_OWNER, "40 53 48 83 ec 20 48 8b d9 48 8b 49 10", "Refresh a changed province owner", &OWNER_CHANGE),
        Point::mid_hook(0x274375, "48 8b 8a 00 1e 00 00", "Publish the envoy list after sending a merchant", &SEND_MERCHANT).uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x27498e, "48 8b 89 00 1e 00 00", "Publish the envoy list after recalling a merchant", &RECALL_MERCHANT).uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0xaf3b0d, "48 8b 98 00 1e 00 00", "Publish subject interaction results without inspecting the page", &SUBJECT_UPDATE).uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x2c09f2, "48 8b 98 00 1e 00 00", "Publish reform results without inspecting country tabs", &REFORM_UPDATE).uses(&[World::MAP_MANAGER]),
        Point::keep(0x2743b9, "48 8b 5c 24 38 48 8b 74 24 40", "Return after sending a merchant"),
        Point::keep(0x2749d2, "48 8b 5c 24 30 48 8b 74 24 38", "Return after recalling a merchant"),
        Point::keep(0xaf3b5c, "48 83 c4 20 5b c3", "Return after the subject interaction"),
        Point::keep(0x2c0a0e, "48 8b 5d 37 48 85 db", "Release the government reform scope"),
        Point::replace(
            MESH_LET_GO,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18",
            "a mesh object's destructor",
            mesh_let_go as MeshLetGo,
            &ORIGINAL_MESH_LET_GO,
        ),
        Point::replace(MAP_TEXT, "48 89 5c 24 10 4c 89 4c 24 20", "a text floating on the map", map_text as MapText, &ORIGINAL_MAP_TEXT),
        // mov rcx, rsi; call string destructor: the text's type destroyed.
        Point::keep(0x6e9f68, "48 8b ce e8 f0 b6 9a ff 90 48 8b 8d a8 00 00 00", "a floating text's strings destroyed"),
        Point::mid_hook(0x833a49, "33 ed 33 f6 0f 1f 00", "Daily panel refreshes", &DAILY_PANELS),
        Point::keep(0x833a50, "39 af 08 11 00 00", "Daily panel checks"),
        Point::keep(0x833bd5, "80 bf 88 05 00 00 00 75 07 c6 87 9c 05 00 00 00", "Daily simulation work"),
        Point::mid_hook(0x81e29c, "e8 cf 62 cc 00 0f 2f 05 fc 36 5a 01 76 05 e8 c1 7e cc 00", "Monthly cache check", &MONTHLY_CACHE),
        Point::keep(0x81e2af, "41 8b 57 2c 49 8b cf", "Monthly map colors"),
        Point::replace(DAILY_REFRESH, "4c 8b dc 49 89 5b 18 55 56 57", "the interface's daily refresh", daily_refresh as DailyRefresh, &ORIGINAL_DAILY_REFRESH),
        Point::replace(
            MONTHLY_REFRESH,
            "40 55 53 56 57 41 54 41 55 41 56 41 57",
            "the interface's monthly refresh",
            monthly_refresh as MonthlyRefresh,
            &ORIGINAL_MONTHLY_REFRESH,
        ),
        Point::method(MAP_MANAGER, LEDGER_REFRESH_SLOT, LEDGER_REFRESH, "the in-game idler's ledger refresh"),
        Point::keep(0x48a23c, "48 8b 89 00 1e 00 00 48 8b 01 ff 90 d8 02 00 00", "a decision requests a ledger refresh")
            .uses(&[WORLD_INTERFACE, LEDGER_REFRESH_SLOT]),
        Point::replace_hook(LEDGER_REFRESH, "48 8b 89 78 16 00 00", "refresh the ledger if visible", &LEDGER_REFRESH_HOOK),
        Point::keep(
            LEDGER_REFRESH + 7,
            "48 85 c9 74 11 48 8b 41 38 80 b8 f5 00 00 00 00 0f 85 93 29 96 00 c3",
            "the ledger visibility check and tail call",
        ),
        Point::replace_hook(MAP_MODE_SET, "48 89 5c 24 08 48 89 6c 24 10", "the map mode set", &MAP_MODE_HOOK),
        Point::replace_hook(PORT_MODEL, "48 8b c4 4c 89 40 18", "a port's model", &PORT_MODEL_HOOK),
        Point::replace_hook(FLAG_MODEL, "48 89 5c 24 10 4c 89 4c 24 20 55 56 57 41 56 41 57", "a province's flag model", &FLAG_MODEL_HOOK),
        // call MAP_MODE_SET; call PORT_MODEL; call FLAG_MODEL: the deferred
        // callers, known by where they return to.
        Point::keep(MAP_MODE_FROM_CAPITAL - 5, "e8 5c 7e e0 ff", "a moved capital's map mode set"),
        Point::keep(PORT_MODEL_FROM_TRADE - 5, "e8 9a eb ea 00", "a center of trade's port model"),
        Point::keep(PORT_MODEL_FROM_MARKERS_A - 5, "e8 49 1e 00 00", "a port's model in the markers update, first"),
        Point::keep(PORT_MODEL_FROM_MARKERS_B - 5, "e8 13 1e 00 00", "a port's model in the markers update, second"),
        Point::keep(PORT_MODEL_FROM_MARKERS_C - 5, "e8 03 1d 00 00", "a port's model in the markers update, third"),
        Point::keep(FLAG_MODEL_FROM_REFORM - 5, "e8 d8 11 b7 00", "a government reform's province flag model"),
        Point::keep(FLAG_MODEL_FROM_MARKERS - 5, "e8 df 0d 00 00", "a province's flag model in the markers update"),
        Point::replace_hook(OWNER_TOLD, "4c 8b c9 83 fa ff", "the map told of a province's new owner", &OWNER_TOLD_HOOK),
        Point::replace_hook(
            PROVINCE_NAMES,
            "40 55 53 56 57 41 54 41 55 41 56 41 57",
            "the map's province and sea names rebuilt",
            &PROVINCE_NAMES_HOOK,
        ),
        // mov rcx, [r13 + 0x1e00]; test rcx, rcx; je; mov rax, [rcx];
        // call [rax + 0x2a8]: the day's call of the interface's daily refresh.
        Point::keep(0x75c5e7, "49 8b 8d 00 1e 00 00 48 85 c9 74 09 48 8b 01 ff 90 a8 02 00 00", "the day's daily refresh of the interface")
            .uses(&[WORLD_INTERFACE, 0x2a8]),
        // mov rcx, [rsi + 0x1e00]; mov rax, [rcx]; call [rax + 0x2b0]: the
        // day's call of the interface's monthly refresh (`0x81e280`).
        Point::keep(0x758c1f, "48 8b 8e 00 1e 00 00 48 8b 01 ff 90 b0 02 00 00", "the day's monthly refresh of the interface").uses(&[WORLD_INTERFACE, 0x2b0]),
        Point::replace(
            SAVE_ERROR_POPUP,
            "48 89 5c 24 08 55 48 8b ec 48 83 ec 60 33 db 48",
            "save error popup window",
            save_error_popup as SaveErrorPopup,
            &ORIGINAL_SAVE_ERROR_POPUP,
        ),
        Point::mid_hook(SAVE_POST_UI, "48 8b 0d 1c 3e d7 01", "post-save dialog hide and camera unlock", &SAVE_POST_UI_HOOK).uses(&[WORLD]),
        Point::keep(SAVE_POST_GOES_ON, "48 8b b9 00 1e 00 00 48 8b 17 48 8b cf ff 92 88 03 00 00 84 c0 74 22", "post-save interface load and in-game check")
            .uses(&[WORLD_INTERFACE, IDLER_IS_IN_GAME_SLOT]),
        Point::keep(
            0x5cc073,
            "48 8b 8f f0 12 00 00 48 83 c1 30 48 8b 11 ff 92 90 00 00 00 48 8b 87 00 12 00 00 c6 80 58 07 00 00 00",
            "post-save dialog hide and camera unlock body",
        )
        .uses(&[
            InGameIdler::MENU,
            SAVE_DIALOG_GUI,
            SAVE_DIALOG_HIDE,
            InGameIdler::CAMERA,
            Camera::LOCKED,
        ]),
        Point::keep(SAVE_POST_SKIP, "48 8d 4d d8 e8 c2 8d ac ff", "post-save cleanup resume"),
        Point::replace(
            MESSAGE_DISPATCH,
            "48 89 5c 24 08 4c 89 44 24 18 48 89 54 24 10",
            "a message dispatched to the interface",
            message_dispatch as MessageDispatch,
            &ORIGINAL_MESSAGE_DISPATCH,
        ),
        Point::keep(
            0x8c07ee,
            "48 8b 1d 83 f6 a7 01 80 bb 66 1e 00 00 07 0f 84 01 0a 00 00 48 39 b3 00 1e 00 00 0f 84 f4 09 00 00 40 38 71 48 0f 84 ea 09 00 00 40 38 b3 e0 74 00 00 0f 84 dd 09 00 00 e8 35 15 00 00 4c 8b f8 48 85 c0 0f 84 cc 09 00 00 4c 8b a3 00 1e 00 00 4c 89 65 c8 40 38 70 12 75 0a 40 38 70 13 0f 84 a0 01 00 00",
            "message dispatch early guards and popup flags",
        )
        .uses(&[
            WORLD,
            WORLD_OBSERVER_STATE,
            WORLD_INTERFACE,
            MESSAGE_HANDLER_ENABLED,
            WORLD_MESSAGES_ACTIVE,
            MESSAGE_SETTINGS_POPUP,
            MESSAGE_SETTINGS_PAUSE,
        ]),
        Point::keep(0x8c09f2, "80 78 14 00 0f 84 97 00 00 00", "message dispatch icon flag").uses(&[MESSAGE_SETTINGS_ICON]),
        Point::keep(0x8c0a93, "41 80 7f 10 00 0f 84 db 02 00 00", "message dispatch map text flag").uses(&[MESSAGE_SETTINGS_MAP]),
        Point::keep(0x8c0d8d, "83 3d 9c ee a7 01 00 0f 84 8a 00 00 00", "message dispatch log file flag").uses(&[MESSAGE_LOG_FILE_ENABLED]),
        Point::keep(0x8c0e24, "41 80 7f 11 00 0f 84 9d 01 00 00", "message dispatch message log flag").uses(&[MESSAGE_SETTINGS_LOG]),
        Point::keep(0x8c1203, "49 8d 4d 60 e8 54 44 7d ff 49 8d 4d 10 e8 fb e4 8e ff", "message dispatch parameter teardown")
            .uses(&[MESSAGE_STRING_OFFSET, MESSAGE_LIST_OFFSET]),
        Point::keep(MESSAGE_SETTINGS_LOOKUP, "48 83 ec 28 48 8b 05 0d e1 a7 01 4c 8b d2", "message settings lookup"),
        Point::keep(MESSAGE_MOVE_CTOR, "45 33 c0 48 8d 05 86 33 a9 01 48 89 01", "message move constructor"),
        Point::keep(MESSAGE_ACTION_CLONE, "48 89 4c 24 08 53 48 83 ec 20 48 8b d9 48 c7 41 38 00 00 00 00", "message action clone"),
        Point::keep(MESSAGE_ACTION_DESTROY, "40 53 48 83 ec 20 48 8b d9 48 8b 49 38 48 85 c9 74 14", "message action destructor"),
        Point::keep(MESSAGE_LIST_DESTROY, "48 89 5c 24 10 56 48 83 ec 20 48 8b 19 48 8b f1", "message parameter list destructor"),
        Point::replace(
            SHOW_EVENT,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 40",
            "an event's window shown to the player",
            show_event as ShowEvent,
            &ORIGINAL_SHOW_EVENT,
        ),
        Point::keep(0x828c20, "48 8b 05 51 72 b1 01 80 b8 e0 74 00 00 00 74 30", "show event world active guard").uses(&[WORLD, WORLD_MESSAGES_ACTIVE]),
        Point::keep(0x10b9ef2, "40 38 b7 84 74 00 00 0f 84 fe 00 00 00", "event window open guard")
            .uses(&[WORLD_EVENT_WINDOW_OPEN]),
    ];
    points.extend(minimap::points());
    points.extend(mode::points());
    points
}

/// Every function RVA guarded by a deferred or crossing-protected hook in this module.
pub(super) fn guarded_rvas() -> &'static [u32] {
    const GUARDED: &[u32] = &[
        REFRESH_TABS as u32,
        REFRESH_OWNER as u32,
        MAP_TEXT as u32,
        DAILY_REFRESH as u32,
        MONTHLY_REFRESH as u32,
        LEDGER_REFRESH as u32,
        OWNER_TOLD.rva() as u32,
        PROVINCE_NAMES.rva() as u32,
        minimap::REDRAW as u32,
        MAP_MODE_SET as u32,
        PORT_MODEL as u32,
        FLAG_MODEL as u32,
        MESH_LET_GO as u32,
        SAVE_ERROR_POPUP as u32,
        MESSAGE_DISPATCH as u32,
        SHOW_EVENT as u32,
    ];
    GUARDED
}

/// Sub-function address ranges `[lo, hi)` guarded by mid-function deferred hooks.
pub(super) fn guarded_ranges() -> &'static [(u32, u32)] {
    &[
        (0x833a49, 0x833bd5),
        (0x81e29c, 0x81e2af),
        (SAVE_POST_UI as u32, SAVE_POST_SKIP as u32),
        (0x274375, 0x2743b9),
        (0x27498e, 0x2749d2),
        (0xaf3b0d, 0xaf3b5c),
        (0x2c09f2, 0x2c0a0e),
        super::canals::GUARDED,
        minimap::GUARDED,
        mode::GUARDED,
    ]
}

/// A text floating on the map (`AnimatedMapText`, eu3idler.cpp): the in-game
/// idler, a province, the text's type and its text, and a number; it makes
/// the text and puts it on the province's list of the map's, which the
/// drawing draws, and answers nothing its callers read. The two strings are
/// passed by value: it destroys them as it returns (`0x6e9f68`).
const MAP_TEXT: usize = 0x6e9860;
type MapText = unsafe extern "C" fn(usize, u32, usize, usize, usize, usize) -> usize;
pub(super) static ORIGINAL_MAP_TEXT: Function<MapText> = Function::new();
/// The interface's daily refresh, its method `+0x2a8`, which the day calls on
/// the world's interface (`world+0x1e00`) once a day: the windows' values and
/// the minimap. It answers nothing the day reads.
const DAILY_REFRESH: usize = 0x8339f0;
type DailyRefresh = unsafe extern "C" fn(usize) -> usize;
static ORIGINAL_DAILY_REFRESH: Function<DailyRefresh> = Function::new();
/// The interface's monthly refresh, its method `+0x2b0`, called only from
/// `0x758c29` in `0x758430` (return value ignored): flushes unreferenced
/// textures and sounds, marks map colors dirty, sets the autosave flag read on
/// the next frame, posts floating tax text, and updates the UI.
const MONTHLY_REFRESH: usize = 0x81e280;
type MonthlyRefresh = unsafe extern "C" fn(usize) -> usize;
static ORIGINAL_MONTHLY_REFRESH: Function<MonthlyRefresh> = Function::new();
/// Decisions (0x48a246), building orders (0x268fdb) and great project
/// construction (0x25f419) request this refresh without using a result.
/// Intercept it before even the first ledger read (idler + 0x1678). The
/// original checks visibility and tail-calls 0x118c190 for the current page.
const LEDGER_REFRESH: usize = 0x8297e0;
const LEDGER_REFRESH_SLOT: usize = 0x2d8;
const WORLD_INTERFACE: usize = World::MAP_MANAGER;
/// The graphical map told that a province changed owner (`0xa00598`,
/// `0xa0e734`): its map entry's flag `+0x13f8` gets bit 3 (`|= 8`), or every
/// entry's for -1, which the map's drawing reads. It answers nothing. Its
/// callers keep `r10` and `r11` across the call (`0xa0e748`, `0xa0e755`),
/// which the function does not touch, so it is entered through a stub that
/// keeps every register, and goes on at its third instruction.
const OWNER_TOLD: GameFunction<2> = GameFunction::at(0x10af990);
/// The graphical map's province and sea name mesh rebuild (`0x10af270(map)`):
/// walks every province in `world+0x1cd8`, lazily initializes `map+0x4e8`'s
/// shared index buffer and render states via `0xfd7f00`, and rebuilds every
/// discovered province and sea name mesh via `0xfd58b0` (through `0xfd5b70`)
/// and `0xfd7200` (each hitting renderer slot `[0x1fd1280]` = `0x16d4da0`
/// alongside vertex-buffer updates). Returns `void` and writes only `map+0x4e8`
/// (read solely by map rendering). During exploration, unit movement
/// (`0xd54572` in `0xd51520` after sending `"DISCOVER"`), tribal migration
/// (`0x2eb380`, `country.cpp:8076`), `change_province_name` effects
/// (`0x66a620`), and rename commands (`0x2a6440`) invoke it directly from the
/// simulation thread. Frame preparation combines these discoveries into one rebuild.
const PROVINCE_NAMES: GameFunction<1> = GameFunction::at(0x10af270);
/// The in-game idler's map mode set (`0x821ff0`, its slot `+0xc8`: the idler,
/// the map mode, two flags): the names made again, the colors asked for, the
/// windows that show the map mode told. Nearly a hundred places call it
/// directly, the interface's buttons among them, which read the map mode back;
/// a moved capital calls it from the provinces' code (`0xa1a18f`, which reads
/// nothing after it), in a day or in the commands' step, and only that call
/// is deferred, to the frame's preparation, known by where it returns to.
const MAP_MODE_SET: usize = eu4_harmony_core_native::objects::map_rva::REFRESH.rva();
const MAP_MODE_FROM_CAPITAL: usize = 0xa1a194;
/// A port's model on the map (`0x13238b0`: the province's entry of the
/// graphical map's, the province, the graphical map, a flag), made, moved or
/// let go. The map's markers' update calls it (`0x1321880`); the center of
/// trade's update does (`0x474d11`, which reads nothing after it), in a day
/// or in the commands' step, and only that call is deferred, known by where
/// it returns to.
const PORT_MODEL: usize = 0x13238b0;
const PORT_MODEL_FROM_TRADE: usize = 0x474d16;
/// Calls to `PORT_MODEL` inside the map's markers update (`0x1321880`), which
/// runs inline before `frame_draws`.
const PORT_MODEL_FROM_MARKERS_A: usize = 0x1321a67;
const PORT_MODEL_FROM_MARKERS_B: usize = 0x1321a9d;
const PORT_MODEL_FROM_MARKERS_C: usize = 0x1321bad;
/// A province's animated 3D flag model on the map (`0x1323560`: the province's
/// entry of the graphical map, the graphical map, owner index, packed 64-bit
/// country tag), destroyed and recreated with `"idle"` animation. Only two
/// call sites exist: the map's markers update (`0x132277c` in `0x1321880`, on
/// the main thread) and government reform changes
/// (`0x7b2383` in `0x7b1e10`, which loops over every province of the reforming
/// country during the day, reads nothing back from the entry, and sets
/// `map+0x25a0 = 1` afterward). Only the reform call is deferred to frame
/// preparation, known by where it returns to.
const FLAG_MODEL: usize = 0x1323560;
const FLAG_MODEL_FROM_REFORM: usize = 0x7b2388;
/// Call to `FLAG_MODEL` inside the map's markers update (`0x1321880`), running
/// inline on the main thread
/// immediately before `frame_draws`.
const FLAG_MODEL_FROM_MARKERS: usize = 0x1322781;
/// A mesh object's scalar deleting destructor (`pdxmeshobject.cpp`, the slot
/// 0 of its vtable `0x1d92408`, called through it only): the object and
/// whether to free it (bit 0). It takes the object off its mesh's list of
/// objects (`[+8]+0x140`), lets its parts go (`+0x58`, `+0x90`, `+0xa0`) and
/// frees its 0xf0 bytes; it answers the object. The map's markers keep the
/// objects of the units and the ports they draw on lists of theirs, which the
/// next update takes them off; the drawing reads them there until then. Freed
/// as the frame is prepared instead, the object outlives every frame that
/// draws it (docs/game/interface/frame-lifecycle.md, "Frames late at speed
/// 5").
const MESH_LET_GO: usize = 0x153e560;
type MeshLetGo = unsafe extern "C" fn(usize, u32) -> usize;
static ORIGINAL_MESH_LET_GO: Function<MeshLetGo> = Function::new();
/// Save error popup dialog (`0x5cb110(error_code)`): deferred to the OS main
/// thread if a simulation-thread autosave fails.
const SAVE_ERROR_POPUP: usize = 0x5cb110;
type SaveErrorPopup = unsafe extern "C" fn(u32);
static ORIGINAL_SAVE_ERROR_POPUP: Function<SaveErrorPopup> = Function::new();
/// Post-save UI cleanup in `0x5cbee0` (`0x5cc055..0x5cc095`): hides the
/// in-game save dialog (`[idler + MENU] + 0x30`, vtable `+0x90`) and clears
/// `camera + LOCKED`. Deferred when `0x5cbee0` runs on the simulation thread.
const SAVE_POST_UI: usize = 0x5cc055;
const SAVE_POST_GOES_ON: usize = 0x5cc05c;
const SAVE_POST_SKIP: usize = 0x5cc095;
pub(super) const IDLER_IS_IN_GAME_SLOT: usize = 0x388;
const SAVE_DIALOG_GUI: usize = 0x30;
const SAVE_DIALOG_HIDE: usize = 0x90;

/// `CMessageHandler` message dispatch (`0x8c07b0(handler, msg_by_val, action_ref)`,
/// `messagehandler.cpp`): the sole caller of message popup construction
/// (`0x8c1430`), right-side message icon construction (`0x123f800`), and the
/// in-game idler's message log addition (`vtable+0x228` -> `0x1241af0` ->
/// `0x1240490`), plus map floating text (`0x6e9860`). Returns `void`.
///
/// `msg_by_val` (`0x90` bytes, vtable `0x1c426e0`) is passed by value and
/// destroyed by the callee (`0x95660` at `+0x60` and `0x1af710` at `+0x10`);
/// moving it via `0x1af350` transfers ownership in O(1) and leaves the caller's
/// stack temporary empty. `action_ref` (`0x40` bytes, MSVC `std::function`) is
/// owned by the caller; cloning it via `0x8d2e20` into a heap-pinned buffer
/// keeps any small-buffer self-pointer at `+0x38` valid until destroyed via
/// `0x9b210`.
const MESSAGE_DISPATCH: usize = 0x8c07b0;
type MessageDispatch = unsafe extern "C" fn(usize, usize, usize);
pub(super) static ORIGINAL_MESSAGE_DISPATCH: Function<MessageDispatch> = Function::new();
const MESSAGE_SETTINGS_LOOKUP: usize = 0x8c1d60;
const MESSAGE_MOVE_CTOR: usize = 0x1af350;
pub(super) const MESSAGE_ACTION_CLONE: usize = 0x8d2e20;
const MESSAGE_ACTION_DESTROY: usize = 0x9b210;
const MESSAGE_LIST_DESTROY: usize = 0x1af710;
const MESSAGE_LOG_FILE_ENABLED: usize = 0x233fc30;
const WORLD_OBSERVER_STATE: usize = 0x1e66;
const WORLD_OBSERVER_MODE: u8 = 7;
const WORLD_MESSAGES_ACTIVE: usize = 0x74e0;
const MESSAGE_HANDLER_ENABLED: usize = 0x48;
pub(super) const MESSAGE_SETTINGS_MAP: usize = 0x10;
pub(super) const MESSAGE_SETTINGS_LOG: usize = 0x11;
pub(super) const MESSAGE_SETTINGS_POPUP: usize = 0x12;
pub(super) const MESSAGE_SETTINGS_PAUSE: usize = 0x13;
pub(super) const MESSAGE_SETTINGS_ICON: usize = 0x14;
const MESSAGE_LIST_OFFSET: usize = 0x10;
const MESSAGE_STRING_OFFSET: usize = 0x60;
const MESSAGE_SIZE: usize = 0x90;
const ACTION_SIZE: usize = 0x40;
/// `CInGameIdler::ShowEvent(idler, event, scope, pending_id)` (`0x828c00`):
/// constructs a `CEventWindow` and adds it to the idler's popup list.
type ShowEvent = unsafe extern "C" fn(usize, usize, usize, u32);
static ORIGINAL_SHOW_EVENT: Function<ShowEvent> = Function::new();
/// World flag checked by `CEventWindow`'s constructor (`0x10b9eeb`) before
/// opening the window (`+0x124 = 1`), building its GUI, and auto-pausing.
const WORLD_EVENT_WINDOW_OPEN: usize = 0x7484;

#[repr(C, align(16))]
struct RawMessageStorage {
    msg: [u8; MESSAGE_SIZE],
    action: [u8; ACTION_SIZE],
}

/// Heap-pinned native `CMessage` (`0x90` bytes) and cloned MSVC `std::function`
/// (`0x40` bytes) deferred from the simulation thread to the OS main thread.
///
/// Stored behind a raw [`std::ptr::NonNull`] (reclaimed via `Box::from_raw` in
/// `Drop`) rather than a `Box<RawMessageStorage>` directly so moving
/// `DeferredMessage` by value through [`DeferredLog`] never reasserts
/// `noalias` unique provenance over MSVC `std::function`'s self-referential
/// small-buffer pointer at `action + 0x38`.
pub(super) struct DeferredMessage {
    storage: std::ptr::NonNull<RawMessageStorage>,
    msg_consumed: bool,
    destroy_msg: fn(usize),
    destroy_action: fn(usize),
}

// SAFETY: `DeferredMessage` owns its heap allocation exclusively and is only
// transferred from the simulation thread to the OS main thread through
// `DEFERRED`'s `Mutex` and replayed only with exclusive world access.
unsafe impl Send for DeferredMessage {}

impl DeferredMessage {
    /// Allocates pinned storage and initializes `msg` and `action` in place.
    ///
    /// # Safety
    /// `init` must leave `storage.msg` and `storage.action` in a state valid to
    /// pass to `destroy_msg` / `destroy_action` (and, for `msg`, to replay into
    /// `ORIGINAL_MESSAGE_DISPATCH`).
    pub(super) unsafe fn new_pinned(init: impl FnOnce(usize, usize), destroy_msg: fn(usize), destroy_action: fn(usize)) -> Self {
        let raw = Box::into_raw(Box::new(RawMessageStorage { msg: [0; MESSAGE_SIZE], action: [0; ACTION_SIZE] }));
        let storage = unsafe { std::ptr::NonNull::new_unchecked(raw) };
        let (msg_ptr, action_ptr) = Self::field_ptrs(storage);
        init(msg_ptr, action_ptr);
        Self { storage, msg_consumed: false, destroy_msg, destroy_action }
    }

    fn field_ptrs(storage: std::ptr::NonNull<RawMessageStorage>) -> (usize, usize) {
        let base = storage.as_ptr();
        let msg_ptr = unsafe { std::ptr::addr_of_mut!((*base).msg) } as usize;
        let action_ptr = unsafe { std::ptr::addr_of_mut!((*base).action) } as usize;
        (msg_ptr, action_ptr)
    }

    pub(super) fn borrowed_parts(&self) -> (usize, usize) {
        Self::field_ptrs(self.storage)
    }
    pub(super) fn take_for_dispatch(&mut self) -> (usize, usize) {
        self.msg_consumed = true;
        Self::field_ptrs(self.storage)
    }
}

impl Drop for DeferredMessage {
    fn drop(&mut self) {
        let (msg_ptr, action_ptr) = Self::field_ptrs(self.storage);
        (self.destroy_action)(action_ptr);
        if !self.msg_consumed {
            (self.destroy_msg)(msg_ptr);
        }
        drop(unsafe { Box::from_raw(self.storage.as_ptr()) });
    }
}

pub(super) fn destroy_game_message(msg_ptr: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let destroy_string: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(game_string::DESTROY_AT.rva())) };
    let destroy_list: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(MESSAGE_LIST_DESTROY)) };
    unsafe {
        destroy_string(msg_ptr + MESSAGE_STRING_OFFSET);
        destroy_list(msg_ptr + MESSAGE_LIST_OFFSET);
    }
}

pub(super) fn destroy_game_action(action_ptr: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let destroy_action: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(MESSAGE_ACTION_DESTROY)) };
    unsafe { destroy_action(action_ptr) };
}

#[repr(C, align(16))]
struct RawEventScopeStorage {
    scope: [u8; scope::SIZE],
}

/// Heap-pinned native `CEventScope` (`0xd0` bytes) deep-copied via `0xcf6a0`
/// when deferring `CInGameIdler::ShowEvent` (`0x828c00`) from simulation work
/// to the OS main thread.
///
/// Stored behind a raw [`std::ptr::NonNull`] (reclaimed via `Box::from_raw` in
/// `Drop`) rather than a `Box<RawEventScopeStorage>` directly because `0xcf6a0`
/// writes self-referential pointers (`ROOT` at `+0x10`, `FROM` at `+0x18`,
/// `PREV` at `+0x20`) pointing into the storage itself; moving a `Box` by value
/// through [`DeferredLog`] would assert `noalias` unique provenance over
/// those self-pointers.
pub(super) struct DeferredEventScope {
    storage: std::ptr::NonNull<RawEventScopeStorage>,
    destroy: fn(usize),
}

// SAFETY: `DeferredEventScope` owns its heap allocation and deep-copied child
// scopes exclusively, and is only transferred from simulation threads to the
// OS main thread through `DEFERRED`'s `Mutex`. Replay needs exclusive world access.
unsafe impl Send for DeferredEventScope {}

impl DeferredEventScope {
    /// Allocates pinned storage and initializes the `CEventScope` in place.
    ///
    /// # Safety
    /// `init` must leave `storage.scope` in a valid state for `destroy` (and
    /// for reading as the `scope` parameter of `CInGameIdler::ShowEvent`).
    pub(super) unsafe fn new_pinned(init: impl FnOnce(usize), destroy: fn(usize)) -> Self {
        let raw = Box::into_raw(Box::new(RawEventScopeStorage { scope: [0; scope::SIZE] }));
        let storage = unsafe { std::ptr::NonNull::new_unchecked(raw) };
        init(Self::raw_ptr(storage));
        Self { storage, destroy }
    }

    fn raw_ptr(storage: std::ptr::NonNull<RawEventScopeStorage>) -> usize {
        let base = storage.as_ptr();
        let ptr = unsafe { std::ptr::addr_of_mut!((*base).scope) };
        ptr as usize
    }

    pub(super) fn scope_ptr(&self) -> usize {
        Self::raw_ptr(self.storage)
    }
}

impl Drop for DeferredEventScope {
    fn drop(&mut self) {
        // Unlike `CMessageHandler` (`0x8c07b0`), `CInGameIdler::ShowEvent`
        // (`0x828c00`) only reads `scope` (copying it into `CEventWindow` via
        // `0xcf6a0`), so our cloned scope is always destroyed here whether
        // replayed or discarded.
        (self.destroy)(self.scope_ptr());
        drop(unsafe { Box::from_raw(self.storage.as_ptr()) });
    }
}

fn destroy_game_scope(scope_ptr: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let destroy: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(SCOPE_DESTROY.rva())) };
    unsafe { destroy(scope_ptr) };
}

/// Keep the order of the simulation's requests across commands and days.
enum Deferred {
    MapText { idler: usize, province: u32, kind: Vec<u8>, text: Vec<u8>, number: usize, last: usize },
    DailyRefresh { interface: usize },
    MonthlyRefresh { interface: usize },
    LedgerRefresh { idler: usize },
    OwnerTold { map: usize, province: i32 },
    ProvinceNames { map: usize },
    Minimap(minimap::Request),
    MapMode { idler: usize, mode: u32, first: u32, second: u32 },
    PortModel { entry: usize, province: usize, map: usize, flag: u32 },
    FlagModel { entry: usize, map: usize, owner_index: i32, country_tag: u64 },
    SaveErrorPopup { code: u32 },
    SavePostUi { interface: usize },
    MessageDispatch { interface: usize, handler: usize, message: DeferredMessage },
    ShowEvent { idler: usize, event: usize, scope: DeferredEventScope, pending_id: u32, opens_window: bool },
}

// Simulation work can finish without a free publication slot. Leave its map
// requests here until a capture actually runs, even across a GUI replay.
static MAP_DIRTY: DeferredLog<Deferred> = DeferredLog::new();

pub(super) fn produce_map(m: &Memory) {
    MAP_DIRTY.replay(&mut NativeReplay::new(m));
}

fn map_queue() -> &'static DeferredLog<Deferred> {
    if super::panels::uses_ordered_inputs() {
        &MAP_DIRTY
    } else {
        &DEFERRED
    }
}

fn queue_map_work() -> bool {
    !super::producing_layers() && (deferring() || (super::on_main() && super::panels::uses_ordered_inputs()))
}

fn wake_map_capture() {
    if super::on_main() {
        if let Some(root) = super::panels::ordered_root() {
            super::WORLD_EXECUTOR.note_world_dirty(root.revision);
        }
    }
}

static DEFERRED: DeferredLog<Deferred> = DeferredLog::new();

pub(super) fn has_pending() -> bool {
    !DEFERRED.items.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
}
fn defer(call: Deferred) {
    DEFERRED.push(call);
}

/// How many calls were deferred since the last log.
pub(super) fn logged() -> u64 {
    DEFERRED.logged()
}

/// Whether at least one simulation-deferred event (`0x828c00`) is waiting to
/// open a `CEventWindow` on the OS main thread at frame preparation.
pub(super) fn has_deferred_events() -> bool {
    DEFERRED.has_open_events() || super::gui_queue::events::waiting()
}

/// Mesh frees stay deferred during main-thread replay while drawing is active.
fn defer_active() -> bool {
    drawing_on()
}

/// Whether a call from the simulation side waits for the OS main thread's next
/// full frame turn. `on_sim_work()` already checks `drawing_on()`.
fn deferring() -> bool {
    let active = on_sim_work();
    DEFERRED.decide(active, active, DeferPolicy::DeferOnly) == DeferredAction::Defer
}

fn defer_from(caller_matches: bool) -> bool {
    let active = on_sim_work();
    DEFERRED.decide(active, active, DeferPolicy::FromCaller { caller_matches }) == DeferredAction::Defer
}

#[called_by_game]
unsafe extern "C" fn map_text(idler: usize, province: u32, kind: usize, text: usize, number: usize, last: usize) -> usize {
    if deferring() {
        let m = eu4_harmony_core_native::hooked_memory();
        match (game_string::read(&m, kind), game_string::read(&m, text)) {
            (Ok(kind_text), Ok(text_text)) => {
                // The strings are the call's to destroy.
                let destroy: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(game_string::DESTROY_AT.rva())) };
                unsafe {
                    destroy(kind);
                    destroy(text);
                }
                if super::panels::uses_ordered_inputs() {
                    if let Some((ctx, province)) = super::WORLD_EXECUTOR.active_context().zip(super::publication::ProvinceId::new(province)) {
                        let item = super::scene::FloatingMapTextItem { province, kind: kind_text, text: text_text, number, last: last as u32 };
                        if !super::scene::FloatingMapTextQueue::push(ctx.root(), item) {
                            log_once!("drawing: floating map text exceeded its limits");
                        }
                    }
                } else {
                    defer(Deferred::MapText { idler, province, kind: kind_text, text: text_text, number, last });
                }
                return 0;
            }
            (k, t) => {
                log_once!("drawing deferred: cannot read map_text strings while deferring (kind={:?}, text={:?})", k.err(), t.err());
            }
        }
    }
    unsafe { ORIGINAL_MAP_TEXT.get()(idler, province, kind, text, number, last) }
}

mid_hook! {
    DAILY_PANELS(ctx) -> Panels = 0x833a50, Tail = 0x833bd5 => {
        ctx.rbp = 0;
        ctx.rsi = 0;
        if on_sim_work() && super::panels::uses_ordered_inputs() {
            let m = eu4_harmony_core_native::hooked_memory();
            if let Ok(Some(world)) = World::current(&m) {
                minimap::Request::Diplomacy(world).enqueue(&MAP_DIRTY);
            }
            Exit::Tail
        } else {
            Exit::Panels
        }
    }
}
mid_hook! {
    MONTHLY_CACHE(_ctx) -> Continue = 0x81e2af => {
        if on_sim_work() && super::panels::uses_ordered_inputs() {
            super::gui_queue::request_cache_trim();
        } else {
            super::gui_queue::trim(&eu4_harmony_core_native::hooked_memory());
        }
        Exit::Continue
    }
}

#[called_by_game]
unsafe extern "C" fn daily_refresh(interface: usize) -> usize {
    if deferring() && !super::panels::uses_ordered_inputs() {
        defer(Deferred::DailyRefresh { interface });
        return 0;
    }
    unsafe { ORIGINAL_DAILY_REFRESH.get()(interface) }
}

#[called_by_game]
unsafe extern "C" fn monthly_refresh(interface: usize) -> usize {
    if deferring() && !super::panels::uses_ordered_inputs() {
        defer(Deferred::MonthlyRefresh { interface });
        return 1;
    }
    unsafe { ORIGINAL_MONTHLY_REFRESH.get()(interface) }
}

// Keep each request in place among messages and events. Page callbacks
// decide whether to refresh, and an earlier call can clear the dirty flag.
fn ledger_refresh(queue: &DeferredLog<Deferred>, idler: usize, on_sim: bool) -> Replace {
    if queue.decide(on_sim, on_sim, DeferPolicy::DeferOnly) != DeferredAction::Defer {
        return Replace::Original;
    }
    if idler != 0 {
        queue.push(Deferred::LedgerRefresh { idler });
    }
    Replace::Return
}

replace_hook! {
    LEDGER_REFRESH_HOOK(ctx) => {
        if deferring() && super::panels::uses_ordered_inputs() { return Replace::Return; }
        ledger_refresh(&DEFERRED, ctx.rcx, on_sim_work())
    }
}

/// Whether the map's owner mark waits for the next frame.
fn owner_told(map: usize, province: i32) -> bool {
    if !queue_map_work() {
        return false;
    }
    map_queue()
        .push_if_absent(Deferred::OwnerTold { map, province }, |d| matches!(d, Deferred::OwnerTold { map: m, province: p } if *m == map && *p == province));
    wake_map_capture();
    true
}

replace_hook! {
    OWNER_TOLD_HOOK(ctx) => {
        if owner_told(ctx.rcx, ctx.edx() as i32) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

/// Queues a coalesced province/sea name rebuild for `map`, ignoring null pointers.
fn queue_province_names(queue: &DeferredLog<Deferred>, map: usize) {
    if map != 0 {
        queue.push_if_absent(Deferred::ProvinceNames { map }, |d| matches!(d, Deferred::ProvinceNames { map: m } if *m == map));
    }
}

/// Whether rebuilding every province and sea name mesh on `map` waits for the
/// next frame; coalesced to once per map.
fn province_names(map: usize) -> bool {
    if !queue_map_work() {
        return false;
    }
    queue_province_names(map_queue(), map);
    wake_map_capture();
    true
}

replace_hook! {
    PROVINCE_NAMES_HOOK(ctx) => {
        if province_names(ctx.rcx) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

/// Whether the map mode's set waits for the next frame: from a moved capital.
fn map_mode_set(idler: usize, mode: u32, first: u32, second: u32, from: usize) -> bool {
    if !(on_sim_work() && super::panels::uses_ordered_inputs()) && !defer_from(from == eu4_harmony_core_native::hooked_memory().at(MAP_MODE_FROM_CAPITAL)) {
        return false;
    }
    super::gui_queue::effects::map_mode();
    map_queue().push(Deferred::MapMode { idler, mode, first: first & 0xff, second: second & 0xff });
    true
}

replace_hook! {
    MAP_MODE_HOOK(ctx) => {
        if super::producing_layers() || mode::adopting() {
            return Replace::Original;
        }
        if super::panels::on_gui_thread() && super::panels::uses_ordered_inputs() {
            if let Some(root) = super::panels::ordered_root() {
                let payload = super::publication::InputPayload::SetMapMode { mode: ctx.edx(), arg: ctx.r8 as u8, force: ctx.r9 as u8 };
                if let Err(error) = super::panels::submit_input(root, payload) {
                    log_once!("drawing: map mode request declined: {error}");
                }
            }
            return Replace::Return;
        }
        let from = unsafe { *(ctx.stack_addr(0) as *const usize) };
        if map_mode_set(ctx.rcx, ctx.edx(), ctx.r8d(), ctx.r9d(), from) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

/// Whether a port's model waits for the next frame: from the center of
/// trade's update. Calls from the map's markers update (`0x1321880`) run
/// inline without crossing since that update already owns the presentation
/// lock immediately before `frame_draws`.
fn port_model(entry: usize, province: usize, map: usize, flag: u32, from: usize) -> bool {
    if on_sim_work() && super::panels::uses_ordered_inputs() {
        return true;
    }
    let base = eu4_harmony_core_native::hooked_memory().base;
    let rva = from.wrapping_sub(base);
    if matches!(rva, PORT_MODEL_FROM_MARKERS_A | PORT_MODEL_FROM_MARKERS_B | PORT_MODEL_FROM_MARKERS_C) {
        return false;
    }
    if !defer_from(rva == PORT_MODEL_FROM_TRADE) {
        return false;
    }
    defer(Deferred::PortModel { entry, province, map, flag: flag & 0xff });
    true
}

replace_hook! {
    PORT_MODEL_HOOK(ctx) => {
        let from = unsafe { *(ctx.stack_addr(0) as *const usize) };
        if port_model(ctx.rcx, ctx.rdx, ctx.r8, ctx.r9d(), from) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

/// Classifies a `FLAG_MODEL` (`0x1323560`) call by return RVA. Returns `None`
/// for the main-thread markers update call site (`0x1321880`) so it runs
/// inline without crossing; otherwise defers the government-reform site and
/// crosses for any unexpected caller.
fn flag_model_policy(rva: usize) -> Option<DeferPolicy> {
    if rva == FLAG_MODEL_FROM_MARKERS {
        return None;
    }
    Some(DeferPolicy::FromCaller { caller_matches: rva == FLAG_MODEL_FROM_REFORM })
}

/// Whether a province's flag model waits for the next frame: from a government
/// reform change (`0x7b1e10`). Calls from the map's markers update
/// (`0x1321880`) run inline immediately before `frame_draws`.
fn flag_model(entry: usize, map: usize, owner_index: i32, country_tag: u64, from: usize) -> bool {
    if on_sim_work() && super::panels::uses_ordered_inputs() {
        return true;
    }
    let base = eu4_harmony_core_native::hooked_memory().base;
    let rva = from.wrapping_sub(base);
    let Some(DeferPolicy::FromCaller { caller_matches }) = flag_model_policy(rva) else {
        return false;
    };
    if !defer_from(caller_matches) {
        return false;
    }
    defer(Deferred::FlagModel { entry, map, owner_index, country_tag });
    true
}

replace_hook! {
    FLAG_MODEL_HOOK(ctx) => {
        let from = unsafe { *(ctx.stack_addr(0) as *const usize) };
        if flag_model(ctx.rcx, ctx.rdx, ctx.r8d() as i32, ctx.r9 as u64, from) {
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

/// A mesh object freed waits until after the next in-game update (`0x10a6d00`)
/// has removed its pointer from the map's marker lists (both when freed on the
/// simulation thread and when freed during [`done`] replay before `0x10a6d00`).
#[called_by_game]
unsafe extern "C" fn mesh_let_go(mesh: usize, free: u32) -> usize {
    if DEFERRED.should_defer_mesh(free, on_sim_work(), defer_active()) {
        DEFERRED.push_mesh_free(mesh, free);
        return mesh;
    }
    static REPORTED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let role = eu4_harmony_core_base::current_thread_role();
    if super::drawing_on() && !role.in_main_domain() && REPORTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 20 {
        let thread = role.label();
        let context = eu4_harmony_core_base::stack::Context::capture();
        let mut frames = [0u64; 16];
        eu4_harmony_core_base::stack::walk(&context.0, &mut frames);
        log!("drawing: {thread} let a mesh object go without the lock: {}", eu4_harmony_core_base::stack::describe(&frames));
    }
    super::meshes::retire(mesh);
    unsafe { ORIGINAL_MESH_LET_GO.get()(mesh, free) }
}

/// Frees deferred mesh objects after the in-game update (`0x10a6d00`) has
/// dropped their pointers from map marker lists, or during quiesce/shutdown.
pub(super) fn free_meshes(m: &Memory) {
    DEFERRED.release_meshes(&mut NativeReplay::new(m));
}

pub(super) fn needs_mesh_release(through: MeshStamp) -> bool {
    DEFERRED.retirements().pending.first().is_some_and(|item| item.stamp <= through)
}

pub(super) fn release_reconciled(m: &Memory, through: MeshStamp) {
    if needs_mesh_release(through) {
        // The old marker lists are gone. Finish any recorded draws using
        // their resources before running destructors without the queue lock.
        if !crate::present::drain() {
            return;
        }
        DEFERRED.release_through(&mut NativeReplay::new(m), through);
        super::WORLD_EXECUTOR.capacity_released();
    }
}

#[called_by_game]
unsafe extern "C" fn save_error_popup(code: u32) {
    if deferring() {
        if super::panels::uses_ordered_inputs() {
            super::gui_queue::save_error(code);
        } else {
            defer(Deferred::SaveErrorPopup { code });
        }
        return;
    }
    unsafe { ORIGINAL_SAVE_ERROR_POPUP.get()(code) };
}

/// Returns the live `world + WORLD_INTERFACE` when `0x8c07b0` will perform any
/// UI, map-text, log, or message-log-file work, or `None` when `0x8c07b0` is
/// guaranteed to take its early no-op exit (observer mode, disabled handler,
/// or no display flags set).
fn message_defer_interface(m: &Memory, handler: usize, msg_ptr: usize) -> Option<usize> {
    let world = World::current(m).ok()??;
    if world.read_at::<u8>(m, WORLD_OBSERVER_STATE).ok()? == WORLD_OBSERVER_MODE {
        return None;
    }
    let interface = world.map_manager(m).ok()??.addr();
    if m.u8(handler + MESSAGE_HANDLER_ENABLED).ok()? == 0 || world.read_at::<u8>(m, WORLD_MESSAGES_ACTIVE).ok()? == 0 {
        return None;
    }
    let lookup: unsafe extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(m.at(MESSAGE_SETTINGS_LOOKUP)) };
    let settings = unsafe { lookup(handler, msg_ptr) };
    if settings == 0 {
        return None;
    }
    let has_display = [MESSAGE_SETTINGS_MAP, MESSAGE_SETTINGS_LOG, MESSAGE_SETTINGS_POPUP, MESSAGE_SETTINGS_PAUSE, MESSAGE_SETTINGS_ICON]
        .iter()
        .any(|&off| m.u8(settings + off).unwrap_or(1) != 0);
    if has_display || m.u32(m.at(MESSAGE_LOG_FILE_ENABLED)).unwrap_or(1) != 0 {
        Some(interface)
    } else {
        None
    }
}

#[called_by_game]
unsafe extern "C" fn message_dispatch(handler: usize, msg_ptr: usize, action_ptr: usize) {
    if deferring() && handler != 0 && msg_ptr != 0 && action_ptr != 0 {
        if super::panels::uses_ordered_inputs() {
            return super::gui_queue::messages::dispatch(handler, msg_ptr, action_ptr);
        }
        let m = eu4_harmony_core_native::hooked_memory();
        if let Some(interface) = message_defer_interface(&m, handler, msg_ptr) {
            let move_msg: unsafe extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(m.at(MESSAGE_MOVE_CTOR)) };
            let clone_action: unsafe extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(m.at(MESSAGE_ACTION_CLONE)) };
            let message = unsafe {
                DeferredMessage::new_pinned(
                    |dst_msg, dst_action| {
                        move_msg(dst_msg, msg_ptr);
                        clone_action(dst_action, action_ptr);
                    },
                    destroy_game_message,
                    destroy_game_action,
                )
            };
            defer(Deferred::MessageDispatch { interface, handler, message });
            return;
        }
    }
    unsafe { ORIGINAL_MESSAGE_DISPATCH.get()(handler, msg_ptr, action_ptr) };
}

pub(super) fn try_queue_event(idler: usize, event: usize, scope: usize, pending_id: u32) -> bool {
    if idler == 0 || event == 0 || scope == 0 {
        return false;
    }
    if !deferring() {
        if pending_id != 0 {
            let m = eu4_harmony_core_native::hooked_memory();
            if let Some(world) = World::current(&m).ok().flatten() {
                if world.read_at::<u8>(&m, WORLD_MESSAGES_ACTIVE).unwrap_or(1) != 0 && super::gui_queue::events::defer_until_bootstrap(&m, world.addr()) {
                    return true;
                }
            }
        }
        return false;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if let Some(world) = World::current(&m).ok().flatten() {
        if world.read_at::<u8>(&m, WORLD_MESSAGES_ACTIVE).unwrap_or(1) == 0 {
            // Matches `0x828c20`: `ShowEvent` returns without building a
            // window when `world + 0x74e0 == 0`.
            return true;
        }
        let opens_window = world.read_at::<u8>(&m, WORLD_EVENT_WINDOW_OPEN).unwrap_or(1) != 0;
        let copy_scope: unsafe extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(m.at(SCOPE_COPY.rva())) };
        let owned_scope = unsafe {
            DeferredEventScope::new_pinned(
                |dst| {
                    copy_scope(dst, scope);
                },
                destroy_game_scope,
            )
        };
        if super::panels::uses_ordered_inputs() {
            if let Err(error) = super::gui_queue::events::queue(&m, event, owned_scope, pending_id, opens_window) {
                log_once!("drawing: event window unavailable: {error}");
            }
        } else {
            defer(Deferred::ShowEvent { idler, event, scope: owned_scope, pending_id, opens_window });
        }
        return true;
    }
    false
}

/// Copy the event scope into pinned storage so the GUI can show the
/// question after the simulation has returned from ShowEvent.
#[called_by_game]
unsafe extern "C" fn show_event(idler: usize, event: usize, scope: usize, pending_id: u32) {
    if try_queue_event(idler, event, scope, pending_id) {
        return;
    }
    unsafe { ORIGINAL_SHOW_EVENT.get()(idler, event, scope, pending_id) };
}

fn save_post_ui() -> usize {
    let m = eu4_harmony_core_native::hooked_memory();
    let world = World::current(&m).ok().flatten();
    if deferring() {
        let interface = world.and_then(|w| w.map_manager(&m).ok().flatten()).map_or(0, |i| i.addr());
        if super::panels::uses_ordered_inputs() {
            super::gui_queue::post_save(interface);
        } else if interface != 0 {
            DEFERRED.push_if_absent(Deferred::SavePostUi { interface }, |d| matches!(d, Deferred::SavePostUi { interface: i } if *i == interface));
        }
        return 0;
    }
    world.map_or(0, |w| w.addr())
}

mid_hook! {
    SAVE_POST_UI_HOOK(ctx) -> GoesOn = SAVE_POST_GOES_ON, Skip = SAVE_POST_SKIP => {
        let world = save_post_ui();
        ctx.rcx = world;
        if world == 0 {
            Exit::Skip
        } else {
            Exit::GoesOn
        }
    }
}

/// Discards any queued deferred calls without invoking game callbacks (for
/// process shutdown where game objects may already be tearing down), dropping
/// owned `DeferredMessage` and `DeferredEventScope` buffers cleanly.
pub(super) fn discard_and_free_meshes(m: &Memory) {
    MAP_DIRTY.discard_and_release_meshes(&mut NativeReplay::new(m));
    DEFERRED.discard_and_release_meshes(&mut NativeReplay::new(m));
}

pub(super) fn drain_and_free_meshes(m: &Memory, after_replay: impl FnOnce()) {
    MAP_DIRTY.discard_and_release_meshes(&mut NativeReplay::new(m));
    DEFERRED.drain_and_release_meshes(&mut NativeReplay::new(m), after_replay);
}

fn last_flag_model_indices(deferred: &[Deferred]) -> HashMap<(usize, usize), usize> {
    let mut last = HashMap::new();
    for (idx, item) in deferred.iter().enumerate() {
        if let Deferred::FlagModel { entry, map, .. } = *item {
            last.insert((entry, map), idx);
        }
    }
    last
}

/// Check both owners immediately before invoking a command's UI callback.
/// The simulation only passed along the receiver's identity.
fn is_current_idler(m: &Memory, idler: usize) -> bool {
    idler_owners(m, idler).is_some()
}

/// Either virtual call can return to a revoked batch. Check the generation
/// before using the saved interface again, even if its address is unchanged.
fn replay_save_post_ui(m: &Memory, doing: &DoingGuard<'_, Deferred>, interface: usize) -> bool {
    finish_save(m, interface, || doing.current())
}
pub(super) fn finish_save(m: &Memory, interface: usize, current: impl Fn() -> bool) -> bool {
    let Ok(is_in_game) = m.vslot(interface, IDLER_IS_IN_GAME_SLOT) else { return false };
    if !m.call(is_in_game, &[interface]).is_ok_and(|r| r as u8 != 0) || !current() {
        return false;
    }
    let mut hidden = false;
    if let Some(dialog) = m.ptr(interface + InGameIdler::MENU).ok().filter(|&p| p != 0) {
        let elem = dialog + SAVE_DIALOG_GUI;
        if let Ok(hide) = m.vslot(elem, SAVE_DIALOG_HIDE) {
            hidden = m.call(hide, &[elem]).is_ok();
            if !current() {
                return false;
            }
        }
    }
    if let Some(camera) = m.ptr(interface + InGameIdler::CAMERA).ok().filter(|&p| p != 0) {
        return m.write(camera + Camera::LOCKED, &[0]).is_ok() && hidden;
    }
    false
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Replay {
    SaveCleanup {
        idler: usize,
    },
    /// A local sender or projected navigation needs new interface values.
    InterfaceChanged,
    /// A crossing, world callback or skipped native frame can have
    /// replaced objects outside the local interface.
    Invalidated,
    Other,
}

/// Replay while the main thread holds exclusive world access.
/// A callback may switch worlds. Never use the saved receivers after that.
pub(super) fn done(m: &Memory) -> Replay {
    DEFERRED.replay(&mut NativeReplay::new(m))
}

struct NativeReplay<'a> {
    m: &'a Memory,
    redraws: minimap::Redraws,
}
impl<'a> NativeReplay<'a> {
    fn new(m: &'a Memory) -> Self {
        Self { m, redraws: Default::default() }
    }
}
impl ReplayTarget for NativeReplay<'_> {
    fn live_targets(&self) -> LiveTargets {
        let m = self.m;
        let idler = match m.ptr(m.at(APP)).and_then(|app| m.ptr(app + Application::CURRENT_IDLER)) {
            Ok(v) => v,
            Err(e) => {
                log_once!("drawing deferred: cannot read current idler in done(): {e}");
                0
            }
        };
        let interface = match World::current(m).and_then(|world| match world {
            Some(w) => w.map_manager(m).map(|i| i.map_or(0, |i| i.addr())),
            None => Ok(0),
        }) {
            Ok(v) => v,
            Err(e) => {
                log_once!("drawing deferred: cannot read current interface in done(): {e}");
                0
            }
        };
        let map = match m.ptr(m.at(APP)).and_then(|app| m.ptr(app + Application::MAP)) {
            Ok(v) => v,
            Err(e) => {
                log_once!("drawing deferred: cannot read current map in done(): {e}");
                0
            }
        };

        LiveTargets { idler, interface, map }
    }
    fn free_mesh(&mut self, mesh: usize, free: u32) {
        super::meshes::retire(mesh);
        unsafe { ORIGINAL_MESH_LET_GO.get()(mesh, free) };
    }
    fn replay(&mut self, d: Deferred, live: LiveTargets, doing: &DoingGuard<'_, Deferred>) -> Replay {
        let idler = live.idler;
        let m = self.m;
        match d {
            Deferred::MapText { idler: of, province, kind, text, number, last } => unsafe {
                // Made as the game makes them, for the call to destroy.
                let (mut kind_s, mut text_s) = (game_string::empty(), game_string::empty());
                let (kind_at, text_at) = (kind_s.as_mut_ptr() as usize, text_s.as_mut_ptr() as usize);
                game_string::append(kind_at, &kind);
                game_string::append(text_at, &text);
                ORIGINAL_MAP_TEXT.get()(of, province, kind_at, text_at, number, last);
            },
            Deferred::OwnerTold { map: of, province } => {
                if let Err(error) = OWNER_TOLD.call(m, [of, province as usize]) {
                    log_once!("drawing: province ownership refresh failed: {error}");
                }
            }
            Deferred::ProvinceNames { map: of } => {
                if let Err(error) = PROVINCE_NAMES.call(m, [of]) {
                    log_once!("drawing: province name refresh failed: {error}");
                }
            }
            Deferred::DailyRefresh { interface: of } => unsafe {
                ORIGINAL_DAILY_REFRESH.get()(of);
            },
            Deferred::MonthlyRefresh { interface: of } => unsafe {
                ORIGINAL_MONTHLY_REFRESH.get()(of);
            },
            Deferred::LedgerRefresh { idler } if is_current_idler(m, idler) => unsafe {
                let refresh: unsafe extern "C" fn(usize) = LEDGER_REFRESH_HOOK.original();
                refresh(idler);
            },
            Deferred::Minimap(request) => self.redraws.replay(m, idler, request),
            Deferred::MapMode { idler: of, mode, first, second } if super::producing_layers() => {
                if let Err(error) = apply_map_mode(m, of, mode, first as u8, second as u8) {
                    log_once!("drawing: could not refresh the map mode: {error}");
                }
            }
            Deferred::MapMode { idler: of, mode, first, second } => unsafe {
                let set: unsafe extern "C" fn(usize, u32, u32, u32) = MAP_MODE_HOOK.original();
                set(of, mode, first, second);
            },
            Deferred::PortModel { entry, province, map: of, flag } => unsafe {
                let model: unsafe extern "C" fn(usize, usize, usize, u32) = PORT_MODEL_HOOK.original();
                model(entry, province, of, flag);
            },
            Deferred::FlagModel { entry, map: of, owner_index, country_tag } => unsafe {
                let model: unsafe extern "C" fn(usize, usize, i32, u64) = FLAG_MODEL_HOOK.original();
                model(entry, of, owner_index, country_tag);
            },
            Deferred::SaveErrorPopup { code } => unsafe {
                ORIGINAL_SAVE_ERROR_POPUP.get()(code);
            },
            Deferred::SavePostUi { interface: of } => {
                // A failure popup or another UI callback in this batch
                // can change the active window or its provider.
                if replay_save_post_ui(m, doing, of) && of == idler {
                    return Replay::SaveCleanup { idler };
                }
            }
            Deferred::MessageDispatch { interface: _, handler, mut message } => {
                let (msg_ptr, action_ptr) = message.take_for_dispatch();
                unsafe { ORIGINAL_MESSAGE_DISPATCH.get()(handler, msg_ptr, action_ptr) };
            }
            Deferred::ShowEvent { idler: of, event, scope, pending_id, .. } => unsafe {
                ORIGINAL_SHOW_EVENT.get()(of, event, scope.scope_ptr(), pending_id);
            },
            Deferred::LedgerRefresh { .. } => {}
        }

        Replay::Invalidated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deferred_queue_deduplicates_and_resets_doing_even_on_unwind() {
        let queue: DeferredLog<(usize, u32)> = DeferredLog::new();
        queue.push_if_absent((10, 1), |x| *x == (10, 1));
        queue.push_if_absent((10, 1), |x| *x == (10, 1));
        queue.push_if_absent((10, 2), |x| *x == (10, 2));
        assert_eq!(queue.logged(), 2);

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (items, _guard) = queue.take_for_execution().unwrap();
            assert_eq!(items.len(), 2);
            assert!(queue.is_doing());
            panic!("simulated unwind during deferred execution");
        }));
        assert!(result.is_err());
        assert!(!queue.is_doing(), "RAII guard must clear `doing` on unwind");
        assert!(queue.take_for_execution().is_none());
    }

    #[test]
    fn deferred_policy_runs_inline_during_replay_without_spurious_crossings() {
        let queue: DeferredLog<u32> = DeferredLog::new();
        assert_eq!(queue.decide(true, false, DeferPolicy::DeferOnly), DeferredAction::RunNow);
        assert_eq!(queue.decide(true, false, DeferPolicy::FromCaller { caller_matches: false }), DeferredAction::RunNow);

        assert_eq!(queue.decide(true, true, DeferPolicy::DeferOnly), DeferredAction::Defer);
        assert_eq!(queue.decide(true, true, DeferPolicy::FromCaller { caller_matches: true }), DeferredAction::Defer);
        assert_eq!(queue.decide(true, true, DeferPolicy::FromCaller { caller_matches: false }), DeferredAction::RunNow);

        queue.push(1);
        let (_items, _guard) = queue.take_for_execution().unwrap();
        assert_eq!(queue.decide(true, true, DeferPolicy::DeferOnly), DeferredAction::RunNow);
        assert_eq!(queue.decide(true, true, DeferPolicy::FromCaller { caller_matches: true }), DeferredAction::RunNow);
        assert_eq!(queue.decide(true, true, DeferPolicy::FromCaller { caller_matches: false }), DeferredAction::RunNow);
    }

    #[test]
    fn ledger_refresh_keeps_each_request_in_command_order() {
        let queue = DeferredLog::new();
        // A synchronous session and the ordinary interface update run inline.
        assert_eq!(ledger_refresh(&queue, 1, false), Replace::Original);
        assert_eq!(ledger_refresh(&queue, 0, true), Replace::Return);
        assert_eq!(queue.logged(), 0);
        // The receiver is just an identity. No ledger pointer can be read
        // from these addresses, and no duplicate may jump an earlier call.
        assert_eq!(ledger_refresh(&queue, 1, true), Replace::Return);
        queue.push(Deferred::DailyRefresh { interface: 1 });
        assert_eq!(ledger_refresh(&queue, 1, true), Replace::Return);
        let (items, replay) = queue.take_for_execution().unwrap();
        assert!(matches!(
            items.as_slice(),
            [Deferred::LedgerRefresh { idler: 1 }, Deferred::DailyRefresh { interface: 1 }, Deferred::LedgerRefresh { idler: 1 }]
        ));
        assert_eq!(ledger_refresh(&queue, 1, true), Replace::Original);
        assert_eq!(queue.logged(), 3);
        assert!(queue.take_for_execution().is_none());
        assert_eq!(replay.pending(items).count(), 3);
    }

    #[test]
    fn only_the_live_in_game_idler_may_receive_command_refreshes() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let idler = Object::new(8).u64(0, m.at(MAP_MANAGER) as u64);
        let app = Object::new(Application::CURRENT_IDLER + 8).u64(Application::CURRENT_IDLER, idler.at() as u64);
        let world = Object::new(World::CLEARING + 1).u64(WORLD_INTERFACE, idler.at() as u64);
        image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
        assert!(is_current_idler(m, idler.at()));
        app.set(Application::CURRENT_IDLER, &0usize.to_le_bytes());
        assert!(!is_current_idler(m, idler.at()));
        app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
        world.set(WORLD_INTERFACE, &0usize.to_le_bytes());
        assert!(!is_current_idler(m, idler.at()));
        world.set(WORLD_INTERFACE, &idler.at().to_le_bytes());
        world.set(World::CLEARING, &[1]);
        assert!(!is_current_idler(m, idler.at()));
        world.set(World::CLEARING, &[0]);
        idler.set(0, &0usize.to_le_bytes());
        assert!(!is_current_idler(m, idler.at()));
    }

    #[test]
    fn a_resumed_simulation_still_defers_during_main_thread_replay() {
        let queue = DeferredLog::new();
        queue.push(Deferred::DailyRefresh { interface: 1 });
        let (items, replay) = queue.take_for_execution().unwrap();
        std::thread::scope(|s| {
            s.spawn(|| {
                assert!(!queue.is_doing());
                assert_eq!(ledger_refresh(&queue, 1, true), Replace::Return);
            });
        });
        assert!(queue.take_for_execution().is_none(), "nested ordinary replay must not overtake the current batch");
        assert_eq!(replay.pending(items).count(), 1);
        drop(replay);
        let (next, _replay) = queue.take_for_execution().unwrap();
        assert!(matches!(next.as_slice(), [Deferred::LedgerRefresh { idler: 1 }]));
    }

    #[test]
    fn switching_worlds_revokes_detached_calls_even_if_the_idler_address_is_reused() {
        let queue = DeferredLog::new();
        queue.push(Deferred::DailyRefresh { interface: 1 });
        queue.push(Deferred::LedgerRefresh { idler: 1 });
        let (items, replay) = queue.take_for_execution().unwrap();
        let mut pending = replay.pending(items);
        assert!(matches!(pending.next(), Some(Deferred::DailyRefresh { .. })));
        queue.revoke_replay();
        // An empty drain during a callback must revoke the outer batch too.
        assert!(queue.take_for_execution().is_none());
        assert_eq!(ledger_refresh(&queue, 1, true), Replace::Return);
        let (new_items, new_replay) = queue.take_for_execution().unwrap();
        assert!(pending.next().is_none());
        drop(pending);
        drop(replay);
        assert!(queue.is_doing());
        assert_eq!(new_replay.pending(new_items).count(), 1);
    }

    #[test]
    fn post_save_cleanup_stops_after_each_callback_that_switches_worlds() {
        use eu4_harmony_core_native::test_image::Object;
        static QUEUE: DeferredLog<Deferred> = DeferredLog::new();
        static CALLS: AtomicU32 = AtomicU32::new(0);
        extern "C" fn stay(_: usize) -> usize {
            CALLS.fetch_add(1, Ordering::Relaxed);
            1
        }
        extern "C" fn switch(_: usize) -> usize {
            CALLS.fetch_add(1, Ordering::Relaxed);
            QUEUE.revoke_replay();
            1
        }
        let m = Memory { base: 0 };
        let camera = Object::new(Camera::LOCKED + 1);
        let idler_class = Object::new(IDLER_IS_IN_GAME_SLOT + 8);
        let dialog_class = Object::new(SAVE_DIALOG_HIDE + 8);
        let dialog = Object::new(SAVE_DIALOG_GUI + 8).u64(SAVE_DIALOG_GUI, dialog_class.at() as u64);
        let interface = Object::new(InGameIdler::MENU + 8)
            .u64(0, idler_class.at() as u64)
            .u64(InGameIdler::MENU, dialog.at() as u64)
            .u64(InGameIdler::CAMERA, camera.at() as u64);
        // Keep the same addresses across all three replays.
        let stay = stay as *const () as usize;
        let switch = switch as *const () as usize;
        for (check, hide, calls, locked) in [(switch, stay, 1, 1), (stay, switch, 2, 1), (stay, stay, 2, 0)] {
            idler_class.set(IDLER_IS_IN_GAME_SLOT, &check.to_le_bytes());
            dialog_class.set(SAVE_DIALOG_HIDE, &hide.to_le_bytes());
            camera.set(Camera::LOCKED, &[1]);
            QUEUE.push(Deferred::SavePostUi { interface: interface.at() });
            let (_, replay) = QUEUE.take_for_execution().unwrap();
            assert_eq!(replay_save_post_ui(&m, &replay, interface.at()), locked == 0);
            assert_eq!(CALLS.swap(0, Ordering::Relaxed), calls);
            assert_eq!(m.u8(camera.at() + Camera::LOCKED), Ok(locked));
        }
    }

    static TEST_LOCK: Mutex<()> = Mutex::new(());
    static MSG_DROP_LOG: Mutex<Vec<(&'static str, usize)>> = Mutex::new(Vec::new());

    fn record_msg_destroy(ptr: usize) {
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).push(("msg", ptr));
    }

    fn record_action_destroy(ptr: usize) {
        // Read back the simulated MSVC `std::function` SBO self-pointer stored
        // at `+0x38` and dereference it to verify provenance stayed intact
        // across by-value `DeferredLog` moves.
        let sbo_self = unsafe { *((ptr + 0x38) as *const *const u64) };
        assert_eq!(sbo_self as usize, ptr);
        assert_eq!(unsafe { *sbo_self }, 0x1234_5678_9abc_def0);
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).push(("action", ptr));
    }

    #[test]
    fn deferred_message_pins_storage_across_queue_moves_and_frees_only_unconsumed_parts() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let (mut m1_init, mut a1_init) = (0usize, 0usize);
        let (mut m2_init, mut a2_init) = (0usize, 0usize);
        let msg1 = unsafe {
            DeferredMessage::new_pinned(
                |m, a| {
                    m1_init = m;
                    a1_init = a;
                    *(a as *mut u64) = 0x1234_5678_9abc_def0;
                    *((a + 0x38) as *mut usize) = a;
                },
                record_msg_destroy,
                record_action_destroy,
            )
        };
        let msg2 = unsafe {
            DeferredMessage::new_pinned(
                |m, a| {
                    m2_init = m;
                    a2_init = a;
                    *(a as *mut u64) = 0x1234_5678_9abc_def0;
                    *((a + 0x38) as *mut usize) = a;
                },
                record_msg_destroy,
                record_action_destroy,
            )
        };

        // Push through `DeferredLog` (growing its backing `Vec`) and take it out
        // to verify the pinned `Box` addresses never change across moves.
        let queue = DeferredLog::new();
        queue.push(msg1);
        queue.push(msg2);
        let (mut drained, _doing) = queue.take_for_execution().unwrap();

        // First message is replayed (callee destroys `msg`; Drop destroys `action` only).
        let mut replayed = drained.remove(0);
        let (m1_replay, a1_replay) = replayed.take_for_dispatch();
        assert_eq!(m1_replay, m1_init);
        assert_eq!(a1_replay, a1_init);
        drop(replayed);

        // Second message is discarded (Drop destroys both `action` and `msg`).
        drop(drained);

        let log = MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(log, vec![("action", a1_init), ("action", a2_init), ("msg", m2_init)]);
    }

    #[test]
    fn flag_model_policy_defers_reform_skips_markers_and_crosses_unknown() {
        let queue: DeferredLog<u32> = DeferredLog::new();
        assert_eq!(flag_model_policy(FLAG_MODEL_FROM_MARKERS), None);

        let reform = flag_model_policy(FLAG_MODEL_FROM_REFORM).expect("reform site must use FromCaller");
        assert_eq!(queue.decide(true, true, reform), DeferredAction::Defer);
        assert_eq!(queue.decide(false, true, reform), DeferredAction::RunNow);

        let unknown = flag_model_policy(0x1234).expect("unknown site must use FromCaller");
        assert_eq!(queue.decide(true, true, unknown), DeferredAction::RunNow);
        assert_eq!(queue.decide(false, true, unknown), DeferredAction::RunNow);
    }

    #[test]
    fn flag_model_replay_keeps_only_last_entry_per_province_and_map() {
        let items = vec![
            Deferred::FlagModel { entry: 0x100, map: 0x10, owner_index: 1, country_tag: 10 },
            Deferred::OwnerTold { map: 0x10, province: 1 },
            Deferred::FlagModel { entry: 0x200, map: 0x10, owner_index: 1, country_tag: 10 },
            Deferred::FlagModel { entry: 0x100, map: 0x10, owner_index: 2, country_tag: 20 },
            Deferred::FlagModel { entry: 0x100, map: 0x20, owner_index: 3, country_tag: 30 },
        ];
        let last = last_flag_model_indices(&items);
        assert_eq!(last.get(&(0x100, 0x10)), Some(&3));
        assert_eq!(last.get(&(0x200, 0x10)), Some(&2));
        assert_eq!(last.get(&(0x100, 0x20)), Some(&4));
        assert_eq!(last.len(), 3);

        let no_flags = vec![Deferred::OwnerTold { map: 0x10, province: 1 }];
        assert!(last_flag_model_indices(&no_flags).is_empty());
    }

    #[test]
    fn province_names_coalesces_per_map_in_deferred_queue() {
        let queue: DeferredLog<Deferred> = DeferredLog::new();
        for map in [0usize, 0x1000, 0x1000, 0x2000, 0x1000, 0] {
            queue_province_names(&queue, map);
        }
        assert_eq!(queue.logged(), 2);
        let (items, _guard) = queue.take_for_execution().unwrap();
        let maps: Vec<usize> = items
            .into_iter()
            .filter_map(|d| match d {
                Deferred::ProvinceNames { map } => Some(map),
                _ => None,
            })
            .collect();
        assert_eq!(maps, vec![0x1000, 0x2000]);
    }

    #[test]
    fn guarded_metadata_covers_every_installed_hook_point() {
        use eu4_harmony_core_native::points::{Action, Place};

        let rvas = guarded_rvas();
        let ranges = guarded_ranges();
        for p in points() {
            let is_hook = !matches!(p.action, Action::Keep);
            if !is_hook {
                continue;
            }
            if let Place::Rva(rva) = p.place {
                let rva = rva as u32;
                let covered = rvas.contains(&rva) || ranges.iter().any(|&(lo, hi)| rva >= lo && rva < hi);
                assert!(covered, "deferred hook {} ({rva:#x}) missing from guarded_rvas/guarded_ranges", p.what);
            }
        }
    }

    static SCOPE_DROP_LOG: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn record_scope_destroy(ptr: usize) {
        // Read back the simulated `CEventScope` ROOT/FROM/PREV self-pointers
        // at `+0x10`, `+0x18`, `+0x20` to verify provenance stayed intact
        // across by-value `DeferredLog` moves.
        for offset in [scope::ROOT, scope::FROM, scope::PREV] {
            let self_ptr = unsafe { *((ptr + offset) as *const *const u64) };
            assert_eq!(self_ptr as usize, ptr);
            assert_eq!(unsafe { *self_ptr }, 0x0165_0000_cafe_babe);
        }
        SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).push(ptr);
    }

    #[test]
    fn deferred_event_scope_pins_storage_destroys_on_drop_and_reports_open_events() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let make_scope = |slot: &mut usize| unsafe {
            DeferredEventScope::new_pinned(
                |dst| {
                    *slot = dst;
                    *(dst as *mut u64) = 0x0165_0000_cafe_babe;
                    for offset in [scope::ROOT, scope::FROM, scope::PREV] {
                        *((dst + offset) as *mut usize) = dst;
                    }
                },
                record_scope_destroy,
            )
        };

        let (mut s1_init, mut s2_init, mut s3_init) = (0usize, 0usize, 0usize);
        let s1 = make_scope(&mut s1_init);
        let s2 = make_scope(&mut s2_init);
        let s3 = make_scope(&mut s3_init);

        let queue: DeferredLog<Deferred> = DeferredLog::new();
        assert!(!queue.has_open_events());
        queue.push(Deferred::ShowEvent { idler: 1, event: 2, scope: s1, pending_id: 10, opens_window: false });
        assert!(!queue.has_open_events(), "hidden event window must not pause advance");
        queue.push(Deferred::ShowEvent { idler: 1, event: 4, scope: s3, pending_id: 0, opens_window: true });
        assert!(!queue.has_open_events(), "zero-option event (pending_id 0) must not pause advance");
        queue.push(Deferred::ShowEvent { idler: 1, event: 3, scope: s2, pending_id: 11, opens_window: true });
        assert!(queue.has_open_events(), "open event window with pending_id must signal pending question");

        let (drained, _doing) = queue.take_for_execution().unwrap();
        assert!(!queue.has_open_events());
        match &drained[0] {
            Deferred::ShowEvent { scope, .. } => assert_eq!(scope.scope_ptr(), s1_init),
            _ => unreachable!(),
        }
        match &drained[1] {
            Deferred::ShowEvent { scope, .. } => assert_eq!(scope.scope_ptr(), s3_init),
            _ => unreachable!(),
        }
        match &drained[2] {
            Deferred::ShowEvent { scope, .. } => assert_eq!(scope.scope_ptr(), s2_init),
            _ => unreachable!(),
        }
        drop(drained);

        let log = SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(log, vec![s1_init, s3_init, s2_init]);
    }
    struct FakeReplay<'a> {
        live: LiveTargets,
        replayed: Vec<String>,
        freed_meshes: Vec<(usize, u32)>,
        panic_on_replay: bool,
        reentrant_mesh: Option<(&'a DeferredLog, usize, u32)>,
    }

    impl<'a> FakeReplay<'a> {
        fn new(live: LiveTargets) -> Self {
            Self { live, replayed: Vec::new(), freed_meshes: Vec::new(), panic_on_replay: false, reentrant_mesh: None }
        }
    }

    impl ReplayTarget for FakeReplay<'_> {
        fn live_targets(&self) -> LiveTargets {
            self.live
        }

        fn replay(&mut self, call: Deferred, _: LiveTargets, _: &DoingGuard<'_, Deferred>) -> Replay {
            if self.panic_on_replay {
                panic!("simulated unwind during deferred replay");
            }
            if let Some((log, mesh, free)) = self.reentrant_mesh.take() {
                assert!(log.is_doing());
                assert!(log.should_defer_mesh(free, false, true));
                log.push_mesh_free(mesh, free);
            }
            let tag = match call {
                Deferred::MapText { province, .. } => format!("map_text:{province}"),
                Deferred::DailyRefresh { interface } => format!("daily:{interface:#x}"),
                Deferred::MonthlyRefresh { interface } => format!("monthly:{interface:#x}"),
                Deferred::OwnerTold { province, .. } => format!("owner:{province}"),
                Deferred::ProvinceNames { map } => format!("names:{map:#x}"),
                Deferred::Minimap(_) => "minimap".into(),
                Deferred::LedgerRefresh { .. } => "ledger".into(),
                Deferred::MapMode { mode, .. } => format!("map_mode:{mode}"),
                Deferred::PortModel { entry, .. } => format!("port:{entry:#x}"),
                Deferred::FlagModel { entry, owner_index, .. } => format!("flag:{entry:#x}:{owner_index}"),
                Deferred::SaveErrorPopup { code } => format!("save_err:{code}"),
                Deferred::SavePostUi { interface } => format!("save_post:{interface:#x}"),
                Deferred::MessageDispatch { handler, mut message, .. } => {
                    let _ = message.take_for_dispatch();
                    format!("msg:{handler:#x}")
                }
                Deferred::ShowEvent { pending_id, .. } => format!("event:{pending_id}"),
            };
            self.replayed.push(tag);
            Replay::Invalidated
        }

        fn free_mesh(&mut self, mesh: usize, free: u32) {
            self.freed_meshes.push((mesh, free));
        }
    }

    #[test]
    fn reconciliation_releases_only_the_sealed_prefix_even_at_capacity() {
        let log = DeferredLog::new();
        let mut target = FakeReplay::new(LiveTargets { idler: 1, interface: 1, map: 2 });
        for mesh in 1..=MAX_DEFERRED_MESHES {
            log.push_mesh_free(mesh, 1);
        }
        assert!(log.retirements().pressured());
        let stamp = log.retirements().latest;
        log.push_mesh_free(0xfeed, 3);
        log.release_through(&mut target, stamp);
        log.release_through(&mut target, stamp);
        assert!(!log.retirements().pressured());
        assert!(target.freed_meshes.iter().copied().eq((1..=MAX_DEFERRED_MESHES).map(|mesh| (mesh, 1))));
        log.discard_and_release_meshes(&mut target);
        assert_eq!(target.freed_meshes.len(), MAX_DEFERRED_MESHES + 1);
        assert_eq!(target.freed_meshes.last(), Some(&(0xfeed, 3)));
    }

    #[test]
    fn replay_filters_stale_targets_coalesces_flag_models_and_keeps_meshes_until_release() {
        let log = DeferredLog::new();
        let live = LiveTargets { idler: 0x100, interface: 0x100, map: 0x200 };

        // Live and stale calls across idler, interface, and map targets.
        log.push(Deferred::DailyRefresh { interface: 0x100 });
        log.push(Deferred::DailyRefresh { interface: 0x999 }); // stale interface
        log.push(Deferred::MapMode { idler: 0x100, mode: 3, first: 0, second: 0 });
        log.push(Deferred::MapMode { idler: 0x888, mode: 4, first: 0, second: 0 }); // stale idler
        log.push(Deferred::FlagModel { entry: 0x10, map: 0x200, owner_index: 1, country_tag: 10 });
        log.push(Deferred::OwnerTold { map: 0x200, province: 7 });
        log.push(Deferred::OwnerTold { map: 0x777, province: 8 }); // stale map
        log.push(Deferred::FlagModel { entry: 0x10, map: 0x200, owner_index: 2, country_tag: 20 }); // supersedes index 4
        log.push(Deferred::FlagModel { entry: 0x20, map: 0x200, owner_index: 3, country_tag: 30 });
        queue_province_names(&log, 0);
        queue_province_names(&log, 0x200);
        queue_province_names(&log, 0x200);
        queue_province_names(&log, 0x777); // stale map
        log.push(Deferred::SaveErrorPopup { code: 42 });
        log.push_mesh_free(0xaa00, 1);

        let mut target = FakeReplay::new(live);
        target.reentrant_mesh = Some((&log, 0xbb00, 1));
        log.replay(&mut target);

        assert!(!log.is_doing());
        assert_eq!(target.replayed, ["daily:0x100", "map_mode:3", "owner:7", "flag:0x10:2", "flag:0x20:3", "names:0x200", "save_err:42"]);
        // Normal frame replay holds both pre-queued and reentrant meshes until `release_meshes`.
        assert!(target.freed_meshes.is_empty());

        log.release_meshes(&mut target);
        assert_eq!(target.freed_meshes, [(0xaa00, 1), (0xbb00, 1)]);
    }

    #[test]
    fn drain_and_discard_atomically_release_meshes_and_reset_doing_on_unwind() {
        let log = DeferredLog::new();
        let live = LiveTargets { idler: 0x100, interface: 0x100, map: 0x200 };

        // Unwind safety during replay.
        log.push(Deferred::DailyRefresh { interface: 0x100 });
        let mut panicking = FakeReplay::new(live);
        panicking.panic_on_replay = true;
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| log.replay(&mut panicking))).is_err());
        assert!(!log.is_doing(), "RAII guard must clear `doing` on unwind");

        // Atomic drain replays calls and frees reentrant meshes in one step.
        log.push(Deferred::MonthlyRefresh { interface: 0x100 });
        log.push_mesh_free(0x1111, 1);
        let mut drained = FakeReplay::new(live);
        drained.reentrant_mesh = Some((&log, 0x2222, 1));
        log.drain_and_release_meshes(&mut drained, || {});
        assert_eq!(drained.replayed, ["monthly:0x100"]);
        assert_eq!(drained.freed_meshes, [(0x1111, 1), (0x2222, 1)]);

        // Atomic discard drops queued calls without replay while still freeing meshes.
        log.push(Deferred::SaveErrorPopup { code: 9 });
        log.push_mesh_free(0x3333, 1);
        let mut discarded = FakeReplay::new(live);
        log.discard_and_release_meshes(&mut discarded);
        assert!(discarded.replayed.is_empty());
        assert_eq!(discarded.freed_meshes, [(0x3333, 1)]);
    }

    #[test]
    fn deferred_policy_and_mesh_deferral_respect_replay_reentrancy() {
        let log = DeferredLog::new();
        assert_eq!(log.decide(false, true, DeferPolicy::DeferOnly), DeferredAction::RunNow);
        assert_eq!(log.decide(false, true, DeferPolicy::FromCaller { caller_matches: false }), DeferredAction::RunNow);
        assert_eq!(log.decide(true, true, DeferPolicy::DeferOnly), DeferredAction::Defer);
        assert_eq!(log.decide(true, true, DeferPolicy::FromCaller { caller_matches: true }), DeferredAction::Defer);
        assert_eq!(log.decide(true, true, DeferPolicy::FromCaller { caller_matches: false }), DeferredAction::RunNow);

        assert!(!log.should_defer_mesh(0, true, true), "non-freeing dtor runs inline");
        assert!(log.should_defer_mesh(1, true, false));
        assert!(!log.should_defer_mesh(1, false, true));

        log.push(Deferred::DailyRefresh { interface: 1 });
        let (_items, _guard) = log.take_for_execution().unwrap();
        assert_eq!(log.decide(true, true, DeferPolicy::DeferOnly), DeferredAction::RunNow);
        assert_eq!(log.decide(true, true, DeferPolicy::FromCaller { caller_matches: false }), DeferredAction::RunNow);
        assert!(log.should_defer_mesh(1, false, true), "main-thread mesh deletion during replay must defer until after 0x10a6d00");
        assert!(!log.should_defer_mesh(1, false, false));
    }

    #[test]
    fn deferred_message_pins_storage_through_live_replay_stale_drop_and_discard() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let make_msg = |m_slot: &mut usize, a_slot: &mut usize| unsafe {
            DeferredMessage::new_pinned(
                |m, a| {
                    *m_slot = m;
                    *a_slot = a;
                    *(a as *mut u64) = 0x1234_5678_9abc_def0;
                    *((a + 0x38) as *mut usize) = a;
                },
                record_msg_destroy,
                record_action_destroy,
            )
        };

        let (mut m1, mut a1, mut m2, mut a2, mut m3, mut a3) = (0, 0, 0, 0, 0, 0);
        let msg1 = make_msg(&mut m1, &mut a1);
        let msg2 = make_msg(&mut m2, &mut a2);
        let msg3 = make_msg(&mut m3, &mut a3);

        let log = DeferredLog::new();
        // msg1 matches live interface (replayed -> msg consumed, Drop destroys action only).
        log.push(Deferred::MessageDispatch { interface: 0x100, handler: 1, message: msg1 });
        // msg2 targets a stale interface (skipped -> Drop destroys action and msg).
        log.push(Deferred::MessageDispatch { interface: 0x999, handler: 2, message: msg2 });

        let mut target = FakeReplay::new(LiveTargets { idler: 0x100, interface: 0x100, map: 0x200 });
        log.replay(&mut target);
        assert_eq!(target.replayed, ["msg:0x1"]);

        // msg3 is discarded on shutdown (never replayed -> Drop destroys action and msg).
        log.push(Deferred::MessageDispatch { interface: 0x100, handler: 3, message: msg3 });
        log.discard_and_release_meshes(&mut target);
        assert_eq!(target.replayed, ["msg:0x1"]);

        let drops = MSG_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(drops, vec![("action", a1), ("action", a2), ("msg", m2), ("action", a3), ("msg", m3)]);
    }

    #[test]
    fn deferred_event_scope_pins_storage_respects_live_idler_and_reports_open_events() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clear();

        let make_scope = |slot: &mut usize| unsafe {
            DeferredEventScope::new_pinned(
                |dst| {
                    *slot = dst;
                    *(dst as *mut u64) = 0x0165_0000_cafe_babe;
                    *((dst + 0x10) as *mut usize) = dst;
                    *((dst + 0x18) as *mut usize) = dst;
                    *((dst + 0x20) as *mut usize) = dst;
                },
                record_scope_destroy,
            )
        };

        let (mut s1_init, mut s2_init, mut s3_init, mut s4_init) = (0, 0, 0, 0);
        let s1 = make_scope(&mut s1_init);
        let s2 = make_scope(&mut s2_init);
        let s3 = make_scope(&mut s3_init);
        let s4 = make_scope(&mut s4_init);

        let log = DeferredLog::new();
        assert!(!log.has_open_events());
        log.push(Deferred::ShowEvent { idler: 0x100, event: 2, scope: s1, pending_id: 10, opens_window: false });
        assert!(!log.has_open_events(), "hidden event window must not pause advance");
        log.push(Deferred::ShowEvent { idler: 0x100, event: 4, scope: s3, pending_id: 0, opens_window: true });
        assert!(!log.has_open_events(), "zero-option event (pending_id 0) must not pause advance");
        log.push(Deferred::ShowEvent { idler: 0x100, event: 3, scope: s2, pending_id: 11, opens_window: true });
        assert!(log.has_open_events(), "open event window with pending_id must signal pending question");
        // Stale idler (or idler != interface) is dropped without replay.
        log.push(Deferred::ShowEvent { idler: 0x999, event: 5, scope: s4, pending_id: 12, opens_window: true });

        let mut target = FakeReplay::new(LiveTargets { idler: 0x100, interface: 0x100, map: 0x200 });
        log.replay(&mut target);
        assert!(!log.has_open_events());
        assert_eq!(target.replayed, ["event:10", "event:0", "event:11"]);

        let drops = SCOPE_DROP_LOG.lock().unwrap_or_else(|e| e.into_inner()).clone();
        assert_eq!(drops, vec![s1_init, s3_init, s2_init, s4_init]);
    }
}
