use super::*;
#[called_by_game]
pub(super) unsafe extern "C" fn ingame_frame_hook(idler: usize, is_normal: u8) {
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

pub(super) struct LiveHost<'a> {
    pub(super) m: &'a Memory,
    pub(super) orig: Option<InGameFrame>,
    // Moves into the executor on handoff. A world change drops it here.
    pub(super) autosave: Option<Autosave>,
    pub(super) executed_before_frame: u64,
}

/// Checks whether the in-game world and application are still the same live,
/// non-quitting, non-returning session as at the start of the frame.
pub(super) fn same_live_world(m: &Memory, idler: usize, world_before: usize) -> bool {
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
pub(super) fn run_prepared_draw(m: &Memory, frame: &staged::Frame, length: f32, is_display: bool) -> bool {
    let before = crate::present::submitted();
    staged::draw_prepared(m, frame, length, is_display) && crate::present::submitted() != before
}

/// Hook at `0x815919` (`call 0x8183b0` inside `0x8137c0`).
///
/// Only the native path has already replaced the marker references here.
pub(super) fn frame_draws(idler: usize) {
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

pub(crate) fn on_app_frame_after(call: &mut Call) {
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
    if !WORLD_EXECUTOR.sim_transition_in_progress() {
        if let Some(mode) = take_pending_main_transition_mode() {
            probes::thread_boundary_disarm_main();
            let mut host = LiveHost { m: &m, orig: None, autosave: None, executed_before_frame: 0 };
            TURN.with(|t| t.complete_deferred_main_transition(&mut host, mode));
        }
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
    let submitted = crate::present::submitted();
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
    let until = TURN.with(|t| t.plan_idle_frame_wait(&PACING, now, crate::vsync::active(), next_day_due, crate::d3d9::display_refresh_rate));
    if !presented {
        wait_for_frame_deadline(until.unwrap_or(now + Duration::from_millis(8)), MsgWakeMode::AllInput);
    } else if let Some(until) = until {
        wait_for_frame_cap(until);
    }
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
pub(super) fn main_draws(m: &Memory) -> bool {
    let debug_text = m.ptr(m.at(DEBUG_COUNTRY)).ok().is_none_or(|c| c != 0);
    debug_text || crate::present::holding()
}

pub(super) fn must_draw_here(m: &Memory) -> bool {
    main_draws(m)
}
