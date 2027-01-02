//! The simulation thread executes ordered inputs, days and local saves.
//! The GUI processes input and prepares frames from immutable publications.
//! The drawing thread executes the recorded device commands.
mod actions;
pub(crate) use actions::event_retirement_point;
mod alerts;
mod ambient;
mod animations;
mod arrows;
mod audio;
mod borders;
mod camera_sync;
pub(crate) use camera_sync::has_pending_orders as has_pending_camera_orders;
pub use camera_sync::{staged_camera, submit_camera_order};
#[cfg(feature = "dev")]
mod camera_test;
#[cfg(feature = "dev")]
pub use camera_test::{camera_tour, CameraStop};
#[cfg(feature = "dev")]
mod display_test;
#[cfg(feature = "dev")]
mod gui_test;
#[cfg(feature = "dev")]
pub use gui_test::{gui_tour, GuiStop};
mod canals;
mod colors;
mod console;
mod cursor;
pub use console::{needs_main_thread as console_command_needs_main_thread, WINDOW as CONSOLE_WINDOW};
mod flags;
mod glyphs;
mod gui;
mod gui_queue;
mod icons;
mod idler_gui;
pub mod interaction;
mod map;
mod map_dirty;
pub use map_dirty::displayed_map_mode;
mod meshes;
mod minimap;
mod names;
mod pacing;
mod panel_goto;
mod panel_host;
#[cfg(test)]
mod panel_tests;
pub mod panels;
mod parallel;
mod particles;
mod prepare;
pub mod publication;
pub mod resources;
mod routes;
mod scene;
mod schedule;
mod sim_loop;
pub use sim_loop::{defer_untracked_local_post, intercept_perform_action, on_country_in_view_changed, ready_for_untracked_session_post};
mod slides;
mod snapshot;
use snapshot::producing_layers;
mod staged;
mod stats;
mod straits;
mod textures;
mod tooltip;
mod vegetation;
mod weather;
mod world;

mod autosave;
use autosave::*;
mod crossings;
pub use crossings::*;
mod diagnostics;
pub(super) use diagnostics::*;
mod events;
use events::*;
mod frame;
pub use frame::*;
mod handoff;
pub use handoff::*;
mod holds;
pub use holds::*;
mod lifecycle;
pub use lifecycle::*;
mod wait;
pub use wait::*;

pub use alerts::AlertTooltips;
pub use icons::{begin_map_icons, retire_map_icon};
pub use staged::{input_active, SceneInput};
pub use tooltip::{
    display_tooltip, finish_tooltip, reject_nested_tooltip, retain_tooltip, tooltip_button_destroyed, tooltip_supplied, TooltipContent, TooltipRequest,
};

use crate::d3d9::{stream, uploads::vertices};
use eu4_harmony_core_base::{called_by_game, current_thread_role, ThreadRole};
use eu4_harmony_core_native::objects::{
    campaign::functions::{CLOSE_PANELS, OPEN_VIEW, TOGGLE_VIEW},
    Renderer,
};
use eu4_harmony_core_native::{
    hooks::Call,
    memory::Memory,
    objects::{
        gui::{
            classes::EDIT_BOX_LISTENER,
            events::NEXT as EVENT_NEXT,
            functions::SETUP_RENDER_STATE,
            globals::{MANAGER as GUI_MANAGER, OTHER_CAMERA, SCALE as GRAPHICS_GLOBAL},
        },
        GuiEditBox,
    },
    probes::{self, Boundary},
};
const ALLOWS_WHEEL: usize = eu4_harmony_core_native::objects::gui::GuiElement::ALLOWS_WHEEL;
use eu4_harmony_core_native::objects::{GuiManager, GuiScene};
const EVENT_SUBTYPE: usize = eu4_harmony_core_native::objects::gui::MouseInput::BUTTON;
const EVENT_KIND: usize = eu4_harmony_core_native::objects::gui::MouseInput::DEVICE;
use eu4_harmony_core_native::objects::{
    campaign::{
        classes::MAP_MANAGER,
        functions::{
            DO_AUTOSAVE as DO_AUTOSAVE_RVA, DO_AUTOSAVE_BYTES, IN_GAME_INPUT, IN_GAME_INPUT_BYTES, IS_PAUSED as PAUSE_QUERY, MAP_MANAGER_FRAME as INGAME_FRAME,
        },
        globals::{RANDOM_FORBIDDEN, WORLD},
    },
    Application, GameSession, InGameIdler, World,
};
use eu4_harmony_core_native::points::{Function, GameFunction, Point};
use eu4_harmony_core_native::speed_up::SpeedUp;
use pacing::{DeadlineWake, FrameRateConfig, MsgWakeMode};
use schedule::{AutosaveCheckAction, FrameHost, GuiCameraState, QuiesceMode, Scheduler};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use world::{Executor, Session};

pub const SPEED_UP: SpeedUp = SpeedUp::new("drawing-thread", "frames", super::drawing_points, false);

/// `CInGameIdler` (`MAP_MANAGER`) vtable slot `+0x20` (`INGAME_FRAME`).
const INGAME_FRAME_SLOT: usize = 0x20;
type InGameFrame = unsafe extern "C" fn(usize, u8);
static ORIGINAL_INGAME_FRAME: AtomicUsize = AtomicUsize::new(0);

const TIME_STEP: GameFunction<2> = GameFunction::at(0x757ad0);
type TimeStep = unsafe extern "C" fn(usize, f32);

/// `CSession::Update` (`0x14ca360`): drains and executes queued session
/// commands, including `DailyTick` -> `CWorld::DailyUpdate`.
const SESSION_UPDATE: GameFunction<1> = GameFunction::at(0x14ca360);
type SessionUpdate = unsafe extern "C" fn(usize) -> u8;

/// Engine helper (`0x171e7e0`) that registers the calling thread as `"Main Thread"`
/// (`entry+0x20 = 1`) in the lock-free thread registry `0x23268b0`.
const REGISTER_MAIN_THREAD: usize = 0x171e7e0;

/// Session command callback wired by `0x20f810` around `0x14ca360`.
const SESSION_COMMAND_CALLBACK: usize = 0x74c170;
const SESSION_CALLBACK_CTX: usize = 0x830;
const SESSION_CALLBACK_FN: usize = 0x838;
const SESSION_HANDLER: usize = 0x58;
use eu4_harmony_core_world::commands::LOCAL_HANDLER_VTABLE;
const IDLER_FRAME_INTERVAL: usize = 0x310;
const IDLER_INPUT_ENABLED: usize = 0x1607;

/// `CInGameIdler::CheckAutoSave` (`0x826bc0`), called at `0x8152e5` inside
/// `CInGameIdler::Update`: shows `"AUTOSAVING"` for one frame (`idler+0x59c`)
/// and then tail-calls `DO_AUTOSAVE` (`0x5cbb00`).
const AUTOSAVE_CHECK: usize = 0x826bc0;
type AutoSaveCheck = unsafe extern "C" fn(usize);
static ORIGINAL_AUTOSAVE_CHECK: Function<AutoSaveCheck> = Function::new();
const DO_AUTOSAVE: GameFunction<0> = GameFunction::at(DO_AUTOSAVE_RVA);
const SESSION_ACTIVE_A: usize = 0x54;
const SESSION_ACTIVE_B: usize = 0x55;
const IDLER_AUTOSAVE_REQUESTED: usize = 0x588;
const IDLER_AUTOSAVE_SHOWING: usize = 0x59c;
const SETTINGS_CLOUD_AUTOSAVE: usize = 0x289;

/// Predicate tested against each live, visible GUI owner returned by a live
/// scene hit-list query.
pub type GuiOwnerPredicate = fn(&Memory, usize) -> bool;

/// Read-only live GUI hit-test callback wired by `app` into `drawing`.
pub type HitListAnyOwnerAt = fn(&Memory, super::input::GameCursor, GuiOwnerPredicate) -> eu4_harmony_core_base::Result<bool>;

/// One native autosave with its extension data, ready for either thread.
pub type Autosave = Box<dyn FnOnce() + Send>;

/// External callbacks wired once by `app` into the `drawing` coordinator.
pub struct DrawingHooks {
    pub map_markers_before: fn(),
    pub map_markers_after: fn(),
    pub needs_main_safe_point: fn() -> bool,
    pub needs_sim_safe_point: fn() -> bool,
    pub sim_safe_point: fn(),
    pub reconcile_extensions: fn(&Memory) -> bool,
    pub poll_display_outside: fn(),
    pub close_extension_panels: fn(),
    pub refresh_army_panel: fn(&Memory, usize),
    pub set_selected_army_id: fn(Option<u64>),
    pub army_panel_extensions_ready: fn(Option<u64>, bool) -> bool,
    /// Submit a diplomatic redraw once the outermost participant batch has
    /// flushed its simulation changes. The world and generation are identities.
    pub after_participants: fn(World, u64, fn(World, u64)),
    /// Process input with this scene's published values.
    pub interact: fn(&Memory, usize, &SceneInput) -> interaction::Progress,
    /// Remember the destination of native input still on a projected page.
    pub reserve_input: fn(&Memory, usize, bool) -> eu4_harmony_core_base::Result<()>,
    /// Verify it after navigation, immediately before native dispatch.
    pub recheck_input: fn(&Memory, usize) -> eu4_harmony_core_base::Result<()>,
    /// Whether a missing color can fall back without entering the game's logger.
    pub missing_color_is_silent: fn(u8) -> bool,
    /// Ask the extensions on the OS main thread before sealing the frame.
    pub prepare_autosave: fn(fn()) -> Autosave,
    /// Prepares GUI window ordering on the OS main thread while staging a
    /// prepared frame.
    pub prepare_scene: fn(&Memory) -> eu4_harmony_core_base::Result<()>,
    /// Refreshes GUI scene hit lists at `cursor` (`0x14e5e50` space) before a
    /// frame dispatches a pending mouse-wheel event when the cursor moved since
    /// the last prepared draw.
    pub prepare_scene_for_wheel: fn(&Memory, super::input::GameCursor) -> eu4_harmony_core_base::Result<()>,
    /// Returns the foremost live, visible GUI owner in the scene's prepared
    /// hit list, if any.
    pub hit_list_top_owner: fn(&Memory) -> eu4_harmony_core_base::Result<Option<usize>>,
    /// Evaluates live GUI hit-testing at `cursor` (`0x14e5e50` space) against
    /// the prepared `DRAW_LIST` without mutating scene state, returning whether
    /// any visible, live GUI owner under the cursor satisfies `matches`.
    pub hit_list_any_owner_at: HitListAnyOwnerAt,
    /// Resolves tooltip text owned directly by a spliced or extension GUI
    /// element (`Some(b"")` when explicitly suppressed), or `None` when native
    /// or snapshot hover owns the element.
    pub managed_tooltip: fn(usize) -> Option<Vec<u8>>,
}

static HOOKS: OnceLock<DrawingHooks> = OnceLock::new();

pub(crate) fn set_hooks(hooks: DrawingHooks) {
    let _ = HOOKS.set(hooks);
}

pub(crate) fn is_wired() -> bool {
    HOOKS.get().is_some()
}

pub(in crate::drawing) fn managed_tooltip(hit: usize) -> Option<Vec<u8>> {
    HOOKS.get().and_then(|h| (h.managed_tooltip)(hit))
}

fn prepare_scene_with(grow_font_pages: fn(), hooks: Option<&DrawingHooks>, m: &Memory) -> eu4_harmony_core_base::Result<()> {
    let Some(h) = hooks else {
        return Ok(());
    };
    grow_font_pages();
    (h.prepare_scene)(m)
}

/// Main-thread entry used by `drawing::staged` before staging a GUI scene:
/// grows font pages on the main thread, then prepares native window ordering.
fn prepare_scene(m: &Memory) -> eu4_harmony_core_base::Result<()> {
    prepare_scene_with(super::present::grow_font_pages, HOOKS.get(), m)
}

/// The in-game frame's call of its drawing: `mov rcx, r13; call 0x8183b0`,
/// `r13` the in-game idler.
const FRAME_DRAWS: usize = 0x815919;
const FRAME_DRAWN: usize = 0x815921;
/// The drawing, given the in-game idler.
const DRAWING: GameFunction<1> = GameFunction::at(0x8183b0);
/// In the drawing: `mov rax, [settings]`, where its first steps begin, and
/// where they end (`mov rcx, [r15 + 0x11f8]`).
const HEAD: usize = 0x8185e7;
const HEAD_GOES_ON: usize = 0x8185ee;
const HEAD_END: usize = 0x818661;
/// The application, session, and current idler.
use eu4_harmony_core_native::objects::application::globals::APP;
/// The settings' global, which the head's first instruction reads.
use eu4_harmony_core_native::objects::application::globals::SETTINGS;
const PDX_MAP: usize = 0x58;
const APP_QUITS: usize = 0x83;
const APP_FOCUS: usize = 0xb8;
const APP_PUMP_QUITS: usize = 0x2f8;
const APP_MINIMIZED: usize = 0x2f9;
const APP_SESSION: usize = Application::SESSION;
const CAMERA_RESET: usize = 0x531;
pub(super) const GRAPHICS_PRESENT_OK: usize = 0x530;
/// The console's debug country, whose values the debug text works out.
const DEBUG_COUNTRY: usize = 0x2340040;
/// First GUI scene pass walk gate (`0x14dd049`).
const GUI_WALK_GATE: usize = 0x14dd049;
const GUI_DRAW_LIST_CALL: usize = 0x14dd2b2;
/// The game's check for a frame inside a day (`0x769ea0`).
const FRAME_CHECK: usize = 0x769ea0;
type FrameCheck = unsafe extern "C" fn(usize, u8, usize, u32);
static ORIGINAL_FRAME_CHECK: Function<FrameCheck> = Function::new();
/// The camera's update (`0x109bee0`) and its frame-length load at `0x831192`
/// (`movss xmm0, [r14 + 0x1658]`) inside `CInGameIdler::HandleInput`.
const CAMERA_LENGTH: usize = 0x831192;
const CAMERA_LENGTH_TAKEN: usize = 0x83119b;
const CAMERA_UPDATE: GameFunction<5> = GameFunction::at(0x109bee0);

#[cfg(feature = "dev")]
replace_hook! {
    CAMERA_UPDATE_HOOK(_ctx) => {
        probes::thread_boundary(Boundary::SimCameraUpdate);
        Replace::Original
    }
}
const IDLER_FRAME_LENGTH: usize = 0x1658;
use eu4_harmony_core_panels::layout::IDLER_MAP;
const MAP_LENGTH: usize = 0x8188f4;
const MAP_LENGTH_TAKEN: usize = 0x8188fd;
const IDLER_CAMERA_A: usize = 0x68;
const IDLER_CAMERA_B: usize = 0x60;
const IDLER_HOLDS_CAMERA_2: usize = 0x3b0;

#[cfg(feature = "dev")]
pub fn main_draw_point(before: fn(&mut Call)) -> Point {
    Point::observe(DRAWING, "48 8b c4 48 89 58 08 55 56 57 41 54 41 55 41 56 41 57", "performance: main-thread drawing", 1, Some(before), None)
}

/// Dependency points required by [`on_app_frame_after`] and
/// [`live_single_player_session`], installed unconditionally via [`super::present`]
/// even when the `drawing-thread` speed-up is routed to the game path.
pub(super) fn frame_pacing_points() -> Vec<Point> {
    vec![
        Point::keep(0x14c2600, "48 8d 77 40", "the application's current idler slot").uses(&[Application::CURRENT_IDLER]),
        Point::keep(0x769fb7, "48 8b 87 70 03 00 00 48 8b 48 58", "session command handler pointer").uses(&[APP_SESSION, SESSION_HANDLER]),
        Point::keep(0x14c2692, "80 bf f9 02 00 00 00 74 18", "the frame's minimized check").uses(&[APP_MINIMIZED]),
        Point::keep(0x14c2dd0, "44 38 b6 f8 02 00 00 75 48", "the run's loop, the pump's quit").uses(&[APP_PUMP_QUITS]),
        Point::keep(0x14c2e18, "44 38 b6 83 00 00 00 74 af", "the run's loop, the quit").uses(&[APP_QUITS]),
    ]
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1560c50, "48 89 5c 24 10 56 48 83 ec 40 4c 8b", "step input devices"),
        Point::keep(0x831297, "48 8b 05 4a 82 b1 01 f3 41 0f 10 8e 10 03 00 00 48 8b 48 20 e8 a0 f9 d2 00", "input device collection and elapsed seconds").uses(&[eu4_harmony_core_native::objects::gui::globals::INPUT]),
        Point::method(MAP_MANAGER, INGAME_FRAME_SLOT, INGAME_FRAME, "in-game idler frame")
            .redirected(ingame_frame_hook as *const () as usize, &ORIGINAL_INGAME_FRAME),
        Point::keep(TIME_STEP, "40 55 48 83 ec 50 80 b9 10 1e 00 00 00", "advance the frame time and post a day"),
        Point::keep(SESSION_UPDATE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "session update"),
        Point::observe(IN_GAME_INPUT, IN_GAME_INPUT_BYTES, "verify projected input before native dispatch", 1, Some(recheck_input), Some(panels::dialogs::input::end_native_input)),
        Point::keep(0x813fae, "49 8b 8d 30 03 00 00 e8 56 b8 9f ff", "the in-game frame updates its own application's session")
            .uses(&[InGameIdler::APPLICATION]),
        Point::mid_hook(0x20f86b, "48 8b 8f 70 03 00 00", "load the session for the frame update", &FRAME_SESSION).uses(&[APP_SESSION]),
        Point::keep(0x20f872, "e8 e9 aa 2b 01", "update the session once this frame"),
        Point::keep(0x20f877, "48 83 3d f9 05 13 02 00", "check the world before clearing the session callback").uses(&[WORLD]),
        Point::replace(
            FRAME_CHECK,
            "48 8b c4 48 89 58 10 4c 89 40 18 55 56 57 41 54",
            "the check for a frame inside a day",
            frame_check_hook as FrameCheck,
            &ORIGINAL_FRAME_CHECK,
        ),
        Point::keep(REGISTER_MAIN_THREAD, "40 53 48 83 ec 20 48 8d 54 24 30 c6 05 12 83 d3", "register thread as main thread in engine registry"),
        Point::keep(
            0x20f847,
            "48 89 88 30 08 00 00 48 8d 0d 1b c9 53 00 eb 0d 48 c7 80 30 08 00 00 00 00 00 00 33 c9 48 89 88 38 08 00 00",
            "session command callback setup",
        )
        .uses(&[SESSION_CALLBACK_CTX, SESSION_COMMAND_CALLBACK, SESSION_CALLBACK_FN]),
        Point::mid_hook(
            0x815306,
            "f3 41 0f 10 8d 10 03 00 00 49 8b cf e8 b9 27 f4 ff",
            "wait for ordered inputs before the in-game time step",
            &BEFORE_TIME_STEP_HOOK,
        )
        .uses(&[IDLER_FRAME_INTERVAL]),
        Point::keep(0x815317, "49 8b 9d 68 05 00 00", "load frame state after time step"),
        Point::keep(0x81501b, "41 80 bd 07 16 00 00 00", "in-game input enabled after drawing").uses(&[IDLER_INPUT_ENABLED]),
        Point::keep(0x109e7a1, "8b 43 50 85 c0 75 3d 8b 43 18 83 f8 04", "camera input event kind and wheel subtype").uses(&[EVENT_KIND, EVENT_SUBTYPE]),
        Point::keep(
            0x109e7e5,
            "83 f8 01 75 54 8b 03 85 c0 74 4e 83 7b 08 ff 74 48 3d 52 00 00 40",
            "camera input keyboard event arrow-key check",
        ),
        Point::keep(0x10a87f0, "83 7b 50 00 0f 85 fc 00 00 00 83 7b 14 01", "mouse-motion event kind and action check").uses(&[EVENT_KIND, EVENT_ACTION]),
        Point::keep(
            0x109e867,
            "f6 41 54 01 74 41 80 7f 14 00 74 06 c6 41 68 01 eb 35 48 8b 41 58 48 85 c0 74 04 48 89 58 60 48 85 db 74 04 48 89 43 58 48 3b 0f 75 03 48 89 1f 48 3b 4f 08 75 04 48 89 47 08 ba 70 00 00 00 e8 45 ac 69 00 ff 4f 10",
            "idler event list unlink, iterating guard, pending-delete flag, node size, and count decrement",
        )
        .uses(&[EVENT_HANDLED, EVENT_LIST_ITERATING, EVENT_PENDING_DELETE, EVENT_PREV, EVENT_NEXT, EVENT_LIST_TAIL, EVENT_NODE_SIZE, EVENT_LIST_COUNT]),
        // In the SDL mouse-motion branch (`rbp = rsp + 0x100`), `[rsp+0x50]` is
        // the stack-built `SInputEvent` passed to the idler queue:
        // `[rsp+0x3c..0x4c]` loads `(x, y, xrel, yrel)` from SDL, `[rsp+0x7c]`
        // stores `yrel` (`+0x2c`), `[rsp+0x74]` stores `(y, xrel)` (`+0x24`,
        // `+0x28`), `[rbp-0x60]` zeroes `kind` (`+0x50`), and `[rbp-0x5c]`
        // zeroes `u16 handled` (`+0x54`).
        Point::keep(
            0x156a389,
            "48 8b 45 78 48 89 44 24 3c 48 8b 45 f8 48 89 44 24 44 8b 44 24 48 89 44 24 7c",
            "SDL mouse-motion x/y/xrel/yrel load and yrel store at event+0x2c",
        ),
        Point::keep(
            0x156a3b1,
            "f2 0f 10 4c 24 40 48 8d 54 24 50 49 8b 06 0f 57 c0 f3 0f 7f 44 24 50 49 8b ce c6 44 24 60 00 0f 10 44 24 30 4c 89 65 80 f2 0f 11 4c 24 74 0f 11 44 24 64 44 89 65 98 66 0f 6f 05 10 77 85 00 f3 0f 7f 45 88 44 89 65 a0 66 44 89 65 a4 c6 45 a6 00",
            "SDL mouse-motion xrel/action/button stores and zeroing of kind and u16 handled",
        ),
        Point::keep(0x109ebf6, "48 8b 05 f3 a8 2a 01 48 8b 88 30 01 00 00 48 85 c9 74 0b 38 91 8a 00 00 00", "hovered GUI element wheel guard")
            .uses(&[GUI_MANAGER, GUI_HOVERED, ALLOWS_WHEEL]),
        Point::replace(
            AUTOSAVE_CHECK,
            "48 8b 81 30 03 00 00 48 8b 90 70 03 00 00 80 7a 54 00 75 15 80 7a 55 00",
            "in-game autosave check",
            autosave_check_hook as AutoSaveCheck,
            &ORIGINAL_AUTOSAVE_CHECK,
        )
        .uses(&[InGameIdler::APPLICATION, APP_SESSION, SESSION_ACTIVE_A, SESSION_ACTIVE_B]),
        Point::keep(
            0x826be9,
            "80 b9 88 05 00 00 00 74 24 80 b9 9c 05 00 00 00 75 08 c6 81 9c 05 00 00 01 c3 c6 81 88 05 00 00 00 c6 81 9c 05 00 00 00 e9 ea 4e da ff c3",
            "in-game autosave flags and tail-call",
        )
        .uses(&[IDLER_AUTOSAVE_REQUESTED, IDLER_AUTOSAVE_SHOWING]),
        Point::keep(DO_AUTOSAVE, DO_AUTOSAVE_BYTES, "autosave runner"),
        Point::keep(0x5cbb4c, "48 8b 05 95 02 e6 01 44 38 b0 89 02 00 00 74 24", "autosave cloud setting check")
            .uses(&[SETTINGS, SETTINGS_CLOUD_AUTOSAVE]),
        Point::mid_hook(FRAME_DRAWS, "49 8b cd e8 8f 2a 00 00", "the in-game frame calls its drawing", &FRAME_DRAWS_HOOK),
        Point::keep(DRAWING, "48 8b c4 48 89 58 08 55 56 57 41 54 41 55 41 56 41 57", "the in-game frame's drawing"),
        Point::keep(
            0x14ddc40,
            "40 53 48 83 ec 20 80 b9 30 05 00 00 00 48 8b d9 74 16 48 8b 05 a7 36 af 00 48 8b 89 88 00 00 00 ff d0 88 83 30 05 00 00 48 83 c4 20 5b c3",
            "the map's Present wrapper returns immediately after Present",
        ),
        Point::keep(
            0x81aa86,
            "49 8b 8f c0 11 00 00 e8 ae 31 cc 00 66 41 c7 87 08 16 00 00 00 00 49 8b 8f f8 11 00 00 48 8b 01 ff 50 28 0f 57 c9 f2 0f 5a c8 f3 0f 11 0d 48 e4 c3 01",
            "the in-game drawing's post-Present tail touches only drawing-private timing state",
        ),
        Point::keep(0x8187a3, "c6 85 08 03 00 00 00", "map pass starts incomplete"),
        Point::keep(0x814df5, "49 8b 85 c0 11 00 00 80 b8 31 05 00 00 00 74 3b 49 8b 7d 60", "Camera controller reset after graphics initialization").uses(&[IDLER_MAP, CAMERA_RESET, IDLER_CAMERA_B]),
        Point::keep(0x814e2b, "49 8b 8d 00 12 00 00 41 0f b6 85 06 16 00 00 88 81 58 07 00 00", "Restore the camera lock").uses(&[InGameIdler::CAMERA, InGameIdler::CAMERA_LOCKED, eu4_harmony_core_native::objects::Camera::LOCKED]),
        Point::keep(0x8187b6, "80 b9 30 05 00 00 00 74 0a b3 01 88 9d 10 03 00 00 eb 11 32 db 88 9d 10 03 00 00 48 85 c9 0f 84 25 03 00 00 e8 71 68 cc 00 84 c0 0f 84 18 03 00 00", "save the map flag before testing the device").uses(&[GRAPHICS_PRESENT_OK]),
        Point::mid_hook(0x8187e7, "84 db 0f 84 10 03 00 00", "map pass after the device check", &MAP_ENABLED),
        Point::keep(MAP_ON, "49 8b 87 c0 11 00 00", "start the map pass").uses(&[IDLER_MAP]),
        Point::keep(0x818af8, "c6 85 08 03 00 00 01", "map pass complete"),
        Point::keep(0x81a939, "0f b6 b5 08 03 00 00 40 84 f6 0f 84 10 01 00 00", "load map pass completion for Present"),
        Point::keep(0x81aa78, "40 84 f6 75 09 40 38 b5 10 03 00 00 75 0c", "skip Present on an incomplete enabled map pass"),
        Point::mid_hook(HEAD, "48 8b 05 fa 37 c1 01", "the drawing's first steps", &HEAD_HOOK).uses(&[SETTINGS]),
        Point::keep(HEAD_END, "49 8b 8f f8 11 00 00", "where the drawing's first steps end"),
        Point::keep(MAP_OFF, "48 8b 0d 3a 75 b2 01", "the debug text's country").uses(&[DEBUG_COUNTRY]),
        Point::mid_hook(CAMERA_LENGTH, "f3 41 0f 10 86 58 16 00 00", "the frame's length the camera's update is given", &CAMERA_LENGTH_HOOK)
            .uses(&[IDLER_FRAME_LENGTH]),
        Point::keep(CAMERA_LENGTH_TAKEN, "f3 0f 11 44 24 20", "the camera's update's frame length stored"),
        Point::mid_hook(MAP_LENGTH, "f3 41 0f 10 9f 58 16 00 00", "the frame's length the 3D map is given", &MAP_LENGTH_HOOK).uses(&[IDLER_FRAME_LENGTH]),
        Point::keep(MAP_LENGTH_TAKEN, "4d 8b 87 00 12 00 00", "the camera the 3D map is given"),
        #[cfg(feature = "dev")]
        Point::replace_hook(CAMERA_UPDATE, "48 89 5c 24 08 57 48 83 ec 70 33 ff 0f 29 74 24 60", "the camera's update", &CAMERA_UPDATE_HOOK),
        #[cfg(not(feature = "dev"))]
        Point::keep(CAMERA_UPDATE, "48 89 5c 24 08 57 48 83 ec 70", "the camera's update"),
        Point::keep(0x831137, "49 8b 8e 80 1b 00 00 80 79 18 00", "map selection holds the camera").uses(&[InGameIdler::SELECTION, InGameIdler::SELECTION_ACTIVE]),
        Point::keep(0x831144, "49 8b 86 b0 03 00 00 80 b8 c8 00 00 00 00", "what holds the camera, second").uses(&[IDLER_HOLDS_CAMERA_2]),
        Point::keep(0x831154, "80 3d f4 ed b0 01 00", "the other camera's switch").uses(&[OTHER_CAMERA]),
        Point::keep(
            0x14c26b3,
            "48 8b 0d fe 6d e8 00 b0 01 0f 29 7c 24 50 48 85 c9 74 07 0f b6 81 30 05 00 00",
            "the frame's Present status check",
        )
        .uses(&[GRAPHICS_GLOBAL, GRAPHICS_PRESENT_OK]),
        Point::mid_hook(IDLER_SWITCH, "48 8d 5f 78 48 3b de", "the application switches its idler", &IDLER_SWITCH_HOOK),
        Point::keep(IDLER_SWITCH_GOES_ON, "74 19 48 8b 06", "the idler switch goes on"),
        Point::keep(SETUP_RENDER_STATE, "48 89 5c 24 08 57 48 83 ec 20 48 8b f9 48 8d 91 bc 25 03 00", "GUI render state setup"),
        Point::mid_hook(GUI_WALK_GATE, "49 8b ce e8 3f ff ff ff", "the first GUI scene's list walk gate", &GUI_WALK_GATE_HOOK),
        Point::keep(GUI_DRAW_LIST_CALL, "48 8b d7 49 8b ce", "the first GUI scene's prepared list drawn"),
    ]
    .into_iter()
    .chain(prepare::points())
    .chain(arrows::points())
    .chain(borders::points())
    .chain(colors::points())
    .chain(textures::points())
    .chain(canals::points())
    .chain(map::points())
    .chain(meshes::points())
    .chain(ambient::points())
    .chain(scene::points())
    .chain(particles::points())
    .chain(routes::points())
    .chain(minimap::points())
    .chain(names::points())
    .chain(glyphs::points())
    .chain(gui::points())
    .chain(straits::points())
    .chain(vegetation::points())
    .chain(weather::points())
    .chain([
        Point::observe(TOGGLE_VIEW, "48 89 5c 24 08 48 89 6c 24 10", "toggle the country view", 1, Some(notify_panel_change), None),
        Point::observe(
            Renderer::SCENE_BEGINS,
            "48 89 5c 24 08 57 48 83 ec 20 48 8b f9",
            "the renderer begins a scene",
            1,
            Some(scene_begins),
            Some(scene_began),
        ),
        Point::observe(
            Renderer::SCENE_ENDS,
            "48 83 ec 28 48 8b 49 08 48 8b 01 ff 90 50 01 00",
            "the renderer ends a scene",
            1,
            None,
            Some(scene_ended),
        ),
    ])
    .chain(parallel::points())
    .chain(map_dirty::points())
    .chain(scene::FloatingMapTextQueue::points())
    .chain(gui_queue::points())
    .chain(flags::points())
    .chain(sim_loop::points())
    .chain(publication::points())
    .chain(actions::points())
    .chain(console::points())
    .chain(cursor::points())
    .chain(interaction::map_points())
    .chain(eu4_harmony_core_panels::points())
    .chain(alerts::points())
    .chain(resources::points())
    .chain(tooltip::points())
    .chain(icons::points())
    .chain(idler_gui::points())
    .chain(slides::points())
    .chain(animations::points())
    .chain(audio::points())
    .chain(staged::points())
    .collect()
}

const IDLER_SWITCH: usize = 0x14c2839;
const IDLER_SWITCH_GOES_ON: usize = 0x14c2840;

mid_hook! {
    IDLER_SWITCH_HOOK(ctx) -> Done = IDLER_SWITCH_GOES_ON => {
        idler_switches();
        let rbx = ctx.rdi.wrapping_add(0x78);
        ctx.rbx = rbx;
        ctx.set_zf(rbx == ctx.rsi);
        Exit::Done
    }
}

/// Thread ID currently executing a prepared `0x8183b0` draw
/// (either `main_thread()` or `0`). Checked by `HEAD_HOOK` and `MAP_LENGTH_HOOK`.
static PREPARED_DRAW_THREAD: AtomicU32 = AtomicU32::new(0);
/// Frame delta in seconds (`f32::to_bits()`) fed to `0x10a59a0` during
/// prepared draws.
static DRAWING_LENGTH: AtomicU32 = AtomicU32::new(0);
/// Non-zero while `CAMERA_LENGTH_HOOK` should replace `[r14 + 0x1658]` with
/// `CAMERA_LENGTH_VALUE` (wall-clock `dt` since the previous camera update).
static CAMERA_LENGTH_OVERRIDE: AtomicU32 = AtomicU32::new(0);
/// Wall-clock delta in seconds (`f32::to_bits()`) fed to `0x109bee0` on native
/// frames so camera pan and zoom follow wall-clock time.
static CAMERA_LENGTH_VALUE: AtomicU32 = AtomicU32::new(0);
/// Set by `CAMERA_LENGTH_HOOK` whenever `CInGameIdler::HandleInput` actually
/// reaches `0x831192` (`CAMERA_UPDATE`); if false when `FrameDtGuards` drops
/// (e.g. unfocused window or modal blocking the camera), `CAMERA_CLOCK` resets
/// instead of crediting phantom unpresented `dt`.
static CAMERA_LENGTH_CONSUMED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Coordinates main-thread frames, GUI camera routing,
    /// pacing policy, and re-entrant hook state.
    static TURN: Scheduler = Scheduler::new(Instant::now());
    /// Tracks main-thread frame-time delta and periodic log counters.
    static MAIN_LOOP: RefCell<MainLoopState> = RefCell::new(MainLoopState::new());
}

struct MainLoopState {
    last_frame: Instant,
    logged: Instant,
    last_gui_drawn: u64,
    last_native_drawn: u64,
    frame_times: stats::FrameTimeStats,
}

impl MainLoopState {
    fn new() -> Self {
        let now = Instant::now();
        Self { last_frame: now, logged: now, last_gui_drawn: 0, last_native_drawn: 0, frame_times: stats::FrameTimeStats::new() }
    }
}

pub(super) fn take_main_draw_dt(now: Instant) -> f32 {
    MAIN_LOOP.with(|s| {
        let mut s = s.borrow_mut();
        let dt = now.saturating_duration_since(s.last_frame).as_secs_f32().min(0.1);
        s.last_frame = now;
        dt
    })
}

mid_hook! {
    GUI_WALK_GATE_HOOK(ctx) -> Walk = GuiScene::FIRST_SCENE_WALK_START, Draw = GUI_DRAW_LIST_CALL => {
        let setup: unsafe extern "C" fn(usize) =
            unsafe { std::mem::transmute(eu4_harmony_core_native::hooked_memory().at(SETUP_RENDER_STATE.rva())) };
        ctx.rcx = ctx.r14;
        unsafe { setup(ctx.r14) };
        if let Some(scene) = GuiScene::from_addr(ctx.r14) {
            if reuse_gui_lists(scene) {
                ctx.rdi = scene.draw_list().addr();
                return Exit::Draw;
            }
        }
        Exit::Walk
    }
}

fn reuse_gui_lists(scene: GuiScene) -> bool {
    if !is_prepared_draw() {
        return false;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let other_camera = m.u8(m.at(OTHER_CAMERA)).is_ok_and(|b| b != 0);
    staged::can_reuse_gui_lists(scene.addr(), other_camera)
}

mid_hook! {
    CAMERA_LENGTH_HOOK(ctx) -> Done = CAMERA_LENGTH_TAKEN => {
        CAMERA_LENGTH_CONSUMED.store(true, Ordering::Relaxed);
        let bits = if CAMERA_LENGTH_OVERRIDE.load(Ordering::Relaxed) != 0 {
            CAMERA_LENGTH_VALUE.load(Ordering::Relaxed)
        } else {
            unsafe { *((ctx.r14 + IDLER_FRAME_LENGTH) as *const u32) }
        };
        ctx.set_xmm_f32(0, f32::from_bits(bits));
        Exit::Done
    }
}

mid_hook! {
    MAP_LENGTH_HOOK(ctx) -> Done = MAP_LENGTH_TAKEN => {
        let bits = if is_prepared_draw() {
            DRAWING_LENGTH.load(Ordering::Relaxed)
        } else {
            unsafe { *((ctx.r15 + IDLER_FRAME_LENGTH) as *const u32) }
        };
        ctx.set_xmm_f32(3, f32::from_bits(bits));
        Exit::Done
    }
}

mid_hook! {
    FRAME_DRAWS_HOOK(ctx) -> Done = FRAME_DRAWN => {
        frame_draws(ctx.r13);
        Exit::Done
    }
}

const MAP_ON: usize = 0x8187ef;
const MAP_OFF: usize = 0x818aff;

// A failed inline retry must still allow the device check. Keep the saved
// enabled byte set and the completion byte clear so the tail skips Present.
mid_hook! {
    MAP_ENABLED(ctx) -> Enabled = MAP_ON, Disabled = MAP_OFF => {
        let enabled = ctx.rbx as u8 != 0;
        if enabled && (is_prepared_draw() || snapshot::ready_for_native_pass()) {
            Exit::Enabled
        } else {
            Exit::Disabled
        }
    }
}

mid_hook! {
    HEAD_HOOK(ctx) -> GoesOn = HEAD_GOES_ON, End = HEAD_END => {
        if staged::completed(prepare::Completed::Colors) {
            return Exit::End;
        }
        ctx.rax = unsafe { *(eu4_harmony_core_native::hooked_memory().at(SETTINGS) as *const usize) };
        Exit::GoesOn
    }
}

static SIM_IN_JOB: AtomicBool = AtomicBool::new(false);

#[cfg(all(test, feature = "dev"))]
pub(super) fn set_sim_in_job_for_test(active: bool) {
    SIM_IN_JOB.store(active, Ordering::Release);
}
static WORLD_EXECUTOR: Executor = Executor::new();
static CURRENT_SESSION_NUMBER: AtomicU64 = AtomicU64::new(1);

#[cfg(any(feature = "dev", test))]
pub fn install_queue_hold(dir: std::path::PathBuf) {
    panels::set_test_hold_events_file(dir.join("hold_events"));
    WORLD_EXECUTOR.set_test_hold_inputs_file(Some(dir.join("hold_inputs")));
}

static PACING: FrameRateConfig = FrameRateConfig::new();

fn drawing_on() -> bool {
    PACING.is_running()
}

fn on_main() -> bool {
    eu4_harmony_core_base::is_main_thread()
}

#[inline]
fn on_main_or_test_gui() -> bool {
    on_main() || (cfg!(test) && panels::on_gui_thread())
}

fn on_sim() -> bool {
    eu4_harmony_core_base::is_sim_thread()
}

/// Whether drawing is active and the current thread is the simulation thread
/// or one of its parallel workers during a simulation job.
///
/// Main-thread parallel workers (`ThreadRole::MainParallelWorker`) and
/// unrelated asynchronous background threads (`ThreadRole::Background`) return
/// `false`.
fn on_sim_work() -> bool {
    drawing_on() && eu4_harmony_core_base::current_thread_role().in_simulation_domain() && SIM_IN_JOB.load(Ordering::Acquire)
}

/// Inline growth is safe only outside a scene and a prepared draw pass.
pub fn can_grow_font_page_inline() -> bool {
    !is_prepared_draw() && !in_main_scene()
}

/// Whether the current thread is executing an already-prepared (`0x8183b0`)
/// draw pass with a pinned scene.
pub fn is_prepared_draw() -> bool {
    let tid = PREPARED_DRAW_THREAD.load(Ordering::Acquire);
    tid != 0 && tid == eu4_harmony_core_base::thread_id()
}

/// Whether a question is waiting for the GUI to open its window.
pub fn has_deferred_events() -> bool {
    gui_queue::events::waiting()
}

fn recording_icons() -> bool {
    TURN.with(Scheduler::should_stage_draw)
}

mid_hook! {
    FRAME_SESSION(ctx) -> Resume = 0x20f877 => {
        if on_main() && panels::uses_ordered_inputs() && WORLD_EXECUTOR.active_normal_lease_id().is_some() {
            return Exit::Resume;
        }
        let session = unsafe { *((ctx.rdi + APP_SESSION) as *const usize) };
        let already_ran = on_main() && TURN.with(|turn| turn.resume_session(session));
        if !already_ran {
            execute_session(&eu4_harmony_core_native::hooked_memory(), session);
        }
        Exit::Resume
    }
}

mid_hook! {
    BEFORE_TIME_STEP_HOOK(ctx) -> Resume = 0x815317 => {
        if on_main() && panels::uses_ordered_inputs() && WORLD_EXECUTOR.active_normal_lease_id().is_some() {
            return Exit::Resume;
        }
        let m = eu4_harmony_core_native::hooked_memory();
        let seconds = f32::from_bits(m.u32(ctx.r13 + IDLER_FRAME_INTERVAL).unwrap_or(0));

        with_session_execution(|| unsafe {
            let step: TimeStep = std::mem::transmute(m.at(TIME_STEP.rva()));
            step(ctx.r15, seconds);
        });
        Exit::Resume
    }
}

#[called_by_game]
unsafe extern "C" fn frame_check_hook(world: usize, flag: u8, third: usize, fourth: u32) {
    eu4_harmony_core_native::probes::frame_check_before();
    if on_sim() {
        eu4_harmony_core_native::probes::frame_check_after();
        return;
    }
    unsafe { ORIGINAL_FRAME_CHECK.get()(world, flag, third, fourth) };
    eu4_harmony_core_native::probes::frame_check_after();
}

#[cfg(feature = "dev")]
static DISABLE_SIM_OFFLOAD: AtomicBool = AtomicBool::new(false);

/// Disables offloading single-player `CSession::Update` to the simulation
/// thread so process-wide main-thread dev tools (`[crossings] enabled = true`)
/// can protect graphics code pages without racing concurrent GUI drawing while
/// still keeping `frame_check_hook` (`0x769ea0`) active for day stretches.
#[cfg(feature = "dev")]
pub fn set_disable_sim_offload(disabled: bool) {
    DISABLE_SIM_OFFLOAD.store(disabled, Ordering::Release);
}

fn simulation_offload_disabled() -> bool {
    #[cfg(feature = "dev")]
    {
        DISABLE_SIM_OFFLOAD.load(Ordering::Acquire)
    }
    #[cfg(not(feature = "dev"))]
    {
        false
    }
}

/// Also called by the extension window observers for opening a page by
/// index and closing the big panels. A page opened and closed within a
/// single interface pass can have changed even if both roots end up hidden.
pub fn notify_panel_change(call: &mut Call) {
    if !on_main() {
        if on_sim_work() {
            panels::invalidate_pages();
        }
        return;
    }
    let m = call.memory();
    if call.observed() == Some(m.at(OPEN_VIEW)) {
        panels::opened(call.arg(0), Some(call.arg(1) as u32 as usize));
    } else if call.observed() == Some(m.at(TOGGLE_VIEW)) {
        panels::opened(call.arg(0), None);
    }
}

pub use gui_queue::events::{open_questions, retire_question, unhosted_questions};
pub use gui_queue::offers::{retire_staged_offer, staged_offers};

#[cfg(feature = "dev")]
pub const fn drawing_rva() -> usize {
    DRAWING.rva()
}

#[cfg(feature = "dev")]
pub fn running_batch() -> Option<u64> {
    WORLD_EXECUTOR.running_batch()
}

#[cfg(feature = "dev")]
pub fn target_interval() -> Option<Duration> {
    PACING.target_interval()
}

fn direct1(m: &Memory, function: GameFunction<1>) -> unsafe extern "C" fn(usize) -> usize {
    unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(usize) -> usize>(m.at(function.rva())) }
}

#[cfg(test)]
mod tests;
