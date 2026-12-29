//! Display published scenes during ordered play and dispatch synchronous native frames at its boundaries.
mod native;
use super::interaction::{Drag, Progress, Remaining};
use super::pacing::{DeadlineWake, FrameRateConfig, InputPacingPolicy, MsgWakeMode, PaceOutcome, WaitPlan};
use super::world::{Executor, ExplicitAccess, NormalLease, Session};
use std::cell::{Cell, RefCell};
use std::time::Instant;

#[cfg(test)]
mod tests;

/// Camera and event-list state at the start of a GUI camera update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GuiCameraState {
    pub(super) camera_blocked: bool,
    pub(super) gui_blocks_wheel: bool,
    pub(super) edit_box_focused: bool,
    pub(super) has_wheel: bool,
    pub(super) has_arrow: bool,
}

/// Decision returned to `autosave_check_hook` (`0x826bc0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AutosaveCheckAction {
    /// Unpaused single-player day-boundary frame: local autosave flags were
    /// cleared and offloaded for dispatch after `0x8137c0` returns.
    Offloaded,
    /// Run native `CInGameIdler::CheckAutoSave` inline.
    RunInline,
}

/// Device suspension preserves the session. The other transitions end
/// the lifetime of its interface and map resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum QuiesceMode {
    SuspendDevice,
    DrainSession,
    ReplaceIdler,
    Shutdown,
}

impl QuiesceMode {
    pub(super) fn merge(self, other: Self) -> Self {
        self.max(other)
    }
}

/// The OS-facing operations of the scheduler. Frame stays on the creating
/// thread from publication to the end of native drawing.
pub(super) trait FrameHost {
    type Frame;
    fn now(&self) -> Instant;
    fn submitted(&self) -> u64;
    fn drawing_queue_full(&self) -> bool;
    fn staged_active(&self) -> bool;

    fn enter_session(&mut self, idler: usize);
    fn finish_native_update(&mut self);
    fn retire_unstaged_frame(&mut self);
    fn reconcile_command_frame(&mut self);
    fn seal(&mut self, idler: usize) -> Option<Self::Frame>;
    fn finish_uploads(&mut self, frame: &Self::Frame);
    fn draw(&mut self, frame: &Self::Frame, draw_started: Instant) -> bool;
    fn sync_published_frame(&mut self, _executor: &Executor, _idler: usize) {}
    fn uses_unified_gui_frame(&self, idler: usize) -> bool;
    #[cfg(feature = "dev")]
    fn arm_thread_boundary(&self, _executor: &Executor) {}
    fn needs_normal_frame(&self, idler: usize, reserved_for_native: bool) -> bool;
    fn requires_immediate_normal(&self, _idler: usize) -> bool {
        false
    }
    fn poll_display_outside(&mut self);
    fn acknowledge_display_poll(&mut self) {}
    fn autosave_requested(&self, idler: usize) -> bool;

    fn interact(&mut self, idler: usize) -> Option<Progress>;
    fn ordered_input(&self) -> bool {
        false
    }
    fn finish_input(&mut self, _idler: usize) {}
    fn current_idler(&self) -> usize;
    fn display_refresh_rate(&self) -> u32;
    fn vsync_active(&self) -> bool;
    fn screenshot_active(&self) -> bool;
    fn wait_for_frame_deadline(&mut self, until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake;
    fn wait_unavailable(&mut self);
    fn read_gui_camera_state(&self, idler: usize, can_live_hit_test: bool) -> Option<GuiCameraState>;
    fn reset_camera_dt(&mut self);
    fn run_gui_camera_update(&mut self, idler: usize, suppress_events: bool);
    fn draw_staged_frame(&mut self, current: usize, draw_started: Instant, advance_input: bool) -> bool;
    fn note_frame_skipped(&mut self);
    fn drain_gui_queue(&mut self);
    fn world_ptr(&self) -> usize;
    fn single_player_session(&self, idler: usize) -> Option<Session>;
    fn game_paused(&self, idler: usize) -> Option<bool>;
    fn can_dispatch_paused(&self, idler: usize, session: Session) -> bool;
    fn main_draws(&self) -> bool;
    fn same_live_world(&self, idler: usize, world_before: usize) -> bool;
    fn has_pending_ordered_or_deferred_session(&self) -> bool;
    fn request_unpaused_session_after_ordered(&mut self, session: Session);
    fn request_paused_commands_after_ordered(&mut self, session: Session);
    fn session_has_pending_commands(&self, session: usize) -> bool;
    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8);

    fn run_session_update_sync(&mut self, session: Session);
    fn prepare_autosave(&mut self);
    fn take_autosave(&mut self) -> super::Autosave;
    fn complete_native_frame(&mut self);

    fn drain_world(&mut self, on_main: bool, cleanup: QuiesceMode);
    fn cleanup_after_quiesce(&mut self, on_main: bool, mode: QuiesceMode);
    fn take_pending_main_transition(&mut self) -> Option<QuiesceMode> {
        None
    }
    fn complete_deferred_main_transition(&mut self, _mode: QuiesceMode) {}
    fn enter_main_gui_pass(&self) {}
    fn exit_main_gui_pass(&self) {}
}

/// Scoped facts read or set by the reentrant native hooks. A draft is
/// private to this invocation until the frame calls have returned.
#[derive(Clone, Copy, Default)]
struct NativeFrame {
    stage: bool,
    draft: Option<usize>,
    skipped_for_cap: bool,
    save: bool,
    cancelled: bool,
}

pub(super) struct Scheduler {
    native: Cell<NativeFrame>,
    missed: Cell<bool>,
    running: Cell<bool>,
    paced_frame: Cell<bool>,
    receipt: Cell<Option<Session>>,
    unstaged_sync_budget: Cell<u8>,
    reserved_for_native: Cell<bool>,
    pacing: RefCell<InputPacingPolicy>,
    resource_deadline: Cell<Instant>,
}

#[derive(Clone, Copy)]
enum CameraInput {
    Hold,
    Inspect,
    SuppressEvents,
}

fn with_main_gui_pass<H: FrameHost, R>(host: &mut H, run: impl FnOnce(&mut H) -> R) -> R {
    struct Guard<'a, H: FrameHost>(&'a mut H);
    impl<H: FrameHost> Drop for Guard<'_, H> {
        fn drop(&mut self) {
            self.0.exit_main_gui_pass();
        }
    }
    host.enter_main_gui_pass();
    let guard = Guard(host);
    run(guard.0)
}

struct Reset<'a>(&'a Scheduler);
impl Drop for Reset<'_> {
    fn drop(&mut self) {
        self.0.native.set(NativeFrame::default());
        // Ordered frames skip the native session call that consumes this receipt.
        if super::panels::uses_ordered_inputs() {
            self.0.receipt.set(None);
        }
        self.0.running.set(false);
    }
}

impl Scheduler {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            native: Cell::default(),
            missed: Cell::new(false),
            running: Cell::new(false),
            paced_frame: Cell::new(false),
            receipt: Cell::new(None),
            unstaged_sync_budget: Cell::new(0),
            reserved_for_native: Cell::new(false),
            pacing: RefCell::new(InputPacingPolicy::new(now)),
            resource_deadline: Cell::new(now),
        }
    }

    pub(super) fn resource_deadline(&self) -> Instant {
        self.resource_deadline.get()
    }

    pub(super) fn take_paced_frame(&self) -> bool {
        self.paced_frame.replace(false)
    }

    pub(super) fn step(&self, executor: &Executor, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize) {
        // Loading and device calls can pump messages recursively.
        // Only the outer invocation can accept a completion or publish.
        if self.running.replace(true) {
            return;
        }
        self.paced_frame.set(false);
        let _reset = Reset(self);
        if executor.poll_main_handoff() {
            self.paced_frame.set(true);
            host.wait_unavailable();
            return;
        }
        if executor.sim_transition_in_progress() {
            eu4_harmony_core_native::probes::thread_boundary_disarm_main();
            self.paced_frame.set(true);
            host.wait_unavailable();
            return;
        }
        if let Some(mode) = host.take_pending_main_transition() {
            eu4_harmony_core_native::probes::thread_boundary_disarm_main();
            self.complete_deferred_main_transition(host, mode);
            if host.current_idler() != idler {
                self.paced_frame.set(true);
                host.wait_unavailable();
                return;
            }
        }
        self.resource_deadline.set(self.pacing.borrow_mut().resource_deadline(config.chosen_limit(), host.now(), || host.display_refresh_rate()));
        let submitted = host.submitted();
        if host.uses_unified_gui_frame(idler) {
            with_main_gui_pass(host, |host| {
                #[cfg(feature = "dev")]
                host.arm_thread_boundary(executor);
                host.sync_published_frame(executor, idler);
            });
            if executor.sim_transition_in_progress() {
                eu4_harmony_core_native::probes::thread_boundary_disarm_main();
                self.paced_frame.set(true);
                host.wait_unavailable();
                return;
            }
            return self.display(executor, host, config, idler, submitted);
        }
        eu4_harmony_core_native::probes::thread_boundary_disarm_main();
        let needs_normal = host.needs_normal_frame(idler, self.reserved_for_native.get());
        let main_priority = needs_normal && host.requires_immediate_normal(idler);
        match executor.acquire_normal_with(needs_normal, main_priority) {
            ExplicitAccess::Normal { lease, completion } => self.normal(host, config, idler, lease, completion),
            ExplicitAccess::Display => return self.display(executor, host, config, idler, submitted),
            ExplicitAccess::Unavailable => host.note_frame_skipped(),
        }
        // The game may skip Present altogether during device loss, even
        // when drawing inline.
        if host.submitted() == submitted {
            self.paced_frame.set(true);
            if self.native.get().skipped_for_cap {
                host.wait_for_frame_deadline(self.resource_deadline(), MsgWakeMode::AllInput);
            } else {
                host.wait_unavailable();
            }
        }
    }

    // SDL has finished filling the native queue. Service it before any
    // frame deadline, even if the device is full.
    // Do not hold a RefCell borrow over a wait.
    fn local_input(&self, host: &mut impl FrameHost, idler: usize) -> (CameraInput, bool) {
        // Once assigned to native dispatch, a suffix cannot be retargeted
        // by a later cursor position or by an additional display turn.
        let ordered = host.ordered_input();
        if ordered {
            self.reserved_for_native.set(false);
        } else if self.reserved_for_native.get() {
            return (CameraInput::SuppressEvents, false);
        }
        let result = if host.staged_active() { self.inspect_input(host, idler, ordered) } else { None };
        if self.native.get().cancelled {
            return (CameraInput::Hold, false);
        }
        let Some(progress) = result else {
            return (CameraInput::Hold, false);
        };
        if !ordered && progress.remaining == Remaining::World {
            self.reserved_for_native.set(true);
            return (CameraInput::SuppressEvents, false);
        }
        let camera = if progress.drag != Drag::None { CameraInput::Hold } else { CameraInput::Inspect };
        (camera, true)
    }

    fn inspect_input(&self, h: &mut impl FrameHost, idler: usize, ordered: bool) -> Option<Progress> {
        if h.current_idler() != idler {
            return None;
        }
        let mut progress = h.interact(idler)?;
        if ordered {
            // The queue cannot cross a pacing wait or a second input pass:
            // either may skip drawing or let a fresh batch arrive.
            if !self.cancelled() && h.current_idler() == idler {
                if let Some(state) = h.read_gui_camera_state(idler, true).filter(|s| !s.camera_blocked && !h.main_draws()) {
                    // A modal overlay or an interrupted manager pass can
                    // leave unfiltered events. Never pan through an editor.
                    let blocked = state.gui_blocks_wheel && state.has_wheel || state.edit_box_focused && state.has_arrow;
                    h.run_gui_camera_update(idler, blocked || progress.remaining != Remaining::Camera);
                } else {
                    h.reset_camera_dt();
                }
                if !self.cancelled() && h.current_idler() == idler {
                    h.finish_input(idler);
                }
            }
            return Some(progress);
        }
        if !self.native.get().cancelled && progress.remaining == Remaining::Camera {
            // Resolve blocked wheels now, before a frame cap can
            // delay the native pass that owns them.
            let state = h.read_gui_camera_state(idler, true);
            if state.is_none_or(|s| s.has_wheel && (s.camera_blocked || s.gui_blocks_wheel)) {
                progress.remaining = Remaining::World;
            }
        }
        Some(progress)
    }

    fn begin_native_input(&self) {
        self.reserved_for_native.set(false);
    }

    fn display(&self, executor: &Executor, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize, submitted: u64) {
        self.paced_frame.set(true);
        let Some((input, inspected_input)) = with_main_gui_pass(host, |host| {
            host.poll_display_outside();
            if executor.sim_transition_in_progress() || (host.uses_unified_gui_frame(idler) && !host.staged_active()) {
                host.acknowledge_display_poll();
                host.note_frame_skipped();
                return None;
            }
            let pair = self.local_input(host, idler);
            host.acknowledge_display_poll();
            Some(pair)
        }) else {
            host.wait_unavailable();
            return;
        };
        if executor.sim_transition_in_progress() {
            host.note_frame_skipped();
            host.wait_unavailable();
            return;
        }
        match self.plan_frame(host, config) {
            WaitPlan::SkipDraw => {
                host.note_frame_skipped();
                if host.submitted() == submitted {
                    host.wait_unavailable();
                }
                return;
            }
            WaitPlan::Wait { until, wake_mode } => {
                let wake = host.wait_for_frame_deadline(until, wake_mode);
                if executor.sim_transition_in_progress() || self.pacing.borrow_mut().apply_wake(until, wake_mode, wake) == PaceOutcome::SkipDraw {
                    host.note_frame_skipped();
                    return;
                }
            }
            WaitPlan::DrawNow => {}
        }
        with_main_gui_pass(host, |host| {
            if executor.sim_transition_in_progress() {
                host.note_frame_skipped();
                return;
            }
            let started = host.now();
            let drew = !self.native.get().cancelled && {
                let current = host.current_idler();
                let active = current == idler && host.staged_active() && !host.main_draws();
                if !active {
                    host.reset_camera_dt();
                }
                if current == idler && !host.ordered_input() {
                    if let Some(state) = host.read_gui_camera_state(idler, active) {
                        if state.camera_blocked || (active && matches!(input, CameraInput::Hold)) {
                            if active {
                                host.reset_camera_dt();
                            }
                        } else {
                            let blocked = state.gui_blocks_wheel && state.has_wheel || state.edit_box_focused && state.has_arrow;
                            if blocked {
                                self.reserved_for_native.set(true);
                            }
                            if active {
                                host.run_gui_camera_update(idler, blocked || matches!(input, CameraInput::SuppressEvents));
                            }
                        }
                    }
                }
                // Input still has to be classified and offered to the live
                // interface even when the drawing thread has no free slot.
                let advance_input = inspected_input && !self.reserved_for_native.get();
                let submitted = host.submitted();
                current == idler && !host.drawing_queue_full() && host.draw_staged_frame(current, started, advance_input) && host.submitted() != submitted
            };
            if !drew {
                host.note_frame_skipped();
            }
            // Every missed presentation earns a deadline, including contention,
            // stale resources and unlimited mode. Wait outside native locks.
            self.note_presented(host, config, started, !drew);
        });
    }

    fn plan_frame(&self, host: &impl FrameHost, config: &FrameRateConfig) -> WaitPlan {
        if self.cancelled() {
            return WaitPlan::SkipDraw;
        }
        let chosen = config.chosen_limit();
        let held_back = self.missed.get() || !host.staged_active();
        let (plan, perf_rate) = self.pacing.borrow_mut().plan_wait(chosen, host.now(), held_back, || host.display_refresh_rate());
        if let Some(rate) = perf_rate {
            config.set_target_rate(rate);
        }
        plan
    }

    fn note_presented(&self, host: &impl FrameHost, config: &FrameRateConfig, draw_started: Instant, held_back: bool) {
        self.missed.set(held_back);
        let chosen = config.chosen_limit();
        if let Some(perf_rate) = self.pacing.borrow_mut().note_presented(chosen, draw_started, host.now(), held_back, || host.display_refresh_rate()) {
            config.set_target_rate(perf_rate);
        }
    }

    pub(super) fn plan_idle_frame_wait(
        &self,
        config: &FrameRateConfig,
        now: Instant,
        vsync_active: bool,
        next_day_due: Option<Instant>,
        query_display: impl FnOnce() -> u32,
    ) -> Option<Instant> {
        self.pacing.borrow_mut().plan_idle_frame_wait(config.chosen_limit(), now, vsync_active, next_day_due, query_display)
    }

    pub(super) fn resume_session(&self, session: usize) -> bool {
        if self.running.get() && self.receipt.get().is_some_and(|r| r.session == session) {
            self.receipt.set(None);
            return true;
        }
        false
    }

    pub(super) fn should_stage_draw(&self) -> bool {
        let f = self.native.get();
        f.stage && !f.cancelled
    }

    pub(super) fn cancelled(&self) -> bool {
        self.native.get().cancelled
    }

    pub(super) fn record_staged_draw(&self, idler: usize) {
        self.native.set(NativeFrame { draft: Some(idler), ..self.native.get() });
    }

    pub(super) fn on_autosave_check(&self, try_offload: impl FnOnce() -> bool) -> AutosaveCheckAction {
        let frame = self.native.get();
        if frame.stage && !frame.cancelled && try_offload() {
            self.native.set(NativeFrame { save: true, ..self.native.get() });
            return AutosaveCheckAction::Offloaded;
        }
        AutosaveCheckAction::RunInline
    }

    fn finish<H: FrameHost>(&self, host: &mut H, idler: usize) -> Option<H::Frame> {
        if self.native.get().draft == Some(idler) {
            host.seal(idler)
        } else {
            // Native input may have destroyed bindings in the previous scene.
            host.retire_unstaged_frame();
            None
        }
    }

    // The autosave hook clears the native request. A device reset can
    // cancel drawing anywhere before handoff. Finish that save in the
    // same world on return from native code, ahead of any queued day.
    fn continue_normal(&self, host: &mut impl FrameHost, idler: usize, world: usize, lease: &NormalLease<'_>) -> bool {
        let native = self.native.get();
        if (native.cancelled && !native.save) || !host.same_live_world(idler, world) {
            return false;
        }
        if native.cancelled && native.save {
            self.native.set(NativeFrame { save: false, ..native });
            if super::panels::uses_ordered_inputs() {
                host.prepare_autosave();
                if host.same_live_world(idler, world) && super::panels::uses_ordered_inputs() {
                    lease.enqueue_autosave(host.take_autosave());
                }
            } else {
                host.take_autosave()();
            }
        }
        !native.cancelled
    }

    fn normal(&self, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize, mut lease: NormalLease<'_>, receipt: Option<Session>) {
        if let Some(session) = receipt {
            self.receipt.set(Some(session));
        }
        host.enter_session(idler);
        if self.cancelled() {
            return;
        }
        host.drain_gui_queue();
        if self.native.get().cancelled {
            return;
        }
        let world = host.world_ptr();
        let player = host.single_player_session(idler);
        if self.receipt.get().is_some_and(|r| r.world != world || player.is_some_and(|s| s != r)) {
            self.receipt.set(None);
            self.unstaged_sync_budget.set(0);
        }
        if self.cancelled() {
            return;
        }
        let paused = player.and_then(|_| host.game_paused(idler));
        let can_dispatch = paused.is_some() && !host.main_draws();
        let ordered = super::panels::uses_ordered_inputs();
        let can_async = can_dispatch && !ordered && paused == Some(false);

        // A paused frame leaves the player's orders queued, just as a
        // save can leave the original day queued. Only hand off the
        // upcoming session call. With a receipt, any further orders
        // belong to the NEXT batch, after this frame's input pass.
        if let Some(session) = player.filter(|s| can_dispatch && self.receipt.get() != Some(*s)) {
            if !host.has_pending_ordered_or_deferred_session()
                && host.session_has_pending_commands(session.session)
                && (can_async || (paused == Some(true) && host.can_dispatch_paused(idler, session)))
            {
                host.reconcile_command_frame();
                // Rebuilding a changed GUI enters native code. Verify the
                // receiver again before handing back the session.
                if self.native.get().cancelled || host.current_idler() != idler || !host.same_live_world(idler, world) {
                    return;
                }
                if !host.has_pending_ordered_or_deferred_session() && host.single_player_session(idler) == Some(session) {
                    lease = match lease.handoff_commands(session) {
                        Ok(()) => return,
                        Err(lease) => lease,
                    };
                }
            }
        }
        if self.native.get().cancelled {
            return;
        }
        self.native.set(NativeFrame { stage: can_dispatch, ..Default::default() });
        self.begin_native_input();
        let had_pending_commands_before = ordered && player.is_some_and(|s| host.session_has_pending_commands(s.session));
        host.run_ingame_frame(idler, 1);
        self.native.set(NativeFrame { stage: false, ..self.native.get() });
        let native = self.native.get();
        if !self.continue_normal(host, idler, world, &lease) {
            if host.same_live_world(idler, world) {
                host.finish_native_update();
            }
            return;
        }
        host.finish_native_update();
        if !self.continue_normal(host, idler, world, &lease) {
            return;
        }
        if native.draft == Some(idler) {
            host.complete_native_frame();
            if !self.continue_normal(host, idler, world, &lease) {
                return;
            }
        }

        // Allow input and extension calls to change the mode, pause
        // or post commands before finalizing either the display or work.
        if native.save && (native.draft.is_some() || super::panels::uses_ordered_inputs()) {
            host.prepare_autosave();
            if !self.continue_normal(host, idler, world, &lease) {
                return;
            }
        }
        let frame = self.finish(host, idler);
        if !self.continue_normal(host, idler, world, &lease) {
            return;
        }
        let paused = host.game_paused(idler);
        if frame.is_some() {
            self.unstaged_sync_budget.set(0);
            self.paced_frame.set(true);
        }
        let running = can_async && paused == Some(false);
        let can_cap_native_draw = can_dispatch && paused == Some(false);
        let session = player.filter(|s| self.receipt.get().is_none() && host.single_player_session(idler) == Some(*s));
        // Leave post-day orders in the session for the next paced time step.
        // Only an empty queue filled by native input needs an earlier check.
        let fresh_session =
            session.filter(|s| ordered && can_cap_native_draw && !native.save && !had_pending_commands_before && host.session_has_pending_commands(s.session));
        let autosave_requested = can_dispatch && host.autosave_requested(idler);
        let request_unstaged_sync = |lease: &NormalLease<'_>| {
            if autosave_requested {
                lease.request_scene_sync();
            } else if can_dispatch && ordered && frame.is_none() && self.unstaged_sync_budget.get() < 2 {
                // A retired draft needs one inline pass and another capture.
                // Give simulation a turn if staging stays disabled.
                self.unstaged_sync_budget.set(self.unstaged_sync_budget.get() + 1);
                lease.request_scene_sync();
            }
        };
        // Arm under the mailbox lock before releasing the lease. Later display
        // inputs belong after the session check, even if the worker is delayed.
        if let Some(session) = fresh_session {
            host.request_unpaused_session_after_ordered(session);
            if autosave_requested {
                lease.request_scene_sync();
            }
            lease.release();
        } else if host.has_pending_ordered_or_deferred_session() {
            if native.save {
                self.native.set(NativeFrame { save: false, ..self.native.get() });
                request_unstaged_sync(&lease);
                lease.enqueue_autosave(host.take_autosave());
            } else if let Some(session) = session {
                if running {
                    host.request_unpaused_session_after_ordered(session);
                    request_unstaged_sync(&lease);
                } else if paused == Some(true) && can_dispatch && host.can_dispatch_paused(idler, session) && host.session_has_pending_commands(session.session)
                {
                    host.request_paused_commands_after_ordered(session);
                    if autosave_requested {
                        lease.request_scene_sync();
                    }
                } else {
                    request_unstaged_sync(&lease);
                }
            } else {
                request_unstaged_sync(&lease);
            }
            lease.release();
        } else if native.save {
            self.native.set(NativeFrame { save: false, ..self.native.get() });
            request_unstaged_sync(&lease);
            if super::panels::uses_ordered_inputs() {
                lease.enqueue_autosave(host.take_autosave());
                lease.release();
            } else {
                drop(lease.handoff_autosave(host.take_autosave(), running && session.is_some() && frame.is_some()));
            }
        } else if let Some(session) = session.filter(|s| {
            host.session_has_pending_commands(s.session) && (running || (paused == Some(true) && can_dispatch && host.can_dispatch_paused(idler, *s)))
        }) {
            if let Err(lease) = lease.handoff_commands(session) {
                if super::panels::uses_ordered_inputs() || host.has_pending_ordered_or_deferred_session() {
                    if running {
                        host.request_unpaused_session_after_ordered(session);
                        request_unstaged_sync(&lease);
                    } else {
                        host.request_paused_commands_after_ordered(session);
                        if autosave_requested {
                            lease.request_scene_sync();
                        }
                    }
                } else if running {
                    self.receipt.set(Some(session));
                    host.run_session_update_sync(session);
                    request_unstaged_sync(&lease);
                } else {
                    request_unstaged_sync(&lease);
                }
                lease.release();
            }
        } else {
            request_unstaged_sync(&lease);
            lease.release();
        }
        if let Some(frame) = frame {
            if self.native.get().cancelled {
                return;
            }
            self.submit_frame(host, config, &frame, if ordered { can_cap_native_draw } else { running });
        }
    }

    fn submit_frame<H: FrameHost>(&self, host: &mut H, config: &FrameRateConfig, frame: &H::Frame, can_cap: bool) {
        let started = host.now();
        // Only omit work before recording the draw. Keep the captured
        // world, command dispatch and every pending graphics transfer.
        // A full queue has no frame deadline. After uploads, step() waits
        // for input or simulation progress.
        if host.drawing_queue_full() {
            host.finish_uploads(frame);
            return;
        }
        if can_cap
            && self
                .pacing
                .borrow_mut()
                .should_skip_native_draw(config.chosen_limit(), started, host.vsync_active(), host.screenshot_active(), || host.display_refresh_rate())
        {
            self.native.set(NativeFrame { skipped_for_cap: true, ..self.native.get() });
            host.finish_uploads(frame);
            return;
        }
        let drew = host.draw(frame, started);
        self.note_presented(host, config, started, !drew);
    }

    pub(super) fn complete_deferred_main_transition(&self, host: &mut impl FrameHost, mode: QuiesceMode) {
        if mode != QuiesceMode::SuspendDevice {
            self.receipt.set(None);
            self.unstaged_sync_budget.set(0);
            self.reserved_for_native.set(false);
        }
        self.missed.set(false);
        self.pacing.borrow_mut().clear();
        if !self.running.get() {
            self.native.set(NativeFrame::default());
        } else {
            self.native.set(NativeFrame { cancelled: true, ..Default::default() });
        }
        host.complete_deferred_main_transition(mode);
    }

    pub(super) fn quiesce(&self, host: &mut impl FrameHost, on_main: bool, mut cleanup: QuiesceMode) {
        if on_main {
            if let Some(pending) = host.take_pending_main_transition() {
                cleanup = cleanup.merge(pending);
            }
        }
        let reset = cleanup != QuiesceMode::SuspendDevice;
        if on_main {
            if reset {
                self.receipt.set(None);
                self.unstaged_sync_budget.set(0);
                self.reserved_for_native.set(false);
            }
            let save = !reset && self.native.get().save;
            self.native.set(NativeFrame { cancelled: true, save, ..Default::default() });
        }
        host.drain_world(on_main, cleanup);
        if on_main {
            self.pacing.borrow_mut().clear();
            if !self.running.get() {
                self.native.set(NativeFrame::default());
            }
        }
        host.cleanup_after_quiesce(on_main, cleanup);
    }
}
