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
pub use console::{needs_main_thread as console_command_needs_main_thread, WINDOW as CONSOLE_WINDOW};
mod flags;
mod glyphs;
mod gui;
mod gui_queue;
mod icons;
pub mod interaction;
mod map;
mod map_dirty;
pub use map_dirty::displayed_map_mode;
mod meshes;
mod minimap;
mod names;
mod pacing;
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
const EVENT_LIST_TAIL: usize = 0x08;
const EVENT_LIST_COUNT: usize = 0x10;
const EVENT_LIST_ITERATING: usize = 0x14;
const EVENT_ACTION: usize = eu4_harmony_core_native::objects::gui::MouseInput::KIND;
const EVENT_XREL: usize = 0x28;
const EVENT_YREL: usize = 0x2c;
const EVENT_HANDLED: usize = 0x54;
const EVENT_PREV: usize = 0x58;
const EVENT_PENDING_DELETE: usize = 0x68;
const EVENT_NODE_SIZE: usize = 0x70;
const GUI_HOVERED: usize = 0x130;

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
}

static HOOKS: OnceLock<DrawingHooks> = OnceLock::new();

pub(crate) fn set_hooks(hooks: DrawingHooks) {
    let _ = HOOKS.set(hooks);
}

pub(crate) fn is_wired() -> bool {
    HOOKS.get().is_some()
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
const IDLER_MAP: usize = 0x11c0;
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
    .chain(panels::points())
    .chain(alerts::points())
    .chain(resources::points())
    .chain(tooltip::points())
    .chain(icons::points())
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

pub fn note_session_began(session: u64) {
    CURRENT_SESSION_NUMBER.store(session.max(1), Ordering::Release);
    if on_sim() {
        sim_loop::on_sim_session_began(&eu4_harmony_core_native::hooked_memory(), session);
    }
}
static PACING: FrameRateConfig = FrameRateConfig::new();

struct DrawingStats {
    gui_drawn: AtomicU64,
    frames_skipped: AtomicU64,
    native_drawn: AtomicU64,
    inline_drawn: AtomicU64,
    async_saves: AtomicU64,
}

impl DrawingStats {
    const fn new() -> Self {
        Self {
            gui_drawn: AtomicU64::new(0),
            frames_skipped: AtomicU64::new(0),
            native_drawn: AtomicU64::new(0),
            inline_drawn: AtomicU64::new(0),
            async_saves: AtomicU64::new(0),
        }
    }
}

static STATS: DrawingStats = DrawingStats::new();
static PRESENT_TIMING: stats::PresentTiming = stats::PresentTiming::new();

/// Records the wall-clock duration of one Direct3D 9 `Present`
/// call for the periodic `drawing:` log summary.
pub(super) fn record_present_duration(elapsed: Duration) {
    PRESENT_TIMING.record(elapsed);
}

/// Records the completion timestamp of one `Present` call into the
/// zero-allocation frame-interval histogram.
pub(super) fn note_main_present(now: Instant) {
    MAIN_LOOP.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            state.frame_times.note_present(now);
        }
    });
}

static IN_MULTIPLAYER_SESSION: AtomicBool = AtomicBool::new(false);

fn live_multiplayer_session_with(m: &Memory) -> bool {
    let Some(app) = m.ptr(m.at(APP)).ok().filter(|&a| a != 0) else { return false };
    let Some(idler) = m.ptr(app + Application::CURRENT_IDLER).ok().filter(|&i| i != 0) else { return false };
    if m.ptr(idler).ok() != Some(m.at(MAP_MANAGER)) {
        return false;
    }
    if m.u8(idler + InGameIdler::MULTIPLAYER).unwrap_or(0) != 0 {
        return true;
    }
    m.ptr(app + APP_SESSION)
        .ok()
        .filter(|&s| s != 0)
        .and_then(|s| m.ptr(s + SESSION_HANDLER).ok().filter(|&h| h != 0))
        .and_then(|h| m.ptr(h).ok())
        .is_some_and(|vtable| vtable != m.at(LOCAL_HANDLER_VTABLE))
}

fn in_multiplayer_session() -> bool {
    if WORLD_EXECUTOR.active_context().is_some() {
        return false;
    }
    IN_MULTIPLAYER_SESSION.load(Ordering::Acquire) || eu4_harmony_core_native::memory().is_some_and(live_multiplayer_session_with)
}

/// Resolves the live single-player `CInGameIdler` as soon as the application
/// installs it at `Application::CURRENT_IDLER` (`0x14c28a2`), including during
/// `CInGameIdler::RestoreDeviceObjects` (`0x81af10`) before frame 1 bootstraps
/// `WORLD_EXECUTOR`. Intentionally ignores `APP_MINIMIZED` so alt-tabbed loads
/// still run ordered single-player interface constructors, strictly excludes
/// the main menu (`CFrontend`) and multiplayer sessions, and never reads
/// `globals::WORLD` on the OS main thread.
fn live_single_player_idler_with(m: &Memory) -> Option<usize> {
    let app = m.ptr(m.at(APP)).ok().filter(|&a| a != 0)?;
    if [APP_QUITS, APP_PUMP_QUITS].iter().any(|&at| m.u8(app + at).ok() != Some(0)) {
        return None;
    }
    let idler = m.ptr(app + Application::CURRENT_IDLER).ok().filter(|&i| i != 0)?;
    if m.ptr(idler).ok()? != m.at(MAP_MANAGER) {
        return None;
    }
    if m.u8(idler + InGameIdler::MULTIPLAYER).ok()? != 0 || m.u8(idler + InGameIdler::RETURN).ok()? != 0 || m.u8(idler + InGameIdler::QUIT).ok()? != 0 {
        return None;
    }
    let session = m.ptr(app + APP_SESSION).ok().filter(|&s| s != 0)?;
    let handler = m.ptr(session + SESSION_HANDLER).ok().filter(|&h| h != 0)?;
    (m.ptr(handler).ok()? == m.at(LOCAL_HANDLER_VTABLE)).then_some(idler)
}

pub(super) fn live_single_player_idler() -> Option<usize> {
    if simulation_offload_disabled() {
        return None;
    }
    eu4_harmony_core_native::memory().and_then(live_single_player_idler_with)
}

fn drawing_on() -> bool {
    PACING.is_running()
}

fn on_main() -> bool {
    eu4_harmony_core_base::is_main_thread()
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

static SIM_SPAWNED: AtomicBool = AtomicBool::new(false);
static SIM_HANDLE: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
static STOPPED_ONCE: AtomicBool = AtomicBool::new(false);

/// Configures frame-rate pacing and starts the simulation thread the first time
/// the speed-up is enabled.
pub fn set(frame_rate_limit: eu4_harmony_core_base::settings::FrameRateLimit) {
    use eu4_harmony_core_base::settings::FrameRateLimit;
    let on = !eu4_harmony_core_native::speed_up::game_path(&SPEED_UP);
    let limit = match frame_rate_limit {
        FrameRateLimit::Hz(r) if !eu4_harmony_core_base::settings::FRAME_RATE_BOUNDS.contains(&r) => FrameRateLimit::Display,
        other => other,
    };
    let display_rate = if matches!(limit, FrameRateLimit::Display) { super::d3d9::display_refresh_rate() } else { 0 };
    PACING.set_limit(limit, display_rate);
    PACING.set_on(on);
    if on && !PACING.is_stopped() && SIM_SPAWNED.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        let spawned = std::thread::Builder::new()
            .name("eu4-harmony simulation".into())
            .stack_size(32 << 20)
            .spawn(|| eu4_harmony_core_base::guarded("simulation thread", run_sim));
        match spawned {
            Ok(handle) => {
                *SIM_HANDLE.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
            }
            Err(e) => {
                SIM_SPAWNED.store(false, Ordering::Release);
                log!("drawing: no simulation thread ({e}): simulation stays on the main thread");
                PACING.set_on(false);
            }
        }
    }
    let where_sim = if on { "off the main thread" } else { "on the main thread" };
    match limit {
        FrameRateLimit::Display => log!("drawing: simulation {where_sim}, presentation at the display's refresh rate"),
        FrameRateLimit::Hz(rate) => log!("drawing: simulation {where_sim}, presentation up to {rate} frames a second"),
        FrameRateLimit::Unlimited => log!("drawing: simulation {where_sim}, presentation unlimited"),
    }
}

/// Dedicated single-player simulation thread entry point.
fn run_sim() {
    let m = eu4_harmony_core_native::hooked_memory();
    // Register this thread in the game's lock-free thread registry (`0x23268b0`)
    // so `CSession::Update` (`0x14ca360`) accepts it as an authorized simulation
    // thread, then keep OS thread priority at Normal so the OS main thread
    // (Above Normal) always wins scheduling for Win32 input and presentation.
    let register: unsafe extern "C" fn() = unsafe { std::mem::transmute(m.at(REGISTER_MAIN_THREAD)) };
    unsafe { register() };
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_NORMAL};
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
    }
    eu4_harmony_core_base::set_sim_thread(eu4_harmony_core_base::thread_id());
    log!("drawing: simulation thread started (tid {})", eu4_harmony_core_base::thread_id());

    while let Some(dispatch) = WORLD_EXECUTOR.receive_simulation() {
        SIM_IN_JOB.store(true, Ordering::Release);
        let completion = sim_loop::execute(&m, dispatch.work);
        eu4_harmony_core_base::threads::clear_work_sets(eu4_harmony_core_base::WorkSetDomain::Simulation);
        SIM_IN_JOB.store(false, Ordering::Release);
        WORLD_EXECUTOR.complete_simulation(dispatch.token, completion);
    }

    eu4_harmony_core_base::set_sim_thread(0);
    log!("drawing: simulation thread exited");
}

fn native_autosave() {
    let m = eu4_harmony_core_native::hooked_memory();
    let save: unsafe extern "C" fn() = unsafe { std::mem::transmute(m.at(DO_AUTOSAVE.rva())) };
    unsafe { save() };
}

thread_local! {
    static IN_SESSION_EXECUTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn in_session_execution() -> bool {
    IN_SESSION_EXECUTION.get()
}

fn with_session_execution(run: impl FnOnce()) {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            IN_SESSION_EXECUTION.set(self.0);
        }
    }
    let _restore = Restore(IN_SESSION_EXECUTION.replace(true));
    run();
}

fn execute_session(m: &Memory, session: usize) {
    with_session_execution(|| unsafe {
        let update: SessionUpdate = std::mem::transmute(m.at(SESSION_UPDATE.rva()));
        update(session);
    });
}

/// Execute one native session batch under exclusive world ownership.
/// Match the callback and random flag of the in-game frame.
fn run_session_update(m: &Memory, batch: Session) {
    let session = batch.session;
    if session == 0 {
        return;
    }
    let rand_flag_at = m.at(RANDOM_FORBIDDEN);
    let saved_rand = m.u8(rand_flag_at).unwrap_or(1);
    let _ = m.write(rand_flag_at, &[0]);

    let world = m.ptr(m.at(WORLD)).unwrap_or(0);
    let callback = if world != 0 { m.at(SESSION_COMMAND_CALLBACK) } else { 0 };
    let _ = m.write(session + SESSION_CALLBACK_CTX, &world.to_le_bytes());
    let _ = m.write(session + SESSION_CALLBACK_FN, &callback.to_le_bytes());

    execute_session(m, session);

    if m.ptr(m.at(WORLD)).unwrap_or(0) != 0 {
        let zero = 0usize.to_le_bytes();
        let _ = m.write(session + SESSION_CALLBACK_CTX, &zero);
        let _ = m.write(session + SESSION_CALLBACK_FN, &zero);
    }
    let _ = m.write(rand_flag_at, &[saved_rand]);
}

/// Hook on `CInGameIdler::CheckAutoSave` (`0x826bc0`).
///
/// Ordered play prepares and writes local saves at a simulation safe point.
/// Other desktop sessions can hand off the write after the saving screen.
#[called_by_game]
unsafe extern "C" fn autosave_check_hook(idler: usize) {
    if on_main() {
        if panels::uses_ordered_inputs() && can_sim_run_local_autosave(&eu4_harmony_core_native::hooked_memory(), idler) {
            wake_sim_for_safe_point();
            return;
        }
        let action = TURN.with(|t| {
            t.on_autosave_check(|| {
                let m = eu4_harmony_core_native::hooked_memory();
                if should_offload_local_autosave(&m, idler) {
                    let _ = m.write(idler + IDLER_AUTOSAVE_REQUESTED, &[0]);
                    let _ = m.write(idler + IDLER_AUTOSAVE_SHOWING, &[0]);
                    true
                } else {
                    false
                }
            })
        });
        if matches!(action, AutosaveCheckAction::Offloaded) {
            return;
        }
    }
    unsafe { ORIGINAL_AUTOSAVE_CHECK.get()(idler) };
}

fn should_offload_local_autosave(m: &Memory, idler: usize) -> bool {
    game_paused(m, idler) == Some(false) && m.u8(idler + IDLER_AUTOSAVE_SHOWING).unwrap_or(0) != 0 && can_sim_run_local_autosave(m, idler)
}

static MAIN_SAVE: AtomicBool = AtomicBool::new(false);

fn can_sim_run_local_autosave(m: &Memory, idler: usize) -> bool {
    if m.u8(idler + IDLER_AUTOSAVE_REQUESTED).unwrap_or(0) == 0 || single_player_session(m, idler).is_none() {
        return false;
    }
    let Ok(app) = m.ptr(idler + InGameIdler::APPLICATION) else {
        return false;
    };
    if app == 0 {
        return false;
    }
    let Ok(session) = m.ptr(app + APP_SESSION) else {
        return false;
    };
    if session == 0 {
        return false;
    }
    let active = m.u8(session + SESSION_ACTIVE_A).is_ok_and(|b| b != 0) || m.u8(session + SESSION_ACTIVE_B).is_ok_and(|b| b != 0);
    if !active {
        return false;
    }
    // Tablet mode (`OTHER_CAMERA != 0`) draws/presents inside `0x470980`.
    if m.u8(m.at(OTHER_CAMERA)).unwrap_or(1) != 0 {
        return false;
    }
    let Ok(world) = m.ptr(m.at(WORLD)) else {
        return false;
    };
    if world == 0 {
        return false;
    }
    let Ok(flag) = m.u8(world + World::IRONMAN) else { return false };
    let ironman = flag != 0;
    if ironman {
        m.u8(world + World::CLOUD_IRONMAN).is_ok_and(|b| b == 0)
    } else {
        m.ptr(m.at(SETTINGS)).and_then(|s| if s == 0 { Ok(1) } else { m.u8(s + SETTINGS_CLOUD_AUTOSAVE) }).is_ok_and(|b| b == 0)
    }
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

fn log_unexpected_scene(role: ThreadRole) {
    let ctx = eu4_harmony_core_base::stack::Context::capture();
    let mut frames = [0u64; 24];
    eu4_harmony_core_base::stack::walk(&ctx.0, &mut frames);
    let stack = eu4_harmony_core_base::stack::describe(&frames);
    log!(
        "drawing: {} (thread {}) began a scene of the renderer while the main thread may be drawing: {stack}",
        role.label(),
        eu4_harmony_core_base::thread_id()
    );
}

/// Whether the OS main thread is currently inside an active Direct3D 9
/// `BeginScene..EndScene` pair started through `0x16d4e00` / `0x16d4e50`.
static MAIN_IN_SCENE: AtomicBool = AtomicBool::new(false);

pub(super) fn in_main_scene() -> bool {
    MAIN_IN_SCENE.load(Ordering::Acquire)
}

fn scene_begins(_call: &mut Call) {
    probes::thread_boundary(Boundary::SimRendererScene);
    let role = current_thread_role();
    if drawing_on() && (role.in_simulation_domain() || (role != ThreadRole::Main && WORLD_EXECUTOR.active_context().is_some())) {
        #[cfg(feature = "dev")]
        log_unheld_renderer_call(_call.observed().unwrap_or(0));
        log_unexpected_scene(role);
    }
}
fn scene_began(call: &mut Call) {
    if call.result().is_some_and(|r| (r & 0xff) != 0) && current_thread_role() == ThreadRole::Main {
        MAIN_IN_SCENE.store(true, Ordering::Release);
    }
}

fn scene_ended(call: &mut Call) {
    if !call.faulted() && current_thread_role() == ThreadRole::Main {
        MAIN_IN_SCENE.store(false, Ordering::Release);
    }
}

#[cfg(feature = "dev")]
static LOG_RENDERER_FALLBACKS: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "dev")]
static RENDERER_FALLBACK_STACKS: Mutex<Vec<(usize, [u64; 12])>> = Mutex::new(Vec::new());
#[cfg(feature = "dev")]
const MAX_RENDERER_FALLBACK_STACKS: usize = 256;

#[cfg(feature = "dev")]
pub fn set_log_renderer_fallbacks(enabled: bool) {
    LOG_RENDERER_FALLBACKS.store(enabled, Ordering::Release);
}
#[cfg(feature = "dev")]
fn log_unheld_renderer_call(into: usize) {
    if !LOG_RENDERER_FALLBACKS.load(Ordering::Acquire) {
        return;
    }
    let context = eu4_harmony_core_base::stack::Context::capture();
    let mut raw = [0u64; 24];
    eu4_harmony_core_base::stack::walk(&context.0, &mut raw);
    let base = eu4_harmony_core_native::hooked_memory().at(0usize) as u64;
    let into_rva = into.wrapping_sub(base as usize);
    let mut frames = [0u64; 12];
    let mut count = 0usize;
    for &addr in &raw {
        if addr == 0 {
            break;
        }
        // Keep game-image frames (and skip our own core DLL trampoline frames)
        // so deduplication and audit matching stay stable across core rebuilds.
        if addr >= base && addr < base.saturating_add(0x400_0000) {
            frames[count] = addr;
            count += 1;
            if count == frames.len() {
                break;
            }
        }
    }
    {
        let mut seen = RENDERER_FALLBACK_STACKS.lock().unwrap_or_else(|e| e.into_inner());
        if seen.len() >= MAX_RENDERER_FALLBACK_STACKS || seen.iter().any(|&(rva, s)| rva == into_rva && s == frames) {
            return;
        }
        seen.push((into_rva, frames));
    }
    let described = if count > 0 { eu4_harmony_core_base::stack::describe(&frames[..count]) } else { eu4_harmony_core_base::stack::describe(&raw) };
    log!("drawing: unheld renderer fallback {into_rva:#x}: {described}");
}

/// Checks whether the current session is single-player with the native local
/// command handler (`0x1d96178`).
fn live_single_player_session(m: &Memory, idler: usize) -> Option<Session> {
    let world = m.ptr(m.at(WORLD)).ok().filter(|&w| w != 0)?;
    if m.i32(world + World::MULTIPLAYER).ok()? != 0 {
        return None;
    }
    Some(Session { world, session: local_handler_session(m, idler)? })
}

fn local_handler_session(m: &Memory, idler: usize) -> Option<usize> {
    let app = m.ptr(m.at(APP)).ok().filter(|&a| a != 0)?;
    if [APP_QUITS, APP_PUMP_QUITS, APP_MINIMIZED].iter().any(|&at| m.u8(app + at).ok() != Some(0)) {
        return None;
    }
    if m.u8(idler + InGameIdler::RETURN).ok()? != 0 || m.u8(idler + InGameIdler::QUIT).ok()? != 0 {
        return None;
    }
    let session = m.ptr(app + APP_SESSION).ok().filter(|&s| s != 0)?;
    let handler = m.ptr(session + SESSION_HANDLER).ok().filter(|&h| h != 0)?;
    let vtable = m.ptr(handler).ok()?;
    if vtable != m.at(LOCAL_HANDLER_VTABLE) {
        return None;
    }
    Some(session)
}

/// Checks whether the current single-player session may offload simulation work
/// off the main thread.
fn single_player_session(m: &Memory, idler: usize) -> Option<Session> {
    if simulation_offload_disabled() {
        return None;
    }
    live_single_player_session(m, idler)
}

/// Whether the single-player session is currently paused (player pause or
/// pausing popup). A missing pause object permits neither kind of handoff.
fn game_paused(m: &Memory, idler: usize) -> Option<bool> {
    let pause_ptr = m.ptr(idler + InGameIdler::PAUSE).ok().filter(|&p| p != 0)?;
    let query: unsafe extern "C" fn(usize) -> u8 = unsafe { std::mem::transmute(m.at(PAUSE_QUERY.rva())) };
    Some(unsafe { query(pause_ptr) != 0 })
}

/// The world and the application must still agree on the command's
/// interface receiver during handoff and map capture.
struct IdlerOwners {
    world: World,
    app: Application,
}

fn idler_owners(m: &Memory, idler: usize) -> Option<IdlerOwners> {
    let world = World::current(m).ok()??;
    let app = Application::current(m).ok()??;
    (idler != 0
        && !world.clearing(m).ok()?
        && world.map_manager(m).ok()??.addr() == idler
        && app.current_idler(m).ok()? == idler
        && m.ptr(idler).ok()? == m.at(MAP_MANAGER))
    .then_some(IdlerOwners { world, app })
}

/// The native frame enters 0x20f810 through the idler's application
/// (0x813fae), while the queue was found through the global application.
fn owns_paused_session(m: &Memory, idler: usize, player: Session) -> bool {
    let Some(IdlerOwners { world, app }) = idler_owners(m, idler) else { return false };
    world.addr() == player.world && m.ptr(idler + InGameIdler::APPLICATION) == Ok(app.addr()) && m.ptr(app.addr() + APP_SESSION) == Ok(player.session)
}

/// Outside the map manager's frame, nested orders must still be
/// accepted by the session (0x14ca2d0). Leave stage transitions and
/// other updates that do more than drain a local batch in place.
fn can_dispatch_paused(m: &Memory, session: usize) -> bool {
    GameSession::from_addr(session)
        .is_some_and(|s| m.u8(session + SESSION_ACTIVE_B).is_ok_and(|b| b != 0) && s.starting(m) == Ok(false) && s.executes_commands(m) == Ok(true))
}

/// On the first in-game frame after starting or loading a campaign,
/// `CSession::Update` (`0x14ca360`) clears `session + 0x840` (`starting`),
/// enters `RUNNING` (`state == 6`), and drains queued startup commands even
/// while the game is paused.
fn needs_startup_session_step(m: &Memory, session: usize) -> bool {
    GameSession::from_addr(session).is_some_and(|s| m.u8(session + SESSION_ACTIVE_B).is_ok_and(|b| b != 0) && s.starting(m) == Ok(true))
}

#[called_by_game]
unsafe extern "C" fn ingame_frame_hook(idler: usize, is_normal: u8) {
    let orig: InGameFrame = unsafe { std::mem::transmute(ORIGINAL_INGAME_FRAME.load(Ordering::Acquire)) };
    // Even if simulation finishes during a display turn, a constructor
    // or a nested native update cannot acquire a page read from it.
    if !on_main() || !drawing_on() || is_normal == 0 {
        probes::thread_boundary(Boundary::MainNativeIngameFrame);
        if on_main() {
            if let Some(idler_obj) = InGameIdler::from_addr(idler) {
                coalesce_mouse_motion_events(&eu4_harmony_core_native::hooked_memory(), idler_obj.addr() + InGameIdler::EVENTS);
            }
        }
        unsafe { orig(idler, is_normal) };
        return;
    }

    let m = eu4_harmony_core_native::hooked_memory();
    let mut host = LiveHost { m: &m, orig: Some(orig), autosave: None, executed_before_frame: 0 };
    TURN.with(|t| t.step(&WORLD_EXECUTOR, &mut host, &PACING, idler));
    // Inline frames must finish native work even when both drawing
    // slots are occupied. Delay any backpressure for their sealed batch
    // until the world lease has been returned.
    stream::pace();
    maybe_log_stats();
    probes::thread_boundary_poll();
}

struct LiveHost<'a> {
    m: &'a Memory,
    orig: Option<InGameFrame>,
    // Moves into the executor on handoff. A world change drops it here.
    autosave: Option<Autosave>,
    executed_before_frame: u64,
}

/// Checks whether the in-game world and application are still the same live,
/// non-quitting, non-returning session as at the start of the frame.
fn same_live_world(m: &Memory, idler: usize, world_before: usize) -> bool {
    if world_before == 0 {
        return false;
    }
    if m.ptr(m.at(WORLD)).ok() != Some(world_before) {
        return false;
    }
    if m.u8(idler + InGameIdler::RETURN).is_ok_and(|b| b != 0) || m.u8(idler + InGameIdler::QUIT).is_ok_and(|b| b != 0) {
        return false;
    }
    m.ptr(m.at(APP)).ok().is_some_and(|app| app != 0 && [APP_QUITS, APP_PUMP_QUITS].iter().all(|&at| m.u8(app + at).is_ok_and(|b| b == 0)))
}

/// Runs `0x8183b0(idler)` on the OS main thread with `HEAD` and `PASSES`
/// rebuilds skipped because preparation already performed them.
fn run_prepared_draw(m: &Memory, frame: &staged::Frame, length: f32, is_display: bool) -> bool {
    let before = super::present::submitted();
    staged::draw_prepared(m, frame, length, is_display) && super::present::submitted() != before
}

/// Hook at `0x815919` (`call 0x8183b0` inside `0x8137c0`).
///
/// Only the native path has already replaced the marker references here.
fn frame_draws(idler: usize) {
    minimap::before_draw();
    let m = eu4_harmony_core_native::hooked_memory();
    camera_sync::sync_from_main(&m, idler);
    let _arrows = arrows::begin_draw(&m);
    if !panels::uses_ordered_inputs() {
        meshes::free_meshes(&m);
    }
    // The original device check still runs exactly once. When the saved
    // graphics flag already forbids the map pass, keep its inline path.
    let allow_stage = TURN.with(Scheduler::should_stage_draw)
        && !main_draws(&m)
        && m.ptr(idler + IDLER_MAP).and_then(|graphics| m.u8(graphics + GRAPHICS_PRESENT_OK)).is_ok_and(|ok| ok != 0);
    if staged::stage_or_fallback(&m, idler, allow_stage) {
        TURN.with(|t| t.record_staged_draw(idler));
    } else {
        STATS.inline_drawn.fetch_add(1, Ordering::Relaxed);
    }
}

/// An empty event list handed to `CAMERA_UPDATE` when a GUI element or focused
/// edit box needs the pending wheel/arrow event instead of the GUI map camera.
static NO_EVENTS: [usize; 2] = [0, 0];

fn is_unhandled_mouse_motion(m: &Memory, node: usize) -> bool {
    m.i32(node + EVENT_KIND).is_ok_and(|k| k == 0)
        && m.i32(node + EVENT_ACTION).is_ok_and(|a| a == 1)
        && m.i32(node + EVENT_SUBTYPE).is_ok_and(|s| s == 0)
        && m.u16(node + EVENT_HANDLED).is_ok_and(|h| h == 0)
        && m.u8(node + EVENT_PENDING_DELETE).is_ok_and(|d| d == 0)
}

/// Collapses contiguous runs of unhandled `SDL_MOUSEMOTION` nodes in the
/// in-game idler's pending event list (`idler + 0x1208`) down to the latest
/// node in each run, summing `xrel`/`yrel` into the kept tail node and freeing
/// dropped predecessors via `free_node`.
///
/// Preserves all non-motion events (clicks, button presses/releases, wheel,
/// keyboard, touch) and already-handled motion nodes in exact relative order,
/// and refuses to mutate the list while its re-entrancy `iterating` flag
/// (`+0x14`) is non-zero or any list invariant is violated.
fn coalesce_mouse_motion_events_with(m: &Memory, events_addr: usize, mut free_node: impl FnMut(usize)) -> usize {
    const MAX_VISITED: usize = 65_536;
    if m.u8(events_addr + EVENT_LIST_ITERATING).unwrap_or(1) != 0 {
        return 0;
    }
    let Ok(mut node) = m.ptr(events_addr) else {
        return 0;
    };
    let mut dropped = 0usize;
    let mut visited = 0usize;
    while node != 0 && visited < MAX_VISITED {
        visited += 1;
        let Ok(next) = m.ptr(node + EVENT_NEXT) else {
            break;
        };
        if next == 0 || !is_unhandled_mouse_motion(m, node) || !is_unhandled_mouse_motion(m, next) {
            node = next;
            continue;
        }
        let Ok(prev) = m.ptr(node + EVENT_PREV) else {
            break;
        };
        let Ok(node_xrel) = m.i32(node + EVENT_XREL) else {
            break;
        };
        let Ok(node_yrel) = m.i32(node + EVENT_YREL) else {
            break;
        };
        let Ok(next_xrel) = m.i32(next + EVENT_XREL) else {
            break;
        };
        let Ok(next_yrel) = m.i32(next + EVENT_YREL) else {
            break;
        };
        let Ok(head) = m.ptr(events_addr) else {
            break;
        };
        let Ok(tail) = m.ptr(events_addr + EVENT_LIST_TAIL) else {
            break;
        };
        let Ok(count) = m.i32(events_addr + EVENT_LIST_COUNT) else {
            break;
        };
        if next == node
            || prev == node
            || tail == node
            || count < 2
            || (prev == 0) != (head == node)
            || m.ptr(next + EVENT_PREV).unwrap_or(0) != node
            || (prev != 0 && m.ptr(prev + EVENT_NEXT).unwrap_or(0) != node)
        {
            break;
        }

        // Unlink `node` completely and check every write before committing
        // accumulated deltas or freeing `node` (restoring links on error).
        if prev != 0 {
            if m.write(prev + EVENT_NEXT, &(next as u64).to_le_bytes()).is_err() {
                break;
            }
            if m.write(next + EVENT_PREV, &(prev as u64).to_le_bytes()).is_err() {
                let _ = m.write(prev + EVENT_NEXT, &(node as u64).to_le_bytes());
                break;
            }
        } else {
            if m.write(next + EVENT_PREV, &0u64.to_le_bytes()).is_err() {
                break;
            }
            if m.write(events_addr, &(next as u64).to_le_bytes()).is_err() {
                let _ = m.write(next + EVENT_PREV, &(node as u64).to_le_bytes());
                break;
            }
        }
        let _ = m.write(events_addr + EVENT_LIST_COUNT, &(count - 1).to_le_bytes());
        let sum_x = next_xrel.saturating_add(node_xrel);
        let sum_y = next_yrel.saturating_add(node_yrel);
        let _ = m.write(next + EVENT_XREL, &sum_x.to_le_bytes());
        let _ = m.write(next + EVENT_YREL, &sum_y.to_le_bytes());
        free_node(node);
        dropped += 1;
        node = next;
    }
    dropped
}

/// Coalesces redundant queued `SDL_MOUSEMOTION` nodes before GUI scans or
/// `CInGameIdler::Update` (`0x8137c0`) so high-polling-rate mice do not run
/// `0x10a87c0`'s full 3D picking raycast once per raw mouse sample.
fn coalesce_mouse_motion_events(m: &Memory, events_addr: usize) {
    let _ = coalesce_mouse_motion_events_with(m, events_addr, |node| {
        if let Err(e) = eu4_harmony_core_native::game_heap::delete(m, node, EVENT_NODE_SIZE) {
            log!("drawing: failed to free coalesced mouse-motion event {node:#x}: {e}");
        }
    });
}

/// Checks whether the in-game idler's pending event list (`idler + 0x1208`)
/// contains a mouse-wheel event (`kind == 0`, `subtype == 4`).
fn event_list_has_wheel(m: &Memory, events_addr: usize) -> bool {
    let Ok(mut node) = m.ptr(events_addr) else {
        return false;
    };
    let mut visited = 0usize;
    while node != 0 && visited < interaction::MAX_EVENTS {
        let kind = m.i32(node + EVENT_KIND).unwrap_or(-1);
        let subtype = m.i32(node + EVENT_SUBTYPE).unwrap_or(-1);
        if kind == 0 && subtype == 4 {
            return true;
        }
        node = m.ptr(node + EVENT_NEXT).unwrap_or(0);
        visited += 1;
    }
    false
}

/// Checks whether the in-game idler's pending event list (`idler + 0x1208`)
/// contains an arrow-key event (`kind == 1`, `SDLK_RIGHT..=SDLK_UP` at `+0`).
fn event_list_has_arrow(m: &Memory, events_addr: usize) -> bool {
    const SDLK_RIGHT: u32 = 0x4000_004f;
    const SDLK_UP: u32 = 0x4000_0052;
    let Ok(mut node) = m.ptr(events_addr) else {
        return false;
    };
    let mut visited = 0usize;
    while node != 0 && visited < interaction::MAX_EVENTS {
        let kind = m.i32(node + EVENT_KIND).unwrap_or(-1);
        if kind == 1 {
            let key = m.u32(node).unwrap_or(0);
            if (SDLK_RIGHT..=SDLK_UP).contains(&key) {
                return true;
            }
        }
        node = m.ptr(node + EVENT_NEXT).unwrap_or(0);
        visited += 1;
    }
    false
}

/// An inline session update at 0x813fae can change the page or put a
/// popup in front of it. Recheck at 0x815028, before the dispatcher
/// copies the queue. Occluded frames may never reach this call.
fn recheck_input(call: &mut Call) {
    if on_main() {
        panels::dialogs::input::begin_native_input(call);
    }
    if !on_main() || TURN.with(Scheduler::cancelled) {
        return;
    }
    if let Some(hooks) = HOOKS.get() {
        let m = eu4_harmony_core_native::hooked_memory();
        if let Err(error) = (hooks.recheck_input)(&m, call.arg(0)) {
            log!("drawing: could not verify projected input: {error}");
        }
    }
}

/// A display pass can change which roots participate in all three
/// prepared lists without moving the cursor or opening a live page.
/// Restore live ordering before a native callback can inspect the lists.
fn restore_panel_lists(m: &Memory) {
    if panels::take_rebuild() {
        gui::release_projection(m);
        if TURN.with(Scheduler::cancelled) {
            return;
        }
        if let Some(hooks) = HOOKS.get() {
            if let Err(error) = (hooks.prepare_scene)(m) {
                log!("drawing: GUI panel lists could not be restored: {error}");
            }
        }
    }
}

/// Refreshes the native GUI scene's `HIT_LIST` before `CInGameIdler::Update`
/// dispatches a pending wheel event when the cursor moved while GUI frames were
/// reusing GUI draw lists.
fn refresh_gui_hits_for_wheel(m: &Memory, idler: usize) {
    if !staged::is_active() || !event_list_has_wheel(m, idler + InGameIdler::EVENTS) {
        return;
    }
    let Some(cursor) = super::input::game_cursor(m) else {
        return;
    };
    let Some(h) = HOOKS.get() else {
        return;
    };
    if let Err(e) = (h.prepare_scene_for_wheel)(m, cursor) {
        log!("drawing: GUI wheel hits could not be refreshed: {e}");
    }
}

/// Use the refreshed hit list. The native hover can still name a panel
/// the mouse left between world updates.
fn gui_blocks_wheel(m: &Memory) -> bool {
    match HOOKS.get().and_then(|h| (h.hit_list_top_owner)(m).ok()) {
        Some(owner) => owner.is_some_and(|elem| gui_element_blocks_wheel(m, elem)),
        None => true,
    }
}

fn gui_element_blocks_wheel(m: &Memory, elem: usize) -> bool {
    m.u8(elem + ALLOWS_WHEEL).is_ok_and(|v| v == 0)
}

/// Checks whether any visible, live GUI element at the current game cursor
/// intercepts mouse-wheel scrolling, using a zero-mutation hit-test against
/// the prepared `DRAW_LIST` (mirroring `0x14ea3d0`'s multi-candidate walk).
/// Conservatively returns `true` if the live cursor or hit-test is unavailable
/// so panel scrolling never leaks to map zoom.
fn gui_blocks_wheel_at_live_cursor(m: &Memory) -> bool {
    let Some(cursor) = super::input::game_cursor(m) else {
        return true;
    };
    let Some(h) = HOOKS.get() else {
        return true;
    };
    match (h.hit_list_any_owner_at)(m, cursor, gui_element_blocks_wheel) {
        Ok(blocks) => blocks,
        Err(e) => {
            log_once!("drawing: live GUI wheel hit-test failed: {e}");
            true
        }
    }
}

/// Whether a GUI edit box currently holds keyboard focus (`[GUI_MANAGER + 0x210]`).
fn gui_edit_box_focused(m: &Memory) -> bool {
    let focused = || -> eu4_harmony_core_base::Result<bool> {
        let Some(gui) = GuiManager::current(m)? else {
            return Ok(false);
        };
        let listener = gui.focused_listener(m)?;
        if listener == 0 || m.ptr(listener)? != m.at(EDIT_BOX_LISTENER) {
            return Ok(false);
        }
        let Some(edit_box) = listener.checked_sub(GuiEditBox::LISTENER).and_then(GuiEditBox::from_addr) else {
            return Ok(false);
        };
        edit_box.focused(m)
    };
    focused().unwrap_or(false)
}

fn high_res_timer() -> isize {
    use windows_sys::Win32::System::Threading::{CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS};
    thread_local! {
        static TIMER: isize = unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS) } as isize;
    }
    TIMER.with(|t| *t)
}

fn wait_for_frame_cap(until: Instant) {
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{SetWaitableTimer, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, PeekMessageW, MSG, PM_NOREMOVE, QS_SENDMESSAGE};
    while let Some(remaining) = until.checked_duration_since(Instant::now()) {
        if remaining.is_zero() {
            break;
        }
        let timer = high_res_timer();
        if timer == 0 {
            std::thread::sleep(remaining.min(Duration::from_millis(1)));
            continue;
        }
        let due = -((remaining.as_nanos() as i64 / 100).max(1));
        let ok = unsafe { SetWaitableTimer(timer as _, &due, 0, None, std::ptr::null(), 0) } != 0;
        if !ok {
            std::thread::sleep(remaining.min(Duration::from_millis(1)));
            continue;
        }
        let handle = timer as HANDLE;
        let result = unsafe { MsgWaitForMultipleObjectsEx(1, &handle, INFINITE, QS_SENDMESSAGE, 0) };
        if result == WAIT_OBJECT_0 + 1 {
            // Dispatch incoming synchronous `SendMessage` traffic (DWM,
            // activation, DPI/display changes) without dequeuing posted input
            // or breaking the frame-rate cap early.
            let mut msg = std::mem::MaybeUninit::<MSG>::zeroed();
            let _ = unsafe { PeekMessageW(msg.as_mut_ptr(), std::ptr::null_mut(), 0, 0, PM_NOREMOVE) };
        }
    }
}

static MAIN_WAKE_EVENT: OnceLock<isize> = OnceLock::new();

fn main_wake_event() -> isize {
    *MAIN_WAKE_EVENT.get_or_init(|| unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) as isize })
}

pub fn wake_main_loop() {
    let wake = main_wake_event();
    if wake != 0 {
        unsafe { windows_sys::Win32::System::Threading::SetEvent(wake as _) };
    }
}

pub use gui_queue::events::{open_questions, retire_question, unhosted_questions};
pub use gui_queue::offers::{retire_staged_offer, staged_offers};

pub fn can_access_world_here() -> bool {
    if !on_main() && !on_sim() {
        return false;
    }
    if MANUAL_SAVE_OWNS_WORLD.load(Ordering::Acquire) {
        return on_main() && SAVE_DEPTH.get() > 0;
    }
    WORLD_EXECUTOR.main_holds_exclusive_world() == on_main()
}

pub fn invalidate_extension_windows() {
    staged::bump_gui_reuse_epoch();
}

pub fn with_sim_map_refresh(f: &mut dyn FnMut()) {
    if on_sim() && in_staged_game_session() {
        snapshot::produce(f);
        if let Some(ctx) = WORLD_EXECUTOR.active_context() {
            WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
        }
    } else {
        f()
    }
}

pub fn with_console_execution<R: Send + 'static>(needs_main: bool, f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    if !on_sim() {
        return Ok(f());
    }
    if needs_main {
        return WORLD_EXECUTOR.run_on_main_from_sim(f);
    }
    let mut run = Some(f);
    let mut out = None;
    with_sim_map_refresh(&mut || {
        if let Some(f) = run.take() {
            out = Some(f());
        }
    });
    Ok(out.expect("simulation console closure ran"))
}

pub fn sim_parked_in_main_handoff() -> bool {
    on_main() && WORLD_EXECUTOR.main_active()
}

pub fn run_on_sim_during_main_handoff<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    WORLD_EXECUTOR.run_on_sim_during_main_handoff(f)
}

pub fn wake_sim_for_safe_point() {
    WORLD_EXECUTOR.trigger_safe_point()
}

pub fn in_staged_game_session() -> bool {
    panels::uses_ordered_inputs()
}

/// A display-thread snapshot is ready once the GUI has projected the newest
/// publication and no pending input or hover result can still change it.
#[cfg(feature = "dev")]
pub fn interface_settled() -> bool {
    if !in_staged_game_session() {
        return true;
    }
    !panels::GuiInputs::has_pending()
        && !has_pending_camera_orders()
        && !WORLD_EXECUTOR.has_pending_ordered_or_deferred_session()
        && !WORLD_EXECUTOR.needs_capture()
        && !WORLD_EXECUTOR.sim_active()
        && !gui_queue::needs_gui_pass()
        && !scene::has_pending_floating_text()
        && tooltip::tooltip_demands_settled()
        && WORLD_EXECUTOR.latest_published_sequence().is_some_and(|seq| panels::display_sequence().map(|s| s.get()) == Some(seq))
}

static FORCE_MAP_NAMES_REBUILD: AtomicBool = AtomicBool::new(false);

/// A larger font page changes the UVs baked into the map's name meshes.
pub fn request_map_names_rebuild() -> bool {
    if !in_staged_game_session() {
        return false;
    }
    FORCE_MAP_NAMES_REBUILD.store(true, Ordering::Release);
    if let Some(ctx) = WORLD_EXECUTOR.active_context() {
        WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
    }
    true
}

fn wait_for_frame_deadline(until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{SetWaitableTimer, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT, QS_HOTKEY, QS_KEY, QS_MOUSEBUTTON, QS_SENDMESSAGE,
    };
    let timer = high_res_timer();
    let (wake_mask, wait_flags) = match wake_mode {
        MsgWakeMode::AllInput => (QS_ALLINPUT, MWMO_INPUTAVAILABLE),
        MsgWakeMode::DiscreteInputOnly => (QS_KEY | QS_MOUSEBUTTON | QS_HOTKEY | QS_SENDMESSAGE, 0),
    };
    while Instant::now() < until {
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let idle_event = WORLD_EXECUTOR.pending_progress_event();
        let due = -((remaining.as_nanos() as i64 / 100).max(1));
        let armed = timer != 0 && unsafe { SetWaitableTimer(timer as _, &due, 0, None, std::ptr::null(), 0) } != 0;
        let mut handles: [windows_sys::Win32::Foundation::HANDLE; 3] = [std::ptr::null_mut(); 3];
        let mut count = 0;
        for handle in [if armed { timer } else { 0 }, main_wake_event(), idle_event] {
            if handle != 0 {
                handles[count] = handle as _;
                count += 1;
            }
        }
        let timeout = if armed { INFINITE } else { remaining.as_nanos().div_ceil(1_000_000).min((INFINITE - 1) as u128) as u32 };
        let result = unsafe { MsgWaitForMultipleObjectsEx(count as u32, handles.as_ptr(), timeout, wake_mask, wait_flags) };
        if result == WAIT_OBJECT_0 + count as u32 {
            return DeadlineWake::MessageArrived;
        }
        if armed && result == WAIT_OBJECT_0 {
            return DeadlineWake::Reached;
        }
        if result >= WAIT_OBJECT_0 + u32::from(armed) && result < WAIT_OBJECT_0 + count as u32 {
            return DeadlineWake::SimIdle;
        }
        if !armed && result == windows_sys::Win32::Foundation::WAIT_TIMEOUT {
            continue;
        }
        // `WAIT_FAILED` or unexpected status: yield briefly instead of spinning.
        std::thread::sleep(remaining.min(Duration::from_millis(1)));
    }
    DeadlineWake::Reached
}

/// Quiesces the simulation thread back to `Idle` and clears staged presentation
/// artifacts before world-replacing transitions, idler switches, device resets,
/// or shutdown.
fn quiesce_simulation(cleanup: QuiesceMode) {
    if on_main() {
        probes::thread_boundary_disarm_main();
    }
    if on_sim() || on_sim_work() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let mut host = LiveHost { m: &m, orig: None, autosave: None, executed_before_frame: 0 };
    TURN.with(|t| t.quiesce(&mut host, on_main(), cleanup));
}

fn idler_switches() {
    probes::thread_boundary_disarm_main();
    quiesce_simulation(QuiesceMode::ReplaceIdler);
    PRESENT_TIMING.reset();
    STATS.inline_drawn.store(0, Ordering::Relaxed);
    STATS.frames_skipped.store(0, Ordering::Relaxed);
    STATS.async_saves.store(0, Ordering::Relaxed);
    MAIN_LOOP.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            state.frame_times.reset();
            state.logged = Instant::now();
            state.last_gui_drawn = STATS.gui_drawn.load(Ordering::Relaxed);
            state.last_native_drawn = STATS.native_drawn.load(Ordering::Relaxed);
        }
    });
    eu4_harmony_core_base::threads::clear_work_sets(eu4_harmony_core_base::WorkSetDomain::Main);
}

/// Finish the current batch and drain the outgoing session.
pub fn quiesce_for_transition() {
    quiesce_simulation(QuiesceMode::DrainSession);
}

static MANUAL_SAVE_OWNS_WORLD: AtomicBool = AtomicBool::new(false);
thread_local! {
    static SAVE_SEQ: Cell<u64> = const { Cell::new(0) };
    static SAVE_DEPTH: Cell<usize> = const { Cell::new(0) };
    static SAVE_HOLD: RefCell<Option<world::DeviceResetHold<'static>>> = const { RefCell::new(None) };
}

// QuiesceMode::SuspendDevice leaves dispatch suspension to its caller. Hold the
// drain across serialization without retiring the active scene or device.
pub fn begin_manual_save() {
    if !on_main() {
        return;
    }
    probes::thread_boundary_disarm_main();
    let depth = SAVE_DEPTH.get();
    SAVE_DEPTH.set(depth + 1);
    if depth == 0 && !sim_parked_in_main_handoff() && !panels::in_exclusive_normal_pass() && WORLD_EXECUTOR.active_context().is_some() {
        let hold = WORLD_EXECUTOR.suspend_dispatch();
        SAVE_SEQ.set(eu4_harmony_core_native::speed_up::world_state_seq());
        SAVE_HOLD.set(Some(hold));
        MANUAL_SAVE_OWNS_WORLD.store(true, Ordering::Release);
    }
}

pub fn end_manual_save() {
    if !on_main() {
        return;
    }
    let depth = SAVE_DEPTH.get().saturating_sub(1);
    SAVE_DEPTH.set(depth);
    if depth == 0 {
        if let Some(_hold) = SAVE_HOLD.take() {
            MANUAL_SAVE_OWNS_WORLD.store(false, Ordering::Release);
            if SAVE_SEQ.get() != eu4_harmony_core_native::speed_up::world_state_seq() {
                if let Some(ctx) = WORLD_EXECUTOR.active_context() {
                    WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
                    wake_sim_for_safe_point();
                }
            }
        }
    }
}

/// Quiesces simulation before a Direct3D 9 device reset on the OS main thread.
pub(super) fn begin_device_reset() -> world::DeviceResetHold<'static> {
    probes::thread_boundary_disarm_main();
    let main = on_main();
    let hold = WORLD_EXECUTOR.begin_device_reset(main);
    quiesce_simulation(QuiesceMode::SuspendDevice);
    // The world remains current, but a paused viewer also needs new layer
    // bindings. Dispatch stays suspended until the reset hold is released.
    if let Some(root) = panels::ordered_root() {
        WORLD_EXECUTOR.note_world_dirty(root.revision);
    }
    hold
}

/// Day-to-interface entry points isolated by publication, interception or queued values.
pub fn guarded_crossing_rvas() -> Vec<u32> {
    let mut rvas = vec![
        0x8c1430,
        0x10a03f0,
        0x1347a50,
        0xded0f0,
        0xde6300,
        0x11bc630,
        0x11bcdc0,
        0x123f800,
        0x1240490,
        0x158bf50,
        0x169e5e0,
        0x16a08f0,
        0x1588560,
        0x169e6d0,
        0x169e780,
        0x16b79a0,
        0x16b8060,
        0x1448880,
        0xd3b130,
        CLOSE_PANELS.rva() as u32,
        OPEN_VIEW.rva() as u32,
        TOGGLE_VIEW.rva() as u32,
    ];
    rvas.extend_from_slice(meshes::guarded_rvas());
    rvas.extend_from_slice(map_dirty::guarded_rvas());
    rvas.extend(gui_queue::guarded_rvas());
    rvas.extend_from_slice(scene::FloatingMapTextQueue::guarded_rvas());
    rvas.extend(audio::guarded_rvas());
    rvas.sort_unstable();
    rvas.dedup();
    rvas
}

/// Sub-function address ranges `[lo, hi)` guarded by mid-function hooks.
pub fn guarded_crossing_ranges() -> &'static [(u32, u32)] {
    static RANGES: std::sync::LazyLock<Vec<(u32, u32)>> = std::sync::LazyLock::new(|| {
        let mut ranges = [meshes::guarded_ranges(), map_dirty::guarded_ranges(), scene::FloatingMapTextQueue::guarded_ranges()].concat();
        ranges.extend(gui_queue::guarded_ranges());
        ranges
    });
    &RANGES
}

pub(super) fn on_app_frame_after(call: &mut Call) {
    if call.faulted() || !on_main() {
        return;
    }
    let m = call.memory();
    let app = call.arg(0);
    let quits = [APP_QUITS, APP_PUMP_QUITS].iter().any(|&at| m.u8(app + at).is_ok_and(|b| b != 0));
    if quits {
        stop();
        return;
    }
    // Menus can present without entering the in-game scheduler. A
    // capped frame or incomplete scene can still have persistent writes.
    // A full queue keeps those writes ahead of the next frame.
    stream::pace();
    if !stream::full() {
        stream::flush();
    }
    let normal = (call.arg(1) & 0xff) != 0;
    // Count submissions on the main thread, including inline menu frames.
    thread_local! {
        static PREVIOUS_SUBMISSION: Cell<u64> = const { Cell::new(0) };
    }
    let submitted = super::present::submitted();
    let presented = PREVIOUS_SUBMISSION.replace(submitted) != submitted;
    let paced_by_scheduler = TURN.with(Scheduler::take_paced_frame);
    if !normal || paced_by_scheduler {
        return;
    }
    let now = Instant::now();
    if drawing_on() && !WORLD_EXECUTOR.can_pace_idle() {
        if !presented {
            wait_for_frame_deadline(now + Duration::from_millis(8), MsgWakeMode::AllInput);
        }
        return;
    }
    let next_day_due = if drawing_on() { WORLD_EXECUTOR.next_unpaused_day_due() } else { sim_loop::day_deadline(&m) };
    let until = TURN.with(|t| t.plan_idle_frame_wait(&PACING, now, super::vsync::active(), next_day_due, super::d3d9::display_refresh_rate));
    if !presented {
        wait_for_frame_deadline(until.unwrap_or(now + Duration::from_millis(8)), MsgWakeMode::AllInput);
    } else if let Some(until) = until {
        wait_for_frame_cap(until);
    }
}

pub fn stop() {
    probes::thread_boundary_disarm_main();
    if STOPPED_ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    // Wait for any in-flight day/autosave to finish and join the simulation
    // thread BEFORE clearing `PACING` so deferrals and crossings stay active
    // until the simulation thread has completely exited.
    let m = eu4_harmony_core_native::hooked_memory();
    let mut host = LiveHost { m: &m, orig: None, autosave: None, executed_before_frame: 0 };
    TURN.with(|t| t.quiesce(&mut host, on_main(), QuiesceMode::Shutdown));
    let handle = SIM_HANDLE.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(handle) = handle {
        let _ = handle.join();
    }
    crate::d3d9::front::shutdown();
    eu4_harmony_core_base::threads::clear_all_work_sets();
    PACING.stop();
    log!("drawing: the game quits; the simulation thread stopped");
}

/// Called from `session::day` (wired by `app`).
pub fn day_begins() {
    if !on_sim() || !drawing_on() {
        return;
    }
    staged::bump_gui_reuse_epoch();
    eu4_harmony_core_native::probes::drawing_day_begins(&eu4_harmony_core_native::hooked_memory());
}

/// Whether the frame must be drawn inline synchronously without staging:
/// console debug text or framework frame holding.
fn main_draws(m: &Memory) -> bool {
    let debug_text = m.ptr(m.at(DEBUG_COUNTRY)).ok().is_none_or(|c| c != 0);
    debug_text || super::present::holding()
}

fn must_draw_here(m: &Memory) -> bool {
    main_draws(m)
}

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

fn maybe_log_stats() {
    MAIN_LOOP.with(|s| {
        let mut s = s.borrow_mut();
        let elapsed = s.logged.elapsed();
        if elapsed < Duration::from_secs(10) {
            return;
        }
        let gui = STATS.gui_drawn.load(Ordering::Relaxed);
        let skipped = STATS.frames_skipped.swap(0, Ordering::Relaxed);
        let native = STATS.native_drawn.load(Ordering::Relaxed);
        let inline = STATS.inline_drawn.swap(0, Ordering::Relaxed);
        let async_saves = STATS.async_saves.swap(0, Ordering::Relaxed);
        let secs = elapsed.as_secs_f64();
        let gui_fps = (gui - s.last_gui_drawn) as f64 / secs;
        let native_fps = (native - s.last_native_drawn) as f64 / secs;
        let inline_fps = inline as f64 / secs;
        let frame_dt = match s.frame_times.take_summary() {
            Some(ft) => format!(
                "; frame dt p50 {:.1} / p95 {:.1} / max {:.1} ms ({} >16.7ms, {} >33.3ms)",
                ft.p50_ms, ft.p95_ms, ft.max_ms, ft.over_16_7ms, ft.over_33_3ms
            ),
            None => String::new(),
        };
        let present = match PRESENT_TIMING.take_summary() {
            Some(pt) => format!("; present avg {:.1} / max {:.1} ms", pt.avg_ms, pt.max_ms),
            None => String::new(),
        };
        let display_hz = super::d3d9::display_refresh_rate();
        let vsync = match super::d3d9::vsync_enabled() {
            Some(true) => "on",
            Some(false) => "off",
            None => "?",
        };
        let cap = match PACING.chosen_limit() {
            0 => format!("display({display_hz})"),
            pacing::UNLIMITED => "unlimited".to_string(),
            rate => format!("{rate}"),
        };
        let metrics = WORLD_EXECUTOR.metrics();
        // The scenario tools parse these two frame rate labels literally.
        log!(
            "drawing: {:.1} L1 fps + {:.1} full fps + {:.1} inline fps ({inline} inline, {skipped} skipped){frame_dt}{present}; display {display_hz}Hz vsync={vsync} cap={cap}; bus {metrics:?}; async saves {async_saves}",
            gui_fps,
            native_fps,
            inline_fps,
        );
        s.last_gui_drawn = gui;
        s.last_native_drawn = native;
        s.logged = Instant::now();
    });
}

#[cfg(test)]
mod tests {
    use super::{can_dispatch_paused, prepare_scene_with, DrawingHooks, GameSession, SESSION_ACTIVE_B};
    use eu4_harmony_core_native::memory::Memory;
    use std::cell::RefCell;

    #[test]
    fn guarded_metadata_covers_every_installed_crossing() {
        use eu4_harmony_core_native::points::{Action, Place};
        let rvas = super::guarded_crossing_rvas();
        let ranges = super::guarded_crossing_ranges();
        for point in super::meshes::points()
            .into_iter()
            .chain(super::map_dirty::points())
            .chain(super::gui_queue::points())
            .chain(super::scene::points())
            .chain(super::scene::FloatingMapTextQueue::points())
        {
            if matches!(point.action, Action::Keep) {
                continue;
            }
            let Place::Rva(rva) = point.place else { panic!("missing RVA for {}", point.what) };
            let rva = rva as u32;
            assert!(rvas.contains(&rva) || ranges.iter().any(|&(lo, hi)| lo <= rva && rva < hi), "{} ({rva:#x}) missing from crossing guards", point.what);
        }
    }

    #[test]
    fn customization_guards_the_dialog_branches_but_not_the_country_refresh() {
        let ranges = super::guarded_crossing_ranges();
        assert!(ranges.contains(&(0x482bed, 0x482d54)));
        assert!(!ranges.iter().any(|&(lo, hi)| lo <= 0x482d54 && 0x482d54 < hi));
        let entries = super::guarded_crossing_rvas();
        assert!(entries.contains(&0xb0fa40));
        assert!(!entries.contains(&0x481f90));
    }

    #[test]
    fn notice_pause_guards_only_the_displaced_instruction() {
        let ranges = super::guarded_crossing_ranges();
        assert!(ranges.contains(&(0x11bdfb3, 0x11bdfba)));
        assert!(!super::guarded_crossing_rvas().contains(&0x11bdfb3));
        assert!(!ranges.iter().any(|&(lo, hi)| lo <= 0x11bdfba && 0x11bdfba < hi));
    }

    thread_local! {
        static ORDER: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }

    // All drawing tests share one checked-address set, whichever runs
    // first. The Unicode module installs the editor fit hook used by tooltips.
    pub(super) fn declared() -> Vec<super::Point> {
        let mut declared = eu4_harmony_core_native::objects::points();
        declared.extend(eu4_harmony_core_world::points());
        declared.extend(eu4_harmony_core_native::game_string::points());
        declared.extend(eu4_harmony_core_native::game_heap::points());
        declared.extend(super::frame_pacing_points());
        declared.extend(eu4_harmony_core_text::unicode::points());
        declared.extend((super::SPEED_UP.points)());
        declared
    }

    mod native_state {
        use super::{super::*, declared};
        use eu4_harmony_core_native::test_image::{Image, Object};
        #[test]
        fn same_live_world_rejects_world_swap_return_and_app_quit() {
            eu4_harmony_core_native::points::register_checked(&declared());
            let img = Image::new();
            let m = img.memory();
            let world = Object::new(0x100);
            let idler = Object::new(InGameIdler::RETURN + 8);
            let app = Object::new(APP_PUMP_QUITS.max(APP_QUITS) + 8);
            img.u64(WORLD, world.at() as u64);
            img.u64(APP, app.at() as u64);

            assert!(same_live_world(m, idler.at(), world.at()));
            assert!(!same_live_world(m, idler.at(), 0), "null world_before is not live");
            assert!(!same_live_world(m, idler.at(), world.at() + 8), "replaced world pointer is not live");

            idler.set(InGameIdler::RETURN, &[1]);
            assert!(!same_live_world(m, idler.at(), world.at()), "returning to menu is not live");
            idler.set(InGameIdler::RETURN, &[0]);

            app.set(APP_QUITS, &[1]);
            assert!(!same_live_world(m, idler.at(), world.at()), "app quitting is not live");
            app.set(APP_QUITS, &[0]);

            app.set(APP_PUMP_QUITS, &[1]);
            assert!(!same_live_world(m, idler.at(), world.at()), "pump quitting is not live");
        }

        #[test]
        fn gui_wheel_blocking_and_edit_box_focus_read_native_gui_manager_state() {
            eu4_harmony_core_native::points::register_checked(&declared());
            let img = Image::new();
            let m = img.memory();

            let elem = Object::new(ALLOWS_WHEEL + 8).u8(ALLOWS_WHEEL, 0);
            let edit_box = Object::new(GuiEditBox::LISTENER + GuiEditBox::FOCUSED + 0x200);
            let listener_addr = edit_box.at() + GuiEditBox::LISTENER;
            edit_box.set(GuiEditBox::LISTENER, &(m.at(EDIT_BOX_LISTENER) as u64).to_le_bytes());
            edit_box.set(GuiEditBox::FOCUSED, &[1]);

            let gui_mgr = Object::new(GUI_HOVERED.max(GuiManager::FOCUSED_LISTENER) + 8)
                .u64(GUI_HOVERED, elem.at() as u64)
                .u64(GuiManager::FOCUSED_LISTENER, listener_addr as u64);
            img.u64(GUI_MANAGER, gui_mgr.at() as u64);

            assert!(gui_element_blocks_wheel(m, elem.at()), "hovered element with allows_wheel == 0 must block map zoom");
            elem.set(ALLOWS_WHEEL, &[1]);
            assert!(!gui_element_blocks_wheel(m, elem.at()));

            assert!(gui_edit_box_focused(m), "focused edit-box listener must report keyboard focus");
            edit_box.set(GuiEditBox::FOCUSED, &[0]);
            assert!(!gui_edit_box_focused(m));
        }

        #[test]
        fn event_list_predicates_detect_wheel_and_arrow_nodes_and_bound_cycles() {
            let m = Memory { base: 0 };
            let wheel_node = Object::new(EVENT_NEXT + 8).i32(EVENT_KIND, 0).i32(EVENT_SUBTYPE, 4);
            let arrow_node = Object::new(EVENT_NEXT + 8).u32(0, 0x4000_0050).i32(EVENT_KIND, 1).u64(EVENT_NEXT, wheel_node.at() as u64);
            let head_ptr = Object::new(8).u64(0, arrow_node.at() as u64);

            assert!(event_list_has_wheel(&m, head_ptr.at()));
            assert!(event_list_has_arrow(&m, head_ptr.at()));

            // A non-wheel / non-arrow cyclic node must terminate cleanly via the event traversal bound.
            let cycle = Object::new(EVENT_NEXT + 8).i32(EVENT_KIND, 9).i32(EVENT_SUBTYPE, 0);
            cycle.set(EVENT_NEXT, &(cycle.at() as u64).to_le_bytes());
            let cycle_head = Object::new(8).u64(0, cycle.at() as u64);
            assert!(!event_list_has_wheel(&m, cycle_head.at()));
            assert!(!event_list_has_arrow(&m, cycle_head.at()));
        }

        #[test]
        fn single_player_session_rejects_multiplayer_and_minimized_windows() {
            eu4_harmony_core_native::points::register_checked(&declared());
            let img = Image::new();
            let m = img.memory();

            let handler = Object::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
            let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
            let world = Object::new(World::MULTIPLAYER + 8).i32(World::MULTIPLAYER, 0);
            let app = Object::new(0x400).u64(APP_SESSION, session.at() as u64);
            let idler = Object::new(InGameIdler::RETURN + 8);
            img.u64(WORLD, world.at() as u64);
            img.u64(APP, app.at() as u64);

            assert_eq!(live_single_player_session(m, idler.at()), Some(Session { world: world.at(), session: session.at() }));
            world.set(World::MULTIPLAYER, &1i32.to_le_bytes());
            assert_eq!(live_single_player_session(m, idler.at()), None, "multiplayer session never offloads");
            world.set(World::MULTIPLAYER, &0i32.to_le_bytes());
            app.set(APP_MINIMIZED, &[1]);
            assert_eq!(live_single_player_session(m, idler.at()), None, "minimized app does not offload");
        }
    }

    #[test]
    fn camera_guards_see_wheel_and_arrow_events_after_a_long_run_of_motion() {
        use super::{event_list_has_arrow, event_list_has_wheel, EVENT_KIND, EVENT_NEXT, EVENT_SUBTYPE};
        use eu4_harmony_core_native::objects::gui::MouseInput;

        use eu4_harmony_core_native::test_image::Object;

        let m = Memory { base: 0 };
        let queue = Object::new(8);
        let events: Vec<_> = (0..300).map(|_| Object::new(EVENT_NEXT + 8).u32(MouseInput::KIND, 1)).collect();
        queue.set(0, &events[0].at().to_le_bytes());
        for pair in events.windows(2) {
            pair[0].set(EVENT_NEXT, &pair[1].at().to_le_bytes());
        }
        assert!(!event_list_has_wheel(&m, queue.at()));
        assert!(!event_list_has_arrow(&m, queue.at()));
        events[298].set(EVENT_SUBTYPE, &4i32.to_le_bytes());
        events[299].set(EVENT_KIND, &1i32.to_le_bytes());
        events[299].set(0, &0x4000_004fu32.to_le_bytes());
        assert!(event_list_has_wheel(&m, queue.at()));
        assert!(event_list_has_arrow(&m, queue.at()));
    }

    #[test]
    fn paused_commands_must_belong_to_the_session_the_native_frame_will_update() {
        use super::{Application, FrameHost, InGameIdler, LiveHost, Session, World, APP, APP_SESSION, MAP_MANAGER, WORLD};
        use eu4_harmony_core_native::test_image::{Image, Object};

        eu4_harmony_core_native::points::register_checked(&declared());
        let image = Image::new();
        let m = image.memory();
        let host = LiveHost { m, orig: None, autosave: None, executed_before_frame: 0 };
        let session = Object::new(GameSession::HELD + 1).u8(SESSION_ACTIVE_B, 1).u32(GameSession::STATE, GameSession::RUNNING);
        let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
        let idler = Object::new(InGameIdler::APPLICATION + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::APPLICATION, app.at() as u64);
        app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
        let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, idler.at() as u64);
        image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
        let player = Session { world: world.at(), session: session.at() };
        let ready = || host.can_dispatch_paused(idler.at(), player);
        assert!(ready());
        assert!(!host.can_dispatch_paused(idler.at(), Session { world: 0, ..player }));
        for (owner, field) in [(&app, APP_SESSION), (&app, Application::CURRENT_IDLER), (&world, World::MAP_MANAGER), (&idler, InGameIdler::APPLICATION)] {
            let original = m.ptr(owner.at() + field).unwrap();
            owner.set(field, &0usize.to_le_bytes());
            assert!(!ready(), "field {field:#x}");
            owner.set(field, &original.to_le_bytes());
            assert!(ready());
        }
        world.set(World::CLEARING, &[1]);
        assert!(!ready());
    }

    #[test]
    fn paused_dispatch_requires_a_local_session_that_can_take_and_run_orders() {
        let m = Memory { base: 0 };
        let mut session = [0u8; GameSession::HELD + 1];
        assert!(!can_dispatch_paused(&m, 0));
        session[SESSION_ACTIVE_B] = 1;
        for state in 0u32..=32 {
            session[GameSession::STATE..][..4].copy_from_slice(&state.to_le_bytes());
            let ready = matches!(state, 2 | 4 | 6 | 14 | 15);
            assert_eq!(can_dispatch_paused(&m, session.as_ptr() as usize), ready, "state {state}");
            for flag in [SESSION_ACTIVE_B, GameSession::STARTING, GameSession::HELD, GameSession::EXECUTING] {
                session[flag] ^= 1;
                assert!(!can_dispatch_paused(&m, session.as_ptr() as usize), "state {state}, flag {flag}");
                session[flag] ^= 1;
            }
        }
    }

    #[test]
    fn prepare_scene_grows_font_pages_before_window_ordering() {
        ORDER.with(|o| o.borrow_mut().clear());
        let hooks = DrawingHooks {
            map_markers_before: || {},
            map_markers_after: || {},
            needs_main_safe_point: || false,
            needs_sim_safe_point: || false,
            sim_safe_point: || {},
            reconcile_extensions: |_| false,
            poll_display_outside: || {},
            after_participants: |world, generation, submit| submit(world, generation),
            interact: |_, _, _| Default::default(),
            reserve_input: |_, _, _| Ok(()),
            close_extension_panels: || {},
            refresh_army_panel: |_, _| {},
            set_selected_army_id: |_| {},
            recheck_input: |_, _| Ok(()),
            missing_color_is_silent: |_| false,
            prepare_autosave: |save| Box::new(save),
            prepare_scene: |_| {
                ORDER.with(|o| o.borrow_mut().push("prepare_scene"));
                Ok(())
            },
            prepare_scene_for_wheel: |_, _| Ok(()),
            hit_list_top_owner: |_| Ok(None),
            hit_list_any_owner_at: |_, _, _| Ok(false),
        };
        prepare_scene_with(|| ORDER.with(|o| o.borrow_mut().push("grow_font_pages")), None, &Memory { base: 0 }).unwrap();
        assert!(ORDER.with(|o| o.borrow().is_empty()), "unwired prepare_scene must be a no-op");
        prepare_scene_with(|| ORDER.with(|o| o.borrow_mut().push("grow_font_pages")), Some(&hooks), &Memory { base: 0 }).unwrap();
        let events = ORDER.with(|o| std::mem::take(&mut *o.borrow_mut()));
        assert_eq!(events, ["grow_font_pages", "prepare_scene"]);
    }
    #[test]
    fn coalesce_mouse_motion_collapses_contiguous_runs_preserves_order_and_guards_iteration() {
        use super::*;
        use eu4_harmony_core_native::test_image::Object;
        let m = Memory { base: 0 };
        let make_node = |kind: i32, action: i32, subtype: i32, xrel: i32, yrel: i32, handled: u16| {
            let n = Object::new(EVENT_NODE_SIZE)
                .i32(EVENT_KIND, kind)
                .i32(EVENT_ACTION, action)
                .i32(EVENT_SUBTYPE, subtype)
                .i32(EVENT_XREL, xrel)
                .i32(EVENT_YREL, yrel);
            n.set(EVENT_HANDLED, &handled.to_le_bytes());
            n
        };
        let link = |nodes: &[&Object]| {
            for (i, node) in nodes.iter().enumerate() {
                let prev = if i == 0 { 0 } else { nodes[i - 1].at() as u64 };
                let next = if i + 1 == nodes.len() { 0 } else { nodes[i + 1].at() as u64 };
                node.set(EVENT_PREV, &prev.to_le_bytes());
                node.set(EVENT_NEXT, &next.to_le_bytes());
            }
            let list = Object::new(0x20);
            list.set(0, &(nodes.first().map_or(0, |n| n.at()) as u64).to_le_bytes());
            list.set(EVENT_LIST_TAIL, &(nodes.last().map_or(0, |n| n.at()) as u64).to_le_bytes());
            list.set(EVENT_LIST_COUNT, &(nodes.len() as i32).to_le_bytes());
            list.set(EVENT_LIST_ITERATING, &[0]);
            list
        };

        // 1. Contiguous runs split by a click and a handled motion node:
        //    [M1, M2, M3, CLICK, M4_HANDLED, M5, M6] -> [M3, CLICK, M4_HANDLED, M6]
        let m1 = make_node(0, 1, 0, 2, -3, 0);
        let m2 = make_node(0, 1, 0, 5, 1, 0);
        let m3 = make_node(0, 1, 0, -1, 4, 0);
        let click = make_node(0, 3, 1, 0, 0, 0);
        let m4_handled = make_node(0, 1, 0, 10, 10, 1);
        let m5 = make_node(0, 1, 0, 7, -2, 0);
        let m6 = make_node(0, 1, 0, 3, 8, 0);
        let list = link(&[&m1, &m2, &m3, &click, &m4_handled, &m5, &m6]);

        let mut freed = Vec::new();
        let dropped = coalesce_mouse_motion_events_with(&m, list.at(), |addr| freed.push(addr));
        assert_eq!(dropped, 3);
        assert_eq!(freed, [m1.at(), m2.at(), m5.at()]);
        assert_eq!(m.ptr(list.at()).unwrap(), m3.at());
        assert_eq!(m.ptr(list.at() + EVENT_LIST_TAIL).unwrap(), m6.at());
        assert_eq!(m.i32(list.at() + EVENT_LIST_COUNT).unwrap(), 4);
        assert_eq!(m.i32(m3.at() + EVENT_XREL).unwrap(), 6);
        assert_eq!(m.i32(m3.at() + EVENT_YREL).unwrap(), 2);
        assert_eq!(m.i32(m6.at() + EVENT_XREL).unwrap(), 10);
        assert_eq!(m.i32(m6.at() + EVENT_YREL).unwrap(), 6);

        // Verify bidirectional links across the surviving nodes.
        let expected = [m3.at(), click.at(), m4_handled.at(), m6.at()];
        let mut forward = Vec::new();
        let mut cur = m.ptr(list.at()).unwrap();
        while cur != 0 {
            forward.push(cur);
            cur = m.ptr(cur + EVENT_NEXT).unwrap();
        }
        assert_eq!(forward, expected);
        let mut backward = Vec::new();
        let mut cur = m.ptr(list.at() + EVENT_LIST_TAIL).unwrap();
        while cur != 0 {
            backward.push(cur);
            cur = m.ptr(cur + EVENT_PREV).unwrap();
        }
        backward.reverse();
        assert_eq!(backward, expected);

        // 2. Re-entrancy guard (`iterating != 0`) leaves the list untouched.
        let a = make_node(0, 1, 0, 1, 1, 0);
        let b = make_node(0, 1, 0, 2, 2, 0);
        let locked = link(&[&a, &b]);
        locked.set(EVENT_LIST_ITERATING, &[1]);
        let mut freed_locked = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, locked.at(), |addr| freed_locked.push(addr)), 0);
        assert!(freed_locked.is_empty());
        assert_eq!(m.i32(locked.at() + EVENT_LIST_COUNT).unwrap(), 2);

        // 3. Single motion node is kept untouched.
        let single = make_node(0, 1, 0, 4, -5, 0);
        let single_list = link(&[&single]);
        let mut freed_single = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, single_list.at(), |addr| freed_single.push(addr)), 0);
        assert!(freed_single.is_empty());
        assert_eq!(m.i32(single_list.at() + EVENT_LIST_COUNT).unwrap(), 1);

        // 4. Empty list is a safe no-op.
        let empty_list = link(&[]);
        let mut freed_empty = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, empty_list.at(), |addr| freed_empty.push(addr)), 0);
        assert!(freed_empty.is_empty());

        // 5. All-motion list collapses to the final node, preserving its (x, y)
        //    and saturating extreme xrel/yrel sums.
        let x1 = make_node(0, 1, 0, i32::MAX, i32::MIN, 0).i32(0x20, 100).i32(0x24, 200);
        let x2 = make_node(0, 1, 0, 5, -5, 0).i32(0x20, 640).i32(0x24, 360);
        let all_motion = link(&[&x1, &x2]);
        let mut freed_all = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, all_motion.at(), |addr| freed_all.push(addr)), 1);
        assert_eq!(freed_all, [x1.at()]);
        assert_eq!(m.ptr(all_motion.at()).unwrap(), x2.at());
        assert_eq!(m.ptr(all_motion.at() + EVENT_LIST_TAIL).unwrap(), x2.at());
        assert_eq!(m.i32(all_motion.at() + EVENT_LIST_COUNT).unwrap(), 1);
        assert_eq!(m.i32(x2.at() + 0x20).unwrap(), 640);
        assert_eq!(m.i32(x2.at() + 0x24).unwrap(), 360);
        assert_eq!(m.i32(x2.at() + EVENT_XREL).unwrap(), i32::MAX);
        assert_eq!(m.i32(x2.at() + EVENT_YREL).unwrap(), i32::MIN);

        // 6. Non-coalescable variants (subtype != 0, high byte of u16 handled,
        //    pending_delete != 0) are left untouched.
        let sub_nonzero = make_node(0, 1, 1, 1, 1, 0);
        let hi_handled = make_node(0, 1, 0, 1, 1, 0x0100);
        let pend_del = make_node(0, 1, 0, 1, 1, 0).u8(EVENT_PENDING_DELETE, 1);
        let plain = make_node(0, 1, 0, 1, 1, 0);
        let variants = link(&[&sub_nonzero, &hi_handled, &pend_del, &plain]);
        let mut freed_var = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, variants.at(), |addr| freed_var.push(addr)), 0);
        assert!(freed_var.is_empty());

        // 7. Corrupted list invariants (count < 2, tail == node, broken prev)
        //    abort safely without freeing nodes.
        let c1 = make_node(0, 1, 0, 1, 1, 0);
        let c2 = make_node(0, 1, 0, 2, 2, 0);
        let bad_count = link(&[&c1, &c2]);
        bad_count.set(EVENT_LIST_COUNT, &1i32.to_le_bytes());
        let mut freed_bad = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, bad_count.at(), |addr| freed_bad.push(addr)), 0);
        assert!(freed_bad.is_empty());

        bad_count.set(EVENT_LIST_COUNT, &2i32.to_le_bytes());
        bad_count.set(EVENT_LIST_TAIL, &(c1.at() as u64).to_le_bytes());
        assert_eq!(coalesce_mouse_motion_events_with(&m, bad_count.at(), |addr| freed_bad.push(addr)), 0);
        assert!(freed_bad.is_empty());

        // 8. Coalescing a 300-node motion backlog collapses the run to one node
        //    ahead of a trailing wheel event.
        let motions: Vec<Object> = (0..300).map(|_| make_node(0, 1, 0, 1, 0, 0)).collect();
        let wheel = make_node(0, 3, 4, 0, 0, 0);
        let mut refs: Vec<&Object> = motions.iter().collect();
        refs.push(&wheel);
        let backlog = link(&refs);
        let mut freed_backlog = Vec::new();
        assert_eq!(coalesce_mouse_motion_events_with(&m, backlog.at(), |addr| freed_backlog.push(addr)), 299);
        assert_eq!(m.i32(backlog.at() + EVENT_LIST_COUNT).unwrap(), 2);
        assert!(event_list_has_wheel(&m, backlog.at()), "coalesced list preserves trailing wheel event");
    }

    #[test]
    fn live_single_player_idler_covers_pre_bootstrap_construction_and_excludes_menus_and_multiplayer() {
        use super::*;
        use eu4_harmony_core_native::test_image::{Image, Object};
        let image = Image::new();
        let m = image.memory();
        let handler = Object::new(0x10).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let remote_handler = Object::new(0x10).u64(0, 0xcafe_babe);
        let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
        let idler = Object::new(InGameIdler::MULTIPLAYER + 8).u64(0, m.at(MAP_MANAGER) as u64);
        let frontend = Object::new(0x40).u64(0, 0xdead_beef);
        let app = Object::new(APP_SESSION + 8).u64(Application::CURRENT_IDLER, idler.at() as u64).u64(APP_SESSION, session.at() as u64).u8(APP_MINIMIZED, 1);
        // Leave WORLD null to prove main-thread gating never dereferences globals::WORLD.
        image.u64(APP, app.at() as u64).u64(WORLD, 0);

        // Single-player CInGameIdler during 0x81af10 (even while minimized and before bootstrap).
        assert!(!live_multiplayer_session_with(m));
        assert_eq!(live_single_player_idler_with(m), Some(idler.at()));

        // Main menu CFrontend must never be treated as an ordered in-game idler or multiplayer.
        app.set(Application::CURRENT_IDLER, &(frontend.at() as u64).to_le_bytes());
        assert!(!live_multiplayer_session_with(m));
        assert_eq!(live_single_player_idler_with(m), None);
        app.set(Application::CURRENT_IDLER, &(idler.at() as u64).to_le_bytes());
        assert_eq!(live_single_player_idler_with(m), Some(idler.at()));

        // Multiplayer flag on InGameIdler or non-local session handler disables ordered mode immediately.
        idler.set(InGameIdler::MULTIPLAYER, &[1]);
        assert!(live_multiplayer_session_with(m));
        assert_eq!(live_single_player_idler_with(m), None);
        idler.set(InGameIdler::MULTIPLAYER, &[0]);

        session.set(SESSION_HANDLER, &(remote_handler.at() as u64).to_le_bytes());
        assert!(live_multiplayer_session_with(m));
        assert_eq!(live_single_player_idler_with(m), None);
        session.set(SESSION_HANDLER, &(handler.at() as u64).to_le_bytes());

        // Returning idler rejects single-player idler resolution.
        idler.set(InGameIdler::RETURN, &[1]);
        assert_eq!(live_single_player_idler_with(m), None);
        idler.set(InGameIdler::RETURN, &[0]);
        assert_eq!(live_single_player_idler_with(m), Some(idler.at()));
    }
}
