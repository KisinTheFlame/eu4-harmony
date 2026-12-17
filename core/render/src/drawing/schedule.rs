//! The OS thread services three independent notifications: a normal frame
//! can run, an input loan is ready, or the display needs a refresh.
//! Only a completed command batch can replace the session call of a normal
//! frame. A draw, a save or an input loan cannot do so.
use super::deferred::Replay;
use super::interaction::{Drag, Progress, Remaining};
use super::pacing::{DeadlineWake, ForwardedInput, FrameRateConfig, InputPacingPolicy, L2Request, MsgWakeMode, PaceOutcome, WaitPlan};
use super::world::{Access, Loan, Session};

use crate::input::ClientCursor;
use std::cell::{Cell, RefCell};
use std::time::Instant;

#[cfg(test)]
mod tests;

/// Saved world flags while the OS main thread executes a yielded mid-day L2
/// frame (`0x8137c0(idler, 0)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MidDayYieldState {
    pub(super) world: usize,
    pub(super) saved_rand: u8,
    pub(super) saved_daily: u8,
}

/// Snapshot of live GUI hover/focus/cursor state read during exclusive world access at the
/// end of a full or L2 frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GuiHintsSnapshot {
    pub(super) edit_box_focused: bool,
    pub(super) cursor: Option<ClientCursor>,
}

/// Snapshot of native camera-blocking and pending event-list state read under
/// `PresentationLock` at the start of an L1 camera update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct L1CameraState {
    pub(super) camera_blocked: bool,
    pub(super) gui_blocks_wheel: bool,
    pub(super) edit_box_focused: bool,
    pub(super) has_wheel: bool,
    pub(super) has_arrow: bool,
}

/// Decision returned to `autosave_check_hook` (`0x826bc0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AutosaveCheckAction {
    /// Mid-day L2 frame: return immediately without clearing autosave flags so
    /// the save runs cleanly at the imminent day boundary.
    DeferMidDay,
    /// Unpaused single-player day-boundary frame: local autosave flags were
    /// cleared and offloaded for dispatch after `0x8137c0` returns.
    Offloaded,
    /// Run native `CInGameIdler::CheckAutoSave` inline.
    RunInline,
}

/// What to do with queued deferred main-thread calls after quiescing or
/// stopping the simulation thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeferredCleanup {
    /// Keep queued calls for a later frame (e.g. across a D3D9 device reset).
    Keep,
    /// Replay queued calls on the main thread and release mesh handles.
    Drain,
    /// Drop queued calls without replaying game UI callbacks (process shutdown)
    /// and release mesh handles.
    Discard,
}

/// The OS-facing operations of the scheduler. Frame stays on the creating
/// thread from publication to the end of native drawing.
pub(super) trait FrameHost {
    type Frame;
    fn now(&self) -> Instant;
    fn submitted(&self) -> u64;
    fn drawing_full(&self) -> bool;
    fn staged_active(&self) -> bool;

    fn poll_world(&mut self, needs_frame: bool) -> Access;
    fn return_loan(&mut self, loan: Loan);
    fn submit_commands(&mut self, session: Session) -> bool;
    fn replay_finished(&mut self, replay: Replay);
    fn seal(&mut self, idler: usize) -> Option<Self::Frame>;
    fn finish_uploads(&mut self, frame: &Self::Frame);
    fn draw(&mut self, frame: &Self::Frame, draw_started: Instant) -> bool;
    fn has_l2_pending(&self) -> bool;
    fn is_sim_busy(&self) -> bool;
    fn request_l2_input(&mut self);
    fn with_presentation_lock<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R;

    fn try_display<R: Default>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R;
    fn interact(&mut self, idler: usize) -> Option<Progress>;
    fn current_idler(&self) -> usize;
    fn crossing_held_back(&self) -> Option<usize>;
    fn display_refresh_rate(&self) -> u32;
    fn vsync_active(&self) -> bool;
    fn screenshot_active(&self) -> bool;
    fn wait_for_l1_deadline(&mut self, until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake;
    fn wait_unavailable(&mut self);
    fn read_l1_camera_state(&self, idler: usize, can_live_hit_test: bool) -> Option<L1CameraState>;
    fn reset_camera_dt(&mut self);
    fn run_camera_update_l1(&mut self, idler: usize, suppress_events: bool);
    fn draw_l1_staged(&mut self, current: usize, held: Option<usize>, draw_started: Instant) -> bool;
    fn note_l1_skipped(&mut self);
    fn replay_deferred(&mut self) -> Replay;
    fn world_ptr(&self) -> usize;
    fn single_player_session(&self, idler: usize) -> Option<Session>;
    fn game_paused(&self, idler: usize) -> Option<bool>;
    fn can_dispatch_paused(&self, idler: usize, session: Session) -> bool;
    fn main_draws(&self) -> bool;
    fn same_live_world(&self, idler: usize, world_before: usize) -> bool;
    fn local_command_queue_nonempty(&self, session: usize) -> bool;
    fn enter_mid_day_flags(&mut self, world: usize) -> MidDayYieldState;
    fn restore_mid_day_flags_for_resume(&mut self, state: MidDayYieldState);
    fn restore_mid_day_flags_for_quiesce(&mut self, state: MidDayYieldState);
    fn restore_random_forbidden(&mut self, saved_rand: u8);
    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8);

    fn run_session_update_sync(&mut self, session: Session);
    fn prepare_autosave(&mut self);
    fn run_autosave(&mut self, allow_dispatch: bool);
    fn read_gui_input_hints(&self) -> GuiHintsSnapshot;
    fn complete_prepared_full_frame(&mut self);

    fn drain_world(&mut self, on_main: bool, reset_world: bool, stop: bool);
    fn cleanup_after_quiesce(&mut self, on_main: bool, deferred: DeferredCleanup);
}

/// Scoped facts read or set by the reentrant native hooks. A draft is
/// private to this invocation until the frame callbacks have returned.
#[derive(Clone, Copy, Default)]
struct NativeFrame {
    stage: bool,
    draft: Option<usize>,
    skipped_for_cap: bool,
    save: bool,
    borrowed: Option<MidDayYieldState>,
    cancelled: bool,
}

pub(super) struct Scheduler {
    native: Cell<NativeFrame>,
    missed: Cell<bool>,
    running: Cell<bool>,
    receipt: Cell<Option<Session>>,
    reserved_for_native: Cell<bool>,
    navigation_lost: Cell<bool>,
    pacing: RefCell<InputPacingPolicy>,
    resource_deadline: Cell<Instant>,
}

#[derive(Clone, Copy)]
enum CameraInput {
    Hold,
    Inspect,
    SuppressEvents,
}

struct Reset<'a>(&'a Scheduler);
impl Drop for Reset<'_> {
    fn drop(&mut self) {
        self.0.native.set(NativeFrame::default());
        self.0.running.set(false);
    }
}

impl Scheduler {
    pub(super) fn new(now: Instant) -> Self {
        Self {
            native: Cell::default(),
            missed: Cell::new(false),
            running: Cell::new(false),
            receipt: Cell::new(None),
            reserved_for_native: Cell::new(false),
            navigation_lost: Cell::new(false),
            pacing: RefCell::new(InputPacingPolicy::new(now)),
            resource_deadline: Cell::new(now),
        }
    }

    pub(super) fn resource_deadline(&self) -> Instant {
        self.resource_deadline.get()
    }

    #[cfg(feature = "dev")]
    pub(super) fn log_pointer_stats(&self) {
        self.pacing.borrow_mut().log_stats();
    }

    /// Classifies one forwarded game-bound Win32 message and returns what
    /// cooperative mid-day L2 yield (if any) should be requested.
    pub(super) fn on_forwarded_input(&self, mut input: ForwardedInput) -> L2Request {
        // Prepared full frames deliver input after staging but before
        // publication. A failed seal will request a native frame on poll.
        let frame = self.native.get();
        input.prepared_active |= frame.draft.is_some() && !frame.cancelled;
        self.pacing.borrow_mut().on_forwarded_input(input)
    }

    pub(super) fn step(&self, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize) {
        // Loading and device callbacks can pump messages recursively.
        // Only the outer invocation can accept a completion or publish.
        if self.running.replace(true) {
            return;
        }
        let _reset = Reset(self);
        self.resource_deadline.set(self.pacing.borrow_mut().resource_deadline(config.chosen_limit(), host.now(), || host.display_refresh_rate()));
        let submitted = host.submitted();
        match host.poll_world(!host.staged_active()) {
            Access::Normal(receipt) => host.with_presentation_lock(|h| self.normal(h, config, idler, receipt)),
            Access::Interface(loan) => host.with_presentation_lock(|h| self.interface(h, config, idler, loan)),
            Access::Display => return self.display(host, config, idler),
            Access::Unavailable => host.note_l1_skipped(),
        }
        // The game may skip Present altogether during device loss, even
        // when drawing inline. Sleep outside the presentation ticket.
        // A capped draw already has a deadline. The next display turn
        // or the app-frame observer waits for it, or an earlier tick.
        if !self.native.get().skipped_for_cap && host.submitted() == submitted {
            host.wait_unavailable();
        }
    }

    // SDL has finished filling the native queue. Service it before any
    // frame deadline, with no world loan and even if the device is full.
    // Do not hold a RefCell borrow or the presentation ticket over a wait.
    fn local_input(&self, host: &mut impl FrameHost, idler: usize) -> CameraInput {
        let wake = self.pacing.borrow_mut().take_pointer();
        // Once assigned to native dispatch, a suffix cannot be retargeted
        // by a later cursor position or by an additional display turn.
        if self.reserved_for_native.get() {
            return CameraInput::SuppressEvents;
        }
        let result = if host.staged_active() && host.crossing_held_back().is_none() {
            host.try_display(|h| {
                if !h.is_sim_busy() || h.current_idler() != idler {
                    return None;
                }
                // The host acquires the exact scene again under the ticket.
                let mut progress = h.interact(idler)?;
                if !self.native.get().cancelled && wake.wheel && progress.remaining == Remaining::Camera {
                    // Resolve blocked wheels now, before a frame cap can
                    // delay the native pass that owns them.
                    let state = h.read_l1_camera_state(idler, true);
                    if state.is_none_or(|s| s.camera_blocked || s.gui_blocks_wheel) {
                        progress.remaining = Remaining::World;
                    }
                }
                Some(progress)
            })
        } else {
            None
        };
        if self.native.get().cancelled {
            return CameraInput::Hold;
        }
        let refresh = self.pacing.borrow_mut().needs_refresh(wake, result);
        // A missed ticket leaves the entire native event sequence for the
        // interface pass. Never let a later cursor position retarget it.
        let Some(progress) = result else {
            if refresh || wake.wheel || wake.button {
                self.reserved_for_native.set(wake.wheel || wake.button);
                host.request_l2_input();
            }
            return CameraInput::Hold;
        };
        if progress.remaining == Remaining::World || (wake.button && !progress.button && progress.remaining != Remaining::Camera) {
            self.reserved_for_native.set(true);
            host.request_l2_input();
            return CameraInput::SuppressEvents;
        }
        if refresh {
            host.request_l2_input();
        }
        if progress.drag != Drag::None {
            CameraInput::Hold
        } else {
            CameraInput::Inspect
        }
    }

    fn begin_native_input(&self) {
        self.reserved_for_native.set(false);
        self.pacing.borrow_mut().take_pointer();
    }

    fn display(&self, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize) {
        let input = self.local_input(host, idler);
        if matches!(self.pace_l1(host, config), PaceOutcome::SkipDraw) {
            host.note_l1_skipped();
            return;
        }
        let started = host.now();
        let drew = host.try_display(|host| {
            if self.native.get().cancelled || !host.is_sim_busy() {
                return false;
            }
            let current = host.current_idler();
            let held = host.crossing_held_back();
            let active = current == idler && held.is_none() && host.staged_active() && !host.main_draws();
            if !active {
                host.reset_camera_dt();
            }
            if current == idler {
                if let Some(state) = host.read_l1_camera_state(idler, active) {
                    if state.camera_blocked || (active && matches!(input, CameraInput::Hold)) {
                        if active {
                            host.reset_camera_dt();
                        }
                    } else {
                        let blocked = state.gui_blocks_wheel && state.has_wheel || state.edit_box_focused && state.has_arrow;
                        if blocked && !self.reserved_for_native.replace(true) {
                            host.request_l2_input();
                        }
                        if active {
                            host.run_camera_update_l1(idler, blocked || matches!(input, CameraInput::SuppressEvents));
                        }
                    }
                }
            }
            // Input still has to be classified and offered to the live
            // interface even when the drawing thread has no free slot.
            let submitted = host.submitted();
            current == idler && !host.drawing_full() && host.draw_l1_staged(current, held, started) && host.submitted() != submitted
        });
        if !drew {
            host.note_l1_skipped();
        }
        // Every missed presentation earns a deadline, including contention,
        // stale resources and unlimited mode. Wait outside native locks.
        self.note_presented(host, config, started, !drew);
    }

    fn pace_l1(&self, host: &mut impl FrameHost, config: &FrameRateConfig) -> PaceOutcome {
        let chosen = config.chosen_limit();
        let held_back = self.missed.get() || !host.staged_active() || host.crossing_held_back().is_some();
        let (plan, perf_rate) =
            self.pacing.borrow_mut().plan_wait(chosen, host.now(), host.is_sim_busy(), host.has_l2_pending(), held_back, || host.display_refresh_rate());
        if let Some(rate) = perf_rate {
            config.set_target_rate(rate);
        }
        match plan {
            WaitPlan::SkipDraw => PaceOutcome::SkipDraw,
            WaitPlan::DrawNow => PaceOutcome::Draw,
            WaitPlan::Wait { until, wake_mode, capped_for_drag } => {
                let wake = host.wait_for_l1_deadline(until, wake_mode);
                self.pacing.borrow_mut().apply_wake(until, wake_mode, capped_for_drag, wake, host.is_sim_busy(), host.has_l2_pending())
            }
        }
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

    fn refresh_hints(&self, host: &impl FrameHost) {
        let hints = host.read_gui_input_hints();
        self.pacing.borrow_mut().refresh_hints(hints.edit_box_focused, hints.cursor, host.now());
    }

    pub(super) fn resume_session(&self, session: usize) -> bool {
        if self.running.get() && self.native.get().borrowed.is_none() && self.receipt.get().is_some_and(|r| r.session == session) {
            self.receipt.set(None);
            return true;
        }
        false
    }

    pub(super) fn should_stage_draw(&self) -> bool {
        let f = self.native.get();
        f.stage && !f.cancelled
    }

    #[cfg(test)]
    pub(super) fn set_test_cancelled(&self, cancelled: bool) {
        self.native.set(NativeFrame { cancelled, ..self.native.get() });
    }

    pub(super) fn cancelled(&self) -> bool {
        self.native.get().cancelled
    }

    pub(super) fn borrowed(&self) -> bool {
        self.native.get().borrowed.is_some()
    }

    // A session handoff can separate replay and the next live input
    // pass. Preserve this even across a device reset, like the suffix.
    pub(super) fn navigation_lost(&self) {
        self.navigation_lost.set(true);
    }

    pub(super) fn take_lost_navigation(&self) -> bool {
        self.navigation_lost.take()
    }

    pub(super) fn autosave_pending(&self) -> bool {
        self.native.get().save
    }

    pub(super) fn record_staged_draw(&self, idler: usize) {
        self.native.set(NativeFrame { draft: Some(idler), ..self.native.get() });
    }

    pub(super) fn on_autosave_check(&self, try_offload: impl FnOnce() -> bool) -> AutosaveCheckAction {
        let frame = self.native.get();
        if frame.borrowed.is_some() {
            return AutosaveCheckAction::DeferMidDay;
        }
        if frame.stage && !frame.cancelled && try_offload() {
            self.native.set(NativeFrame { save: true, ..self.native.get() });
            return AutosaveCheckAction::Offloaded;
        }
        AutosaveCheckAction::RunInline
    }

    /// A loan is for the game's input and interface pass, never for an
    /// extra session update. Return it before drawing the sealed frame.
    fn interface(&self, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize, loan: Loan) {
        let state = host.enter_mid_day_flags(host.world_ptr());
        self.native.set(NativeFrame { borrowed: Some(state), ..Default::default() });
        host.replay_deferred();
        if self.native.get().cancelled {
            return;
        }
        self.native.set(NativeFrame { stage: !host.main_draws(), ..self.native.get() });
        self.begin_native_input();
        host.run_ingame_frame(idler, 0);
        self.native.set(NativeFrame { stage: false, ..self.native.get() });
        if self.native.get().cancelled {
            return;
        }
        self.refresh_hints(host);
        let frame = self.finish(host, idler);
        if self.native.take().cancelled {
            return;
        }
        host.restore_mid_day_flags_for_resume(state);
        host.return_loan(loan);
        if let Some(frame) = frame {
            self.submit_frame(host, config, &frame, false);
        }
    }

    fn finish<H: FrameHost>(&self, host: &mut H, idler: usize) -> Option<H::Frame> {
        if self.native.get().draft == Some(idler) {
            host.seal(idler)
        } else {
            // After native input with no draft, neither a save receipt nor
            // a harmless rejection proves that the old holders survived.
            host.replay_finished(Replay::Invalidated);
            None
        }
    }

    // The autosave hook clears the native request. A device reset can
    // cancel drawing anywhere before handoff. Finish that save in the
    // same world on return from native code, ahead of any queued tick.
    fn continue_normal(&self, host: &mut impl FrameHost, idler: usize, world: usize) -> bool {
        let native = self.native.get();
        if (native.cancelled && !native.save) || !host.same_live_world(idler, world) {
            return false;
        }
        if native.cancelled && native.save {
            self.native.set(NativeFrame { save: false, ..native });
            host.run_autosave(false);
        }
        !native.cancelled
    }

    fn normal(&self, host: &mut impl FrameHost, config: &FrameRateConfig, idler: usize, receipt: Option<Session>) {
        if let Some(session) = receipt {
            self.receipt.set(Some(session));
        }
        let replay = host.replay_deferred();
        if self.native.get().cancelled {
            return;
        }
        let world = host.world_ptr();
        let player = host.single_player_session(idler);
        if self.receipt.get().is_some_and(|r| r.world != world || player.is_some_and(|s| s != r)) {
            self.receipt.set(None);
        }
        let paused = player.and_then(|_| host.game_paused(idler));
        let can_dispatch = paused.is_some() && !host.main_draws();
        let can_async = can_dispatch && paused == Some(false);

        // A paused frame leaves the player's orders queued, just as a
        // save can leave the original tick queued. Only hand off the
        // upcoming session call. With a receipt, any further orders
        // belong to the NEXT batch, after this frame's input pass.
        if let Some(session) = player.filter(|s| can_dispatch && self.receipt.get() != Some(*s)) {
            if host.local_command_queue_nonempty(session.session) && (can_async || host.can_dispatch_paused(idler, session)) {
                let replay = match replay {
                    Replay::SaveCleanup { .. } if !can_async || receipt.is_some() => Replay::Other,
                    other => other,
                };
                host.replay_finished(replay);
                // Rebuilding a changed GUI enters native code. Verify the
                // receiver again before handing back the session.
                if self.native.get().cancelled || host.current_idler() != idler || !host.same_live_world(idler, world) {
                    return;
                }
                if host.single_player_session(idler) == Some(session) && host.submit_commands(session) {
                    return;
                }
            }
        }
        if self.native.get().cancelled {
            return;
        }
        self.native.set(NativeFrame { stage: can_async, ..Default::default() });
        self.begin_native_input();
        host.run_ingame_frame(idler, 1);
        self.native.set(NativeFrame { stage: false, ..self.native.get() });
        let native = self.native.get();
        if !self.continue_normal(host, idler, world) {
            return;
        }
        if native.draft == Some(idler) {
            host.complete_prepared_full_frame();
            if !self.continue_normal(host, idler, world) {
                return;
            }
        }

        // Allow input and extension callbacks to change the mode, pause
        // or post commands before finalizing either the display or work.
        self.refresh_hints(host);
        if native.save && native.draft.is_some() {
            host.prepare_autosave();
            if !self.continue_normal(host, idler, world) {
                return;
            }
        }
        let frame = self.finish(host, idler);
        if !self.continue_normal(host, idler, world) {
            return;
        }
        let running = can_async && host.game_paused(idler) == Some(false);
        let session = player.filter(|s| running && host.single_player_session(idler) == Some(*s));
        if native.save {
            self.native.set(NativeFrame { save: false, ..self.native.get() });
            host.run_autosave(session.is_some() && frame.is_some());
        } else if let Some(session) = session {
            if host.local_command_queue_nonempty(session.session) && (frame.is_none() || !host.submit_commands(session)) {
                // Nested device resets preserve the batch. Loads and
                // shutdown revoke it even if the address is reused.
                self.receipt.set(Some(session));
                host.run_session_update_sync(session);
            }
        }
        if let Some(frame) = frame {
            if self.native.get().cancelled {
                return;
            }
            self.submit_frame(host, config, &frame, running);
        }
    }

    fn submit_frame<H: FrameHost>(&self, host: &mut H, config: &FrameRateConfig, frame: &H::Frame, can_cap: bool) {
        let started = host.now();
        // Only omit work before recording the draw. Keep the captured
        // world, command dispatch and every pending graphics transfer.
        // Queue pressure, unlike a frame cap, has no existing deadline:
        // step() waits for input or simulation progress outside the lock.
        if host.drawing_full() {
            host.finish_uploads(frame);
            return;
        }
        if can_cap
            && self
                .pacing
                .borrow_mut()
                .should_skip_full_draw(config.chosen_limit(), started, host.vsync_active(), host.screenshot_active(), || host.display_refresh_rate())
        {
            self.native.set(NativeFrame { skipped_for_cap: true, ..self.native.get() });
            host.finish_uploads(frame);
            return;
        }
        let drew = host.draw(frame, started);
        self.note_presented(host, config, started, !drew);
    }

    /// Reentrant reset or load must return borrowed world flags before
    /// draining, since the worker resumes on the same native stack.
    pub(super) fn quiesce(&self, host: &mut impl FrameHost, on_main: bool, cleanup: DeferredCleanup) {
        let reset = cleanup != DeferredCleanup::Keep;
        let flags = if on_main {
            if reset {
                self.receipt.set(None);
                self.reserved_for_native.set(false);
                self.navigation_lost.set(false);
            }
            let save = !reset && self.native.get().save;
            self.native.replace(NativeFrame { cancelled: true, save, ..Default::default() }).borrowed
        } else {
            None
        };
        if let Some(state) = flags {
            host.restore_mid_day_flags_for_quiesce(state);
        }
        host.drain_world(on_main, reset, cleanup == DeferredCleanup::Discard);
        if let Some(state) = flags {
            host.restore_random_forbidden(state.saved_rand);
        }
        if on_main {
            self.pacing.borrow_mut().clear();
            if !self.running.get() {
                self.native.set(NativeFrame::default());
            }
        }
        host.cleanup_after_quiesce(on_main, cleanup);
    }
}
