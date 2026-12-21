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
    executor: &'a Executor,
    saves: Arc<AtomicUsize>,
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
    input_pass: Option<InputPass<'a>>,
    replay: Replay,
    quiesce_inside_frame: bool,
    prepared: usize,
    finished_updates: usize,

    events: Vec<&'static str>,
}

impl<'a> MockHost<'a> {
    fn new(turn: &'a Scheduler, executor: &'a Executor, clock: Instant) -> Self {
        Self {
            turn,
            clock,
            staged_active: true,
            executor,
            saves: Arc::default(),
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
            input_pass: None,
            replay: Replay::Other,
            quiesce_inside_frame: false,
            prepared: 0,
            finished_updates: 0,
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

    fn enter_session(&mut self, _: usize) {
        assert!(self.executor.active_normal_lease_id().is_some());
    }
    fn finish_native_update(&mut self) {
        self.finished_updates += 1;
    }
    fn is_sim_busy(&self) -> bool {
        self.executor.sim_active()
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
        assert!(self.l1_locks_held.get() && self.is_sim_busy());
        if self.crossing_held.is_some() || !self.staged_active || self.main_draws {
            return None;
        }
        self.events.push("interact");
        if self.reset_at == Some("complete") {
            self.complete_commands();
        }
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
        self.events.push("orig_full");
        if is_normal == 1 && self.session.is_some_and(|session| self.turn.resume_session(session)) {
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
    fn take_autosave(&mut self) -> crate::drawing::Autosave {
        let saves = self.saves.clone();
        Box::new(move || {
            saves.fetch_add(1, Ordering::Relaxed);
        })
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
        assert_eq!(self.executor.active_normal_lease_id(), None);
        self.events.push("draw_staged_full");
        self.submitted += u64::from(!self.device_lost);
        true
    }

    fn drain_world(&mut self, on_main: bool, cleanup: DeferredCleanup) {
        match cleanup {
            DeferredCleanup::Keep => {
                self.executor.device_reset(on_main);
            }
            DeferredCleanup::Discard => self.executor.shutdown(on_main),
            _ => {
                self.executor.reset_world(on_main);
            }
        }
    }
    fn cleanup_after_quiesce(&mut self, _: bool, deferred: DeferredCleanup) {
        self.prepared = 0;
        self.events.push(match deferred {
            DeferredCleanup::Keep => "cleanup_after_quiesce_keep",
            DeferredCleanup::Drain | DeferredCleanup::ReplaceIdler => "cleanup_after_quiesce",
            DeferredCleanup::Discard => "cleanup_after_quiesce_discard",
        });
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
        assert!(!self.l1_locks_held.get());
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
        assert!(h.events.contains(&"draw_staged_full"));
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
        assert!(h.events.contains(&"inline_draw"));
        h.events.clear();
        h.step();
        assert!(!h.events.contains(&"orig_full"));
        h.complete_commands();
        h.step();
        assert!(h.events.contains(&"skipped_session_update"));
        assert!(!h.executor.busy());
        h.step();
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
        h.drawing_full = true;
        h.step();
        assert!(h.events.ends_with(&["finish_uploads", "release_pres", "wait_unavailable"]));
        h.complete_commands();
    });
}

#[test]
fn capped_frames_wait_for_handed_off_work_but_leave_idle_pacing_to_the_app() {
    scenario(|h| {
        h.vsync_active = false;
        h.queue_nonempty = false;
        h.step();
        assert_eq!(h.submitted, 1);
        h.events.clear();
        h.step();
        assert!(h.events.ends_with(&["finish_uploads", "release_pres"]));
        h.queue_nonempty = true;
        h.events.clear();
        h.step();
        assert!(h.executor.busy());
        assert!(h.events.ends_with(&["finish_uploads", "release_pres", "wait_unavailable"]));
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
        assert!(h.events.ends_with(&["wait_l1_deadline"]));
        assert!(!h.events.contains(&"wait_unavailable"));
        h.events.clear();
        h.reset_at = Some("complete");
        h.step();
        assert!(h.events.ends_with(&["release_l1_locks", "wait_unavailable"]));
        assert!(!h.events.contains(&"wait_l1_deadline"));
    });
}

#[test]
fn device_reset_during_a_live_frame_finishes_the_native_update_once() {
    scenario(|h| {
        h.reset_at = Some("frame");
        h.step();
        assert!(h.events.contains(&"cleanup_after_quiesce_keep"));
        assert_eq!(h.finished_updates, 1);
        assert!(!h.events.contains(&"sealed"));
        assert_eq!(h.executor.active_normal_lease_id(), None);
    });
}

#[test]
fn missed_publication_runs_one_batch_under_the_lease() {
    scenario(|h| {
        h.fail_seal = true;
        h.step();
        assert!(!h.executor.busy());
        assert!(h.events.contains(&"session_update_sync"));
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
fn display_reserves_the_native_suffix_and_paces_missed_draws() {
    scenario(|h| {
        h.queue_before_frame = true;
        h.step();
        h.events.clear();
        h.progress = Some(Progress { remaining: Remaining::World, ..Default::default() });
        h.drawing_full = true;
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
fn replacing_the_idler_during_reconciliation_releases_normal_ownership() {
    scenario(|h| {
        h.queue_before_frame = true;
        h.reset_at = Some("replace idler");
        h.step();
        assert!(!h.executor.busy());
        assert_eq!(h.executor.active_normal_lease_id(), None);
        assert!(!h.events.contains(&"orig_full"));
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
    let handler = Object::new(8).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
    let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
    let idler = Object::new(InGameIdler::RETURN.max(InGameIdler::PAUSE) + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::PAUSE, 1);
    app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
    let native = Object::new(World::CLEARING.max(World::MULTIPLAYER) + 8).u64(World::MAP_MANAGER, idler.at() as u64);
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
        assert!(crate::drawing::defer_frame_interval(m, idler.at(), session.world, 0.25));
    };
    let mut host = MockHost::new(&turn, world, clock);
    host.world = native.at();
    host.session = Some(session.at());
    host.queue_nonempty = false;
    host.input_pass = Some(&input);
    ELAPSED.set(0.0);
    for frame in 1..=8 {
        host.step();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
        assert_eq!(ELAPSED.get(), (frame - 1) as f32 * 0.25);
        let input_reports = vec![OrderedInputReport::Settled { ticket: task.inputs[0].ticket, outcome: TicketOutcome::Executed }];
        world.complete_simulation(dispatch.token, SimulationCompletion { input_reports, build: task.build, ..Default::default() });
        let step = world.receive_simulation().unwrap();
        assert!(matches!(&step.work, SimulationWork::TimeStep(task) if task.check_session));
        let completion = sim_loop::execute(m, step.work);
        assert!(!completion.ran_session);
        world.complete_simulation(step.token, completion);
        assert_eq!(ELAPSED.get(), frame as f32 * 0.25);
        drop(world.take_events());
        drop(world.acquire());
    }
    assert_eq!(ELAPSED.get().floor(), 2.0);
    assert!(!host.events.contains(&"skipped_session_update"));
}
