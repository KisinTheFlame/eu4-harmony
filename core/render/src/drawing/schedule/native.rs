//! Native frame operations used by the main-thread scheduler.
use crate::drawing::*;

impl LiveHost<'_> {
    fn main_autosave_requested(&self, idler: usize) -> bool {
        if panels::uses_ordered_inputs() {
            return MAIN_SAVE.load(Ordering::Acquire);
        }
        self.m.u8(idler + IDLER_AUTOSAVE_REQUESTED).unwrap_or(0) != 0
    }

    fn session_leaving(&self, idler: usize) -> bool {
        self.m.u8(idler + InGameIdler::RETURN).unwrap_or(0) != 0
            || self.m.u8(idler + InGameIdler::QUIT).unwrap_or(0) != 0
            || self.m.ptr(self.m.at(APP)).is_ok_and(|app| app != 0 && [APP_QUITS, APP_PUMP_QUITS].iter().any(|&at| self.m.u8(app + at).unwrap_or(0) != 0))
    }

    fn requires_main_turn(&self, idler: usize) -> bool {
        !panels::uses_ordered_inputs()
            || self.current_idler() != idler
            || self.main_draws()
            || self.crossing_held_back().is_some()
            || deferred::has_pending()
            || self.session_leaving(idler)
            || self.main_autosave_requested(idler)
            || HOOKS.get().is_some_and(|h| (h.needs_main_safe_point)())
    }
}

impl FrameHost for LiveHost<'_> {
    type Frame = staged::Frame;
    fn submitted(&self) -> u64 {
        crate::present::submitted()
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
            self.try_display(|host| {
                let idler = host.current_idler();
                if idler == 0 || host.m.ptr(idler) != Ok(host.m.at(MAP_MANAGER)) {
                    return;
                }
                let _pass = panels::GuiPassGuard::enter(host.m, Some(idler));
                if HOOKS.get().is_some_and(|h| (h.reconcile_extensions)(host.m)) {
                    wake_sim_for_safe_point();
                    staged::bump_gui_reuse_epoch();
                }
            });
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

    fn sync_published_frame(&mut self, executor: &publication::Executor, idler: usize) {
        if self.requires_main_turn(idler) {
            return;
        }
        self.poll_display_outside();
        self.try_display(|host| {
            if host.current_idler() == idler && host.crossing_held_back().is_none() {
                staged::sync_published_frame(host.m, idler, executor);
            }
        });
    }

    fn requires_immediate_normal(&self, idler: usize) -> bool {
        self.requires_main_turn(idler)
    }

    fn needs_normal_frame(&self, idler: usize, _reserved_for_native: bool) -> bool {
        if self.requires_main_turn(idler) {
            return true;
        }
        if WORLD_EXECUTOR.idle_session_needs_normal_sync(idler) {
            return true;
        }
        let Some(active) = WORLD_EXECUTOR.active_context() else { return true };
        let expected_id = publication::SessionId::new(CURRENT_SESSION_NUMBER.load(Ordering::Acquire)).unwrap_or(publication::SessionId::FIRST);
        active.session != expected_id
            || !WORLD_EXECUTOR.is_active_context_publication_current_or_pending()
            || !staged::has_matching_frame(idler, active.root(), WORLD_EXECUTOR.device_generation())
    }
    fn with_presentation_lock<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let _pres = PRESENTATION.acquire_presentation();
        f(self)
    }

    fn try_display<R: Default>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let Some(_pres) = PRESENTATION.try_present() else {
            return R::default();
        };
        let _learn = LearnLocksGuard::enter();
        f(self)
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
        self.m.ptr(self.m.at(APP)).and_then(|app| self.m.ptr(app + Application::CURRENT_IDLER)).unwrap_or(0)
    }

    fn crossing_held_back(&self) -> Option<usize> {
        crossings::holding_back()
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
        camera_sync::sync_from_main(self.m, idler);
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
        camera_sync::sync_from_main(self.m, idler);
    }

    fn draw_l1_staged(&mut self, current: usize, held: Option<usize>, draw_started: Instant, advance_input: bool) -> bool {
        camera_sync::sync_from_main(self.m, current);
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
        let draw = || {
            let refreshed;
            let frame = if panels::uses_ordered_inputs() {
                if staged::refresh_interface(self.m, current).is_none() {
                    return false;
                }
                refreshed = staged::acquire(current, self.crossing_held_back(), must_draw_here(self.m));
                let Some(next) = refreshed.as_ref() else {
                    return false;
                };
                next
            } else {
                &frame
            };
            run_prepared_draw(self.m, frame, length, true)
        };
        #[cfg(feature = "dev")]
        let draw = || display_test::observe(self.m, &frame, draw);
        if !draw() {
            return false;
        }
        #[cfg(feature = "dev")]
        let held_by_tour = display_test::is_held();
        #[cfg(not(feature = "dev"))]
        let held_by_tour = false;
        if !held_by_tour {
            crate::present::complete_l1_display_frame(advance_input);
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
                    (hooks.reserve_input)(self.m, idler, true)
                } else {
                    staged::with_handoff_panels(self.m, idler, || (hooks.reserve_input)(self.m, idler, false))
                };
                if let Err(error) = result {
                    log!("drawing: could not reserve projected input: {error}");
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
                if panels::uses_ordered_inputs() && gui_queue::needs_gui_pass() {
                    let idler = self.current_idler();
                    let _pass = panels::GuiPassGuard::frame(self.m, idler);
                    if TURN.with(Scheduler::cancelled) {
                        return deferred::Replay::Invalidated;
                    }
                }
                let replay = deferred::done(self.m);
                if crossed || TURN.with(Scheduler::cancelled) {
                    return deferred::Replay::Invalidated;
                }
                if replay == deferred::Replay::Other && panels::navigation_changed() {
                    return deferred::Replay::InterfaceChanged;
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
            minimap::prepare(|| unsafe { orig(idler, is_normal) });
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
    fn complete_prepared_full_frame(&mut self) {
        crate::present::complete_prepared_full_frame();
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

    fn drain_world(&mut self, on_main: bool, cleanup: DeferredCleanup) {
        PRESENTATION.with_main_presentation_suspended(on_main, || {
            // Stop producers before the final drain. The transition revokes
            // the context, so only the outgoing idler may receive this batch.
            let hold = (on_main && matches!(cleanup, DeferredCleanup::Drain | DeferredCleanup::ReplaceIdler) && panels::uses_ordered_inputs())
                .then(|| WORLD_EXECUTOR.suspend_dispatch());
            if hold.is_some() && gui_queue::needs_gui_pass() {
                let _pres = PRESENTATION.acquire_presentation();
                let idler = self.current_idler();
                if cleanup == DeferredCleanup::ReplaceIdler {
                    gui_queue::replace_idler(idler, 0);
                }
                if idler == panels::gui_idler_addr() {
                    gui_queue::drain(self.m, idler);
                }
            }
            sim_loop::transition(on_main, cleanup);
            if cleanup != DeferredCleanup::Keep {
                gui_queue::clear();
            }
            // No further world writes can enter the old stream. Complete
            // its draws before retiring any native or device resources.
            if on_main {
                crate::present::drain();
            }
        });
    }

    fn cleanup_after_quiesce(&mut self, on_main: bool, deferred_cleanup: schedule::DeferredCleanup) {
        if on_main {
            let _pres = PRESENTATION.acquire_presentation();
            if deferred_cleanup != DeferredCleanup::Keep {
                actions::reset();
            }
            gui::release_projection(self.m);
        }
        if on_main && matches!(deferred_cleanup, DeferredCleanup::Drain | DeferredCleanup::ReplaceIdler) {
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
            DeferredCleanup::Drain | DeferredCleanup::ReplaceIdler => {
                let _pres = PRESENTATION.acquire_presentation();
                // Replaying a final popup can bind new controls in the
                // outgoing world. They must not survive address reuse.
                deferred::drain_and_free_meshes(self.m, actions::reset);
            }
            schedule::DeferredCleanup::Discard => {
                let _pres = PRESENTATION.acquire_presentation();
                deferred::discard_and_free_meshes(self.m);
            }
        }
        // Replaying deferred callbacks and draining layer snapshots can
        // enqueue final uploads. Keep those in this world too.
        if matches!(deferred_cleanup, DeferredCleanup::Drain | DeferredCleanup::ReplaceIdler) {
            PRESENTATION.with_main_presentation_suspended(true, crate::present::drain);
        }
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
}
