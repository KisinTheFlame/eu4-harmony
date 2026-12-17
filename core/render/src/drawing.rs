//! The OS thread owns input, native widgets and the normal frame clock.
//! Native session work runs on a single consumer. It can lend the world
//! for one interface invocation, but it cannot present or start another
//! command batch on its own. The drawing thread takes ordered device
//! commands, without borrowing the world or holding the presentation lock.
mod actions;
mod alerts;
mod ambient;
mod animations;
mod arrows;
mod borders;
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
mod crossings;
mod deferred;
mod flags;
mod glyphs;
mod gui;
mod icons;
pub mod interaction;
mod map;
mod meshes;
mod minimap;
mod names;
mod pacing;
pub mod panels;
mod parallel;
mod particles;
mod prepare;
mod presentation;
pub mod resources;
mod routes;
mod schedule;
mod slides;
mod snapshot;
mod staged;
mod stats;
mod straits;
mod textures;
mod tooltip;
mod ui;
mod vegetation;
mod weather;
mod world;

pub use alerts::AlertTooltips;
pub use crossings::guard_panel_change;
pub use icons::{begin_map_icons, retire_map_icon};
pub use staged::{input_active, SceneInput};
pub use tooltip::{
    defer_truncated_tooltip, display_tooltip, finish_tooltip, reject_nested_tooltip, retain_tooltip, tooltip_button_destroyed, tooltip_supplied,
    TooltipContent, TooltipRequest,
};

use crate::d3d9::{stream, uploads::vertices};
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::gui::{
    classes::EDIT_BOX_LISTENER,
    edit_box,
    element::ALLOWS_WHEEL,
    events::NEXT as EVENT_NEXT,
    functions::SETUP_RENDER_STATE,
    globals::{MANAGER as GUI_MANAGER, OTHER_CAMERA, SCALE as GRAPHICS_GLOBAL},
    manager::FOCUSED_LISTENER,
    mouse_input::{BUTTON as EVENT_SUBTYPE, DEVICE as EVENT_KIND},
    scene::FIRST_SCENE_WALK_START as GUI_WALK_START,
};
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
use pacing::{DeadlineWake, ForwardedInput, FrameRateConfig, L2Request, MsgWakeMode};
use presentation::Presentation;
use schedule::{AutosaveCheckAction, DeferredCleanup, FrameHost, GuiHintsSnapshot, L1CameraState, MidDayYieldState, Scheduler};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use world::{Access, Executor, Loan, Session, Work};

pub const SPEED_UP: SpeedUp = SpeedUp::new("drawing-thread", "frames", super::drawing_points, false);

/// `CInGameIdler` (`MAP_MANAGER`) vtable slot `+0x20` (`INGAME_FRAME`).
const INGAME_FRAME_SLOT: usize = 0x20;
type InGameFrame = unsafe extern "C" fn(usize, u8);
static ORIGINAL_INGAME_FRAME: AtomicUsize = AtomicUsize::new(0);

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
const LOCAL_HANDLER_VTABLE: usize = 0x1d96178;
const LOCAL_HANDLER_QUEUE: usize = 0x118;
const LOCAL_HANDLER_LIST_COUNT: usize = 0xd8;
const TBB_QUEUE_HEAD: usize = 0x0;
const TBB_QUEUE_TAIL: usize = 0x80;
const TBB_QUEUE_INVALID: usize = 0x110;

/// World field toggled around mid-day frames (`0x769efb`, `0x769f24`).
const WORLD_IN_MID_DAY: usize = 0x1e18;
const IDLER_INPUT_ENABLED: usize = 0x1607;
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
    /// Submit a diplomatic redraw once the outermost participant batch has
    /// flushed its simulation changes. The world and generation are identities.
    pub after_participants: fn(World, u64, fn(World, u64)),
    /// Process input under the presentation ticket with this scene's published values.
    pub interact: fn(&Memory, usize, &SceneInput) -> interaction::Progress,
    /// Remember the destination of native input still on a projected page.
    pub reserve_input: fn(&Memory, usize, bool) -> eu4_harmony_core_base::Result<()>,
    /// Verify it after navigation, immediately before native dispatch.
    pub recheck_input: fn(&Memory, usize, bool) -> eu4_harmony_core_base::Result<()>,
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
const APP_IDLER: usize = 0x40;
const PDX_MAP: usize = 0x58;
const APP_QUITS: usize = 0x83;
const APP_FOCUS: usize = 0xb8;
const APP_PUMP_QUITS: usize = 0x2f8;
const APP_MINIMIZED: usize = 0x2f9;
const APP_SESSION: usize = 0x370;
pub(super) const GRAPHICS_PRESENT_OK: usize = 0x530;
/// The console's debug country, whose values the debug text works out.
const DEBUG_COUNTRY: usize = 0x2340040;
/// First GUI scene pass walk gate (`0x14dd049`).
const GUI_WALK_GATE: usize = 0x14dd049;
const GUI_DRAW_LIST_CALL: usize = 0x14dd2b2;
const GUI_DRAW_LIST_OFFSET: usize = 0x298;
/// The game's check for a frame inside a day (`0x769ea0`).
const FRAME_CHECK: usize = 0x769ea0;
type FrameCheck = unsafe extern "C" fn(usize, u8, usize, u32);
static ORIGINAL_FRAME_CHECK: Function<FrameCheck> = Function::new();
/// The camera's update (`0x109bee0`) and its frame-length load at `0x831192`
/// (`movss xmm0, [r14 + 0x1658]`) inside `CInGameIdler::HandleInput`.
const CAMERA_LENGTH: usize = 0x831192;
const CAMERA_LENGTH_TAKEN: usize = 0x83119b;
const CAMERA_UPDATE: GameFunction<5> = GameFunction::at(0x109bee0);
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
/// [`next_unpaused_day_due`], installed unconditionally via [`super::present`]
/// even when the `drawing-thread` speed-up is routed to the game path.
pub(super) fn frame_pacing_points() -> Vec<Point> {
    vec![
        Point::keep(0x14c2600, "48 8d 77 40", "the application's current idler slot").uses(&[APP_IDLER]),
        Point::keep(0x769fb7, "48 8b 87 70 03 00 00 48 8b 48 58", "session command handler pointer").uses(&[APP_SESSION, SESSION_HANDLER]),
        Point::method(LOCAL_HANDLER_VTABLE, 0x0, 0x15800d0, "local command handler vtable"),
        Point::keep(0x14c2692, "80 bf f9 02 00 00 00 74 18", "the frame's minimized check").uses(&[APP_MINIMIZED]),
        Point::keep(0x14c2dd0, "44 38 b6 f8 02 00 00 75 48", "the run's loop, the pump's quit").uses(&[APP_PUMP_QUITS]),
        Point::keep(0x14c2e18, "44 38 b6 83 00 00 00 74 af", "the run's loop, the quit").uses(&[APP_QUITS]),
    ]
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(MAP_MANAGER, INGAME_FRAME_SLOT, INGAME_FRAME, "in-game idler frame")
            .redirected(ingame_frame_hook as *const () as usize, &ORIGINAL_INGAME_FRAME),
        Point::keep(SESSION_UPDATE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "session update"),
        Point::observe(IN_GAME_INPUT, IN_GAME_INPUT_BYTES, "verify projected input before native dispatch", 1, Some(recheck_input), None),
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
        Point::keep(0x769efb, "c6 81 18 1e 00 00 01", "world mid-day frame flag").uses(&[WORLD_IN_MID_DAY]),
        Point::keep(0x81501b, "41 80 bd 07 16 00 00 00", "in-game input enabled after drawing").uses(&[IDLER_INPUT_ENABLED]),
        Point::keep(0x109e7a1, "8b 43 50 85 c0 75 3d 8b 43 18 83 f8 04", "camera input event kind and wheel subtype").uses(&[EVENT_KIND, EVENT_SUBTYPE]),
        Point::keep(
            0x109e7e5,
            "83 f8 01 75 54 8b 03 85 c0 74 4e 83 7b 08 ff 74 48 3d 52 00 00 40",
            "camera input keyboard event arrow-key check",
        ),
        Point::keep(0x109ebf6, "48 8b 05 f3 a8 2a 01 48 8b 88 30 01 00 00 48 85 c9 74 0b 38 91 8a 00 00 00", "hovered GUI element wheel guard")
            .uses(&[GUI_MANAGER, GUI_HOVERED, ALLOWS_WHEEL]),
        Point::keep(0x15801e0, "48 8b 95 18 01 00 00 48 8b 8a 80 00 00 00 90 4c 8b 02 90 48 8b 82 80 00", "local command handler concurrent queue")
            .uses(&[LOCAL_HANDLER_QUEUE, TBB_QUEUE_TAIL, TBB_QUEUE_HEAD]),
        Point::keep(0x1580200, "48 8b 82 10 01 00 00 90 49 03 c0 48 3b c8", "local command handler concurrent queue invalid count")
            .uses(&[TBB_QUEUE_INVALID]),
        Point::keep(0x158030b, "8b 95 d8 00 00 00 48 89 85 d0 00 00", "local command handler queued list count").uses(&[LOCAL_HANDLER_LIST_COUNT]),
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
    .chain(particles::points())
    .chain(routes::points())
    .chain(minimap::points())
    .chain(names::points())
    .chain(glyphs::points())
    .chain(gui::points())
    .chain(straits::points())
    .chain(vegetation::points())
    .chain(weather::points())
    .chain(crossings::points())
    .chain(parallel::points())
    .chain(deferred::points())
    .chain(flags::points())
    .chain(actions::points())
    .chain(panels::points())
    .chain(alerts::points())
    .chain(resources::points())
    .chain(tooltip::points())
    .chain(ui::points())
    .chain(icons::points())
    .chain(slides::points())
    .chain(animations::points())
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

/// Thread ID currently executing a prepared concurrent/L1 `0x8183b0` draw
/// (either `main_thread()` or `0`). Checked by `HEAD_HOOK` and `MAP_LENGTH_HOOK`.
static PREPARED_DRAW_THREAD: AtomicU32 = AtomicU32::new(0);
/// Non-zero while the OS main thread is inside a concurrent L1 or prepared-draw
/// presentation section holding `PresentationLock` (covering `move_camera_l1`,
/// L1 icon/tooltip/slide updates, `flush_textures`, and `0x8183b0`), so
/// `LOCK_ORDER` learns every game lock taken concurrently with simulation.
static PRESENTATION_LOCK_LEARNING: AtomicU32 = AtomicU32::new(0);
/// Frame delta in seconds (`f32::to_bits()`) fed to `0x10a59a0` during
/// prepared/L1 draws.
static DRAWING_LENGTH: AtomicU32 = AtomicU32::new(0);
/// Non-zero while `CAMERA_LENGTH_HOOK` should replace `[r14 + 0x1658]` with
/// `CAMERA_LENGTH_VALUE` (wall-clock `dt` since the previous camera update).
static CAMERA_LENGTH_OVERRIDE: AtomicU32 = AtomicU32::new(0);
/// Wall-clock delta in seconds (`f32::to_bits()`) fed to `0x109bee0` on full
/// and L2 frames so camera pan/zoom speed stays strictly 1.0x wall-clock time.
static CAMERA_LENGTH_VALUE: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Coordinates main-thread frame turns (L1/L2/full), L1 camera routing,
    /// pacing policy, and re-entrant hook state.
    static TURN: Scheduler = Scheduler::new(Instant::now());
    /// Tracks main-thread frame-time delta and periodic log counters.
    static MAIN_LOOP: RefCell<MainLoopState> = RefCell::new(MainLoopState::new());
}

struct MainLoopState {
    last_frame: Instant,
    logged: Instant,
    last_l1_drawn: u64,
    last_full_drawn: u64,
    frame_times: stats::FrameTimeStats,
}

impl MainLoopState {
    fn new() -> Self {
        let now = Instant::now();
        Self { last_frame: now, logged: now, last_l1_drawn: 0, last_full_drawn: 0, frame_times: stats::FrameTimeStats::new() }
    }
}

/// RAII scope marking the OS main thread as executing concurrent presentation
/// work under `PresentationLock` so `LOCK_ORDER` records every game lock it
/// acquires (including `move_camera_l1`, L1 updates, and draw).
struct LearnLocksGuard(u32);

impl LearnLocksGuard {
    fn enter() -> Self {
        let prev = PRESENTATION_LOCK_LEARNING.swap(eu4_harmony_core_base::thread_id(), Ordering::AcqRel);
        Self(prev)
    }
}

impl Drop for LearnLocksGuard {
    fn drop(&mut self) {
        PRESENTATION_LOCK_LEARNING.store(self.0, Ordering::Release);
    }
}

mid_hook! {
    GUI_WALK_GATE_HOOK(ctx) -> Walk = GUI_WALK_START, Draw = GUI_DRAW_LIST_CALL => {
        let setup: unsafe extern "C" fn(usize) =
            unsafe { std::mem::transmute(eu4_harmony_core_native::hooked_memory().at(SETUP_RENDER_STATE.rva())) };
        ctx.rcx = ctx.r14;
        unsafe { setup(ctx.r14) };
        if reuse_gui_lists(ctx.r14) {
            ctx.rdi = ctx.r14.wrapping_add(GUI_DRAW_LIST_OFFSET);
            Exit::Draw
        } else {
            Exit::Walk
        }
    }
}

fn reuse_gui_lists(graphics: usize) -> bool {
    if !is_prepared_draw() {
        return false;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let other_camera = m.u8(m.at(OTHER_CAMERA)).is_ok_and(|b| b != 0);
    staged::can_reuse_gui_lists(graphics, other_camera)
}

mid_hook! {
    CAMERA_LENGTH_HOOK(ctx) -> Done = CAMERA_LENGTH_TAKEN => {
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

static PRESENTATION: Presentation = Presentation::new();
static WORLD_EXECUTOR: Executor = Executor::new();
static PACING: FrameRateConfig = FrameRateConfig::new();

struct DrawingStats {
    l1_drawn: AtomicU64,
    l1_skipped: AtomicU64,
    l1_held_no_draw: AtomicU64,
    full_drawn: AtomicU64,
    inline_drawn: AtomicU64,
    async_saves: AtomicU64,
}

impl DrawingStats {
    const fn new() -> Self {
        Self {
            l1_drawn: AtomicU64::new(0),
            l1_skipped: AtomicU64::new(0),
            l1_held_no_draw: AtomicU64::new(0),
            full_drawn: AtomicU64::new(0),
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

fn sim_holds() -> bool {
    PRESENTATION.sim_holds_presentation()
}

pub fn main_holds() -> bool {
    PRESENTATION.main_holds_presentation()
}

/// Process device receipts only when no simulation crossing can be
/// changing the game's presentation state. Leave busy receipts queued.
pub(super) fn try_with_presentation(f: impl FnOnce()) {
    if let Some(_pres) = PRESENTATION.try_present() {
        f();
    }
}

/// Whether the simulation thread currently holds `PresentationLock` (for
/// write-watch classification).
#[cfg(feature = "dev")]
pub fn sim_holds_presentation() -> bool {
    PRESENTATION.sim_holds_presentation()
}

/// Whether the current main-thread operation excludes concurrent simulation
/// presentation crossings.
pub fn main_owns_presentation() -> bool {
    on_main() && (!drawing_on() || main_holds())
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

/// Whether the current thread is executing simulation work off the OS main
/// thread (`ThreadRole::Simulation` or `ThreadRole::SimParallelWorker`) while
/// the simulation thread owns the world (`SimPhase::Running`).
///
/// Main-thread parallel workers (`ThreadRole::MainParallelWorker`) and
/// unrelated asynchronous background threads (`ThreadRole::Background`) return
/// `false` without taking simulation crossings or presentation locks.
fn on_sim_work() -> bool {
    drawing_on() && eu4_harmony_core_base::current_thread_role().in_simulation_domain() && PRESENTATION.is_sim_running()
}

/// Whether the current thread is executing an already-prepared (`0x8183b0`)
/// draw pass (either right after releasing exclusive world access on a full/L2 frame, or
/// on an L1 presentation-only frame).
pub fn is_prepared_draw() -> bool {
    let tid = PREPARED_DRAW_THREAD.load(Ordering::Acquire);
    tid != 0 && tid == eu4_harmony_core_base::thread_id()
}

/// Whether the current OS main thread is inside a concurrent presentation
/// section holding `PresentationLock` whose acquired game locks must be
/// recorded in `LOCK_ORDER`.
pub(super) fn is_learning_presentation_locks() -> bool {
    let tid = PRESENTATION_LOCK_LEARNING.load(Ordering::Acquire);
    tid != 0 && tid == eu4_harmony_core_base::thread_id()
}

/// Acquires `PresentationLock` on the simulation thread (released by
/// [`day_ends`]) before touching UI/pause state during remote-control `advance`.
pub fn cross_presentation_for_sim() {
    if on_sim() && drawing_on() && !sim_holds() {
        let _ = PRESENTATION.sim_cross_presentation();
    }
}

/// Whether at least one simulation-deferred event (`0x828c00`) is waiting to
/// open a `CEventWindow` on the OS main thread at frame preparation.
pub fn has_deferred_events() -> bool {
    deferred::has_deferred_events()
}

fn recording_icons() -> bool {
    TURN.with(Scheduler::should_stage_draw)
}

/// Signals that discrete L2 input (mouse click, non-arrow key press, or
/// scrollable GUI wheel) arrived on the OS main thread and needs a cooperative
/// mid-day yield if simulation is currently running.
pub fn request_l2_yield() {
    if drawing_on() {
        WORLD_EXECUTOR.request_input();
    }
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
        // Seed long-lived heap locks on the OS main thread before the
        // simulation thread exists so `LOCK_ORDER` keeps a single writer.
        if let Some(m) = eu4_harmony_core_native::memory() {
            crossings::seed_persistent_locks(m);
        }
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

    while let Some(dispatch) = WORLD_EXECUTOR.receive() {
        PRESENTATION.enter_simulation();
        match dispatch.work {
            Work::Commands(session) => {
                #[cfg(feature = "dev")]
                display_test::hold();
                run_session_update(&m, session);
            }
            Work::Save(save) => {
                #[cfg(feature = "dev")]
                display_test::hold_save();
                save();
                STATS.async_saves.fetch_add(1, Ordering::Relaxed);
            }
        }
        eu4_harmony_core_base::threads::clear_work_sets(eu4_harmony_core_base::WorkSetDomain::Simulation);
        PRESENTATION.leave_simulation();
        WORLD_EXECUTOR.complete(dispatch.request);
    }

    eu4_harmony_core_base::set_sim_thread(0);
    log!("drawing: simulation thread exited");
}

fn native_autosave() {
    let m = eu4_harmony_core_native::hooked_memory();
    let save: unsafe extern "C" fn() = unsafe { std::mem::transmute(m.at(DO_AUTOSAVE.rva())) };
    unsafe { save() };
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

    unsafe {
        let update: SessionUpdate = std::mem::transmute(m.at(SESSION_UPDATE.rva()));
        update(session);
    }

    if m.ptr(m.at(WORLD)).unwrap_or(0) != 0 {
        let zero = 0usize.to_le_bytes();
        let _ = m.write(session + SESSION_CALLBACK_CTX, &zero);
        let _ = m.write(session + SESSION_CALLBACK_FN, &zero);
    }
    let _ = m.write(rand_flag_at, &[saved_rand]);
}

/// Hook on `CInGameIdler::CheckAutoSave` (`0x826bc0`).
///
/// - During a mid-day L2 yielded frame (`is_normal = 0`), returns immediately
///   without clearing the autosave flags so the save never stalls L2 input and
///   instead runs cleanly at the imminent day boundary.
/// - During an unpaused single-player day-boundary frame on desktop Windows,
///   when Frame 2 of a **local** autosave (regular or ironman) is ready, clears
///   the flags, polls live Lua `save_data` on the OS main thread, and hands the
///   actual `0x5cbb00` serialization/file write to the simulation thread.
#[called_by_game]
unsafe extern "C" fn autosave_check_hook(idler: usize) {
    if on_main() {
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
        if matches!(action, AutosaveCheckAction::DeferMidDay | AutosaveCheckAction::Offloaded) {
            return;
        }
    }
    unsafe { ORIGINAL_AUTOSAVE_CHECK.get()(idler) };
}

fn should_offload_local_autosave(m: &Memory, idler: usize) -> bool {
    if single_player_session(m, idler).is_none() || game_paused(m, idler) != Some(false) {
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
    if m.u8(idler + IDLER_AUTOSAVE_REQUESTED).unwrap_or(0) == 0 || m.u8(idler + IDLER_AUTOSAVE_SHOWING).unwrap_or(0) == 0 {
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
    let ironman = m.u8(world + World::IRONMAN).unwrap_or(0) != 0;
    if ironman {
        m.u8(world + World::CLOUD_IRONMAN).is_ok_and(|b| b == 0)
    } else {
        m.ptr(m.at(SETTINGS)).and_then(|s| if s == 0 { Ok(1) } else { m.u8(s + SETTINGS_CLOUD_AUTOSAVE) }).is_ok_and(|b| b == 0)
    }
}

// Only this call belongs to the normal frame. Leave independent updates
// (including the one at ironman exit) alone. The caller ignores the result
// and still restores the callback and random flag before its graphics tail.
mid_hook! {
    FRAME_SESSION(ctx) -> Update = 0x20f872, Resume = 0x20f877 => {
        ctx.rcx = unsafe { *((ctx.rdi + APP_SESSION) as *const usize) };
        if on_main() && TURN.with(|turn| turn.resume_session(ctx.rcx)) {
            Exit::Resume
        } else {
            Exit::Update
        }
    }
}

/// Hook on `CWorld::CheckFrame` (`0x769ea0`).
///
/// On the simulation thread:
/// - releases any crossing presentation lock;
/// - fast-paths out on a single atomic load when no L2 input is waiting;
/// - otherwise lends the world without a presentation ticket while the OS
///   main thread runs one `is_normal = 0` L2 frame.
#[called_by_game]
unsafe extern "C" fn frame_check_hook(world: usize, flag: u8, third: usize, fourth: u32) {
    eu4_harmony_core_native::probes::frame_check_before();
    if on_sim() {
        WORLD_EXECUTOR.checkpoint(&PRESENTATION);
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
/// can protect graphics code pages without racing concurrent L1 drawing while
/// still keeping `frame_check_hook` (`0x769ea0`) active for day stretches.
#[cfg(feature = "dev")]
pub fn set_disable_sim_offload(disabled: bool) {
    DISABLE_SIM_OFFLOAD.store(disabled, Ordering::Release);
}

/// Enables logging deduplicated call stacks whenever the simulation thread hits
/// a low-level renderer fallback (`RENDERER_TABLE` / `BeginScene`) without
/// already holding the presentation lock from an enclosing high-level crossing.
#[cfg(feature = "dev")]
pub fn set_log_renderer_fallbacks(enabled: bool) {
    crossings::set_log_renderer_fallbacks(enabled);
}

/// Checks whether the current session is single-player with the native local
/// command handler (`0x1d96178`).
fn live_single_player_session(m: &Memory, idler: usize) -> Option<Session> {
    let world = m.ptr(m.at(WORLD)).ok().filter(|&w| w != 0)?;
    if m.i32(world + World::MULTIPLAYER).ok()? != 0 {
        return None;
    }
    let app = m.ptr(m.at(APP)).ok().filter(|&a| a != 0)?;
    if [APP_QUITS, APP_PUMP_QUITS, APP_MINIMIZED].iter().any(|&at| m.u8(app + at).ok() != Some(0)) {
        return None;
    }
    if m.u8(idler + InGameIdler::RETURN).ok()? != 0 {
        return None;
    }
    let session = m.ptr(app + APP_SESSION).ok().filter(|&s| s != 0)?;
    let handler = m.ptr(session + SESSION_HANDLER).ok().filter(|&h| h != 0)?;
    let vtable = m.ptr(handler).ok()?;
    if vtable != m.at(LOCAL_HANDLER_VTABLE) {
        return None;
    }
    Some(Session { world, session })
}

/// Checks whether the current single-player session may offload simulation work
/// off the main thread.
fn single_player_session(m: &Memory, idler: usize) -> Option<Session> {
    #[cfg(feature = "dev")]
    if DISABLE_SIM_OFFLOAD.load(Ordering::Acquire) {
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
/// interface receiver, both at handoff and during deferred replay.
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
        && m.ptr(app.addr() + APP_IDLER).ok()? == idler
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

/// A background save can postpone the batch that would have followed
/// this scene immediately. Compare both queue tickets, never just the
/// length. A partial transfer or an unstable read cannot certify a batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SavedBatch {
    player: Session,
    handler: usize,
    queue: usize,
    head: u64,
    tail: u64,
    ui_state: u64,
}

impl SavedBatch {
    fn capture(m: &Memory, idler: usize) -> Option<Self> {
        let player = single_player_session(m, idler)?;
        let handler = m.ptr(player.session + SESSION_HANDLER).ok()?;
        if m.u32(handler + LOCAL_HANDLER_LIST_COUNT).ok()? != 0 {
            return None;
        }
        let queue = m.ptr(handler + LOCAL_HANDLER_QUEUE).ok().filter(|&q| q != 0)?;
        let tail = m.u64(queue + TBB_QUEUE_TAIL).ok()?;
        let head = m.u64(queue + TBB_QUEUE_HEAD).ok()?;
        if head == tail || m.u64(queue + TBB_QUEUE_INVALID).ok()? != 0 || m.u64(queue + TBB_QUEUE_TAIL).ok()? != tail {
            return None;
        }
        Some(Self { player, handler, queue, head, tail, ui_state: eu4_harmony_core_native::speed_up::ui_state_seq() })
    }
}

/// Lock-free read of the local command handler's `tbb::concurrent_queue` and
/// staging list (`0x15801e0..0x158020e`, `0x158030b`) to check whether any
/// command (`DailyTick` or player/AI order) is queued.
fn local_command_queue_nonempty(m: &Memory, session: usize) -> bool {
    let Ok(handler) = m.ptr(session + SESSION_HANDLER) else {
        return false;
    };
    if handler == 0 {
        return false;
    }
    if m.u32(handler + LOCAL_HANDLER_LIST_COUNT).is_ok_and(|n| n > 0) {
        return true;
    }
    let Ok(queue) = m.ptr(handler + LOCAL_HANDLER_QUEUE) else {
        return false;
    };
    if queue == 0 {
        return false;
    }
    let Ok(tail1) = m.u64(queue + TBB_QUEUE_TAIL) else {
        return false;
    };
    let Ok(head) = m.u64(queue + TBB_QUEUE_HEAD) else {
        return false;
    };
    let Ok(tail2) = m.u64(queue + TBB_QUEUE_TAIL) else {
        return false;
    };
    if tail1 != tail2 {
        return true;
    }
    let Ok(invalid) = m.u64(queue + TBB_QUEUE_INVALID) else {
        return false;
    };
    tail1 != head.wrapping_add(invalid)
}

/// Replacement for `CInGameIdler::Update` (`0x1cb8460` vtable slot `+0x20`,
/// `0x8137c0`). Dispatches between:
/// - **L1 presentation-only frame** when the simulation thread is running and
///   no discrete L2 input is waiting;
/// - **L2 cooperative-yield frame** (`is_normal = 0`) when the simulation
///   thread is running and discrete L2 input arrived;
/// - **Day-boundary / paused full frame** (`is_normal = 1`) when the simulation
///   thread is idle.
#[called_by_game]
unsafe extern "C" fn ingame_frame_hook(idler: usize, is_normal: u8) {
    let orig: InGameFrame = unsafe { std::mem::transmute(ORIGINAL_INGAME_FRAME.load(Ordering::Acquire)) };
    // Even if simulation finishes during a display turn, a constructor
    // or a nested native update cannot acquire a page read from it.
    let _suspended = ui::suspend();
    if !on_main() || !drawing_on() || is_normal == 0 {
        unsafe { orig(idler, is_normal) };
        return;
    }

    let m = eu4_harmony_core_native::hooked_memory();
    let mut host = LiveHost { m: &m, orig: Some(orig), autosave: None };
    TURN.with(|t| t.step(&mut host, &PACING, idler));
    // Inline frames must finish native work even when both drawing
    // slots are occupied. Delay any backpressure for their sealed batch
    // until the world loan and presentation ticket have been returned.
    if !main_holds() {
        stream::pace();
    }
    maybe_log_stats(m.base);
}

struct LiveHost<'a> {
    m: &'a Memory,
    orig: Option<InGameFrame>,
    // Moves into the executor on handoff. A world change drops it here.
    autosave: Option<Autosave>,
}

impl FrameHost for LiveHost<'_> {
    type Frame = staged::Frame;
    fn submitted(&self) -> u64 {
        super::present::submitted()
    }
    fn drawing_full(&self) -> bool {
        stream::full()
    }
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn staged_active(&self) -> bool {
        staged::is_active()
    }

    fn poll_world(&mut self, needs_frame: bool) -> Access {
        WORLD_EXECUTOR.poll(needs_frame)
    }
    fn return_loan(&mut self, loan: Loan) {
        WORLD_EXECUTOR.return_loan(loan);
    }
    fn submit_commands(&mut self, session: Session) -> bool {
        WORLD_EXECUTOR.submit_commands(session)
    }
    fn has_l2_pending(&self) -> bool {
        WORLD_EXECUTOR.pending_input()
    }
    fn is_sim_busy(&self) -> bool {
        WORLD_EXECUTOR.busy()
    }
    fn request_l2_input(&mut self) {
        WORLD_EXECUTOR.request_from_display();
    }

    fn with_presentation_lock<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let _pres = PRESENTATION.acquire_presentation();
        let _owner = ui::owner(self.m, self.current_idler());
        f(self)
    }

    fn try_display<R: Default>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let Some(_pres) = PRESENTATION.try_present() else {
            return R::default();
        };
        let _learn = LearnLocksGuard::enter();
        f(self)
    }

    fn interact(&mut self, idler: usize) -> Option<interaction::Progress> {
        let hooks = HOOKS.get()?;
        let scene = staged::acquire(idler, self.crossing_held_back(), self.main_draws())?;
        // The native frame skips all dispatch after an occluded draw.
        // Application focus gates the map camera later, not GUI input.
        if self.m.u8(idler + IDLER_INPUT_ENABLED).ok()? == 0 {
            return None;
        }
        #[cfg(feature = "dev")]
        use eu4_harmony_core_native::probes;
        #[cfg(feature = "dev")]
        let sample = probes::begin_interaction();
        let progress = staged::interact(self.m, &scene, |input| (hooks.interact)(self.m, idler, input))?;
        if progress.changed() {
            staged::bump_gui_reuse_epoch();
            #[cfg(feature = "dev")]
            probes::end_interaction(sample, progress.sample());
        }
        Some(progress)
    }

    fn current_idler(&self) -> usize {
        self.m.ptr(self.m.at(APP)).and_then(|app| self.m.ptr(app + APP_IDLER)).unwrap_or(0)
    }

    fn crossing_held_back(&self) -> Option<usize> {
        crossings::holding_back()
    }

    fn display_refresh_rate(&self) -> u32 {
        super::d3d9::display_refresh_rate()
    }

    fn vsync_active(&self) -> bool {
        super::vsync::active()
    }

    fn screenshot_active(&self) -> bool {
        super::screenshot::is_active()
    }

    fn wait_for_l1_deadline(&mut self, until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
        wait_for_l1_deadline(until, wake_mode)
    }

    fn wait_unavailable(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, QS_ALLINPUT};
        let event = WORLD_EXECUTOR.pending_progress_event();
        let handles = [event as _];
        unsafe { MsgWaitForMultipleObjectsEx(u32::from(event != 0), handles.as_ptr(), 8, QS_ALLINPUT, 0) };
    }

    fn read_l1_camera_state(&self, idler: usize, can_live_hit_test: bool) -> Option<L1CameraState> {
        let read = || -> eu4_harmony_core_base::Result<L1CameraState> {
            if !interaction::desktop_camera(self.m, idler)? {
                return Ok(L1CameraState { camera_blocked: true, gui_blocks_wheel: false, edit_box_focused: false, has_wheel: false, has_arrow: false });
            }
            let events_addr = idler + InGameIdler::EVENTS;
            let has_wheel = event_list_has_wheel(self.m, events_addr);
            // Short-circuit when no wheel event is queued (avoids per-frame
            // `HIT_LIST` scans), and never dereference invalidated GUI lists
            // while a simulation crossing holds back L1 drawing.
            let blocks_wheel = if !has_wheel {
                false
            } else if !can_live_hit_test {
                true
            } else {
                staged::with_panels(self.m, idler, || Ok(gui_blocks_wheel(self.m) || gui_blocks_wheel_at_live_cursor(self.m)))?
            };
            Ok(L1CameraState {
                camera_blocked: false,
                gui_blocks_wheel: blocks_wheel,
                edit_box_focused: gui_edit_box_focused(self.m),
                has_wheel,
                has_arrow: event_list_has_arrow(self.m, events_addr),
            })
        };
        match read() {
            Ok(state) => Some(state),
            Err(e) => {
                log!("drawing: L1 camera update failed: {e}");
                None
            }
        }
    }

    fn reset_camera_dt(&mut self) {
        staged::reset_camera_dt();
    }

    fn run_camera_update_l1(&mut self, idler: usize, suppress_events: bool) {
        let update = || -> eu4_harmony_core_base::Result<()> {
            let event_list = if suppress_events { NO_EVENTS.as_ptr() as usize } else { idler + InGameIdler::EVENTS };
            let dt = staged::take_camera_l1_dt(Instant::now());
            let camera = self.m.ptr(idler + InGameIdler::CAMERA)?;
            let (a, b) = (self.m.ptr(idler + IDLER_CAMERA_A)?, self.m.ptr(idler + IDLER_CAMERA_B)?);
            let camera_update: unsafe extern "C" fn(usize, usize, usize, usize, f32) -> usize = unsafe { std::mem::transmute(self.m.at(CAMERA_UPDATE.rva())) };
            let advance = || unsafe { camera_update(camera, a, b, event_list, dt) };
            if !suppress_events && event_list_has_wheel(self.m, event_list) {
                staged::with_panels(self.m, idler, || interaction::with_wheel_hover(self.m, idler, advance))?;
            } else {
                advance();
            }
            Ok(())
        };
        if let Err(e) = update() {
            log!("drawing: L1 camera update failed: {e}");
        }
    }

    fn draw_l1_staged(&mut self, current: usize, held: Option<usize>, draw_started: Instant) -> bool {
        let Some(frame) = staged::acquire(current, held, must_draw_here(self.m)) else {
            if held.is_some() {
                STATS.l1_held_no_draw.fetch_add(1, Ordering::Relaxed);
            }
            return false;
        };
        let length = MAIN_LOOP.with(|s| {
            let mut s = s.borrow_mut();
            let dt = s.last_frame.elapsed().as_secs_f32().min(0.1);
            s.last_frame = draw_started;
            dt
        });
        let draw = || run_prepared_draw(self.m, &frame, length, true);
        #[cfg(feature = "dev")]
        let draw = || display_test::observe(self.m, &frame, draw);
        if !draw() {
            return false;
        }
        #[cfg(feature = "dev")]
        staged::note_displayed(&frame);
        STATS.l1_drawn.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn note_l1_skipped(&mut self) {
        STATS.l1_skipped.fetch_add(1, Ordering::Relaxed);
    }

    fn replay_deferred(&mut self) -> deferred::Replay {
        // Replaying navigation can itself open and refresh a page.
        let _pages = ui::frame(self.current_idler());
        // The worker may have finished between SDL delivery and polling.
        // In that case the suffix never went through local_input.
        let crossed = self.crossing_held_back().is_some();
        if crossed {
            panels::invalidate_pages();
        }
        if panels::has_projection() || (!crossed && staged::is_active()) {
            if let Some(hooks) = HOOKS.get() {
                let idler = self.current_idler();
                // A crossing can destroy the nodes in the native lists
                // without retiring the publication that supplied them.
                let result = if crossed {
                    TURN.with(Scheduler::navigation_lost);
                    (hooks.reserve_input)(self.m, idler, true)
                } else {
                    staged::with_panels(self.m, idler, || (hooks.reserve_input)(self.m, idler, false))
                };
                if let Err(error) = result {
                    log!("drawing: could not reserve projected input: {error}");
                    TURN.with(Scheduler::navigation_lost);
                }
            }
        }
        if TURN.with(Scheduler::cancelled) {
            return deferred::Replay::Other;
        }
        restore_panel_lists(self.m, crossed);
        if TURN.with(Scheduler::cancelled) {
            return deferred::Replay::Other;
        }
        let replay = minimap::prepare(|| {
            glyphs::prepare(|| {
                let replay = deferred::done(self.m);
                // Drain earlier simulation effects first. Submit the local prefix
                // in input order, before checking the native session queue or
                // dispatching the untouched suffix in the next interface pass.
                if !TURN.with(Scheduler::cancelled) {
                    let report = actions::replay(self.m);
                    if report.lost_navigation && !TURN.with(Scheduler::cancelled) {
                        TURN.with(Scheduler::navigation_lost);
                    }
                    let cancelled = TURN.with(Scheduler::cancelled);
                    let invalidated = crossed || replay == deferred::Replay::Invalidated || cancelled;
                    #[cfg(feature = "dev")]
                    if report.attempted || crossed {
                        let local = if report.interface_changed {
                            "interface"
                        } else if report.attempted {
                            "rejected"
                        } else {
                            "none"
                        };
                        let cause = if cancelled {
                            "reset"
                        } else if crossed {
                            "crossing"
                        } else if replay == deferred::Replay::Invalidated {
                            "deferred"
                        } else {
                            "local"
                        };
                        let effect = if invalidated { "invalidated" } else { local };
                        let sequence = staged::published_sequence().unwrap_or_default();
                        log!("drawing: GUI replay effect={effect} sequence={sequence} local={local} cause={cause}");
                    }
                    if invalidated {
                        return deferred::Replay::Invalidated;
                    }
                    if report.interface_changed {
                        return deferred::Replay::InterfaceChanged;
                    }
                }
                replay
            })
        });
        staged::bump_gui_reuse_epoch();
        replay
    }

    fn world_ptr(&self) -> usize {
        self.m.ptr(self.m.at(WORLD)).unwrap_or(0)
    }

    fn single_player_session(&self, idler: usize) -> Option<Session> {
        single_player_session(self.m, idler)
    }

    fn game_paused(&self, idler: usize) -> Option<bool> {
        game_paused(self.m, idler)
    }

    fn can_dispatch_paused(&self, idler: usize, session: Session) -> bool {
        owns_paused_session(self.m, idler, session) && can_dispatch_paused(self.m, session.session)
    }

    fn main_draws(&self) -> bool {
        main_draws(self.m)
    }

    fn same_live_world(&self, idler: usize, world_before: usize) -> bool {
        same_live_world(self.m, idler, world_before)
    }

    fn local_command_queue_nonempty(&self, session: usize) -> bool {
        local_command_queue_nonempty(self.m, session)
    }

    fn enter_mid_day_flags(&mut self, world: usize) -> MidDayYieldState {
        let rand_at = self.m.at(RANDOM_FORBIDDEN);
        let saved_rand = self.m.u8(rand_at).unwrap_or(1);
        let saved_daily = if world != 0 { self.m.u8(world + World::DAILY_UPDATE).unwrap_or(0) } else { 0 };
        let _ = self.m.write(rand_at, &[1]);
        if world != 0 {
            let _ = self.m.write(world + World::DAILY_UPDATE, &[1]);
            let _ = self.m.write(world + WORLD_IN_MID_DAY, &[1]);
        }
        MidDayYieldState { world, saved_rand, saved_daily }
    }

    fn restore_mid_day_flags_for_resume(&mut self, state: MidDayYieldState) {
        if state.world != 0 {
            let _ = self.m.write(state.world + World::DAILY_UPDATE, &[state.saved_daily]);
            let _ = self.m.write(state.world + WORLD_IN_MID_DAY, &[0]);
        }
        let _ = self.m.write(self.m.at(RANDOM_FORBIDDEN), &[state.saved_rand]);
    }

    fn restore_mid_day_flags_for_quiesce(&mut self, state: MidDayYieldState) {
        if state.world != 0 {
            let _ = self.m.write(state.world + World::DAILY_UPDATE, &[state.saved_daily]);
            let _ = self.m.write(state.world + WORLD_IN_MID_DAY, &[0]);
        }
        let _ = self.m.write(self.m.at(RANDOM_FORBIDDEN), &[0]);
    }

    fn restore_random_forbidden(&mut self, saved_rand: u8) {
        let _ = self.m.write(self.m.at(RANDOM_FORBIDDEN), &[saved_rand]);
    }

    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8) {
        if let Some(orig) = self.orig {
            let _pages = ui::frame(idler);
            restore_panel_lists(self.m, false);
            if TURN.with(Scheduler::cancelled) {
                return;
            }
            refresh_gui_hits_for_wheel(self.m, idler);
            if TURN.with(Scheduler::cancelled) {
                return;
            }
            let capture_for_l1 = TURN.with(Scheduler::should_stage_draw);
            let _dt = staged::enter_frame_dt_guards(&CAMERA_LENGTH_OVERRIDE, &CAMERA_LENGTH_VALUE, capture_for_l1);
            WORLD_EXECUTOR.begin_input_pass();
            minimap::prepare(|| unsafe { orig(idler, is_normal) });
        }
    }

    fn run_session_update_sync(&mut self, session: Session) {
        run_session_update(self.m, session);
    }

    fn prepare_autosave(&mut self) {
        self.autosave = HOOKS.get().map(|h| eu4_harmony_core_base::guarded("poll save data", || (h.prepare_autosave)(native_autosave)));
    }

    fn run_autosave(&mut self, allow_dispatch: bool) {
        // A reset before preparation leaves polling to the native writer.
        let save = self.autosave.take().unwrap_or_else(|| Box::new(native_autosave));
        WORLD_EXECUTOR.run_autosave(save, allow_dispatch);
    }

    fn read_gui_input_hints(&self) -> GuiHintsSnapshot {
        GuiHintsSnapshot { edit_box_focused: gui_edit_box_focused(self.m), cursor: super::input::client_cursor_now() }
    }

    fn complete_prepared_full_frame(&mut self) {
        super::present::complete_prepared_full_frame();
    }

    fn replay_finished(&mut self, replay: deferred::Replay) {
        staged::replay_finished(self.m, replay);
    }
    fn seal(&mut self, idler: usize) -> Option<Self::Frame> {
        staged::seal(self.m, idler)
    }
    fn finish_uploads(&mut self, frame: &Self::Frame) {
        staged::finish_uploads(self.m, frame);
    }
    fn draw(&mut self, frame: &Self::Frame, draw_started: Instant) -> bool {
        let length = MAIN_LOOP.with(|s| {
            let mut s = s.borrow_mut();
            let dt = s.last_frame.elapsed().as_secs_f32().min(0.1);
            s.last_frame = draw_started;
            dt
        });
        if !run_prepared_draw(self.m, frame, length, false) {
            return false;
        }
        STATS.full_drawn.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn drain_world(&mut self, on_main: bool, reset_world: bool, stop: bool) {
        if reset_world {
            actions::reset();
        }
        ui::reset();
        PRESENTATION.with_main_presentation_suspended(on_main, || {
            WORLD_EXECUTOR.drain(on_main, reset_world, stop);
            // No further world writes can enter the old stream. Complete
            // its draws before retiring any native or device resources.
            if on_main {
                super::present::drain();
            }
        });
    }

    fn cleanup_after_quiesce(&mut self, on_main: bool, deferred_cleanup: schedule::DeferredCleanup) {
        if on_main {
            let _pres = PRESENTATION.acquire_presentation();
            gui::release_projection(self.m);
        }
        if on_main && deferred_cleanup == schedule::DeferredCleanup::Drain {
            let _pres = PRESENTATION.acquire_presentation();
            snapshot::drain(self.m);
        } else {
            snapshot::release_resources();
        }
        staged::reset_all(self.m, on_main);
        if !on_main {
            return;
        }
        match deferred_cleanup {
            schedule::DeferredCleanup::Keep => {}
            schedule::DeferredCleanup::Drain => {
                let _pres = PRESENTATION.acquire_presentation();
                deferred::drain(self.m);
                // Replaying a final popup can bind new controls in the
                // outgoing world. They must not survive address reuse.
                actions::reset();
                deferred::free_meshes();
            }
            schedule::DeferredCleanup::Discard => {
                let _pres = PRESENTATION.acquire_presentation();
                deferred::discard();
                deferred::free_meshes();
            }
        }
        // Replaying deferred callbacks and draining layer snapshots can
        // enqueue final uploads. Keep those in this world too.
        if deferred_cleanup == schedule::DeferredCleanup::Drain {
            PRESENTATION.with_main_presentation_suspended(true, super::present::drain);
        }
    }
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
    if m.u8(idler + InGameIdler::RETURN).is_ok_and(|b| b != 0) {
        return false;
    }
    m.ptr(m.at(APP)).ok().is_some_and(|app| app != 0 && [APP_QUITS, APP_PUMP_QUITS].iter().all(|&at| m.u8(app + at).is_ok_and(|b| b == 0)))
}

/// Runs `0x8183b0(idler)` on the OS main thread with `HEAD` and `PASSES`
/// rebuilds skipped (already performed during `prepare`), while holding
/// `PresentationLock` through command recording only.
fn run_prepared_draw(m: &Memory, frame: &staged::Frame, length: f32, is_l1: bool) -> bool {
    let _learn = LearnLocksGuard::enter();
    let before = super::present::submitted();
    staged::draw_prepared(m, frame, length, is_l1) && super::present::submitted() != before
}

/// Hook at `0x815919` (`call 0x8183b0` inside `0x8137c0`).
///
/// Runs after `0x10a6d00` (map markers update), so deferred mesh deletions are
/// freed here before staging or inline drawing.
fn frame_draws(idler: usize) {
    minimap::before_draw();
    let m = eu4_harmony_core_native::hooked_memory();
    let _arrows = arrows::begin_draw(&m);
    deferred::free_meshes();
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
/// edit box needs the pending wheel/arrow event instead of the L1 map camera.
static NO_EVENTS: [usize; 2] = [0, 0];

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
    if !on_main() || !main_holds() || TURN.with(Scheduler::cancelled) {
        return;
    }
    if let Some(hooks) = HOOKS.get() {
        let m = eu4_harmony_core_native::hooked_memory();
        let lost = TURN.with(Scheduler::take_lost_navigation);
        if let Err(error) = (hooks.recheck_input)(&m, call.arg(0), lost) {
            log!("drawing: could not verify projected input: {error}");
        }
    }
}

/// A display pass can change which roots participate in all three
/// prepared lists without moving the cursor or opening a live page.
/// Restore live ordering before a native callback can inspect the lists.
fn restore_panel_lists(m: &Memory, crossed: bool) {
    if panels::take_rebuild() || crossed {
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
/// dispatches a pending wheel event when the cursor moved while L1 frames were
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
            log_once!("drawing: live L1 wheel hit-test failed: {e}");
            true
        }
    }
}

/// Whether a GUI edit box currently holds keyboard focus (`[GUI_MANAGER + 0x210]`).
fn gui_edit_box_focused(m: &Memory) -> bool {
    let focused = || -> eu4_harmony_core_base::Result<bool> {
        let gui = m.ptr(m.at(GUI_MANAGER))?;
        if gui == 0 {
            return Ok(false);
        }
        let listener = m.ptr(gui + FOCUSED_LISTENER)?;
        if listener == 0 || m.ptr(listener)? != m.at(EDIT_BOX_LISTENER) {
            return Ok(false);
        }
        Ok(m.u8(listener - edit_box::LISTENER + edit_box::FOCUSED)? != 0)
    };
    focused().unwrap_or(false)
}

/// Single unidirectional entry called by `window_input` for every game-bound
/// Win32 message: updates cursor-motion/drag state and requests a cooperative
/// mid-day L2 yield when required.
pub(super) fn note_forwarded_input(message: u32, forwarded_wparam: usize, lparam: isize) {
    let prepared_active = drawing_on() && staged::is_active();
    let sim_can_yield = prepared_active && WORLD_EXECUTOR.can_lend();
    let wheel_cursor =
        (message == windows_sys::Win32::UI::WindowsAndMessaging::WM_MOUSEWHEEL && prepared_active).then(super::input::client_cursor_now).flatten();
    let request = TURN.with(|t| {
        t.on_forwarded_input(ForwardedInput { message, wparam: forwarded_wparam, lparam, wheel_cursor, prepared_active, sim_can_yield, now: Instant::now() })
    });
    match request {
        L2Request::None => {}
        L2Request::Discrete => request_l2_yield(),
    }
}

fn high_res_timer() -> isize {
    use windows_sys::Win32::System::Threading::{CreateWaitableTimerExW, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS};
    thread_local! {
        static TIMER: isize = unsafe { CreateWaitableTimerExW(std::ptr::null(), std::ptr::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS) } as isize;
    }
    TIMER.with(|t| *t)
}

fn wait_for_frame_deadline(until: Instant) {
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

fn wait_for_l1_deadline(until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
    use windows_sys::Win32::System::Threading::{SetWaitableTimer, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT, QS_HOTKEY, QS_KEY, QS_MOUSEBUTTON, QS_SENDMESSAGE,
    };
    let idle_event = WORLD_EXECUTOR.progress_event();
    let timer = high_res_timer();
    let (wake_mask, wait_flags) = match wake_mode {
        MsgWakeMode::AllInput => (QS_ALLINPUT, MWMO_INPUTAVAILABLE),
        MsgWakeMode::AllNewInput => (QS_ALLINPUT, 0),
        MsgWakeMode::DiscreteInputOnly => (QS_KEY | QS_MOUSEBUTTON | QS_HOTKEY | QS_SENDMESSAGE, 0),
    };
    while Instant::now() < until {
        if WORLD_EXECUTOR.pending_input() || !WORLD_EXECUTOR.busy() {
            return DeadlineWake::SimIdle;
        }
        let remaining = until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        if timer == 0 || idle_event == 0 {
            std::thread::sleep(remaining.min(Duration::from_millis(1)));
            continue;
        }
        let due = -((remaining.as_nanos() as i64 / 100).max(1));
        let ok = unsafe { SetWaitableTimer(timer as _, &due, 0, None, std::ptr::null(), 0) } != 0;
        if !ok {
            std::thread::sleep(remaining.min(Duration::from_millis(1)));
            continue;
        }
        let handles = [timer as _, idle_event as _];
        let result = unsafe { MsgWaitForMultipleObjectsEx(handles.len() as u32, handles.as_ptr(), INFINITE, wake_mask, wait_flags) };
        if result == WAIT_OBJECT_0 {
            return DeadlineWake::Reached;
        }
        if result == WAIT_OBJECT_0 + 1 {
            return DeadlineWake::SimIdle;
        }
        if result == WAIT_OBJECT_0 + handles.len() as u32 {
            return DeadlineWake::MessageArrived;
        }
        // `WAIT_FAILED` or unexpected status: yield briefly instead of spinning.
        std::thread::sleep(remaining.min(Duration::from_millis(1)));
    }
    DeadlineWake::Reached
}

/// Quiesces the simulation thread back to `Idle` and clears staged presentation
/// artifacts before world-replacing transitions, idler switches, device resets,
/// or shutdown.
///
/// Releases `PresentationLock` temporarily while waiting on exclusive world access so a
/// simulation crossing can never AB-BA deadlock against the OS main thread. If
/// called inside a yielded mid-day L2 frame, restores the simulation thread's
/// live world flags before waking it to finish the day cleanly.
fn quiesce_simulation(drain_deferred: bool) {
    if on_sim() || on_sim_work() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let mut host = LiveHost { m: &m, orig: None, autosave: None };
    let cleanup = if drain_deferred { DeferredCleanup::Drain } else { DeferredCleanup::Keep };
    TURN.with(|t| t.quiesce(&mut host, on_main(), cleanup));
}

fn idler_switches() {
    let m = eu4_harmony_core_native::hooked_memory();
    quiesce_simulation(true);
    PRESENT_TIMING.reset();
    STATS.inline_drawn.store(0, Ordering::Relaxed);
    STATS.l1_skipped.store(0, Ordering::Relaxed);
    STATS.l1_held_no_draw.store(0, Ordering::Relaxed);
    STATS.async_saves.store(0, Ordering::Relaxed);
    MAIN_LOOP.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            state.frame_times.reset();
            state.logged = Instant::now();
            state.last_l1_drawn = STATS.l1_drawn.load(Ordering::Relaxed);
            state.last_full_drawn = STATS.full_drawn.load(Ordering::Relaxed);
        }
    });
    eu4_harmony_core_base::threads::clear_work_sets(eu4_harmony_core_base::WorkSetDomain::Main);
    #[cfg(feature = "dev")]
    crossings::flush_seen_for_dev(m.at(0usize));
    crossings::reset_lock_order(&m);
}

/// Quiesces any in-flight simulation day and flushes deferred main-thread calls
/// before a session transition, world reset, or in-game load on the OS main
/// thread.
pub fn quiesce_for_transition() {
    quiesce_simulation(true);
}

/// Quiesces simulation before a Direct3D 9 device reset on the OS main thread.
pub(super) fn device_reset() {
    quiesce_simulation(false);
}

pub fn tooltip_invalidated(owner: usize) {
    tooltip::owner_invalidated(owner);
}

/// Every function RVA guarded by crossing observers or deferred hooks in `drawing`.
pub fn guarded_crossing_rvas() -> Vec<u32> {
    let mut rvas = crossings::guarded_rvas();
    rvas.extend_from_slice(deferred::guarded_rvas());
    rvas
}

/// Sub-function address ranges `[lo, hi)` guarded by mid-function deferred hooks.
pub fn guarded_crossing_ranges() -> &'static [(u32, u32)] {
    deferred::guarded_ranges()
}

/// Earliest wall-clock instant by which the next unpaused single-player day is
/// due to be posted by `0x757ad0`, or `None` when paused or outside single
/// player. Keeps a low `frame_rate_limit` from sleeping past a faster custom
/// game speed.
fn next_unpaused_day_due(m: &Memory, app: usize, now: Instant) -> Option<Instant> {
    let idler = m.ptr(app + APP_IDLER).ok().filter(|&p| p != 0)?;
    let world = m.ptr(m.at(WORLD)).ok().filter(|&w| w != 0)?;
    if m.u8(world + World::CLEARING).ok()? != 0 {
        return None;
    }
    if m.ptr(world + World::MAP_MANAGER).ok()? != idler || m.ptr(idler).ok()? != m.at(MAP_MANAGER) {
        return None;
    }
    let _ = live_single_player_session(m, idler)?;
    if game_paused(m, idler) != Some(false) {
        return None;
    }
    let speed_idx = m.i32(world + World::SPEED).ok()?;
    let speeds = eu4_harmony_core_base::settings::current_game_speeds();
    let speed = speeds.get(speed_idx.clamp(0, 4) as usize).copied()?;
    let threshold = match speed.rate() {
        Some(rate) if rate.is_finite() && rate > 0.0 => 1.0 / rate,
        _ => return Some(now),
    };
    let accum = f32::from_bits(m.u32(world + World::DAY_ACCUMULATOR).ok()?);
    let remaining = if accum.is_finite() { (threshold - accum).clamp(0.0, threshold) } else { threshold };
    // Add 1 ms slack so EU4's f32 frame delta reliably crosses `threshold` on
    // wake; any tiny overshoot carries over via `tweaks::game_speed`.
    Some(now + Duration::from_secs_f32(remaining) + Duration::from_millis(1))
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
    if !main_holds() {
        stream::pace();
        if !stream::full() {
            stream::flush();
        }
    }
    let normal = (call.arg(1) & 0xff) != 0;
    if !normal {
        return;
    }
    // Display waits already wake on progress. Service an offered loan or
    // completion promptly even if it arrived just after a display wait.
    if drawing_on() && !WORLD_EXECUTOR.can_pace_idle() {
        return;
    }
    let now = Instant::now();
    let next_day_due = next_unpaused_day_due(&m, app, now);
    let until = TURN.with(|t| t.plan_idle_frame_wait(&PACING, now, super::vsync::active(), next_day_due, super::d3d9::display_refresh_rate));
    if let Some(until) = until {
        wait_for_frame_deadline(until);
    }
}

pub fn stop() {
    if STOPPED_ONCE.swap(true, Ordering::AcqRel) {
        return;
    }
    // Wait for any in-flight day/autosave to finish and join the simulation
    // thread BEFORE clearing `PACING` so deferrals and crossings stay active
    // until the simulation thread has completely exited.
    let m = eu4_harmony_core_native::hooked_memory();
    let mut host = LiveHost { m: &m, orig: None, autosave: None };
    TURN.with(|t| t.quiesce(&mut host, on_main(), DeferredCleanup::Discard));
    #[cfg(feature = "dev")]
    TURN.with(|t| t.log_pointer_stats());
    ui::log_stats();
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

/// Called from `session::day` (wired by `app`).
pub fn day_ends() {
    if !on_sim() {
        return;
    }
    PRESENTATION.sim_release_crossing();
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

fn direct3(m: &Memory, function: GameFunction<3>) -> unsafe extern "C" fn(usize, usize, usize) -> usize {
    unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(usize, usize, usize) -> usize>(m.at(function.rva())) }
}

fn maybe_log_stats(base: usize) {
    MAIN_LOOP.with(|s| {
        let mut s = s.borrow_mut();
        let elapsed = s.logged.elapsed();
        if elapsed < Duration::from_secs(10) {
            return;
        }
        let l1 = STATS.l1_drawn.load(Ordering::Relaxed);
        let skipped = STATS.l1_skipped.swap(0, Ordering::Relaxed);
        let held_no_draw = STATS.l1_held_no_draw.swap(0, Ordering::Relaxed);
        let full = STATS.full_drawn.load(Ordering::Relaxed);
        let inline = STATS.inline_drawn.swap(0, Ordering::Relaxed);
        let async_saves = STATS.async_saves.swap(0, Ordering::Relaxed);
        let secs = elapsed.as_secs_f64();
        let l1_fps = (l1 - s.last_l1_drawn) as f64 / secs;
        let full_fps = (full - s.last_full_drawn) as f64 / secs;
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
        let crossings_log = crossings::logged(base);
        #[cfg(feature = "dev")]
        TURN.with(|t| t.log_pointer_stats());
        ui::log_stats();
        let (sim_waited, draw_waited) = PRESENTATION.swap_presentation_waits();
        let (yields, yield_wait) = WORLD_EXECUTOR.take_yield_stats();
        let other = if crossings_log.other_by_count.is_empty() {
            String::new()
        } else {
            format!("; other crossings by count: {}", crossings_log.other_by_count)
        };
        log!(
            "drawing: {:.1} L1 fps + {:.1} full fps + {:.1} inline fps ({inline} inline, {skipped} skipped, {held_no_draw} held){frame_dt}{present}; display {display_hz}Hz vsync={vsync} cap={cap}; L2 yields {yields} ({:.1} ms total); async saves {async_saves}; presentation wait sim {:.0} ms / main {:.0} ms; {} crossing(s), {} deferred, held back longest by {}{other}",
            l1_fps,
            full_fps,
            inline_fps,
            yield_wait.as_secs_f64() * 1000.0,
            sim_waited as f64 / 1000.0,
            draw_waited as f64 / 1000.0,
            crossings_log.taken,
            deferred::logged(),
            crossings_log.held_longest,
        );
        s.last_l1_drawn = l1;
        s.last_full_drawn = full;
        s.logged = Instant::now();
    });
}

#[cfg(test)]
mod tests {
    use super::{can_dispatch_paused, prepare_scene_with, DrawingHooks, GameSession, SESSION_ACTIVE_B};
    use eu4_harmony_core_native::memory::Memory;
    use std::cell::RefCell;

    thread_local! {
        static ORDER: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }

    // All drawing tests share one checked-address set, whichever runs
    // first. The Unicode module installs the editor fit hook used by tooltips.
    pub(super) fn declared() -> Vec<super::Point> {
        let mut declared = eu4_harmony_core_native::objects::points();
        declared.extend(super::frame_pacing_points());
        declared.extend(eu4_harmony_core_text::unicode::points());
        declared.extend((super::SPEED_UP.points)());
        declared
    }

    #[test]
    fn camera_guards_see_wheel_and_arrow_events_after_a_long_run_of_motion() {
        use super::{event_list_has_arrow, event_list_has_wheel, EVENT_KIND, EVENT_NEXT, EVENT_SUBTYPE};
        use eu4_harmony_core_native::objects::gui::mouse_input;
        use eu4_harmony_core_native::test_image::Object;

        let m = Memory { base: 0 };
        let queue = Object::new(8);
        let events: Vec<_> = (0..300).map(|_| Object::new(EVENT_NEXT + 8).u32(mouse_input::KIND, 1)).collect();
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
    fn a_postponed_command_batch_must_keep_both_queue_tickets() {
        use super::*;
        use eu4_harmony_core_native::test_image::{Image, Object};

        eu4_harmony_core_native::points::register_checked(&declared());
        let image = Image::new();
        let m = image.memory();
        let queue = Object::new(TBB_QUEUE_INVALID + 8).u64(TBB_QUEUE_HEAD, 10).u64(TBB_QUEUE_TAIL, 21);
        let handler = Object::new(LOCAL_HANDLER_QUEUE + 8).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64).u64(LOCAL_HANDLER_QUEUE, queue.at() as u64);
        let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
        let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
        let idler = Object::new(InGameIdler::RETURN + 1);
        let world = Object::new(World::MULTIPLAYER + 4);
        image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
        let read = || SavedBatch::capture(m, idler.at());
        let original = read().unwrap();
        assert_eq!(original.head, 10);
        assert_eq!(original.tail, 21);
        queue.set(TBB_QUEUE_TAIL, &22u64.to_le_bytes());
        assert_ne!(read(), Some(original));
        queue.set(TBB_QUEUE_HEAD, &11u64.to_le_bytes());
        assert_ne!(read(), Some(original));
        handler.set(LOCAL_HANDLER_LIST_COUNT, &[1]);
        assert_eq!(read(), None);
        handler.set(LOCAL_HANDLER_LIST_COUNT, &[0]);
        queue.set(TBB_QUEUE_INVALID, &[1]);
        assert_eq!(read(), None);
        queue.set(TBB_QUEUE_INVALID, &[0]);
        queue.set(TBB_QUEUE_HEAD, &22u64.to_le_bytes());
        assert_eq!(read(), None);
    }

    #[test]
    fn paused_commands_must_belong_to_the_session_the_native_frame_will_update() {
        use super::{FrameHost, InGameIdler, LiveHost, Session, World, APP, APP_IDLER, APP_SESSION, MAP_MANAGER, WORLD};
        use eu4_harmony_core_native::test_image::{Image, Object};

        eu4_harmony_core_native::points::register_checked(&declared());
        let image = Image::new();
        let m = image.memory();
        let host = LiveHost { m, orig: None, autosave: None };
        let session = Object::new(GameSession::HELD + 1).u8(SESSION_ACTIVE_B, 1).u32(GameSession::STATE, GameSession::RUNNING);
        let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
        let idler = Object::new(InGameIdler::APPLICATION + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::APPLICATION, app.at() as u64);
        app.set(APP_IDLER, &idler.at().to_le_bytes());
        let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, idler.at() as u64);
        image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
        let player = Session { world: world.at(), session: session.at() };
        let ready = || host.can_dispatch_paused(idler.at(), player);
        assert!(ready());
        assert!(!host.can_dispatch_paused(idler.at(), Session { world: 0, ..player }));
        for (owner, field) in [(&app, APP_SESSION), (&app, APP_IDLER), (&world, World::MAP_MANAGER), (&idler, InGameIdler::APPLICATION)] {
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
            after_participants: |world, generation, submit| submit(world, generation),
            interact: |_, _, _| Default::default(),
            reserve_input: |_, _, _| Ok(()),
            recheck_input: |_, _, _| Ok(()),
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
}
