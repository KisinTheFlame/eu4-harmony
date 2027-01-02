use super::*;
pub fn note_session_began(session: u64) {
    CURRENT_SESSION_NUMBER.store(session.max(1), Ordering::Release);
    if on_sim() {
        sim_loop::on_sim_session_began(&eu4_harmony_core_native::hooked_memory(), session);
    }
}

/// Resolves the live single-player `CInGameIdler` as soon as the application
/// installs it at `Application::CURRENT_IDLER` (`0x14c28a2`), including during
/// `CInGameIdler::RestoreDeviceObjects` (`0x81af10`) before frame 1 bootstraps
/// `WORLD_EXECUTOR`. Intentionally ignores `APP_MINIMIZED` so alt-tabbed loads
/// still run ordered single-player interface constructors, strictly excludes
/// the main menu (`CFrontend`) and non-local session handlers, and never reads
/// `globals::WORLD` on the OS main thread.
pub(super) fn live_single_player_idler_with(m: &Memory) -> Option<usize> {
    let app = m.ptr(m.at(APP)).ok().filter(|&a| a != 0)?;
    if [APP_QUITS, APP_PUMP_QUITS].iter().any(|&at| m.u8(app + at).ok() != Some(0)) {
        return None;
    }
    let idler = m.ptr(app + Application::CURRENT_IDLER).ok().filter(|&i| i != 0)?;
    if m.ptr(idler).ok()? != m.at(MAP_MANAGER) {
        return None;
    }
    if m.u8(idler + InGameIdler::RETURN).ok()? != 0 || m.u8(idler + InGameIdler::QUIT).ok()? != 0 {
        return None;
    }
    let session = m.ptr(app + APP_SESSION).ok().filter(|&s| s != 0)?;
    let handler = m.ptr(session + SESSION_HANDLER).ok().filter(|&h| h != 0)?;
    (m.ptr(handler).ok()? == m.at(LOCAL_HANDLER_VTABLE)).then_some(idler)
}

pub(crate) fn live_single_player_idler() -> Option<usize> {
    if simulation_offload_disabled() {
        return None;
    }
    eu4_harmony_core_native::memory().and_then(live_single_player_idler_with)
}

pub(super) static SIM_SPAWNED: AtomicBool = AtomicBool::new(false);
pub(super) static SIM_HANDLE: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);
pub(super) static STOPPED_ONCE: AtomicBool = AtomicBool::new(false);

/// Configures frame-rate pacing and starts the simulation thread the first time
/// the speed-up is enabled.
pub fn set(frame_rate_limit: eu4_harmony_core_base::settings::FrameRateLimit) {
    use eu4_harmony_core_base::settings::FrameRateLimit;
    let on = !eu4_harmony_core_native::speed_up::game_path(&SPEED_UP);
    let limit = match frame_rate_limit {
        FrameRateLimit::Hz(r) if !eu4_harmony_core_base::settings::FRAME_RATE_BOUNDS.contains(&r) => FrameRateLimit::Display,
        other => other,
    };
    let display_rate = if matches!(limit, FrameRateLimit::Display) { crate::d3d9::display_refresh_rate() } else { 0 };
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
pub(super) fn run_sim() {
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

thread_local! {
    static IN_SESSION_EXECUTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn in_session_execution() -> bool {
    IN_SESSION_EXECUTION.get()
}

pub(super) fn with_session_execution(run: impl FnOnce()) {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            IN_SESSION_EXECUTION.set(self.0);
        }
    }
    let _restore = Restore(IN_SESSION_EXECUTION.replace(true));
    run();
}

pub(super) fn execute_session(m: &Memory, session: usize) {
    with_session_execution(|| unsafe {
        let update: SessionUpdate = std::mem::transmute(m.at(SESSION_UPDATE.rva()));
        update(session);
    });
}

/// Execute one native session batch under exclusive world ownership.
/// Match the callback and random flag of the in-game frame.
pub(super) fn run_session_update(m: &Memory, batch: Session) {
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

    super::gui_queue::with_atomic_sim_batch(|| execute_session(m, session));

    if m.ptr(m.at(WORLD)).unwrap_or(0) != 0 {
        let zero = 0usize.to_le_bytes();
        let _ = m.write(session + SESSION_CALLBACK_CTX, &zero);
        let _ = m.write(session + SESSION_CALLBACK_FN, &zero);
    }
    let _ = m.write(rand_flag_at, &[saved_rand]);
}

/// Checks whether the current session is single-player with the native local
/// command handler (`0x1d96178`).
pub(super) fn live_single_player_session(m: &Memory, idler: usize) -> Option<Session> {
    let world = m.ptr(m.at(WORLD)).ok().filter(|&w| w != 0)?;
    Some(Session { world, session: local_handler_session(m, idler)? })
}

pub(super) fn local_handler_session(m: &Memory, idler: usize) -> Option<usize> {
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
pub(super) fn single_player_session(m: &Memory, idler: usize) -> Option<Session> {
    if simulation_offload_disabled() {
        return None;
    }
    live_single_player_session(m, idler)
}

/// Whether the single-player session is currently paused (player pause or
/// pausing popup). A missing pause object permits neither kind of handoff.
pub(super) fn game_paused(m: &Memory, idler: usize) -> Option<bool> {
    let pause_ptr = m.ptr(idler + InGameIdler::PAUSE).ok().filter(|&p| p != 0)?;
    let query: unsafe extern "C" fn(usize) -> u8 = unsafe { std::mem::transmute(m.at(PAUSE_QUERY.rva())) };
    Some(unsafe { query(pause_ptr) != 0 })
}

/// The world and the application must still agree on the command's
/// interface receiver during handoff and map capture.
pub(super) struct IdlerOwners {
    pub(super) world: World,
    pub(super) app: Application,
}

pub(super) fn idler_owners(m: &Memory, idler: usize) -> Option<IdlerOwners> {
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
pub(super) fn owns_paused_session(m: &Memory, idler: usize, player: Session) -> bool {
    let Some(IdlerOwners { world, app }) = idler_owners(m, idler) else { return false };
    world.addr() == player.world && m.ptr(idler + InGameIdler::APPLICATION) == Ok(app.addr()) && m.ptr(app.addr() + APP_SESSION) == Ok(player.session)
}

/// Outside the map manager's frame, nested orders must still be
/// accepted by the session (0x14ca2d0). Leave stage transitions and
/// other updates that do more than drain a local batch in place.
pub(super) fn can_dispatch_paused(m: &Memory, session: usize) -> bool {
    GameSession::from_addr(session)
        .is_some_and(|s| m.u8(session + SESSION_ACTIVE_B).is_ok_and(|b| b != 0) && s.starting(m) == Ok(false) && s.executes_commands(m) == Ok(true))
}

/// On the first in-game frame after starting or loading a campaign,
/// `CSession::Update` (`0x14ca360`) clears `session + 0x840` (`starting`),
/// enters `RUNNING` (`state == 6`), and drains queued startup commands even
/// while the game is paused.
pub(super) fn needs_startup_session_step(m: &Memory, session: usize) -> bool {
    GameSession::from_addr(session).is_some_and(|s| m.u8(session + SESSION_ACTIVE_B).is_ok_and(|b| b != 0) && s.starting(m) == Ok(true))
}

const PENDING_TRANSITION_NONE: u8 = 0;
const PENDING_TRANSITION_DRAIN_SESSION: u8 = 1;
const PENDING_TRANSITION_REPLACE_IDLER: u8 = 2;
static PENDING_MAIN_TRANSITION: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(PENDING_TRANSITION_NONE);

struct MainGuiFence {
    depth: Mutex<usize>,
    idle: std::sync::Condvar,
}

static MAIN_GUI_FENCE: MainGuiFence = MainGuiFence { depth: Mutex::new(0), idle: std::sync::Condvar::new() };

pub(super) fn enter_main_gui_fence() {
    if on_main() {
        *MAIN_GUI_FENCE.depth.lock().unwrap_or_else(|e| e.into_inner()) += 1;
    }
}

pub(super) fn exit_main_gui_fence() {
    if on_main() {
        let mut depth = MAIN_GUI_FENCE.depth.lock().unwrap_or_else(|e| e.into_inner());
        *depth = depth.saturating_sub(1);
        if *depth == 0 {
            MAIN_GUI_FENCE.idle.notify_all();
        }
    }
}

fn wait_for_main_gui_fence_idle() {
    debug_assert!(!on_main());
    let mut depth = MAIN_GUI_FENCE.depth.lock().unwrap_or_else(|e| e.into_inner());
    while *depth != 0 {
        depth = MAIN_GUI_FENCE.idle.wait(depth).unwrap_or_else(|e| e.into_inner());
    }
}

fn record_pending_main_transition(mode: QuiesceMode) {
    let code = match mode {
        QuiesceMode::SuspendDevice => PENDING_TRANSITION_NONE,
        QuiesceMode::DrainSession => PENDING_TRANSITION_DRAIN_SESSION,
        QuiesceMode::ReplaceIdler | QuiesceMode::Shutdown => PENDING_TRANSITION_REPLACE_IDLER,
    };
    if code != PENDING_TRANSITION_NONE {
        PENDING_MAIN_TRANSITION.fetch_max(code, Ordering::AcqRel);
    }
}

pub(super) fn take_pending_main_transition_mode() -> Option<QuiesceMode> {
    match PENDING_MAIN_TRANSITION.swap(PENDING_TRANSITION_NONE, Ordering::AcqRel) {
        PENDING_TRANSITION_DRAIN_SESSION => Some(QuiesceMode::DrainSession),
        PENDING_TRANSITION_REPLACE_IDLER => Some(QuiesceMode::ReplaceIdler),
        _ => None,
    }
}

pub(super) fn reset_main_loop_idler_stats() {
    PRESENT_TIMING.reset();
    STATS.inline_drawn.store(0, Ordering::Relaxed);
    STATS.frames_skipped.store(0, Ordering::Relaxed);
    STATS.async_saves.store(0, Ordering::Relaxed);
    if on_main() {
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
}

/// Quiesces the simulation thread back to `Idle` and clears staged presentation
/// artifacts before world-replacing transitions, idler switches, device resets,
/// or shutdown. When invoked off the OS main thread, revokes publications and
/// shared state immediately (Phase 1), waits for any non-blocking main-thread
/// GUI pass to exit, and arms deterministic Phase 2 main-thread resource drain.
pub(super) fn quiesce_simulation(cleanup: QuiesceMode) {
    if on_main() {
        let m = eu4_harmony_core_native::hooked_memory();
        probes::thread_boundary_disarm_main();
        let mut host = LiveHost { m: &m, orig: None, autosave: None, executed_before_frame: 0 };
        TURN.with(|t| t.quiesce(&mut host, true, cleanup));
        return;
    }
    record_pending_main_transition(cleanup);
    if on_sim() || on_sim_work() {
        sim_loop::revoke_from_sim(cleanup);
    } else {
        sim_loop::transition(false, cleanup);
    }
    if cleanup != QuiesceMode::SuspendDevice {
        gui_queue::clear();
        map_dirty::clear();
        actions::revoke_shared();
        if on_sim() {
            if let Some(m) = eu4_harmony_core_native::memory() {
                if let Err(e) = minimap::release_sim_stub(m) {
                    log_once!("drawing: minimap cleanup failed: {e}");
                }
            }
        }
    }
    staged::revoke_shared();
    wait_for_main_gui_fence_idle();
    wake_main_loop();
}

pub(super) fn idler_switches() {
    if on_main() {
        probes::thread_boundary_disarm_main();
    }
    quiesce_simulation(QuiesceMode::ReplaceIdler);
    reset_main_loop_idler_stats();
}

/// Finish the current batch and drain the outgoing session.
pub fn quiesce_for_transition() {
    quiesce_simulation(QuiesceMode::DrainSession);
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
