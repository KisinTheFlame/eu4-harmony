use super::*;
use crate::drawing::publication::SimulationWork;
use eu4_harmony_core_base::settings::FrameRateLimit;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

type InputPass<'a> = &'a dyn Fn(&Executor, Session);

struct MockHost<'a> {
    turn: &'a Scheduler,
    clock: Instant,
    staged_active: bool,
    needs_normal: bool,
    ordered_input: bool,
    session_leaving: bool,
    main_save: bool,
    sync_count: usize,
    polls: usize,
    executor: &'a Executor,
    saves: Arc<AtomicUsize>,
    fail_seal: bool,
    device_lost: bool,
    drawing_queue_full: bool,
    submitted: u64,
    in_callbacks: bool,
    reset_at: Option<&'static str>,
    current_idler: usize,
    display_hz: u32,
    vsync_active: bool,
    screenshot_active: bool,
    display_queries: Cell<usize>,
    wait_result: DeadlineWake,
    wait_calls: Vec<(Instant, MsgWakeMode)>,
    camera_state: Option<GuiCameraState>,
    progress: Option<Progress>,
    camera_state_reads: Cell<usize>,
    last_live_hit_test: Cell<Option<bool>>,
    camera_suppress_calls: Vec<bool>,
    advance_input: Vec<bool>,
    staged_draw_succeeds: bool,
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
    autosave_requested: bool,
    input_pass: Option<InputPass<'a>>,
    quiesce_inside_frame: bool,
    prepared: usize,
    finished_updates: usize,
    receipt_at_finish: Option<Session>,
    pending_main_transition: Option<QuiesceMode>,
    gui_pass_depth: Cell<usize>,

    events: Vec<&'static str>,
}

impl<'a> MockHost<'a> {
    fn new(turn: &'a Scheduler, executor: &'a Executor, clock: Instant) -> Self {
        Self {
            turn,
            clock,
            staged_active: true,
            needs_normal: true,
            ordered_input: false,
            session_leaving: false,
            main_save: false,
            sync_count: 0,
            polls: 0,
            executor,
            saves: Arc::default(),
            fail_seal: false,
            device_lost: false,
            drawing_queue_full: false,
            submitted: 0,
            in_callbacks: false,
            reset_at: None,
            current_idler: 0x900,
            display_hz: 60,
            vsync_active: true,
            screenshot_active: false,
            display_queries: Cell::new(0),
            wait_result: DeadlineWake::Reached,
            wait_calls: Vec::new(),
            camera_state: Some(GuiCameraState { camera_blocked: false, gui_blocks_wheel: false, edit_box_focused: false, has_wheel: false, has_arrow: false }),
            progress: Some(Progress::default()),
            camera_state_reads: Cell::new(0),
            last_live_hit_test: Cell::new(None),
            camera_suppress_calls: Vec::new(),
            advance_input: Vec::new(),
            staged_draw_succeeds: true,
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
            autosave_requested: false,
            input_pass: None,
            quiesce_inside_frame: false,
            prepared: 0,
            finished_updates: 0,
            receipt_at_finish: None,
            pending_main_transition: None,
            gui_pass_depth: Cell::new(0),
            events: Vec::new(),
        }
    }
}

impl FrameHost for MockHost<'_> {
    type Frame = usize;
    fn submitted(&self) -> u64 {
        self.submitted
    }
    fn drawing_queue_full(&self) -> bool {
        self.drawing_queue_full
    }
    fn now(&self) -> Instant {
        self.clock
    }
    fn staged_active(&self) -> bool {
        self.staged_active
    }

    fn enter_session(&mut self, _: usize) {
        assert!(self.executor.active_normal_lease_id().is_some());
    }
    fn finish_native_update(&mut self) {
        self.receipt_at_finish = self.turn.receipt.get();
        self.finished_updates += 1;
    }
    fn sync_published_frame(&mut self, executor: &Executor, idler: usize) {
        assert_eq!(self.current_idler, idler);
        self.sync_count += 1;
        if let Some(context) = executor.active_context() {
            self.needs_normal = !executor.acknowledge_published_scene(context.root());
        }
    }
    fn uses_unified_gui_frame(&self, _: usize) -> bool {
        self.ordered_input && !self.main_draws && !self.main_save && !self.session_leaving && self.session.is_some() && self.world != 0
    }
    fn needs_normal_frame(&self, _: usize, reserved: bool) -> bool {
        assert!(!self.uses_unified_gui_frame(self.current_idler));
        self.needs_normal || reserved
    }
    fn autosave_requested(&self, _: usize) -> bool {
        self.autosave_requested
    }
    fn poll_display_outside(&mut self) {
        assert!(self.executor.active_normal_lease_id().is_none());
        self.polls += 1;
    }
    fn seal(&mut self, idler: usize) -> Option<Self::Frame> {
        if self.reset_at == Some("seal") {
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
        }
        self.events.push("sealed");
        (!self.fail_seal && self.prepared == idler).then_some(idler)
    }
    fn retire_unstaged_frame(&mut self) {
        self.staged_active = false;
        self.events.push("retire_unstaged_frame");
    }
    fn reconcile_command_frame(&mut self) {
        if self.reset_at == Some("replace idler") {
            self.current_idler += 1;
        }
        self.events.push("reconcile_command_frame");
    }
    fn finish_uploads(&mut self, _: &Self::Frame) {
        self.events.push("finish_uploads");
    }
    fn current_idler(&self) -> usize {
        self.current_idler
    }
    fn ordered_input(&self) -> bool {
        self.ordered_input
    }
    fn finish_input(&mut self, idler: usize) {
        assert_eq!(idler, self.current_idler);
        self.events.push("finish_input");
    }
    fn interact(&mut self, idler: usize) -> Option<Progress> {
        assert_eq!(idler, self.current_idler);
        assert!(self.executor.active_normal_lease_id().is_none());
        if !self.staged_active || self.main_draws {
            return None;
        }
        self.events.push("interact");
        if self.reset_at == Some("complete") {
            self.complete_commands();
        }
        if self.reset_at == Some("interact") {
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
        }
        self.progress
    }
    fn display_refresh_rate(&self) -> u32 {
        self.display_queries.set(self.display_queries.get() + 1);
        self.display_hz
    }
    fn vsync_active(&self) -> bool {
        self.vsync_active
    }
    fn screenshot_active(&self) -> bool {
        self.screenshot_active
    }
    fn wait_for_frame_deadline(&mut self, until: Instant, wake_mode: MsgWakeMode) -> DeadlineWake {
        self.wait_calls.push((until, wake_mode));
        self.events.push("wait_frame_deadline");
        self.wait_result
    }
    fn wait_unavailable(&mut self) {
        self.events.push("wait_unavailable");
    }
    fn read_gui_camera_state(&self, _: usize, can_live_hit_test: bool) -> Option<GuiCameraState> {
        self.camera_state_reads.set(self.camera_state_reads.get() + 1);
        self.last_live_hit_test.set(Some(can_live_hit_test));
        self.camera_state
    }
    fn reset_camera_dt(&mut self) {
        self.events.push("reset_camera_dt");
    }
    fn run_gui_camera_update(&mut self, _: usize, suppress_events: bool) {
        self.camera_suppress_calls.push(suppress_events);
        self.events.push(if suppress_events { "gui_camera_suppressed" } else { "gui_camera" });
    }
    fn draw_staged_frame(&mut self, _: usize, _: Instant, advance_input: bool) -> bool {
        if self.staged_draw_succeeds {
            self.advance_input.push(advance_input);
            self.submitted += u64::from(!self.device_lost);
            self.events.push("draw_staged");
            true
        } else {
            self.events.push("skip_staged_draw");
            false
        }
    }
    fn note_frame_skipped(&mut self) {}
    fn drain_gui_queue(&mut self) {
        self.events.push("drain_gui_queue");
        if self.reset_at == Some("gui_queue") {
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
        }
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
    fn has_pending_ordered_or_deferred_session(&self) -> bool {
        self.executor.has_pending_ordered_or_deferred_session()
    }
    fn request_unpaused_session_after_ordered(&mut self, session: Session) {
        self.executor.request_unpaused_session_after_ordered(session);
    }
    fn request_paused_commands_after_ordered(&mut self, session: Session) {
        self.executor.request_paused_commands_after_ordered(session);
    }
    fn session_has_pending_commands(&self, _: usize) -> bool {
        self.queue_before_frame
    }
    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8) {
        assert_eq!(is_normal, 1);
        self.events.push("run_native_frame");
        if !crate::drawing::panels::uses_ordered_inputs() && self.session.is_some_and(|session| self.turn.resume_session(session)) {
            self.events.push("skipped_session_update");
            assert!(!self.session.is_some_and(|session| self.turn.resume_session(session)));
        }
        if is_normal == 1 {
            self.queue_before_frame = self.queue_nonempty;
        }
        if let Some(input) = self.input_pass {
            input(self.executor, self.single_player_session(idler).unwrap());
        }
        if self.trigger_autosave {
            match self.turn.on_autosave_check(|| true) {
                AutosaveCheckAction::Offloaded => self.events.push("autosave_offloaded"),
                AutosaveCheckAction::RunInline => self.events.push("autosave_inline"),
            }
        }
        if self.quiesce_inside_frame {
            self.turn.quiesce(self, true, QuiesceMode::DrainSession);
            return;
        }
        if self.reset_at == Some("frame") {
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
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
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
        }
        self.events.push("session_update_sync");
    }
    fn prepare_autosave(&mut self) {
        if self.reset_at == Some("data") {
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
        }
        if self.reset_at == Some("load") {
            self.turn.quiesce(self, true, QuiesceMode::DrainSession);
        }
        self.events.push("prepare_autosave");
    }
    fn take_autosave(&mut self) -> crate::drawing::Autosave {
        let saves = self.saves.clone();
        Box::new(move || {
            saves.fetch_add(1, Ordering::Relaxed);
        })
    }
    fn complete_native_frame(&mut self) {
        self.events.push("complete_native_frame");

        if self.in_callbacks {
            self.turn.quiesce(self, true, QuiesceMode::DrainSession);
        }
    }
    fn draw(&mut self, _: &Self::Frame, _: Instant) -> bool {
        if self.reset_at == Some("draw") {
            self.turn.quiesce(self, true, QuiesceMode::SuspendDevice);
        }
        assert_eq!(self.executor.active_normal_lease_id(), None);
        self.events.push("draw_native_frame");
        self.submitted += u64::from(!self.device_lost);
        true
    }

    fn drain_world(&mut self, on_main: bool, cleanup: QuiesceMode) {
        match cleanup {
            QuiesceMode::SuspendDevice => {
                self.executor.device_reset(on_main);
            }
            QuiesceMode::Shutdown => self.executor.shutdown(on_main),
            _ => {
                self.executor.reset_world(on_main);
            }
        }
    }
    fn cleanup_after_quiesce(&mut self, _: bool, mode: QuiesceMode) {
        self.prepared = 0;
        self.events.push(match mode {
            QuiesceMode::SuspendDevice => "suspend_device",
            QuiesceMode::DrainSession | QuiesceMode::ReplaceIdler => "cleanup_after_quiesce",
            QuiesceMode::Shutdown => "shutdown",
        });
    }
    fn take_pending_main_transition(&mut self) -> Option<QuiesceMode> {
        self.pending_main_transition.take()
    }
    fn complete_deferred_main_transition(&mut self, mode: QuiesceMode) {
        assert_eq!(self.gui_pass_depth.get(), 0);
        self.prepared = 0;
        self.staged_active = false;
        self.events.push(match mode {
            QuiesceMode::SuspendDevice => "deferred_suspend_device",
            QuiesceMode::DrainSession => "deferred_drain_session",
            QuiesceMode::ReplaceIdler => "deferred_replace_idler",
            QuiesceMode::Shutdown => "deferred_shutdown",
        });
    }
    fn enter_main_gui_pass(&self) {
        self.gui_pass_depth.set(self.gui_pass_depth.get() + 1);
    }
    fn exit_main_gui_pass(&self) {
        self.gui_pass_depth.set(self.gui_pass_depth.get().checked_sub(1).expect("balanced main GUI pass"));
    }
}

fn config(limit: FrameRateLimit, display_hz: u32) -> FrameRateConfig {
    let cfg = FrameRateConfig::new();
    cfg.set_limit(limit, display_hz);
    cfg
}

fn scenario(test: impl FnOnce(&mut MockHost<'_>)) {
    let clock = Instant::now();
    let turn = Scheduler::new(clock);
    let world = Executor::new();
    let mut host = MockHost::new(&turn, &world, clock);
    test(&mut host);
}

impl MockHost<'_> {
    fn step(&mut self) {
        self.turn.step(self.executor, self, &config(FrameRateLimit::Hz(60), 60), 0x900);
    }
    fn complete_commands(&self) {
        assert!(self.executor.busy());
        let dispatch = self.executor.receive_simulation().unwrap();
        let SimulationWork::Commands(batch) = dispatch.work else { panic!() };
        assert_eq!(Some(batch.session), self.single_player_session(0x900));
        self.executor.complete_simulation(dispatch.token, crate::drawing::publication::SimulationCompletion { ran_session: true, ..Default::default() });
    }
}

#[test]
fn a_normal_frame_hands_off_after_input_and_only_consumes_its_receipt_once() {
    scenario(|h| {
        h.step();
        assert!(h.events.contains(&"draw_native_frame"));
        h.complete_commands();
        h.queue_nonempty = false;
        h.step();
        h.step();
        assert_eq!(h.events.iter().filter(|&&s| s == "skipped_session_update").count(), 1);
        assert!(!h.executor.busy());
    });
}

#[test]
fn paused_input_and_replies_reach_separate_batches_without_resuming_time() {
    scenario(|h| {
        h.paused_before = true;
        h.step();
        assert!(h.events.contains(&"draw_native_frame"));
        assert!(h.turn.take_paced_frame());
        h.events.clear();
        h.step();
        assert!(!h.events.contains(&"run_native_frame"));
        h.complete_commands();
        h.step();
        assert!(h.events.contains(&"skipped_session_update"));
        h.complete_commands();
    });
}

#[test]
fn unavailable_or_missing_draw_waits_outside_presentation() {
    scenario(|h| {
        let access = h.executor.acquire_normal();
        h.step();
        assert_eq!(h.events, ["wait_unavailable"]);
        drop(access);
        h.drawing_queue_full = true;
        h.step();
        assert!(h.events.ends_with(&["finish_uploads", "wait_unavailable"]));
        h.complete_commands();
    });
}

#[test]
fn main_handoff_waits_for_input_or_progress_after_returning_the_world() {
    scenario(|h| {
        h.step();
        h.events.clear();
        let executor = h.executor;
        let dispatch = executor.receive_simulation().unwrap();
        std::thread::scope(|scope| {
            let request = scope.spawn(|| executor.run_on_main_from_sim(|| 42));
            let wake = executor.progress_event();
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            assert_eq!(unsafe { WaitForSingleObject(wake as _, 5000) }, 0);
            h.step();
            assert_eq!(request.join().unwrap(), Ok(42));
        });
        assert_eq!(h.events, ["wait_unavailable"]);
        assert!(h.turn.take_paced_frame());
        executor.complete_simulation(dispatch.token, Default::default());
    });
}

#[test]
fn capped_frames_keep_the_existing_deadline_after_handoff() {
    scenario(|h| {
        h.vsync_active = false;
        h.queue_nonempty = false;
        h.step();
        assert_eq!(h.submitted, 1);
        h.events.clear();
        h.step();
        assert_eq!(h.submitted, 1);
        assert!(h.turn.take_paced_frame());
        assert!(h.events.ends_with(&["finish_uploads", "wait_frame_deadline"]));
        assert_eq!(h.wait_calls, [(h.turn.resource_deadline(), MsgWakeMode::AllInput)]);
        assert!(h.wait_calls[0].0 > h.clock);
        h.queue_nonempty = true;
        h.events.clear();
        h.step();
        assert!(h.executor.busy());
        assert!(h.events.ends_with(&["finish_uploads", "wait_frame_deadline"]));
        assert!(h.turn.take_paced_frame());
        assert_eq!(h.wait_calls[0], h.wait_calls[1]);
        h.complete_commands();
    });
}

#[test]
fn display_waits_once_when_simulation_finishes_during_input_or_a_message_interrupts_the_deadline() {
    scenario(|h| {
        h.step();
        h.events.clear();
        h.wait_result = DeadlineWake::MessageArrived;
        h.step();
        assert!(h.events.ends_with(&["wait_frame_deadline"]));
        assert!(!h.events.contains(&"wait_unavailable"));
        h.events.clear();
        h.reset_at = Some("complete");
        h.step();
        assert!(h.events.ends_with(&["wait_frame_deadline"]));
        assert!(!h.events.contains(&"wait_unavailable"));
    });
}

#[test]
fn device_reset_during_a_live_frame_finishes_the_native_update_once() {
    scenario(|h| {
        h.reset_at = Some("frame");
        h.step();
        assert!(h.events.contains(&"suspend_device"));
        assert_eq!(h.finished_updates, 1);
        assert!(!h.events.contains(&"sealed"));
        assert_eq!(h.executor.active_normal_lease_id(), None);
    });
}

#[test]
fn missed_publication_still_hands_off_the_batch() {
    scenario(|h| {
        h.fail_seal = true;
        h.step();
        assert!(!h.events.contains(&"session_update_sync"));
        h.complete_commands();
        h.queue_nonempty = false;
        h.step();
        assert!(h.events.contains(&"skipped_session_update"));
    });
}

#[test]
fn reset_finishes_a_pending_save_once_and_a_load_revokes_it() {
    for reset in [None, Some("frame"), Some("data"), Some("seal"), Some("load")] {
        scenario(|h| {
            h.trigger_autosave = true;
            h.reset_at = reset;
            h.step();
            if reset.is_none() {
                assert!(h.executor.busy());
                let dispatch = h.executor.receive_simulation().unwrap();
                let SimulationWork::Save(save) = dispatch.work else { panic!() };
                save();
                h.executor.complete_simulation(dispatch.token, crate::drawing::publication::SimulationCompletion { ran_session: true, ..Default::default() });
            }
            assert_eq!(h.saves.load(Ordering::Relaxed), usize::from(reset != Some("load")));
            assert!(!h.executor.busy());
        });
    }
}

#[test]
fn ordered_sync_consumes_a_scene_before_deciding_to_take_a_normal_frame() {
    scenario(|h| {
        use crate::drawing::publication::{SessionId, Viewer};
        h.executor.install_world(true, SessionId::FIRST, Viewer::Player(eu4_harmony_core_world::Tag(1))).unwrap();
        h.executor.request_scene_sync();
        h.ordered_input = true;
        h.step();
        assert!(!h.needs_normal);
        assert_eq!(h.finished_updates, 0);
        assert_eq!(h.polls, 1);
    });
}

#[test]
fn ordered_display_finishes_before_pacing_even_without_a_draw() {
    scenario(|h| {
        h.queue_before_frame = true;
        h.step();
        h.events.clear();
        h.ordered_input = true;
        h.drawing_queue_full = true;
        h.progress = Some(Progress { remaining: Remaining::Camera, ..Default::default() });
        let state = h.camera_state.as_mut().unwrap();
        state.has_wheel = true;
        state.gui_blocks_wheel = true;
        state.edit_box_focused = true;
        state.has_arrow = true;
        h.step();
        assert!(!h.turn.reserved_for_native.get());
        assert!(h.events.windows(3).any(|w| w == ["interact", "gui_camera_suppressed", "finish_input"]));
        let state = h.camera_state.as_mut().unwrap();
        state.gui_blocks_wheel = false;
        state.edit_box_focused = false;
        h.progress = Some(Progress { remaining: Remaining::Camera, ..Default::default() });
        h.step();
        assert!(h.events.windows(3).any(|w| w == ["interact", "gui_camera", "finish_input"]));
        h.camera_state.as_mut().unwrap().camera_blocked = true;
        h.step();
        assert!(!h.turn.reserved_for_native.get());
        assert!(h.events.windows(3).any(|w| w == ["interact", "reset_camera_dt", "finish_input"]));
        h.complete_commands();
    });
}

#[test]
fn display_reserves_the_native_suffix_and_paces_missed_draws() {
    scenario(|h| {
        h.queue_before_frame = true;
        h.step();
        h.events.clear();
        h.progress = Some(Progress { remaining: Remaining::World, ..Default::default() });
        h.drawing_queue_full = true;
        h.step();
        assert_eq!(h.camera_suppress_calls, [true]);
        h.step();
        assert_eq!(h.events.iter().filter(|&&s| s == "interact").count(), 1);
        assert!(!h.wait_calls.is_empty());
        assert!(h.turn.reserved_for_native.get());
        h.complete_commands();
        h.step();
        assert!(!h.turn.reserved_for_native.get());
    });
}

#[test]
fn device_reset_during_gui_drain_stops_native_dispatch() {
    scenario(|h| {
        h.queue_before_frame = true;
        h.reset_at = Some("gui_queue");
        h.step();
        assert!(h.events.starts_with(&["drain_gui_queue", "suspend_device"]));
        assert!(!h.events.contains(&"run_native_frame"));
        assert!(!h.events.contains(&"reconcile_command_frame"));
        assert!(!h.executor.busy());
        assert_eq!(h.executor.active_normal_lease_id(), None);
    });
}

#[test]
fn replacing_the_idler_during_handoff_releases_normal_ownership() {
    scenario(|h| {
        h.queue_before_frame = true;
        h.reset_at = Some("replace idler");
        h.step();
        assert!(h.events.starts_with(&["drain_gui_queue", "reconcile_command_frame"]));
        assert!(!h.executor.busy());
        assert_eq!(h.executor.active_normal_lease_id(), None);
        assert!(!h.events.contains(&"run_native_frame"));
    });
}

#[test]
fn repeated_economy_frames_keep_sub_day_intervals_and_only_real_batches_leave_receipts() {
    use crate::drawing::publication::*;
    use crate::drawing::{
        sim_loop, Application, InGameIdler, World, APP, APP_SESSION, LOCAL_HANDLER_VTABLE, MAP_MANAGER, PAUSE_QUERY, SESSION_HANDLER, TIME_STEP, WORLD,
    };
    use eu4_harmony_core_native::{
        objects::campaign::Tag,
        test_image::{Image, Object},
    };
    thread_local! { static ELAPSED: Cell<f32> = const { Cell::new(0.0) }; }
    extern "C" fn unpaused(_: usize) -> u8 {
        0
    }
    extern "C" fn advance(_: usize, seconds: f32) {
        ELAPSED.set(ELAPSED.get() + seconds);
    }

    let _guard = crate::drawing::panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let handler = Object::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
    let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
    let idler = Object::new(InGameIdler::RETURN.max(InGameIdler::PAUSE) + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::PAUSE, 1);
    app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
    let native = Object::new(World::CLEARING + 8).u64(World::MAP_MANAGER, idler.at() as u64);
    image
        .u64(WORLD, native.at() as u64)
        .u64(APP, app.at() as u64)
        .function(TIME_STEP.rva(), advance as *const ())
        .function(PAUSE_QUERY.rva(), unpaused as *const ());
    let world = world_executor();
    world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let clock = Instant::now();
    let turn = Scheduler::new(clock);
    let input = |world: &Executor, session: Session| {
        let ctx = world.active_context().unwrap();
        let action =
            EconomyPricingAction::BalanceUpdate { actor: ctx.viewer.seen_as(), controls: EconomyControlSlots::ALL_PRESENT, sliders: EconomySliders::default() };
        let payload = InputPayload::EconomyPreview(EconomyPreviewInput { any_country_page_open: true, selected_page: Some(CountryPageIndex::ECONOMY), action });
        world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
        world.defer_time_step(session, 0.25);
    };
    let mut host = MockHost::new(&turn, world, clock);
    host.world = native.at();
    host.session = Some(session.at());
    host.queue_nonempty = false;
    host.input_pass = Some(&input);
    ELAPSED.set(0.0);
    for _ in 1..=8 {
        host.step();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
        let before = ELAPSED.get();
        let input_reports = vec![OrderedInputReport::Settled { ticket: task.inputs[0].ticket, outcome: TicketOutcome::Executed }];
        world.complete_simulation(dispatch.token, SimulationCompletion { input_reports, build: task.build, ..Default::default() });
        let step = world.receive_simulation().unwrap();
        let paced_step = matches!(&step.work, SimulationWork::TimeStep(task) if !task.check_session && task.seconds == 0.25);
        let completion = sim_loop::execute(m, step.work);
        let ran_session = completion.ran_session;
        world.complete_simulation(step.token, completion);
        assert!(paced_step);
        assert!(!ran_session);
        assert!(ELAPSED.get() >= before + 0.25);
        drop(world.take_events());
        drop(world.acquire());
    }
    assert!(ELAPSED.get() >= 2.0);
    assert!(!host.events.contains(&"skipped_session_update"));
}

#[test]
fn idle_display_polls_and_draws_without_a_world_lease() {
    for paused in [true, false] {
        scenario(|h| {
            h.needs_normal = false;
            h.paused_before = paused;
            for _ in 0..2 {
                h.step();
                assert!(h.turn.take_paced_frame());
                assert!(!h.turn.take_paced_frame());
            }
            assert_eq!(h.polls, 2);
            assert_eq!(h.submitted, 2);
            assert!(h.events.contains(&"interact"));
            assert!(h.events.contains(&"draw_staged"));
            assert!(!h.events.contains(&"run_native_frame"));
            assert_eq!(h.finished_updates, 0);
        });
    }
}

#[test]
fn autosave_showing_keeps_the_next_day_behind_the_second_frame() {
    use crate::drawing::publication::{SessionId, Viewer};
    use eu4_harmony_core_native::objects::campaign::Tag;
    scenario(|h| {
        h.executor.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        h.executor.set_active_session(h.single_player_session(h.current_idler));
        h.queue_nonempty = false;
        h.autosave_requested = true;
        h.step();
        h.executor.set_next_unpaused_day_due(Some(Instant::now()));
        h.autosave_requested = false;
        h.needs_normal = false;
        h.trigger_autosave = true;
        h.step();
        assert_eq!(h.finished_updates, 2);
        let dispatch = h.executor.receive_simulation().unwrap();
        let SimulationWork::Save(save) = dispatch.work else { panic!() };
        save();
        h.executor.complete_simulation(dispatch.token, Default::default());
        assert_eq!(h.saves.load(Ordering::Relaxed), 1);
    });
}

fn ordered_scenario(test: impl FnOnce(&mut MockHost<'_>, Session)) {
    use crate::drawing::publication::{world_executor, SessionId, Viewer};
    use eu4_harmony_core_native::objects::campaign::Tag;
    let _guard = crate::drawing::panels::test_publication_lock();
    let world = world_executor();
    world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    let clock = Instant::now();
    let turn = Scheduler::new(clock);
    let mut host = MockHost::new(&turn, world, clock);
    let session = host.single_player_session(host.current_idler).unwrap();
    world.set_active_session(Some(session));
    assert!(crate::drawing::panels::uses_ordered_inputs());
    test(&mut host, session);
}

#[test]
fn ordered_commands_wait_for_the_next_day_unless_paused() {
    use crate::drawing::publication::SimulationCompletion;
    ordered_scenario(|h, session| {
        let world = h.executor;
        world.defer_time_step(session, 0.25);
        let day = world.receive_simulation().unwrap();
        let SimulationWork::TimeStep(step) = day.work else { panic!() };
        world.complete_simulation(day.token, SimulationCompletion { ran_session: true, build: step.build, ..Default::default() });
        h.queue_before_frame = true;
        h.step();
        assert_eq!(h.receipt_at_finish, Some(session));
        assert_eq!(h.turn.receipt.get(), None);
        assert!(!world.has_pending_ordered_or_deferred_session());
        h.step();
        assert_eq!(h.finished_updates, 2);
        assert!(!world.has_pending_ordered_or_deferred_session());
        h.paused_before = true;
        world.sync_native_player_paused(true);
        h.step();
        assert_eq!(h.finished_updates, 2);
        h.complete_commands();
    });
}

#[test]
fn only_fresh_native_orders_request_an_early_unpaused_check() {
    for pending in [false, true] {
        for prefix in [false, true] {
            ordered_scenario(|h, session| {
                use crate::drawing::publication::{InputPayload, OrderedInput, PauseInput, SimulationCompletion};
                let world = h.executor;
                h.queue_before_frame = pending;
                if prefix {
                    h.input_pass = Some(&|world, _| {
                        let ctx = world.active_context().unwrap();
                        let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(false));
                        world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
                    });
                }
                h.step();
                if prefix {
                    let dispatch = world.receive_simulation().unwrap();
                    let SimulationWork::OrderedInputs(inputs) = dispatch.work else { panic!() };
                    world.complete_simulation(dispatch.token, SimulationCompletion { build: inputs.build, ..Default::default() });
                }
                assert_eq!(world.has_pending_ordered_or_deferred_session(), !pending);
                if !pending {
                    let dispatch = world.receive_simulation().unwrap();
                    let SimulationWork::TimeStep(step) = dispatch.work else { panic!() };
                    assert_eq!(step.session, session);
                    assert!(step.check_session);
                    world.complete_simulation(dispatch.token, Default::default());
                }
            });
        }
    }
}

#[test]
fn ordered_scene_retries_cover_inline_recovery_but_stop_if_staging_stays_disabled() {
    for recovered in [true, false] {
        ordered_scenario(|h, _| {
            h.queue_nonempty = false;
            h.fail_seal = true;
            h.step();
            assert_eq!(h.turn.unstaged_sync_budget.get(), 1);
            h.needs_normal = false;
            h.fail_seal = false;
            h.stage_succeeds = false;
            h.step();
            assert_eq!(h.turn.unstaged_sync_budget.get(), 2);
            h.stage_succeeds = recovered;
            h.step();
            assert_eq!(h.finished_updates, 3);
            assert_eq!(h.turn.unstaged_sync_budget.get(), if recovered { 0 } else { 2 });
            h.step();
            assert_eq!(h.polls, 1);
            assert_eq!(h.finished_updates, 3);
        });
    }
}

#[test]
fn ordered_autosave_stays_on_simulation_after_device_reset() {
    ordered_scenario(|host, _| {
        let world = host.executor;
        host.trigger_autosave = true;
        host.reset_at = Some("frame");
        host.step();
        assert_eq!(host.saves.load(Ordering::Relaxed), 0);
        assert!(host.events.contains(&"prepare_autosave"));
        assert!(world.sim_active());
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::Save(save) = dispatch.work else { panic!() };
        save();
        world.complete_simulation(dispatch.token, Default::default());
        assert_eq!(host.saves.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn unstaged_paused_frame_hands_off_posted_session_commands_before_requesting_scene_sync() {
    ordered_scenario(|h, session| {
        let world = h.executor;
        h.paused_before = true;
        h.paused_batch_ready = true;
        h.queue_before_frame = false;
        h.queue_nonempty = true;
        h.stage_succeeds = false;
        h.step();
        let dispatch = world.receive_simulation().expect("posted console command must hand off immediately");
        let SimulationWork::Commands(cmd) = dispatch.work else { panic!("expected immediate command batch") };
        assert_eq!(cmd.session, session);
        world.complete_simulation(dispatch.token, crate::drawing::publication::SimulationCompletion { ran_session: true, ..Default::default() });
    });
}

#[test]
fn display_frames_pause_remote_input_playback_only_while_native_dispatch_is_pending() {
    ordered_scenario(|h, _| {
        let world = h.executor;
        world.set_next_unpaused_day_due(Some(Instant::now()));
        let running = world.receive_simulation().expect("simulation day running");
        h.needs_normal = false;

        // Ordinary GUI turns (including local scrollbar drags) advance remote input playback.
        h.progress = Some(Progress { drag: Drag::Scrollbar, remaining: Remaining::Empty, ..Default::default() });
        h.step();
        assert_eq!(h.advance_input, [true]);

        // Deferring an unhandled click edge to native pauses GUI remote input playback
        // across subsequent GUI turns until the simulation task completes and a normal frame runs.
        h.progress = Some(Progress { remaining: Remaining::World, ..Default::default() });
        h.step();
        h.progress = Some(Progress::default());
        h.step();
        assert_eq!(h.advance_input, [true, false, false]);
        assert!(h.turn.reserved_for_native.get());

        world.complete_simulation(running.token, crate::drawing::publication::SimulationCompletion { ran_session: true, ..Default::default() });
        h.queue_nonempty = false;
        h.step();
        assert!(!h.turn.reserved_for_native.get());
        assert_eq!(h.finished_updates, 1);

        // Next GUI turn resumes remote input playback immediately.
        h.step();
        assert_eq!(h.advance_input, [true, false, false, true]);
    });
}

#[test]
fn unified_frames_wait_for_bootstrap_and_recapture_and_keep_displaying_after_save() {
    use crate::drawing::publication::{SessionId, SimulationCompletion, Viewer};
    scenario(|h| {
        h.ordered_input = true;
        h.staged_active = false;
        h.step();
        assert_eq!(h.events.last(), Some(&"wait_unavailable"));
        let world = h.executor;
        let session = h.single_player_session(h.current_idler).unwrap();
        world.request_bootstrap(h.current_idler, SessionId::FIRST);
        let dispatch = world.receive_simulation().unwrap();
        assert!(matches!(dispatch.work, SimulationWork::Bootstrap { .. }));
        h.step();
        assert_eq!(h.events.last(), Some(&"wait_unavailable"));
        let first = world.install_on_sim(h.current_idler, SessionId::FIRST, Viewer::Player(eu4_harmony_core_world::Tag(1)), session).unwrap();
        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(first.build), ..Default::default() });
        h.staged_active = true;
        h.step();
        assert!(h.events.contains(&"draw_staged"));
        h.autosave_requested = true;
        let safe = world.receive_simulation().unwrap();
        assert!(matches!(safe.work, SimulationWork::SimSafePoint));
        world.complete_simulation(safe.token, Default::default());
        assert!(world.enqueue_autosave(h.take_autosave()).is_ok());
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::Save(save) = dispatch.work else { panic!("expected an autosave") };
        save();
        world.complete_simulation(dispatch.token, Default::default());
        assert!(matches!(world.acquire_normal_with(false, false), ExplicitAccess::Display));
        h.step();
        assert!(!h.needs_normal);
        let hold = world.begin_device_reset(true);
        world.note_world_dirty(world.active_context().unwrap().revision);
        drop(hold);
        h.staged_active = false;
        h.step();
        assert_eq!(h.events.last(), Some(&"wait_unavailable"));
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(task) = dispatch.work else { panic!("expected recapture") };
        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        h.staged_active = true;
        h.step();
        assert_eq!(h.sync_count, 6);
        assert_eq!(h.finished_updates, 0);
        assert!(!h.events.contains(&"run_native_frame"));
        assert_eq!(h.saves.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn leaving_debug_and_main_save_use_the_native_frame() {
    for reason in 0..3 {
        scenario(|h| {
            h.ordered_input = true;
            h.session_leaving = reason == 0;
            h.main_draws = reason == 1;
            h.main_save = reason == 2;
            h.queue_nonempty = false;
            h.step();
            assert_eq!(h.sync_count, 0);
            assert!(h.events.contains(&"run_native_frame"));
        });
    }
}

#[test]
fn off_main_sim_transition_revokes_world_fences_gui_and_drains_on_next_main_step() {
    use crate::drawing::publication::{Revision, SessionId, SimulationCompletion, Viewer};
    use std::sync::mpsc;

    scenario(|h| {
        h.ordered_input = true;
        h.staged_active = true;
        let world = h.executor;
        let session = h.single_player_session(h.current_idler).unwrap();
        world.install_world(true, SessionId::FIRST, Viewer::Player(eu4_harmony_core_world::Tag(1))).unwrap();
        world.set_active_session(Some(session));
        world.enable_safe_points();
        world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        assert!(world.acquire().is_some());

        // Dispatch a simulation safe-point task that triggers an off-main transition (such as in_game_load).
        world.trigger_safe_point();
        let dispatch = world.receive_simulation().unwrap();
        assert!(matches!(dispatch.work, SimulationWork::SimSafePoint));

        let handoff_ran = std::sync::atomic::AtomicBool::new(false);
        let handoff_flag = &handoff_ran;
        let (revoked_tx, revoked_rx) = mpsc::channel();
        let (finish_tx, finish_rx) = mpsc::channel();
        std::thread::scope(|s| {
            let sim = s.spawn(move || {
                // Phase 1 on simulation thread: immediately revokes world context and publications.
                world.revoke_world_from_sim();
                revoked_tx.send(()).unwrap();
                // Even during an active simulation transition, main-thread handoffs remain serviceable.
                let handoff_value = world.run_on_main_from_sim(|| 42usize).unwrap();
                handoff_flag.store(true, Ordering::Release);
                assert_eq!(handoff_value, 42);
                finish_rx.recv().unwrap();
                world.complete_simulation(dispatch.token, SimulationCompletion::default());
            });

            revoked_rx.recv().unwrap();
            assert!(world.sim_transition_in_progress());
            assert!(world.acquire().is_none());
            h.pending_main_transition = Some(QuiesceMode::DrainSession);

            // Step 1 while `run_on_main_from_sim` is waiting: `poll_main_handoff` runs first without deadlocking.
            for _ in 0..200 {
                h.events.clear();
                h.step();
                if handoff_ran.load(Ordering::Acquire) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            assert!(handoff_ran.load(Ordering::Acquire));
            // While simulation transition is still active, unified GUI steps remain fenced and Phase 2 waits.
            h.events.clear();
            h.step();
            assert_eq!(h.sync_count, 0);
            assert_eq!(h.events, vec!["wait_unavailable"]);
            assert_eq!(h.pending_main_transition, Some(QuiesceMode::DrainSession));
            assert_eq!(h.gui_pass_depth.get(), 0);

            finish_tx.send(()).unwrap();
            sim.join().unwrap();
        });

        assert!(!world.sim_transition_in_progress());
        // Next main-thread step deterministically executes Phase 2 drain before unified GUI sync.
        h.events.clear();
        h.step();
        assert_eq!(h.pending_main_transition, None);
        assert_eq!(h.events.first(), Some(&"deferred_drain_session"));
        assert_eq!(h.sync_count, 1);
        assert_eq!(h.gui_pass_depth.get(), 0);
    });
}
