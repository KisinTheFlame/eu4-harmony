//! Single-player frame-turn coordinator (`FrameTurnCoordinator`) for
//! off-main-thread simulation (ADR simulation-runs-off-the-main-thread).
//!
//! Replaces eight independent `thread_local! Cell` flags with one explicit
//! `TurnPhase` state machine managed by RAII turn guards, so every re-entrant
//! native hook (`session_update`, `autosave_check`, `frame_draws`,
//! `icons::placed`, `quiesce`, and `stop`) queries and advances one cohesive
//! state machine. Native memory reads, game calls, and presentation staging
//! sit behind the private internal [`FrameHost`] seam so all high-risk
//! fallback and nested-quiesce paths are verified directly through this
//! module's interface.
use super::sim::{MainWorldTurn, SimJob};
use std::cell::Cell;

/// Saved world flags while the OS main thread executes a yielded mid-day L2
/// frame (`0x8137c0(idler, 0)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MidDayYieldState {
    pub(super) world: usize,
    pub(super) saved_rand: u8,
    pub(super) saved_daily: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TurnPhase {
    None,
    IdleFull { can_async: bool, staged_idler: usize, pending_autosave: bool, quiesced: bool },
    MidDayL2 { stage_only: bool, staged_idler: usize, yield_state: Option<MidDayYieldState> },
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

/// Private internal seam isolating native game memory/calls underneath
/// [`FrameTurnCoordinator`].
pub(super) trait FrameHost {
    fn replay_deferred(&mut self);
    fn world_ptr(&self) -> usize;
    fn single_player_session(&self, idler: usize) -> Option<(usize, usize)>;
    fn is_game_paused(&self, idler: usize) -> bool;
    fn main_draws(&self) -> bool;
    fn same_live_world(&self, idler: usize, world_before: usize, quiesced: bool) -> bool;
    fn prepared_idler(&self) -> usize;
    fn local_command_queue_nonempty(&self, session: usize) -> bool;
    fn enter_mid_day_flags(&mut self, world: usize) -> MidDayYieldState;
    fn restore_mid_day_flags_for_resume(&mut self, state: MidDayYieldState);
    fn restore_mid_day_flags_for_quiesce(&mut self, state: MidDayYieldState);
    fn restore_random_forbidden(&mut self, saved_rand: u8);
    fn run_ingame_frame(&mut self, idler: usize, is_normal: u8);
    fn run_session_update_sync(&mut self, job: SimJob);
    fn poll_save_data(&mut self);
    fn run_autosave_sync(&mut self);
    fn refresh_gui_input_hints(&mut self);
    fn complete_prepared_full_frame(&mut self);
    fn end_main_turn(&mut self, turn: MainWorldTurn, dispatch: Option<SimJob>);
    fn draw_staged_full(&mut self, idler: usize);
    fn quiesce_gate(&mut self, on_main: bool);
    fn cleanup_after_quiesce(&mut self, on_main: bool, deferred: DeferredCleanup);
}

/// Coordinates full day-boundary/paused turns, mid-day L2 yielded turns,
/// re-entrant hook decisions, and lifecycle quiesce/shutdown cleanup.
pub(super) struct FrameTurnCoordinator {
    phase: Cell<TurnPhase>,
    drained_queue_last_turn: Cell<bool>,
}

struct ResetPhaseGuard<'a>(&'a Cell<TurnPhase>);

impl Drop for ResetPhaseGuard<'_> {
    fn drop(&mut self) {
        self.0.set(TurnPhase::None);
    }
}

impl FrameTurnCoordinator {
    pub(super) const fn new() -> Self {
        Self { phase: Cell::new(TurnPhase::None), drained_queue_last_turn: Cell::new(false) }
    }

    /// Whether `session_update_hook` (`0x14ca360`) should skip inline execution
    /// on the OS main thread because the current idle turn expects async
    /// simulation-thread dispatch.
    pub(super) fn should_skip_session_update(&self) -> bool {
        matches!(self.phase.get(), TurnPhase::IdleFull { can_async: true, .. })
    }

    /// Whether `frame_draws` (`0x815919`) should stage the frame for concurrent
    /// drawing instead of drawing inline.
    pub(super) fn should_stage_draw(&self) -> bool {
        matches!(self.phase.get(), TurnPhase::IdleFull { can_async: true, .. } | TurnPhase::MidDayL2 { stage_only: true, .. })
    }

    /// Whether `icons::placed` should record map-icon placements for the
    /// upcoming L1 frames.
    pub(super) fn recording_icons(&self) -> bool {
        self.should_stage_draw()
    }

    /// Records that `frame_draws` staged `idler` for post-`WorldGate` drawing.
    pub(super) fn record_staged_draw(&self, idler: usize) {
        let next = match self.phase.get() {
            TurnPhase::IdleFull { can_async, pending_autosave, quiesced, .. } => {
                TurnPhase::IdleFull { can_async, staged_idler: idler, pending_autosave, quiesced }
            }
            TurnPhase::MidDayL2 { stage_only, yield_state, .. } => TurnPhase::MidDayL2 { stage_only, staged_idler: idler, yield_state },
            TurnPhase::None => TurnPhase::None,
        };
        self.phase.set(next);
    }

    /// Handles `autosave_check_hook` (`0x826bc0`) according to the active turn
    /// phase: defers mid-day L2 checks, offloads eligible local autosaves on
    /// unpaused single-player idle frames, and otherwise runs inline.
    pub(super) fn on_autosave_check(&self, try_offload: impl FnOnce() -> bool) -> AutosaveCheckAction {
        match self.phase.get() {
            TurnPhase::MidDayL2 { yield_state: Some(_), .. } => AutosaveCheckAction::DeferMidDay,
            TurnPhase::IdleFull { can_async: true, staged_idler, quiesced, .. } => {
                if try_offload() {
                    self.phase.set(TurnPhase::IdleFull { can_async: true, staged_idler, pending_autosave: true, quiesced });
                    AutosaveCheckAction::Offloaded
                } else {
                    AutosaveCheckAction::RunInline
                }
            }
            _ => AutosaveCheckAction::RunInline,
        }
    }

    /// Runs one mid-day L2 input/UI frame (`is_normal = 0`) while the
    /// simulation thread is parked at `0x769ea0`, releasing `WorldGate` before
    /// presenting so simulation resumes immediately without waiting for VSync.
    pub(super) fn run_l2_yielded(&self, host: &mut impl FrameHost, idler: usize) {
        let world = host.world_ptr();
        let yield_state = host.enter_mid_day_flags(world);
        // Replay deferred calls with mid-day flags already in place.
        host.replay_deferred();

        let stage_only = !host.main_draws();
        self.phase.set(TurnPhase::MidDayL2 { stage_only, staged_idler: 0, yield_state: Some(yield_state) });
        let guard = ResetPhaseGuard(&self.phase);

        host.run_ingame_frame(idler, 0);

        let phase = self.phase.replace(TurnPhase::None);
        drop(guard);

        let TurnPhase::MidDayL2 { staged_idler, yield_state, .. } = phase else {
            return;
        };
        // If a nested lifecycle hook called `quiesce`, it already restored
        // world flags, let the simulation day finish back to `Idle`, and
        // cleared staged artifacts — do not touch the potentially replaced world.
        let Some(state) = yield_state else {
            return;
        };
        host.refresh_gui_input_hints();
        host.restore_mid_day_flags_for_resume(state);
        host.end_main_turn(MainWorldTurn::YieldedInDay, None);

        if staged_idler != 0 && host.prepared_idler() == staged_idler {
            host.draw_staged_full(staged_idler);
        }
    }

    /// Runs a full `is_normal = 1` frame while simulation is `Idle` (paused or
    /// at a day boundary). Dispatches queued `CSession::Update` or local
    /// autosave work to the simulation thread when running single-player, and
    /// falls back cleanly to synchronous execution if staging failed or the
    /// session paused mid-frame.
    pub(super) fn run_idle_full(&self, host: &mut impl FrameHost, idler: usize) {
        host.replay_deferred();

        // Inside `0x8137c0`, `0x813fb5` (`CSession::Update`) runs BEFORE
        // `0x8152e5` (`CheckAutoSave`) and `0x815312` (`0x757ad0`, which posts
        // the next day's `DailyTick`). When the previous frame offloaded a
        // local autosave (or paused mid-frame), that `DailyTick` stays queued
        // while the autosave runs. Drain the pre-existing queue on the
        // simulation thread before entering `0x8137c0` again; otherwise
        // `0x757ad0` would enqueue a second `DailyTick` onto the non-empty
        // queue and `CSession::Update` would advance two days in one call,
        // skipping an intermediate main-thread safe frame.
        if !host.main_draws() && !host.is_game_paused(idler) {
            if let Some((app, session)) = host.single_player_session(idler) {
                if host.local_command_queue_nonempty(session) && !self.drained_queue_last_turn.get() {
                    self.drained_queue_last_turn.set(true);
                    host.end_main_turn(MainWorldTurn::Idle, Some(SimJob { app, session, run_autosave: false, run_session_update: true }));
                    return;
                }
            }
        }
        self.drained_queue_last_turn.set(false);

        let world_before = host.world_ptr();
        let can_async = host.single_player_session(idler).is_some() && !host.is_game_paused(idler) && !host.main_draws();

        self.phase.set(TurnPhase::IdleFull { can_async, staged_idler: 0, pending_autosave: false, quiesced: false });
        let guard = ResetPhaseGuard(&self.phase);

        host.run_ingame_frame(idler, 1);

        let phase = self.phase.replace(TurnPhase::None);
        drop(guard);

        let (staged_idler, pending_autosave, frame_quiesced) = match phase {
            TurnPhase::IdleFull { staged_idler, pending_autosave, quiesced, .. } => (staged_idler, pending_autosave, quiesced),
            _ => (0, false, true),
        };
        let live_world = host.same_live_world(idler, world_before, frame_quiesced);
        let can_draw_staged = staged_idler != 0 && live_world && host.prepared_idler() == staged_idler;

        // If `orig(idler, 1)` skipped inline `CSession::Update` expecting async
        // staging, but `frame_draws` fell back inline (e.g. `prepare` error),
        // run any queued session work synchronously so simulation never stalls.
        if can_async && staged_idler == 0 && live_world && !host.is_game_paused(idler) {
            if let Some((app, session)) = host.single_player_session(idler) {
                if host.local_command_queue_nonempty(session) {
                    host.run_session_update_sync(SimJob { app, session, run_autosave: false, run_session_update: true });
                }
            }
        }

        // Re-check single-player/pause/quit state after `0x8137c0`. Never
        // bundle a local autosave with the next day's `CSession::Update` so a
        // pause pressed during the save stops cleanly before advancing.
        let dispatch = if can_async && can_draw_staged && !host.is_game_paused(idler) {
            host.single_player_session(idler).and_then(|(app, session)| {
                if pending_autosave {
                    host.poll_save_data();
                    Some(SimJob { app, session, run_autosave: true, run_session_update: false })
                } else if host.local_command_queue_nonempty(session) {
                    Some(SimJob { app, session, run_autosave: false, run_session_update: true })
                } else {
                    None
                }
            })
        } else {
            None
        };

        if pending_autosave && dispatch.is_none() && live_world {
            host.run_autosave_sync();
        }

        if live_world {
            host.refresh_gui_input_hints();
        }
        if can_draw_staged {
            host.complete_prepared_full_frame();
        }

        host.end_main_turn(MainWorldTurn::Idle, dispatch);

        if can_draw_staged {
            host.draw_staged_full(staged_idler);
        }
    }

    /// Quiesces the simulation thread back to `Idle` and clears staged
    /// presentation artifacts before world-replacing transitions, idler
    /// switches, device resets, or shutdown.
    pub(super) fn quiesce(&self, host: &mut impl FrameHost, on_main: bool, drain_deferred: bool) {
        let mut taken_yield = None;
        if on_main {
            self.drained_queue_last_turn.set(false);
            match self.phase.get() {
                TurnPhase::MidDayL2 { stage_only, yield_state, .. } => {
                    taken_yield = yield_state;
                    self.phase.set(TurnPhase::MidDayL2 { stage_only, staged_idler: 0, yield_state: None });
                }
                TurnPhase::IdleFull { can_async, pending_autosave, .. } => {
                    self.phase.set(TurnPhase::IdleFull { can_async, staged_idler: 0, pending_autosave, quiesced: true });
                }
                TurnPhase::None => {}
            }
        }
        if let Some(state) = taken_yield {
            host.restore_mid_day_flags_for_quiesce(state);
        }
        host.quiesce_gate(on_main);
        if let Some(state) = taken_yield {
            host.restore_random_forbidden(state.saved_rand);
        }
        host.cleanup_after_quiesce(on_main, if drain_deferred { DeferredCleanup::Drain } else { DeferredCleanup::Keep });
    }

    /// Runs the unified post-stop cleanup after shutdown has stopped and
    /// joined the simulation thread.
    pub(super) fn finish_stop(&self, host: &mut impl FrameHost, on_main: bool) {
        if on_main {
            self.drained_queue_last_turn.set(false);
            match self.phase.get() {
                TurnPhase::IdleFull { can_async, pending_autosave, .. } => {
                    self.phase.set(TurnPhase::IdleFull { can_async, staged_idler: 0, pending_autosave, quiesced: true });
                }
                TurnPhase::MidDayL2 { stage_only, .. } => {
                    self.phase.set(TurnPhase::MidDayL2 { stage_only, staged_idler: 0, yield_state: None });
                }
                TurnPhase::None => {}
            }
        }
        host.cleanup_after_quiesce(on_main, DeferredCleanup::Discard);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockHost<'a> {
        turn: &'a FrameTurnCoordinator,
        world: usize,
        session: Option<(usize, usize)>,
        paused_before: bool,
        paused_after: Option<bool>,
        main_draws: bool,
        queue_before_frame: bool,
        queue_nonempty: bool,
        stage_succeeds: bool,
        trigger_autosave: bool,
        quiesce_inside_frame: bool,
        prepared: usize,
        dispatched: Option<SimJob>,
        events: Vec<&'static str>,
    }

    impl<'a> MockHost<'a> {
        fn new(turn: &'a FrameTurnCoordinator) -> Self {
            Self {
                turn,
                world: 0x1000,
                session: Some((0x10, 0x20)),
                paused_before: false,
                paused_after: None,
                main_draws: false,
                queue_before_frame: false,
                queue_nonempty: true,
                stage_succeeds: true,
                trigger_autosave: false,
                quiesce_inside_frame: false,
                prepared: 0,
                dispatched: None,
                events: Vec::new(),
            }
        }
    }

    impl FrameHost for MockHost<'_> {
        fn replay_deferred(&mut self) {
            self.events.push("replay_deferred");
        }
        fn world_ptr(&self) -> usize {
            self.world
        }
        fn single_player_session(&self, _: usize) -> Option<(usize, usize)> {
            self.session
        }
        fn is_game_paused(&self, _: usize) -> bool {
            self.paused_before
        }
        fn main_draws(&self) -> bool {
            self.main_draws
        }
        fn same_live_world(&self, _: usize, world_before: usize, quiesced: bool) -> bool {
            !quiesced && world_before != 0 && self.world == world_before
        }
        fn prepared_idler(&self) -> usize {
            self.prepared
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
            if is_normal == 1 && self.turn.should_skip_session_update() {
                self.events.push("skipped_session_update");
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
                self.turn.quiesce(self, true, true);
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
            }
        }
        fn run_session_update_sync(&mut self, _: SimJob) {
            self.events.push("session_update_sync");
        }
        fn poll_save_data(&mut self) {
            self.events.push("poll_save_data");
        }
        fn run_autosave_sync(&mut self) {
            self.events.push("autosave_sync_fallback");
        }
        fn refresh_gui_input_hints(&mut self) {
            self.events.push("refresh_hints");
        }
        fn complete_prepared_full_frame(&mut self) {
            self.events.push("complete_prepared_full_frame");
        }
        fn end_main_turn(&mut self, turn: MainWorldTurn, dispatch: Option<SimJob>) {
            self.dispatched = dispatch;
            self.events.push(match turn {
                MainWorldTurn::Idle => "end_turn_idle",
                MainWorldTurn::YieldedInDay => "end_turn_yielded",
                _ => "end_turn_other",
            });
        }
        fn draw_staged_full(&mut self, _: usize) {
            self.events.push("draw_staged_full");
        }
        fn quiesce_gate(&mut self, _: bool) {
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

    #[test]
    fn idle_full_turn_stages_dispatches_session_update_and_draws_concurrently() {
        let turn = FrameTurnCoordinator::new();
        let mut host = MockHost::new(&turn);
        turn.run_idle_full(&mut host, 0x900);
        assert_eq!(host.dispatched, Some(SimJob { app: 0x10, session: 0x20, run_autosave: false, run_session_update: true }));
        assert_eq!(
            host.events,
            [
                "replay_deferred",
                "orig_full",
                "skipped_session_update",
                "staged",
                "refresh_hints",
                "complete_prepared_full_frame",
                "end_turn_idle",
                "draw_staged_full"
            ]
        );
        assert!(!turn.should_skip_session_update());
        assert!(!turn.recording_icons());
    }

    #[test]
    fn idle_full_turn_runs_skipped_session_update_synchronously_when_staging_fails() {
        let turn = FrameTurnCoordinator::new();
        let mut host = MockHost::new(&turn);
        host.stage_succeeds = false;
        turn.run_idle_full(&mut host, 0x900);
        assert_eq!(host.dispatched, None);
        assert_eq!(
            host.events,
            ["replay_deferred", "orig_full", "skipped_session_update", "inline_draw", "session_update_sync", "refresh_hints", "end_turn_idle"]
        );
    }

    #[test]
    fn idle_full_turn_offloads_local_autosave_without_bundling_and_falls_back_on_pause() {
        // Running unpaused: polls Lua save_data and dispatches autosave-only SimJob.
        let turn = FrameTurnCoordinator::new();
        let mut host = MockHost::new(&turn);
        host.trigger_autosave = true;
        turn.run_idle_full(&mut host, 0x900);
        assert_eq!(host.dispatched, Some(SimJob { app: 0x10, session: 0x20, run_autosave: true, run_session_update: false }));
        assert!(host.events.contains(&"autosave_offloaded"));
        assert!(host.events.contains(&"poll_save_data"));
        assert!(!host.events.contains(&"autosave_sync_fallback"));

        // Paused mid-frame after autosave_check offloaded: runs autosave synchronously.
        let mut paused_host = MockHost::new(&turn);
        paused_host.trigger_autosave = true;
        paused_host.paused_after = Some(true);
        turn.run_idle_full(&mut paused_host, 0x900);
        assert_eq!(paused_host.dispatched, None);
        assert!(paused_host.events.contains(&"autosave_offloaded"));
        assert!(paused_host.events.contains(&"autosave_sync_fallback"));
    }

    #[test]
    fn idle_full_turn_drains_preexisting_queue_before_running_next_ingame_frame() {
        let turn = FrameTurnCoordinator::new();
        let mut host = MockHost::new(&turn);
        // Frame 1 offloads a local autosave while `0x757ad0` leaves a DailyTick
        // queued (`queue_before_frame` becomes true during `orig_full`).
        host.trigger_autosave = true;
        turn.run_idle_full(&mut host, 0x900);
        assert_eq!(host.dispatched, Some(SimJob { app: 0x10, session: 0x20, run_autosave: true, run_session_update: false }));
        assert!(host.queue_before_frame);

        // Frame 2 (after autosave finishes, still unpaused): drains the queued
        // DailyTick on the sim thread BEFORE entering `orig_full`, so `0x757ad0`
        // cannot append a second DailyTick onto the same queue and skip a day.
        host.trigger_autosave = false;
        host.dispatched = None;
        host.events.clear();
        turn.run_idle_full(&mut host, 0x900);
        assert_eq!(host.dispatched, Some(SimJob { app: 0x10, session: 0x20, run_autosave: false, run_session_update: true }));
        assert_eq!(host.events, ["replay_deferred", "end_turn_idle"]);

        // Starvation guard: if the queue somehow stayed non-empty after an
        // early-drain turn, the next turn still enters `orig_full`.
        host.dispatched = None;
        host.events.clear();
        turn.run_idle_full(&mut host, 0x900);
        assert!(host.events.contains(&"orig_full"));
    }

    #[test]
    fn l2_yielded_turn_defers_autosave_and_handles_nested_quiesce_without_touching_stale_world() {
        // Normal L2 turn defers autosave, restores flags, resumes sim, then draws.
        let turn = FrameTurnCoordinator::new();
        let mut host = MockHost::new(&turn);
        host.trigger_autosave = true;
        turn.run_l2_yielded(&mut host, 0x900);
        assert_eq!(
            host.events,
            [
                "enter_mid_day_flags",
                "replay_deferred",
                "orig_l2",
                "autosave_deferred_mid_day",
                "staged",
                "refresh_hints",
                "restore_mid_day_resume",
                "end_turn_yielded",
                "draw_staged_full"
            ]
        );

        // Nested quiesce inside L2 restores sim flags before waking sim, runs cleanup,
        // and exits outer turn cleanly without touching the stale world or ending turn.
        let mut quiesced_host = MockHost::new(&turn);
        quiesced_host.quiesce_inside_frame = true;
        turn.run_l2_yielded(&mut quiesced_host, 0x900);
        assert_eq!(
            quiesced_host.events,
            [
                "enter_mid_day_flags",
                "replay_deferred",
                "orig_l2",
                "restore_mid_day_quiesce",
                "quiesce_gate",
                "restore_random_forbidden",
                "cleanup_after_quiesce"
            ]
        );
    }

    #[test]
    fn finish_stop_discards_deferred_queue_instead_of_replaying_ui() {
        let turn = FrameTurnCoordinator::new();
        let mut host = MockHost::new(&turn);
        turn.finish_stop(&mut host, true);
        assert_eq!(host.events, ["cleanup_after_quiesce_discard"]);
    }
}
