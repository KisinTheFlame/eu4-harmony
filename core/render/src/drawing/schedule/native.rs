//! Native frame operations used by the main-thread scheduler.
use crate::drawing::*;

fn peek_gui_clock_dt(clock: &Cell<Option<Instant>>, now: Instant) -> f32 {
    clock.get().map_or(staged::DEFAULT_FIRST_CAMERA_DT, |last| now.saturating_duration_since(last).as_secs_f32().min(0.1))
}

fn advance_gui_clock(clock: &Cell<Option<Instant>>, draw_started: Instant) -> (Option<Instant>, f32) {
    let previous = clock.replace(Some(draw_started));
    let dt = previous.map_or(staged::DEFAULT_FIRST_CAMERA_DT, |last| draw_started.saturating_duration_since(last).as_secs_f32().min(0.1));
    (previous, dt)
}

impl LiveHost<'_> {
    fn main_autosave_requested(&self, idler: usize) -> bool {
        if panels::ordered_mode() {
            return MAIN_SAVE.load(Ordering::Acquire);
        }
        self.m.u8(idler + IDLER_AUTOSAVE_REQUESTED).unwrap_or(0) != 0
    }

    fn step_gui_clock_and_camera(&self, idler: usize) -> eu4_harmony_core_base::Result<()> {
        use eu4_harmony_core_native::objects::Camera;
        let m = self.m;
        let dt = GUI_CLOCK.with(|c| peek_gui_clock_dt(c, Instant::now()));
        m.write(idler + IDLER_FRAME_INTERVAL, &dt.to_le_bytes())?;
        m.write(idler + IDLER_FRAME_LENGTH, &dt.to_le_bytes())?;
        let graphics = m.ptr(idler + IDLER_MAP)?;
        if graphics != 0 && m.u8(graphics + CAMERA_RESET)? == 1 {
            let ctrl = m.ptr(idler + IDLER_CAMERA_B)?;
            if ctrl != 0 {
                let value = m.call(m.vslot(ctrl, 0x48)?, &[ctrl])?;
                m.call(m.vslot(ctrl, 0x20)?, &[ctrl, value as u32 as usize])?;
            }
            m.write(graphics + CAMERA_RESET, &[0])?;
            let camera = m.ptr(idler + InGameIdler::CAMERA)?;
            if camera != 0 {
                m.write(camera + Camera::LOCKED, &[m.u8(idler + InGameIdler::CAMERA_LOCKED)?])?;
                camera_sync::sync_from_main(m, idler);
            }
        }
        Ok(())
    }
}

thread_local! {
    static GUI_CLOCK: Cell<Option<Instant>> = const { Cell::new(None) };
}

impl FrameHost for LiveHost<'_> {
    type Frame = staged::Frame;
    fn submitted(&self) -> u64 {
        crate::present::submitted()
    }
    fn drawing_queue_full(&self) -> bool {
        stream::full()
    }
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn staged_active(&self) -> bool {
        if panels::ordered_mode() {
            let Some(active) = WORLD_EXECUTOR.active_context() else { return false };
            if active.session != sim_loop::expected_session_id() {
                return false;
            }
            return staged::has_active_frame(self.current_idler());
        }
        staged::is_active()
    }

    fn enter_session(&mut self, idler: usize) {
        sim_loop::enter_session(self.m, idler);
    }
    fn finish_native_update(&mut self) {
        let advanced = eu4_harmony_core_world::commands::executed_commands_seq() != self.executed_before_frame;
        sim_loop::finish_native_update(self.m, advanced);
        if MAIN_SAVE.load(Ordering::Acquire) && self.m.u8(self.current_idler() + IDLER_AUTOSAVE_REQUESTED) == Ok(0) {
            MAIN_SAVE.store(false, Ordering::Release);
        }
    }
    fn poll_display_outside(&mut self) {
        if WORLD_EXECUTOR.poll_main_handoff() {
            return;
        }
        if panels::uses_ordered_inputs() {
            {
                let host = &mut *self;
                let idler = host.current_idler();
                if idler == 0 || host.m.ptr(idler) != Ok(host.m.at(MAP_MANAGER)) {
                    return;
                }
                let _pass = panels::GuiPassGuard::enter(host.m, Some(idler));
                if HOOKS.get().is_some_and(|h| (h.reconcile_extensions)(host.m)) {
                    wake_sim_for_safe_point();
                    staged::bump_gui_reuse_epoch();
                }
            }
        }
        #[cfg(feature = "dev")]
        if display_test::is_held() {
            return;
        }
        if let Some(h) = HOOKS.get() {
            (h.poll_display_outside)();
        }
    }

    fn autosave_requested(&self, idler: usize) -> bool {
        self.main_autosave_requested(idler)
    }

    fn acknowledge_display_poll(&mut self) {
        WORLD_EXECUTOR.acknowledge_display_poll();
    }

    fn uses_unified_gui_frame(&self, idler: usize) -> bool {
        let m = self.m;
        if idler == 0 || self.current_idler() != idler || m.ptr(idler) != Ok(m.at(MAP_MANAGER)) {
            return false;
        }
        panels::ordered_mode()
            && local_handler_session(m, idler).is_some()
            && !self.main_draws()
            && !MAIN_SAVE.load(Ordering::Acquire)
            && !HOOKS.get().is_some_and(|h| (h.needs_main_safe_point)())
    }

    #[cfg(feature = "dev")]
    fn arm_thread_boundary(&self, executor: &Executor) {
        if !probes::thread_boundary_enabled() {
            return;
        }
        if on_main()
            && SAVE_DEPTH.get() == 0
            && !MANUAL_SAVE_OWNS_WORLD.load(Ordering::Acquire)
            && executor.active_context().is_some()
            && !executor.main_holds_exclusive_world()
        {
            if let Some(live_world) = executor.active_world_addr() {
                probes::thread_boundary_arm_main(self.m, live_world);
                return;
            }
        }
        probes::thread_boundary_disarm_main();
    }

    fn sync_published_frame(&mut self, executor: &publication::Executor, idler: usize) {
        if let Err(e) = self.step_gui_clock_and_camera(idler) {
            log_once!("drawing: camera or frame clock unavailable: {e}");
        }
        if sim_loop::sync_session(self.m, idler) && self.current_idler() == idler {
            staged::sync_published_frame(self.m, idler, executor);
        }
    }

    fn requires_immediate_normal(&self, idler: usize) -> bool {
        !self.uses_unified_gui_frame(idler)
    }

    fn needs_normal_frame(&self, idler: usize, _reserved_for_native: bool) -> bool {
        !self.uses_unified_gui_frame(idler)
    }

    fn ordered_input(&self) -> bool {
        panels::uses_ordered_inputs()
    }

    fn finish_input(&mut self, idler: usize) {
        if let Err(error) = finish_input(self.m, idler) {
            log_once!("drawing: input cleanup failed: {error}");
        }
    }

    fn interact(&mut self, idler: usize) -> Option<interaction::Progress> {
        let hooks = HOOKS.get()?;
        let scene = staged::acquire(idler, self.main_draws())?;
        // The native frame skips all dispatch after an occluded draw.
        // Application focus gates the map camera later, not GUI input.
        if self.m.u8(idler + IDLER_INPUT_ENABLED).ok()? == 0 {
            return None;
        }
        coalesce_mouse_motion_events(self.m, idler + InGameIdler::EVENTS);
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
        self.m.ptr(self.m.at(APP)).and_then(|app| self.m.ptr(app + Application::CURRENT_IDLER)).unwrap_or(0)
    }

    fn display_refresh_rate(&self) -> u32 {
        crate::d3d9::display_refresh_rate()
    }

    fn vsync_active(&self) -> bool {
        crate::vsync::active()
    }

    fn screenshot_active(&self) -> bool {
        crate::screenshot::is_active()
    }

    fn wait_for_frame_deadline(&mut self, until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
        wait_for_frame_deadline(until, wake_mode)
    }

    fn wait_unavailable(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, QS_ALLINPUT};
        let event = WORLD_EXECUTOR.pending_progress_event();
        let handles = [event as _];
        unsafe { MsgWaitForMultipleObjectsEx(u32::from(event != 0), handles.as_ptr(), 8, QS_ALLINPUT, 0) };
    }

    fn read_gui_camera_state(&self, idler: usize, can_live_hit_test: bool) -> Option<GuiCameraState> {
        let read = || -> eu4_harmony_core_base::Result<GuiCameraState> {
            if !interaction::desktop_camera(self.m, idler)? {
                return Ok(GuiCameraState { camera_blocked: true, gui_blocks_wheel: false, edit_box_focused: false, has_wheel: false, has_arrow: false });
            }
            let events_addr = idler + InGameIdler::EVENTS;
            let has_wheel = event_list_has_wheel(self.m, events_addr);
            // Short-circuit when no wheel event is queued (avoids per-frame
            // `HIT_LIST` scans), and never dereference invalidated GUI lists
            // when the prepared scene is unavailable.
            let blocks_wheel = if !has_wheel {
                false
            } else if !can_live_hit_test {
                true
            } else {
                staged::with_panels(self.m, idler, || Ok(gui_blocks_wheel(self.m) || gui_blocks_wheel_at_live_cursor(self.m)))?
            };
            Ok(GuiCameraState {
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
                log!("drawing: GUI camera update failed: {e}");
                None
            }
        }
    }

    fn reset_camera_dt(&mut self) {
        staged::reset_camera_dt();
    }

    fn run_gui_camera_update(&mut self, idler: usize, suppress_events: bool) {
        camera_sync::sync_from_main(self.m, idler);
        let update = || -> eu4_harmony_core_base::Result<()> {
            let event_list = if suppress_events { NO_EVENTS.as_ptr() as usize } else { idler + InGameIdler::EVENTS };
            let dt = staged::take_camera_dt(Instant::now());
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
            log!("drawing: GUI camera update failed: {e}");
        }
        camera_sync::sync_from_main(self.m, idler);
    }

    fn draw_staged_frame(&mut self, current: usize, draw_started: Instant, advance_input: bool) -> bool {
        let (prev_gui_clock, gui_dt) = GUI_CLOCK.with(|c| advance_gui_clock(c, draw_started));
        if let Err(e) =
            self.m.write(current + IDLER_FRAME_INTERVAL, &gui_dt.to_le_bytes()).and_then(|()| self.m.write(current + IDLER_FRAME_LENGTH, &gui_dt.to_le_bytes()))
        {
            log_once!("drawing: frame clock unavailable: {e}");
        }
        camera_sync::sync_from_main(self.m, current);
        let length = take_main_draw_dt(draw_started);
        let prepare_frame = || {
            if panels::uses_ordered_inputs() {
                staged::sync_published_frame(self.m, current, &WORLD_EXECUTOR);
            }
            staged::acquire(current, must_draw_here(self.m))
        };
        let draw_frame = |frame: &staged::Frame| {
            let refreshed;
            let active = if panels::uses_ordered_inputs() {
                if staged::refresh_interface(self.m, current).is_none() {
                    return false;
                }
                refreshed = staged::acquire(current, must_draw_here(self.m));
                let Some(next) = refreshed.as_ref() else {
                    return false;
                };
                next
            } else {
                frame
            };
            run_prepared_draw(self.m, active, length, true)
        };
        #[cfg(feature = "dev")]
        let Some(frame) = display_test::observe(self.m, prepare_frame, draw_frame) else {
            GUI_CLOCK.set(prev_gui_clock);
            return false;
        };
        #[cfg(not(feature = "dev"))]
        if !prepare_frame().is_some_and(|frame| draw_frame(&frame)) {
            GUI_CLOCK.set(prev_gui_clock);
            return false;
        }
        #[cfg(feature = "dev")]
        let held_by_tour = display_test::is_held();
        #[cfg(not(feature = "dev"))]
        let held_by_tour = false;
        if !held_by_tour {
            crate::present::complete_gui_frame(advance_input);
        }
        #[cfg(feature = "dev")]
        staged::note_displayed(&frame);
        STATS.gui_drawn.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn note_frame_skipped(&mut self) {
        STATS.frames_skipped.fetch_add(1, Ordering::Relaxed);
    }

    fn drain_gui_queue(&mut self) {
        // The worker may have finished between SDL delivery and polling.
        // In that case the suffix never went through local_input.
        if panels::has_projection() || staged::is_active() {
            if let Some(hooks) = HOOKS.get() {
                let idler = self.current_idler();
                let result = staged::with_handoff_panels(self.m, idler, || (hooks.reserve_input)(self.m, idler, false));
                if let Err(error) = result {
                    log!("drawing: could not reserve projected input: {error}");
                }
            }
        }
        if TURN.with(Scheduler::cancelled) {
            return;
        }
        restore_panel_lists(self.m);
        if TURN.with(Scheduler::cancelled) {
            return;
        }
        if panels::uses_ordered_inputs() && gui_queue::needs_gui_pass() {
            let idler = self.current_idler();
            minimap::prepare(|| {
                glyphs::prepare(|| {
                    // Entering the outer GUI pass drains the queue under its publication.
                    let _pass = panels::GuiPassGuard::frame(self.m, idler);
                })
            });
        }
        staged::bump_gui_reuse_epoch();
    }

    fn world_ptr(&self) -> usize {
        self.m.ptr(self.m.at(WORLD)).unwrap_or(0)
    }

    fn single_player_session(&self, idler: usize) -> Option<Session> {
        sim_loop::ready_session(self.m, idler)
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

    fn has_pending_ordered_or_deferred_session(&self) -> bool {
        WORLD_EXECUTOR.has_pending_ordered_or_deferred_session()
    }
    fn request_unpaused_session_after_ordered(&mut self, session: Session) {
        WORLD_EXECUTOR.request_unpaused_session_after_ordered(session);
    }
    fn request_paused_commands_after_ordered(&mut self, session: Session) {
        WORLD_EXECUTOR.request_paused_commands_after_ordered(session);
    }
    fn session_has_pending_commands(&self, session: usize) -> bool {
        GameSession::from_addr(session).is_some_and(|s| eu4_harmony_core_world::commands::session_has_pending_commands(self.m, s))
    }

    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8) {
        self.executed_before_frame = eu4_harmony_core_world::commands::executed_commands_seq();
        if let Some(orig) = self.orig {
            coalesce_mouse_motion_events(self.m, idler + InGameIdler::EVENTS);
            restore_panel_lists(self.m);
            if TURN.with(Scheduler::cancelled) {
                return;
            }
            refresh_gui_hits_for_wheel(self.m, idler);
            if TURN.with(Scheduler::cancelled) {
                return;
            }
            let capture_for_display = TURN.with(Scheduler::should_stage_draw);
            let _dt = staged::enter_frame_dt_guards(&CAMERA_LENGTH_OVERRIDE, &CAMERA_LENGTH_VALUE, capture_for_display);
            minimap::prepare(|| {
                probes::thread_boundary(Boundary::MainNativeIngameFrame);
                unsafe { orig(idler, is_normal) }
            });
        }
    }

    fn run_session_update_sync(&mut self, session: Session) {
        run_session_update(self.m, session);
        sim_loop::finish_native_update(self.m, true);
    }

    fn prepare_autosave(&mut self) {
        if self.autosave.is_none() {
            self.autosave = HOOKS.get().map(|h| eu4_harmony_core_base::guarded("poll save data", || (h.prepare_autosave)(native_autosave)));
        }
    }

    fn take_autosave(&mut self) -> Autosave {
        self.autosave.take().unwrap_or_else(|| Box::new(native_autosave))
    }
    fn complete_native_frame(&mut self) {
        crate::present::complete_native_frame();
    }

    fn retire_unstaged_frame(&mut self) {
        staged::retire_unstaged_frame(self.m);
    }

    fn reconcile_command_frame(&mut self) {
        staged::reconcile_command_frame(self.m, panels::navigation_changed());
    }

    fn seal(&mut self, idler: usize) -> Option<Self::Frame> {
        staged::seal(self.m, idler)
    }
    fn finish_uploads(&mut self, frame: &Self::Frame) {
        staged::finish_uploads(self.m, frame);
    }
    fn draw(&mut self, frame: &Self::Frame, draw_started: Instant) -> bool {
        let length = take_main_draw_dt(draw_started);
        if !run_prepared_draw(self.m, frame, length, false) {
            return false;
        }
        STATS.native_drawn.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn drain_world(&mut self, on_main: bool, cleanup: QuiesceMode) {
        // Stop producers before the final drain. The transition revokes
        // the context, so only the outgoing idler may receive this batch.
        let hold = (on_main && matches!(cleanup, QuiesceMode::DrainSession | QuiesceMode::ReplaceIdler) && panels::uses_ordered_inputs())
            .then(|| WORLD_EXECUTOR.suspend_dispatch());
        if hold.is_some() && gui_queue::needs_gui_pass() {
            let idler = self.current_idler();
            if cleanup == QuiesceMode::ReplaceIdler {
                gui_queue::replace_idler(idler, 0);
            }
            if idler == panels::gui_idler_addr() {
                gui_queue::drain(self.m, idler);
            }
        }
        sim_loop::transition(on_main, cleanup);
        if cleanup != QuiesceMode::SuspendDevice {
            gui_queue::clear();
            map_dirty::clear();
        }
        // No further world writes can enter the old stream. Complete
        // its draws before retiring any native or device resources.
        if on_main {
            crate::present::drain();
        }
    }

    fn cleanup_after_quiesce(&mut self, on_main: bool, mode: QuiesceMode) {
        if on_main {
            if mode != QuiesceMode::SuspendDevice {
                actions::reset();
            }
            gui::release_projection(self.m);
        }
        if on_main && matches!(mode, QuiesceMode::DrainSession | QuiesceMode::ReplaceIdler) {
            snapshot::drain(self.m);
        } else {
            snapshot::release_resources();
        }
        if mode != QuiesceMode::SuspendDevice {
            if let Err(e) = minimap::release_sim_stub(self.m) {
                log_once!("drawing: minimap cleanup failed: {e}");
            }
        }
        GUI_CLOCK.set(None);
        staged::reset_all(self.m, on_main);
        if !on_main {
            return;
        }
        if mode != QuiesceMode::SuspendDevice {
            meshes::free_meshes(self.m);
        }
        // Keep final uploads from the outgoing layers in this session.
        if matches!(mode, QuiesceMode::DrainSession | QuiesceMode::ReplaceIdler) {
            crate::present::drain();
        }
    }

    fn take_pending_main_transition(&mut self) -> Option<QuiesceMode> {
        take_pending_main_transition_mode()
    }

    fn complete_deferred_main_transition(&mut self, mode: QuiesceMode) {
        crate::present::drain();
        if mode != QuiesceMode::SuspendDevice {
            actions::reset_gui_thread();
        }
        gui::release_projection(self.m);
        if matches!(mode, QuiesceMode::DrainSession | QuiesceMode::ReplaceIdler) {
            snapshot::drain(self.m);
        } else {
            snapshot::release_resources();
        }
        if mode != QuiesceMode::SuspendDevice {
            if let Err(e) = minimap::release_sim_stub(self.m) {
                log_once!("drawing: minimap cleanup failed: {e}");
            }
        }
        GUI_CLOCK.set(None);
        staged::reset_all(self.m, true);
        if mode != QuiesceMode::SuspendDevice {
            meshes::free_meshes(self.m);
        }
        if matches!(mode, QuiesceMode::DrainSession | QuiesceMode::ReplaceIdler) {
            crate::present::drain();
        }
        if mode == QuiesceMode::ReplaceIdler {
            reset_main_loop_idler_stats();
        }
    }

    fn enter_main_gui_pass(&self) {
        enter_main_gui_fence();
    }

    fn exit_main_gui_pass(&self) {
        exit_main_gui_fence();
    }
}

fn finish_input(m: &Memory, idler: usize) -> eu4_harmony_core_base::Result<()> {
    use eu4_harmony_core_native::{
        game_heap,
        objects::{gui::globals, list},
    };
    thread_local! { static LAST: Cell<Option<Instant>> = const { Cell::new(None) }; }
    let now = Instant::now();
    let dt = LAST.replace(Some(now)).map_or(1.0 / 60., |last| now.duration_since(last).as_secs_f32().min(0.1));
    let alive = interaction::input_lifetime();
    let input = m.ptr(m.at(globals::INPUT))?;
    if input != 0 {
        let devices = m.ptr(input + 0x20)?;
        if devices != 0 {
            // SAFETY: the verified native method takes seconds in xmm1.
            let step: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(0x1560c50usize)) };
            unsafe { step(devices, dt) };
        }
    }
    alive()?;
    let queue = idler + InGameIdler::EVENTS;
    let mut node = m.ptr(queue + list::HEAD)?;
    m.write(queue + list::HEAD, &0usize.to_le_bytes())?;
    m.write(queue + list::TAIL, &0usize.to_le_bytes())?;
    m.write(queue + list::COUNT, &0i32.to_le_bytes())?;
    while node != 0 {
        let next = m.ptr(node + EVENT_NEXT)?;
        game_heap::delete(m, node, 0x70)?;
        node = next;
    }
    Ok(())
}

#[cfg(test)]
mod finish_input_tests {
    use super::*;
    use eu4_harmony_core_base::called_by_game;
    use eu4_harmony_core_native::{
        game_heap,
        objects::{gui::globals, list},
        test_image::{Image, Object},
    };

    #[test]
    fn input_devices_step_before_the_remaining_nodes_are_freed() {
        thread_local! { static TRACE: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) }; }
        #[called_by_game]
        unsafe extern "C" fn step(devices: usize, dt: f32) {
            if (0.0..=0.1).contains(&dt) {
                TRACE.with_borrow_mut(|v| v.push(devices));
            }
        }
        #[called_by_game]
        unsafe extern "C" fn free(node: usize, size: usize) -> usize {
            if size == 0x70 {
                TRACE.with_borrow_mut(|v| v.push(node));
            }
            0
        }
        let _guard = panels::test_publication_lock();
        let image = Image::new();
        let input = Object::new(0x28).u64(0x20, 37);
        let second = Object::new(0x70);
        let first = Object::new(0x70).u64(EVENT_NEXT, second.at() as u64);
        let idler = Object::new(InGameIdler::EVENTS + list::SIZE)
            .u64(InGameIdler::EVENTS + list::HEAD, first.at() as u64)
            .u64(InGameIdler::EVENTS + list::TAIL, second.at() as u64)
            .i32(InGameIdler::EVENTS + list::COUNT, 2);
        image.u64(globals::INPUT, input.at() as u64).function(0x1560c50, step as *const ()).function(game_heap::DELETE.rva(), free as *const ());
        let m = image.memory();
        finish_input(m, idler.at()).unwrap();
        let queue = idler.at() + InGameIdler::EVENTS;
        assert_eq!(TRACE.take(), [37, first.at(), second.at()]);
        assert_eq!(m.ptr(queue + list::HEAD), Ok(0));
        assert_eq!(m.ptr(queue + list::TAIL), Ok(0));
        assert_eq!(m.i32(queue + list::COUNT), Ok(0));
    }

    #[test]
    fn gui_clock_preserves_elapsed_dt_across_skipped_iterations_and_aborted_draws() {
        let clock = Cell::new(None);
        let t0 = Instant::now();

        // Peeking during pre-draw synchronization never consumes the baseline.
        assert_eq!(peek_gui_clock_dt(&clock, t0), staged::DEFAULT_FIRST_CAMERA_DT);
        assert!(clock.get().is_none());

        // First committed draw establishes `t0`.
        let (prev0, dt0) = advance_gui_clock(&clock, t0);
        assert!(prev0.is_none());
        assert_eq!(dt0, staged::DEFAULT_FIRST_CAMERA_DT);
        assert_eq!(clock.get(), Some(t0));

        // Two early-woken / skipped loop iterations at +4 ms and +10 ms do not discard elapsed time.
        let _ = peek_gui_clock_dt(&clock, t0 + Duration::from_millis(4));
        let _ = peek_gui_clock_dt(&clock, t0 + Duration::from_millis(10));
        assert_eq!(clock.get(), Some(t0));

        // Aborted draw at +12 ms restores `t0` so the next committed draw receives the full 16 ms.
        let (prev1, _) = advance_gui_clock(&clock, t0 + Duration::from_millis(12));
        clock.set(prev1);
        assert_eq!(clock.get(), Some(t0));

        let (_, dt1) = advance_gui_clock(&clock, t0 + Duration::from_millis(16));
        assert!((dt1 - 0.016).abs() < 1e-6, "expected 0.016s dt, got {dt1}");
    }
}
