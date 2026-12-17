use super::*;
use eu4_harmony_core_base::settings::FrameRateLimit;
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Commands(Session),
    Save,
}

struct MockHost<'a> {
    turn: &'a Scheduler,
    clock: Instant,
    staged_active: bool,
    sim_busy: bool,
    next_turn: Access,
    last_begin: Option<bool>,
    waiting: Option<Session>,
    refuse: bool,
    fail_seal: bool,
    device_lost: bool,
    drawing_full: bool,
    submitted: u64,
    in_callbacks: bool,
    reset_at: Option<&'static str>,
    blocked: bool,
    current_idler: usize,
    crossing_held: Option<usize>,
    display_hz: u32,
    vsync_active: bool,
    screenshot_active: bool,
    display_queries: Cell<usize>,
    l1_locks_held: Cell<bool>,
    wait_result: DeadlineWake,
    wait_calls: Vec<(Instant, MsgWakeMode)>,
    camera_state: Option<L1CameraState>,
    progress: Option<Progress>,
    camera_state_reads: Cell<usize>,
    last_live_hit_test: Cell<Option<bool>>,
    camera_suppress_calls: Vec<bool>,
    l1_draw_succeeds: bool,
    world: usize,
    session: Option<usize>,
    paused_before: bool,
    paused_after: Option<bool>,
    paused_batch_ready: bool,
    main_draws: bool,
    queue_before_frame: bool,
    queue_nonempty: bool,
    stage_succeeds: bool,
    trigger_autosave: bool,
    replay: Replay,
    quiesce_inside_frame: bool,
    prepared: usize,

    dispatched: Option<Work>,
    hints: GuiHintsSnapshot,
    events: Vec<&'static str>,
}

impl<'a> MockHost<'a> {
    fn normal(&mut self, cfg: &FrameRateConfig) {
        self.turn.running.set(true);
        let _reset = Reset(self.turn);
        self.dispatched = None;
        let receipt = self.waiting.take();
        self.turn.normal(self, cfg, 0x900, receipt);
    }

    fn loan(&mut self, cfg: &FrameRateConfig) {
        self.turn.running.set(true);
        let _reset = Reset(self.turn);
        self.turn.interface(self, cfg, 0x900, Loan(1));
    }

    fn new(turn: &'a Scheduler, clock: Instant) -> Self {
        Self {
            turn,
            clock,
            staged_active: true,
            sim_busy: true,
            next_turn: Access::Normal(None),
            last_begin: None,
            waiting: None,
            refuse: false,
            fail_seal: false,
            device_lost: false,
            drawing_full: false,
            submitted: 0,
            in_callbacks: false,
            reset_at: None,
            blocked: false,
            current_idler: 0x900,
            crossing_held: None,
            display_hz: 60,
            vsync_active: true,
            screenshot_active: false,
            display_queries: Cell::new(0),
            l1_locks_held: Cell::new(false),
            wait_result: DeadlineWake::Reached,
            wait_calls: Vec::new(),
            camera_state: Some(L1CameraState { camera_blocked: false, gui_blocks_wheel: false, edit_box_focused: false, has_wheel: false, has_arrow: false }),
            progress: Some(Progress::default()),
            camera_state_reads: Cell::new(0),
            last_live_hit_test: Cell::new(None),
            camera_suppress_calls: Vec::new(),
            l1_draw_succeeds: true,
            world: 0x1000,
            session: Some(0x20),
            paused_before: false,
            paused_after: None,
            paused_batch_ready: true,
            main_draws: false,
            queue_before_frame: false,
            queue_nonempty: true,
            stage_succeeds: true,
            trigger_autosave: false,
            replay: Replay::Other,
            quiesce_inside_frame: false,
            prepared: 0,
            dispatched: None,
            hints: GuiHintsSnapshot { edit_box_focused: false, cursor: Some(ClientCursor::new(100, 100)) },
            events: Vec::new(),
        }
    }
}

impl FrameHost for MockHost<'_> {
    type Frame = usize;
    fn submitted(&self) -> u64 {
        self.submitted
    }
    fn drawing_full(&self) -> bool {
        self.drawing_full
    }
    fn now(&self) -> Instant {
        self.clock
    }
    fn staged_active(&self) -> bool {
        self.staged_active
    }

    fn poll_world(&mut self, needs_frame: bool) -> Access {
        self.last_begin = Some(needs_frame);
        match self.next_turn {
            Access::Normal(_) => {
                self.dispatched = None;
                Access::Normal(self.waiting.take())
            }
            other => other,
        }
    }
    fn has_l2_pending(&self) -> bool {
        false // Display requests are armed immediately.
    }
    fn is_sim_busy(&self) -> bool {
        self.sim_busy
    }
    fn request_l2_input(&mut self) {
        self.events.push("request_l2_input");
    }

    fn submit_commands(&mut self, session: Session) -> bool {
        if self.refuse {
            return false;
        }
        self.dispatched = Some(Work::Commands(session));
        self.waiting = Some(session);
        self.events.push("submitted");
        true
    }

    fn seal(&mut self, idler: usize) -> Option<Self::Frame> {
        if self.reset_at == Some("seal") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
        }
        self.events.push("sealed");
        (!self.fail_seal && self.prepared == idler).then_some(idler)
    }
    fn replay_finished(&mut self, replay: Replay) {
        if replay == Replay::Invalidated {
            self.staged_active = false;
        }
        if self.reset_at == Some("replace idler") {
            self.current_idler += 1;
        }
        if self.reset_at == Some("replay") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
        }
        self.events.push(match replay {
            Replay::SaveCleanup { .. } => "save_cleanup",
            Replay::InterfaceChanged => "interface_changed",
            Replay::Invalidated => "invalidated",
            Replay::Other => "replay_finished",
        });
    }
    fn finish_uploads(&mut self, _: &Self::Frame) {
        self.events.push("finish_uploads");
    }
    fn return_loan(&mut self, _: Loan) {
        self.events.push("returned");
    }
    fn with_presentation_lock<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        self.events.push("acquire_pres");
        let r = f(self);
        self.events.push("release_pres");
        r
    }

    fn try_display<R: Default>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        if self.blocked {
            return R::default();
        }
        self.events.push("acquire_l1_locks");
        self.l1_locks_held.set(true);
        let r = f(self);
        self.l1_locks_held.set(false);
        self.events.push("release_l1_locks");
        r
    }
    fn current_idler(&self) -> usize {
        self.current_idler
    }
    fn interact(&mut self, idler: usize) -> Option<Progress> {
        assert_eq!(idler, self.current_idler);
        assert!(self.l1_locks_held.get() && self.sim_busy);
        if self.crossing_held.is_some() || !self.staged_active || self.main_draws {
            return None;
        }
        self.events.push("interact");
        if self.reset_at == Some("interact") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
        }
        self.progress
    }
    fn crossing_held_back(&self) -> Option<usize> {
        self.crossing_held
    }
    fn display_refresh_rate(&self) -> u32 {
        assert!(!self.l1_locks_held.get(), "display_refresh_rate must never be queried while holding L1 presentation locks");
        self.display_queries.set(self.display_queries.get() + 1);
        self.display_hz
    }
    fn vsync_active(&self) -> bool {
        self.vsync_active
    }
    fn screenshot_active(&self) -> bool {
        self.screenshot_active
    }
    fn wait_for_l1_deadline(&mut self, until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
        assert!(!self.l1_locks_held.get());
        self.wait_calls.push((until, wake_mode));
        self.events.push("wait_l1_deadline");
        self.wait_result
    }
    fn wait_unavailable(&mut self) {
        self.events.push("wait_unavailable");
    }
    fn read_l1_camera_state(&self, _: usize, can_live_hit_test: bool) -> Option<L1CameraState> {
        self.camera_state_reads.set(self.camera_state_reads.get() + 1);
        self.last_live_hit_test.set(Some(can_live_hit_test));
        self.camera_state
    }
    fn reset_camera_dt(&mut self) {
        self.events.push("reset_camera_dt");
    }
    fn run_camera_update_l1(&mut self, _: usize, suppress_events: bool) {
        self.camera_suppress_calls.push(suppress_events);
        self.events.push(if suppress_events { "camera_l1_suppressed" } else { "camera_l1" });
    }
    fn draw_l1_staged(&mut self, _: usize, held: Option<usize>, _: Instant) -> bool {
        if self.l1_draw_succeeds && held.is_none() {
            self.submitted += u64::from(!self.device_lost);
            self.events.push("draw_l1");
            true
        } else {
            self.events.push("skip_l1_held");
            false
        }
    }
    fn note_l1_skipped(&mut self) {}
    fn replay_deferred(&mut self) -> Replay {
        self.events.push("replay_deferred");
        std::mem::replace(&mut self.replay, Replay::Other)
    }
    fn world_ptr(&self) -> usize {
        self.world
    }
    fn single_player_session(&self, _: usize) -> Option<Session> {
        self.session.map(|session| Session { world: self.world, session })
    }
    fn game_paused(&self, _: usize) -> Option<bool> {
        Some(self.paused_before)
    }
    fn can_dispatch_paused(&self, idler: usize, session: Session) -> bool {
        assert_eq!(Some(session), self.single_player_session(self.current_idler));
        assert!(self.paused_before && self.queue_before_frame && !self.main_draws);
        self.paused_batch_ready && idler == self.current_idler
    }
    fn main_draws(&self) -> bool {
        self.main_draws
    }
    fn same_live_world(&self, _: usize, world_before: usize) -> bool {
        world_before != 0 && self.world == world_before
    }
    fn local_command_queue_nonempty(&self, _: usize) -> bool {
        self.queue_before_frame
    }
    fn enter_mid_day_flags(&mut self, world: usize) -> MidDayYieldState {
        self.events.push("enter_mid_day_flags");
        MidDayYieldState { world, saved_rand: 0, saved_daily: 1 }
    }
    fn restore_mid_day_flags_for_resume(&mut self, _: MidDayYieldState) {
        self.events.push("restore_mid_day_resume");
    }
    fn restore_mid_day_flags_for_quiesce(&mut self, _: MidDayYieldState) {
        self.events.push("restore_mid_day_quiesce");
    }
    fn restore_random_forbidden(&mut self, _: u8) {
        self.events.push("restore_random_forbidden");
    }
    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8) {
        self.events.push(if is_normal == 1 { "orig_full" } else { "orig_l2" });
        if is_normal == 1 && self.session.is_some_and(|session| self.turn.resume_session(session)) {
            self.events.push("skipped_session_update");
            assert!(!self.session.is_some_and(|session| self.turn.resume_session(session)));
        }
        if is_normal == 1 {
            self.queue_before_frame = self.queue_nonempty;
        }
        if self.trigger_autosave {
            match self.turn.on_autosave_check(|| true) {
                AutosaveCheckAction::DeferMidDay => self.events.push("autosave_deferred_mid_day"),
                AutosaveCheckAction::Offloaded => self.events.push("autosave_offloaded"),
                AutosaveCheckAction::RunInline => self.events.push("autosave_inline"),
            }
        }
        if self.quiesce_inside_frame {
            self.turn.quiesce(self, true, DeferredCleanup::Drain);
            return;
        }
        if self.reset_at == Some("frame") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
            return;
        }
        if let Some(p) = self.paused_after {
            self.paused_before = p;
        }
        if self.turn.should_stage_draw() && self.stage_succeeds {
            self.prepared = idler;
            self.turn.record_staged_draw(idler);
            self.events.push("staged");
        } else {
            self.prepared = 0;
            self.events.push("inline_draw");
            self.submitted += u64::from(!self.device_lost);
        }
    }
    fn run_session_update_sync(&mut self, _: Session) {
        if self.reset_at == Some("sync") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
        }
        self.events.push("session_update_sync");
    }
    fn prepare_autosave(&mut self) {
        if self.reset_at == Some("data") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
        }
        if self.reset_at == Some("load") {
            self.turn.quiesce(self, true, DeferredCleanup::Drain);
        }
        self.events.push("prepare_autosave");
    }
    fn run_autosave(&mut self, allow_dispatch: bool) {
        if allow_dispatch && !self.refuse {
            self.dispatched = Some(Work::Save);
            self.events.push("submitted");
        } else {
            self.events.push("autosave_sync_fallback");
        }
    }
    fn read_gui_input_hints(&self) -> GuiHintsSnapshot {
        self.hints
    }
    fn complete_prepared_full_frame(&mut self) {
        self.events.push("complete_prepared_full_frame");

        if self.in_callbacks {
            self.turn.quiesce(self, true, DeferredCleanup::Drain);
        }
    }
    fn draw(&mut self, _: &Self::Frame, _: Instant) -> bool {
        if self.reset_at == Some("draw") {
            self.turn.quiesce(self, true, DeferredCleanup::Keep);
        }
        self.events.push("draw_staged_full");
        self.submitted += u64::from(!self.device_lost);
        true
    }

    fn drain_world(&mut self, _: bool, reset_world: bool, _: bool) {
        if reset_world {
            self.waiting = None;
        }
        self.events.push("quiesce_gate");
    }
    fn cleanup_after_quiesce(&mut self, _: bool, deferred: DeferredCleanup) {
        self.prepared = 0;
        self.events.push(match deferred {
            DeferredCleanup::Keep => "cleanup_after_quiesce_keep",
            DeferredCleanup::Drain => "cleanup_after_quiesce",
            DeferredCleanup::Discard => "cleanup_after_quiesce_discard",
        });
    }
}

fn config(limit: FrameRateLimit, display_hz: u32) -> FrameRateConfig {
    let cfg = FrameRateConfig::new();
    cfg.set_limit(limit, display_hz);
    cfg
}

const COMMANDS: Work = Work::Commands(Session { world: 0x1000, session: 0x20 });

#[test]
fn fast_days_honor_the_cap_without_deferring_dispatch_or_skipping_uploads() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 144);
    let mut host = MockHost::new(&turn, t0);
    host.vsync_active = false;
    host.display_hz = 144;
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.dispatched, Some(COMMANDS));
    assert_eq!(host.submitted, 1);

    host.clock = t0 + Duration::from_millis(3);
    host.events.clear();
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.dispatched, Some(COMMANDS));
    assert_eq!(host.submitted, 1);
    assert!(host.events.contains(&"complete_prepared_full_frame"));
    assert!(host.events.ends_with(&["sealed", "submitted", "finish_uploads", "release_pres"]));

    // A screenshot or pause forces an immediate full presentation.
    host.clock = t0 + Duration::from_millis(6);
    host.screenshot_active = true;
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.submitted, 2);
    host.clock = t0 + Duration::from_millis(9);
    host.screenshot_active = false;
    host.paused_after = Some(true);
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.submitted, 3);
    assert_eq!(host.dispatched, None);
}

#[test]
fn idle_full_turn_stages_dispatches_session_update_and_draws_concurrently() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.normal(&cfg);
    assert_eq!(host.dispatched, Some(COMMANDS));
    assert_eq!(host.events, ["replay_deferred", "orig_full", "staged", "complete_prepared_full_frame", "sealed", "submitted", "draw_staged_full"]);
    assert!(!turn.resume_session(0x20));
    assert!(!turn.should_stage_draw());
}

#[test]
fn idle_full_turn_runs_the_next_batch_synchronously_when_staging_fails() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.stage_succeeds = false;
    host.normal(&cfg);
    assert_eq!(host.dispatched, None);
    assert_eq!(host.events, ["replay_deferred", "orig_full", "inline_draw", "invalidated", "session_update_sync"]);
    host.events.clear();
    host.normal(&cfg);
    assert_eq!(host.events, ["replay_deferred", "orig_full", "skipped_session_update", "inline_draw", "invalidated", "session_update_sync"]);
}

#[test]
fn replies_wait_for_the_next_batch_even_when_a_day_yields_or_the_device_resets() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.normal(&cfg);
    assert!(matches!(host.dispatched, Some(Work::Commands(_))));
    host.next_turn = Access::Display;
    turn.step(&mut host, &cfg, 0x900);
    host.loan(&cfg);
    turn.quiesce(&mut host, true, DeferredCleanup::Keep);

    // The day posted orders. The full frame must put its next tick
    // behind those orders BEFORE they execute and post their replies.
    for _ in 0..2 {
        assert!(host.queue_before_frame);
        host.events.clear();
        host.normal(&cfg);
        assert_eq!(
            host.events,
            ["replay_deferred", "orig_full", "skipped_session_update", "staged", "complete_prepared_full_frame", "sealed", "submitted", "draw_staged_full"]
        );
        assert!(matches!(host.dispatched, Some(Work::Commands(_))));
    }
}

#[test]
fn a_paused_or_inline_frame_resumes_once_then_processes_input_normally() {
    for pause in [true, false] {
        let t0 = Instant::now();
        let turn = Scheduler::new(t0);
        let cfg = config(FrameRateLimit::Hz(60), 60);
        let mut host = MockHost::new(&turn, t0);
        host.normal(&cfg);
        host.paused_before = pause;
        host.main_draws = !pause;
        host.queue_nonempty = false;
        for resumed in [true, false] {
            host.events.clear();
            host.normal(&cfg);
            assert_eq!(host.events.contains(&"skipped_session_update"), resumed);
            assert!(host.events.contains(&"inline_draw"));
            assert_eq!(host.dispatched, None);
        }
    }
}

#[test]
fn a_paused_order_runs_before_the_next_input_pass_and_its_reply_waits_one_batch() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.paused_before = true;
    host.staged_active = false;
    host.trigger_autosave = true;
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.dispatched, None);
    assert!(host.queue_before_frame);
    for reply in [true, false] {
        host.events.clear();
        turn.step(&mut host, &cfg, 0x900);
        assert_eq!(host.dispatched, Some(COMMANDS));
        assert_eq!(host.events, ["acquire_pres", "replay_deferred", "replay_finished", "submitted", "release_pres", "wait_unavailable"]);
        // An order posted from inside the batch must survive a device
        // reset without taking the completed session call's place.
        host.queue_before_frame = reply;
        host.queue_nonempty = reply;
        turn.quiesce(&mut host, true, DeferredCleanup::Keep);
        host.events.clear();
        turn.step(&mut host, &cfg, 0x900);
        assert_eq!(host.dispatched, None);
        assert_eq!(
            host.events,
            ["acquire_pres", "replay_deferred", "orig_full", "skipped_session_update", "autosave_inline", "inline_draw", "invalidated", "release_pres"]
        );
    }
    host.events.clear();
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.dispatched, None);
    assert!(!host.events.contains(&"skipped_session_update"));
}

#[test]
fn a_paused_frame_keeps_ineligible_or_rejected_work_in_the_native_session_call() {
    for reason in ["multiplayer", "inline", "held", "idler changed", "refused"] {
        let t0 = Instant::now();
        let turn = Scheduler::new(t0);
        let cfg = config(FrameRateLimit::Hz(60), 60);
        let mut host = MockHost::new(&turn, t0);
        host.paused_before = true;
        host.queue_before_frame = true;
        host.queue_nonempty = false;
        match reason {
            "multiplayer" => host.session = None,
            "inline" => host.main_draws = true,
            "held" => host.paused_batch_ready = false,
            "idler changed" => host.current_idler += 1,
            _ => host.refuse = true,
        }
        for _ in 0..2 {
            host.events.clear();
            host.normal(&cfg);
            assert_eq!(host.dispatched, None);
            assert!(host.events.ends_with(&["orig_full", "inline_draw", "invalidated"]), "{reason}");
        }
    }
}

#[test]
fn replacing_the_idler_during_gui_reconciliation_stops_the_old_turn() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.queue_before_frame = true;
    host.reset_at = Some("replace idler");
    host.replay = Replay::InterfaceChanged;
    host.normal(&cfg);
    assert_eq!(host.events, ["replay_deferred", "interface_changed"]);
    assert_eq!(host.dispatched, None);
}

#[test]
fn a_cancelled_paused_handoff_retries_after_reset_and_resumes_after_unpause() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.paused_before = true;
    host.queue_before_frame = true;
    host.reset_at = Some("replay");
    host.normal(&cfg);
    assert_eq!(host.dispatched, None);
    assert!(!host.events.contains(&"orig_full"));
    host.reset_at = None;
    host.normal(&cfg);
    assert_eq!(host.dispatched, Some(COMMANDS));
    host.paused_before = false;
    host.queue_nonempty = false;
    for resumed in [true, false] {
        host.events.clear();
        host.normal(&cfg);
        assert_eq!(host.dispatched, None);
        assert!(host.events.contains(&"staged"));
        assert_eq!(host.events.contains(&"skipped_session_update"), resumed);
    }
}

#[test]
fn an_empty_slow_frame_does_not_claim_the_following_update() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.queue_nonempty = false;
    host.normal(&cfg);
    assert_eq!(host.dispatched, None);
    host.queue_before_frame = true;
    host.events.clear();
    host.normal(&cfg);
    assert_eq!(host.events, ["replay_deferred", "replay_finished", "submitted"]);
    assert!(matches!(host.dispatched, Some(Work::Commands(_))));
}

#[test]
fn an_advance_never_crosses_world_session_or_lifecycle_boundaries() {
    for change in ["world", "session", "load", "stop"] {
        let t0 = Instant::now();
        let turn = Scheduler::new(t0);
        let cfg = config(FrameRateLimit::Hz(60), 60);
        let mut host = MockHost::new(&turn, t0);
        host.normal(&cfg);
        match change {
            "world" => host.world += 1,
            "session" => host.session = Some(0x21),
            "load" => turn.quiesce(&mut host, true, DeferredCleanup::Drain),
            _ => turn.quiesce(&mut host, true, DeferredCleanup::Discard),
        }
        host.events.clear();
        host.normal(&cfg);
        assert_eq!(host.events, ["replay_deferred", "replay_finished", "submitted"], "{change}");
    }
}

#[test]
fn failed_staging_keeps_the_sync_autosave_ahead_of_the_queued_tick() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.trigger_autosave = true;
    host.stage_succeeds = false;
    host.normal(&cfg);
    assert_eq!(host.events, ["replay_deferred", "orig_full", "autosave_offloaded", "inline_draw", "invalidated", "autosave_sync_fallback"]);
    host.events.clear();
    host.normal(&cfg);
    assert_eq!(host.events, ["replay_deferred", "replay_finished", "submitted"]);
    assert!(matches!(host.dispatched, Some(Work::Commands(_))));
}

#[test]
fn idle_full_turn_offloads_local_autosave_without_bundling_and_falls_back_on_pause() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.trigger_autosave = true;
    host.normal(&cfg);
    assert_eq!(host.dispatched, Some(Work::Save));
    assert!(host.events.contains(&"autosave_offloaded"));
    assert!(host.events.contains(&"prepare_autosave"));
    assert!(!host.events.contains(&"autosave_sync_fallback"));

    let mut paused_host = MockHost::new(&turn, t0);
    paused_host.trigger_autosave = true;
    paused_host.paused_after = Some(true);
    paused_host.normal(&cfg);
    assert_eq!(paused_host.dispatched, None);
    assert!(paused_host.events.contains(&"autosave_offloaded"));
    assert!(paused_host.events.contains(&"autosave_sync_fallback"));
}

#[test]
fn no_replacement_frame_still_retires_a_changed_scene_after_a_loan_or_normal_input() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Hz(60), 60);
    for loan in [true, false] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.stage_succeeds = false;
        host.replay = Replay::InterfaceChanged;
        if loan {
            host.loan(&cfg);
        } else {
            host.normal(&cfg);
        }
        assert!(host.events.contains(&"invalidated"));
        assert!(!host.events.contains(&"replay_finished"));
    }
}

#[test]
fn local_actions_reconcile_their_scene_before_dispatching_a_paused_or_running_batch() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Hz(60), 60);
    for paused in [true, false] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.paused_before = paused;
        host.queue_before_frame = true;
        host.replay = Replay::InterfaceChanged;
        host.normal(&cfg);
        assert_eq!(host.events, ["replay_deferred", "interface_changed", "submitted"]);
        assert_eq!(host.dispatched, Some(COMMANDS));
    }
}

#[test]
fn a_command_first_handoff_allows_camera_updates_until_an_actual_revocation() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for replay in [Replay::Other, Replay::InterfaceChanged, Replay::Invalidated] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.queue_before_frame = true;
        host.replay = replay;
        host.normal(&cfg);
        assert_eq!(host.dispatched, Some(COMMANDS));
        host.next_turn = Access::Display;
        host.l1_draw_succeeds = host.staged_active;
        for _ in 0..40 {
            host.clock += Duration::from_millis(20);
            turn.step(&mut host, &cfg, 0x900);
            assert_eq!(host.last_begin, Some(replay == Replay::Invalidated));
        }
        let expected = if replay == Replay::Invalidated { 0 } else { 40 };
        assert_eq!(host.submitted, expected);
        assert_eq!(host.camera_suppress_calls.len() as u64, expected);
    }
}

#[test]
fn idle_full_turn_drains_preexisting_queue_before_running_next_ingame_frame() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.trigger_autosave = true;
    host.normal(&cfg);
    assert_eq!(host.dispatched, Some(Work::Save));
    assert!(host.queue_before_frame);

    host.trigger_autosave = false;
    host.replay = Replay::SaveCleanup { idler: 0x900 };
    host.dispatched = None;
    host.events.clear();
    host.normal(&cfg);
    assert_eq!(host.dispatched, Some(COMMANDS));
    assert_eq!(host.events, ["replay_deferred", "save_cleanup", "submitted"]);

    host.dispatched = None;
    host.events.clear();
    host.normal(&cfg);
    assert!(host.events.contains(&"orig_full"));
}

#[test]

fn l2_yielded_turn_defers_autosave_and_handles_nested_quiesce_without_touching_stale_world() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let mut host = MockHost::new(&turn, t0);
    host.trigger_autosave = true;
    host.loan(&cfg);
    assert_eq!(
        host.events,
        [
            "enter_mid_day_flags",
            "replay_deferred",
            "orig_l2",
            "autosave_deferred_mid_day",
            "staged",
            "sealed",
            "restore_mid_day_resume",
            "returned",
            "draw_staged_full"
        ]
    );

    let mut quiesced_host = MockHost::new(&turn, t0);
    quiesced_host.quiesce_inside_frame = true;
    quiesced_host.loan(&cfg);
    assert_eq!(
        quiesced_host.events,
        ["enter_mid_day_flags", "replay_deferred", "orig_l2", "restore_mid_day_quiesce", "quiesce_gate", "restore_random_forbidden", "cleanup_after_quiesce"]
    );
}

#[test]
fn l1_unlimited_held_back_by_crossing_paces_at_display_refresh_after_releasing_locks() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Unlimited, 144);
    let mut host = MockHost::new(&turn, t0);
    host.display_hz = 100;
    host.next_turn = Access::Display;
    host.crossing_held = Some(7);

    // Turn 1: held back -> resets camera dt, skips camera advance and draw,
    // drops L1 presentation locks, and advances pacing under display refresh
    // even when limit is Unlimited.
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.last_begin, Some(false));
    assert!(host.wait_calls.is_empty());
    assert_eq!(host.display_queries.get(), 1);
    assert_eq!(host.last_live_hit_test.get(), Some(false));
    assert_eq!(host.events, ["acquire_l1_locks", "reset_camera_dt", "skip_l1_held", "release_l1_locks"]);
    assert!(host.camera_suppress_calls.is_empty(), "held-back L1 turn must not advance camera invisibly");

    // Turn 2 (1 ms later, still held back): must sleep interruptibly until the 10 ms display deadline.
    host.events.clear();
    host.clock = t0 + Duration::from_millis(1);
    host.wait_result = DeadlineWake::MessageArrived;
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.wait_calls.len(), 1);
    assert_eq!(host.wait_calls[0].0, t0 + Duration::from_millis(10));
    assert_eq!(host.wait_calls[0].1, MsgWakeMode::AllInput);
    assert!(!host.events.contains(&"acquire_l1_locks"), "MessageArrived wake must skip draw immediately");

    // Turn 3 (2 s later, display refresh cache expired): refreshes display rate outside locks.
    host.events.clear();
    host.wait_calls.clear();
    host.clock = t0 + Duration::from_secs(2);
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.display_queries.get(), 2);
    assert_eq!(host.events, ["acquire_l1_locks", "reset_camera_dt", "skip_l1_held", "release_l1_locks"]);
}

#[test]
fn failed_publication_keeps_logical_update_and_never_draws_an_old_frame() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    for failed_seal in [true, false] {
        let mut host = MockHost::new(&turn, t0);
        host.fail_seal = failed_seal;
        host.refuse = !failed_seal;
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"complete_prepared_full_frame"));
        assert!(host.events.contains(&"session_update_sync"));
        assert_eq!(host.events.contains(&"draw_staged_full"), !failed_seal);
        assert_eq!(host.events.contains(&"wait_unavailable"), failed_seal);
        assert!(host.dispatched.is_none());
    }
}

#[test]
fn callback_cancellation_neither_dispatches_nor_replays_an_unsealed_frame() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Hz(60), 60);
    for during_poll in [false, true] {
        let mut host = MockHost::new(&turn, t0);
        host.in_callbacks = !during_poll;
        host.reset_at = during_poll.then_some("load");
        host.trigger_autosave = true;
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"complete_prepared_full_frame"));
        assert_eq!(host.events.contains(&"prepare_autosave"), during_poll);
        assert!(!host.events.contains(&"sealed"));
        assert!(!host.events.contains(&"draw_staged_full"));
        assert!(host.dispatched.is_none());
        assert!(!host.events.contains(&"autosave_sync_fallback"));
    }
}

#[test]
fn reset_keeps_only_unsubmitted_saves_and_completed_batches() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for at in ["frame", "data", "seal", "draw"] {
        let scheduler = Scheduler::new(t0);
        let mut host = MockHost::new(&scheduler, t0);
        host.trigger_autosave = true;
        host.reset_at = Some(at);
        scheduler.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"cleanup_after_quiesce_keep"));
        let sync = host.events.iter().filter(|e| **e == "autosave_sync_fallback").count();
        assert_eq!(sync + usize::from(host.dispatched == Some(Work::Save)), 1, "{at}");
        assert!(!host.events.contains(&"session_update_sync"));
        host.trigger_autosave = false;
        host.reset_at = None;
        scheduler.step(&mut host, &cfg, 0x900);
        assert_eq!(host.dispatched, Some(COMMANDS));
    }

    let scheduler = Scheduler::new(t0);
    let mut host = MockHost::new(&scheduler, t0);
    host.stage_succeeds = false;
    host.reset_at = Some("sync");
    scheduler.step(&mut host, &cfg, 0x900);
    host.events.clear();
    host.reset_at = None;
    scheduler.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"skipped_session_update"));
}

#[test]
fn shutdown_waits_for_messages_and_forbids_recursive_dispatch() {
    let now = Instant::now();
    let scheduler = Scheduler::new(now);
    let mut host = MockHost::new(&scheduler, now);
    let cfg = config(FrameRateLimit::Unlimited, 60);
    host.next_turn = Access::Unavailable;
    scheduler.step(&mut host, &cfg, 0x900);
    assert_eq!(host.events, ["wait_unavailable"]);
    scheduler.running.set(true);
    host.next_turn = Access::Normal(None);
    scheduler.step(&mut host, &cfg, 0x900);
    assert_eq!(host.events, ["wait_unavailable"]);
}

#[test]
fn missing_present_paces_inline_full_loan_and_display_even_with_a_valid_frame() {
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let t0 = Instant::now();
    for access in [Access::Normal(None), Access::Interface(Loan(1)), Access::Display] {
        for inline in [true, false] {
            let turn = Scheduler::new(t0);
            let mut host = MockHost::new(&turn, t0);
            host.next_turn = access;
            host.device_lost = true;
            host.stage_succeeds = !inline;
            turn.step(&mut host, &cfg, 0x900);
            if access == Access::Display {
                assert!(host.events.contains(&"draw_l1"));
                host.clock += Duration::from_millis(1);
                turn.step(&mut host, &cfg, 0x900);
                assert_eq!(host.wait_calls.len(), 1);
            } else {
                assert!(host.events.ends_with(&["release_pres", "wait_unavailable"]));
            }
        }
    }
}

#[test]
fn a_full_draw_queue_preserves_commands_loans_and_uploads_and_waits_outside_the_lock() {
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for access in [Access::Normal(None), Access::Interface(Loan(1))] {
        let now = Instant::now();
        let turn = Scheduler::new(now);
        let mut host = MockHost::new(&turn, now);
        host.drawing_full = true;
        host.next_turn = access;
        turn.step(&mut host, &cfg, 0x900);
        assert_eq!(host.submitted, 0);
        let handoff = if access == Access::Normal(None) { "submitted" } else { "returned" };
        assert!(host.events.ends_with(&[handoff, "finish_uploads", "release_pres", "wait_unavailable"]));
        host.drawing_full = false;
        turn.step(&mut host, &cfg, 0x900);
        assert_eq!(host.submitted, 1);
    }
}

#[test]
fn a_full_queue_keeps_the_paused_native_frame_and_its_inline_callbacks() {
    let now = Instant::now();
    let turn = Scheduler::new(now);
    let mut host = MockHost::new(&turn, now);
    host.paused_before = true;
    host.drawing_full = true;
    host.trigger_autosave = true;
    turn.step(&mut host, &config(FrameRateLimit::Unlimited, 60), 0x900);
    assert_eq!(host.events, ["acquire_pres", "replay_deferred", "orig_full", "autosave_inline", "inline_draw", "invalidated", "release_pres"]);
    assert_eq!(host.submitted, 1);
}

#[test]
fn full_queue_still_classifies_l1_input_and_earns_a_deadline() {
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let now = Instant::now();
    let turn = Scheduler::new(now);
    let mut host = MockHost::new(&turn, now);
    host.drawing_full = true;
    host.next_turn = Access::Display;
    host.camera_state = Some(L1CameraState { camera_blocked: false, gui_blocks_wheel: true, edit_box_focused: false, has_wheel: true, has_arrow: false });
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"request_l2_input"));
    assert!(!host.events.contains(&"draw_l1"));
    host.clock += Duration::from_millis(1);
    host.drawing_full = false;
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.wait_calls.len(), 1);
    assert_eq!(host.submitted, 1);
}

#[test]
fn a_pointer_delivered_between_staging_and_publication_waits_for_local_dispatch() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let turn = Scheduler::new(t0);
    let mut host = MockHost::new(&turn, t0);
    let wheel = ForwardedInput { message: WM_MOUSEWHEEL, wparam: 0, lparam: 0, wheel_cursor: None, prepared_active: false, sim_can_yield: false, now: t0 };
    turn.record_staged_draw(0x900);
    assert_eq!(turn.on_forwarded_input(wheel), L2Request::None);
    turn.native.take();
    host.next_turn = Access::Display;
    host.progress = Some(Progress { wheel: 1, scrolled: true, ..Default::default() });
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"interact"));
    assert!(!host.events.contains(&"request_l2_input"));

    turn.record_staged_draw(0x900);
    assert_eq!(turn.on_forwarded_input(wheel), L2Request::None);
    turn.native.take();
    host.staged_active = false;
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"request_l2_input"));
}

#[test]
fn wheel_and_drag_have_local_priority_over_frame_waits_and_a_full_device_queue() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Hz(60), 60);
    let turn = Scheduler::new(t0);
    let mut host = MockHost::new(&turn, t0);
    host.next_turn = Access::Display;
    host.drawing_full = true;
    let wheel = ForwardedInput { message: WM_MOUSEWHEEL, wparam: 0, lparam: 0, wheel_cursor: None, prepared_active: true, sim_can_yield: true, now: t0 };
    assert_eq!(turn.on_forwarded_input(wheel), L2Request::None);
    host.progress = Some(Progress { wheel: 1, scrolled: true, ..Default::default() });
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.events.iter().filter(|e| **e == "interact").count(), 1);
    assert!(!host.events.contains(&"request_l2_input"));
    assert_eq!(host.submitted, 0);

    host.clock += Duration::from_millis(1);
    host.events.clear();
    host.wait_result = DeadlineWake::MessageArrived;
    assert_eq!(turn.on_forwarded_input(ForwardedInput { message: WM_MOUSEMOVE, wparam: 1, now: host.clock, ..wheel }), L2Request::None);
    host.progress = Some(Progress { drag: Drag::Window, remaining: Remaining::Motion, ..Default::default() });
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.events, ["acquire_l1_locks", "interact", "release_l1_locks", "wait_l1_deadline"]);

    host.clock += Duration::from_millis(20);
    host.events.clear();
    host.drawing_full = false;
    host.progress = Some(Progress { drag: Drag::Scrollbar, remaining: Remaining::Motion, ..Default::default() });
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"reset_camera_dt"));
    assert!(!host.events.contains(&"camera_l1"));
    assert_eq!(host.submitted, 1);
}

#[test]
fn a_stationary_caret_or_tooltip_update_redraws_without_requesting_the_world() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for progress in [
        Progress { caret: true, ..Default::default() },
        Progress { tooltip: true, ..Default::default() },
        Progress { tooltip_motion: true, ..Default::default() },
    ] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.next_turn = Access::Display;
        assert!(progress.changed());
        host.progress = Some(progress);
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"interact"));
        assert!(!host.events.contains(&"request_l2_input"));
        assert_eq!(host.submitted, 1);
    }
}

#[test]
fn an_established_hover_stays_local_until_the_first_unserved_move() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for remaining in [Remaining::Empty, Remaining::Motion] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.next_turn = Access::Display;
        turn.pacing.borrow_mut().refresh_hints(false, Some(ClientCursor::new(0, 0)), t0);
        // Once settled, repeating the exact hover should not require
        // content changes or a new native input pass.
        for (ms, served) in [(33, true), (66, true), (67, false)] {
            host.clock = t0 + Duration::from_millis(ms);
            let motion = ForwardedInput {
                message: WM_MOUSEMOVE,
                wparam: 0,
                lparam: ms as isize,
                wheel_cursor: None,
                prepared_active: true,
                sim_can_yield: true,
                now: host.clock,
            };
            assert_eq!(turn.on_forwarded_input(motion), L2Request::None);
            host.progress = Some(Progress { remaining, hover_served: served, ..Default::default() });
            assert!(!host.progress.unwrap().changed());
            turn.step(&mut host, &cfg, 0x900);
            assert_eq!(host.events.contains(&"request_l2_input"), !served);
            assert!(host.events.contains(&"interact"));
            host.events.clear();
        }
        assert_eq!(host.submitted, 3);
    }
}

#[test]
fn clamping_a_checked_drag_owns_the_delta_without_dirtying_the_picture() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let turn = Scheduler::new(t0);
    let mut host = MockHost::new(&turn, t0);
    host.next_turn = Access::Display;
    let motion = ForwardedInput { message: WM_MOUSEMOVE, wparam: 1, lparam: 0, wheel_cursor: None, prepared_active: true, sim_can_yield: true, now: t0 };
    assert_eq!(turn.on_forwarded_input(motion), L2Request::None);
    host.progress = Some(Progress { drag: Drag::Clamped, remaining: Remaining::Motion, ..Default::default() });
    assert!(!host.progress.unwrap().changed());
    turn.step(&mut host, &cfg, 0x900);
    assert!(!host.events.contains(&"request_l2_input"));
    assert!(host.events.contains(&"reset_camera_dt"));
    assert!(!host.events.contains(&"camera_l1"));
    assert_eq!(host.submitted, 1);
}

#[test]
fn rejected_or_unavailable_pointer_input_stays_with_the_native_pass() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for case in ["busy", "replaced", "crossing", "inactive", "inline", "mixed", "focus", "blocked", "drag", "hover", "tooltip"] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.next_turn = Access::Display;
        let mut input =
            ForwardedInput { message: WM_MOUSEWHEEL, wparam: 0, lparam: 0, wheel_cursor: None, prepared_active: true, sim_can_yield: true, now: t0 };
        match case {
            "busy" => host.blocked = true,
            "replaced" => host.current_idler = 9,
            "crossing" => host.crossing_held = Some(7),
            "inactive" => host.staged_active = false,
            "inline" => host.main_draws = true,
            "mixed" => host.progress.as_mut().unwrap().remaining = Remaining::World,
            "focus" => host.progress = None,
            "blocked" => {
                host.progress.as_mut().unwrap().remaining = Remaining::Camera;
                host.camera_state.as_mut().unwrap().camera_blocked = true;
            }
            "drag" => {
                input.message = WM_MOUSEMOVE;
                input.wparam = 1;
            }
            "hover" | "tooltip" => {
                // Displaying a known tooltip does not discharge the native
                // dispatcher's unrelated hover listeners.
                let progress = host.progress.as_mut().unwrap();
                progress.pointer = case == "hover";
                progress.tooltip = case == "tooltip";
                input.message = WM_MOUSEMOVE;
            }
            _ => unreachable!(),
        }
        assert_eq!(turn.on_forwarded_input(input), L2Request::None);
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"request_l2_input"), "{case}");
        if !matches!(case, "drag" | "hover" | "tooltip") {
            assert!(!host.camera_suppress_calls.contains(&false), "{case}");
        } else {
            assert!(host.events.contains(&"interact"), "{case}");
        }
        if matches!(case, "busy" | "replaced" | "crossing" | "inactive" | "inline") {
            assert!(!host.events.contains(&"interact"), "{case}");
        }
    }
}

#[test]
fn a_button_can_consume_a_click_or_shortcut_before_a_loan_even_with_a_full_draw_queue() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let turn = Scheduler::new(t0);
    let mut host = MockHost::new(&turn, t0);
    host.next_turn = Access::Display;
    host.drawing_full = true;
    host.progress = Some(Progress { button: true, remaining: Remaining::Motion, ..Default::default() });
    let input = ForwardedInput { message: WM_LBUTTONDOWN, wparam: 1, lparam: 0, wheel_cursor: None, prepared_active: true, sim_can_yield: true, now: t0 };
    assert_eq!(turn.on_forwarded_input(ForwardedInput { prepared_active: false, ..input }), L2Request::Discrete);
    for (message, wparam) in [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0), (WM_KEYDOWN, 0x70)] {
        host.events.clear();
        assert_eq!(turn.on_forwarded_input(ForwardedInput { message, wparam, ..input }), L2Request::None);
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"interact"));
        assert!(!host.events.contains(&"request_l2_input"));
        assert!(!turn.reserved_for_native.get());
    }
}

#[test]
fn an_unclaimed_button_or_a_native_suffix_reserves_the_rest_of_the_input_pass() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for progress in [None, Some(Progress::default()), Some(Progress { button: true, remaining: Remaining::World, ..Default::default() })] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.next_turn = Access::Display;
        host.progress = progress;
        let input = ForwardedInput { message: WM_LBUTTONUP, wparam: 0, lparam: 0, wheel_cursor: None, prepared_active: true, sim_can_yield: true, now: t0 };
        assert_eq!(turn.on_forwarded_input(input), L2Request::None);
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"request_l2_input"));
        host.events.clear();
        host.progress = Some(Progress { button: true, ..Default::default() });
        turn.step(&mut host, &cfg, 0x900);
        assert!(!host.events.contains(&"interact"));
        assert!(!host.camera_suppress_calls.contains(&false));
    }
}

#[test]
fn a_native_suffix_cannot_be_retargeted_between_the_display_and_a_loan() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    for remaining in [Remaining::World, Remaining::Camera] {
        let turn = Scheduler::new(t0);
        let mut host = MockHost::new(&turn, t0);
        host.next_turn = Access::Display;
        host.progress.as_mut().unwrap().remaining = remaining;
        host.camera_state.as_mut().unwrap().gui_blocks_wheel = remaining == Remaining::Camera;
        host.camera_state.as_mut().unwrap().has_wheel = true;
        let wheel = ForwardedInput { message: WM_MOUSEWHEEL, wparam: 0, lparam: 0, wheel_cursor: None, prepared_active: true, sim_can_yield: true, now: t0 };
        assert_eq!(turn.on_forwarded_input(wheel), L2Request::None);
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"request_l2_input"));

        // Cursor moved back onto open map before the native world checkpoint.
        host.events.clear();
        host.progress = Some(Progress::default());
        host.camera_state.as_mut().unwrap().gui_blocks_wheel = false;
        turn.step(&mut host, &cfg, 0x900);
        assert_eq!(host.camera_suppress_calls, [true, true]);
        assert!(!host.events.contains(&"interact"));
        assert!(!host.events.contains(&"request_l2_input"));

        host.loan(&cfg);
        turn.step(&mut host, &cfg, 0x900);
        assert!(host.events.contains(&"interact"));
        assert_eq!(host.camera_suppress_calls, [true, true, false]);
    }
}

#[test]
fn a_reset_during_interaction_cannot_advance_the_retired_camera_or_submit_a_frame() {
    let t0 = Instant::now();
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let turn = Scheduler::new(t0);
    let mut host = MockHost::new(&turn, t0);
    host.next_turn = Access::Display;
    host.reset_at = Some("interact");
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"interact"));
    assert_eq!(host.camera_state_reads.get(), 0);
    assert_eq!(host.submitted, 0);
}

#[test]
fn contention_does_not_block_the_window_and_earns_a_deadline() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Unlimited, 60);
    let mut host = MockHost::new(&turn, t0);
    host.blocked = true;
    host.next_turn = Access::Display;
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.is_empty());
    host.clock += Duration::from_millis(1);
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.wait_calls.len(), 1);
}

#[test]
fn l1_camera_routing_resets_dt_when_blocked_and_escalates_gui_wheel_and_edit_arrows_to_l2() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Unlimited, 60);

    // 1. Blocked camera resets dt and skips camera_update_l1.
    let mut host = MockHost::new(&turn, t0);
    host.next_turn = Access::Display;
    host.camera_state = Some(L1CameraState { camera_blocked: true, gui_blocks_wheel: false, edit_box_focused: false, has_wheel: true, has_arrow: false });
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"reset_camera_dt"));
    assert!(host.camera_suppress_calls.is_empty());

    // 2. Refresh hints at (100, 100), move cursor >= 4 px, then send wheel:
    //    - When live hit-test says cursor is still on open map (`gui_blocks_wheel == false`),
    //      display zooms immediately on L1 without requesting L2.
    host.events.clear();
    host.next_turn = Access::Normal(None);
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(
        turn.on_forwarded_input(ForwardedInput {
            message: WM_MOUSEMOVE,
            wparam: 0,
            lparam: (100 << 16) | 120,
            wheel_cursor: None,
            prepared_active: true,
            sim_can_yield: true,
            now: t0,
        }),
        L2Request::None
    );
    host.events.clear();
    host.next_turn = Access::Display;
    host.camera_state = Some(L1CameraState { camera_blocked: false, gui_blocks_wheel: false, edit_box_focused: false, has_wheel: true, has_arrow: false });
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.last_live_hit_test.get(), Some(true));
    assert_eq!(host.camera_suppress_calls, [false]);
    assert!(!host.events.contains(&"request_l2_input"));
    assert!(host.events.contains(&"draw_l1"));

    // GUI input stays in the native list. The display can still advance.
    host.events.clear();
    host.camera_suppress_calls.clear();
    host.next_turn = Access::Display;
    host.camera_state = Some(L1CameraState { camera_blocked: false, gui_blocks_wheel: true, edit_box_focused: false, has_wheel: true, has_arrow: false });
    turn.step(&mut host, &cfg, 0x900);
    assert!(host.events.contains(&"request_l2_input"));

    assert_eq!(host.camera_suppress_calls, [true]);
    assert!(host.events.contains(&"request_l2_input"));
    assert!(host.events.contains(&"draw_l1"));

    // 4. Held-back crossing with pending wheel resets camera dt and escalates to L2 without stepping camera.
    turn.begin_native_input();
    host.events.clear();
    host.camera_suppress_calls.clear();
    host.next_turn = Access::Display;
    host.crossing_held = Some(0x1234);
    host.camera_state = Some(L1CameraState { camera_blocked: false, gui_blocks_wheel: true, edit_box_focused: false, has_wheel: true, has_arrow: false });
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.last_live_hit_test.get(), Some(false));
    assert!(host.events.contains(&"reset_camera_dt"));
    assert!(host.events.contains(&"request_l2_input"));
    assert!(host.camera_suppress_calls.is_empty());

    // 5. Arrow key with focused edit box suppresses camera events and requests L2 while busy.
    turn.begin_native_input();
    host.crossing_held = None;
    host.events.clear();
    host.camera_suppress_calls.clear();
    host.next_turn = Access::Display;
    host.camera_state = Some(L1CameraState { camera_blocked: false, gui_blocks_wheel: false, edit_box_focused: true, has_wheel: false, has_arrow: true });
    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.camera_suppress_calls, [true]);
    assert!(host.events.contains(&"request_l2_input"));
}

#[test]
fn an_empty_frame_requests_a_checkpoint_without_waiting() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let cfg = config(FrameRateLimit::Display, 120);
    let mut host = MockHost::new(&turn, t0);
    host.staged_active = false;
    host.next_turn = Access::Normal(None);

    turn.step(&mut host, &cfg, 0x900);
    assert_eq!(host.last_begin, Some(true));
    assert_eq!(host.events.first(), Some(&"acquire_pres"));
    assert_eq!(host.events.last(), Some(&"release_pres"));
}

#[test]
fn finish_stop_discards_deferred_queue_instead_of_replaying_ui() {
    let t0 = Instant::now();
    let turn = Scheduler::new(t0);
    let mut host = MockHost::new(&turn, t0);
    turn.quiesce(&mut host, true, DeferredCleanup::Discard);
    assert_eq!(host.events, ["quiesce_gate", "cleanup_after_quiesce_discard"]);
}
