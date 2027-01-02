//! Reserve build and event capacity before handing work to the simulation thread.
use super::*;

impl Executor {
    pub(in crate::drawing) fn bootstrap_needed(&self, idler: usize, session_id: SessionId) -> bool {
        let m = self.lock();
        m.context.is_none_or(|ctx| ctx.session != session_id) && m.pending_bootstrap != Some(Bootstrap { idler, session_id })
    }

    pub(in crate::drawing) fn request_bootstrap(&self, idler: usize, session_id: SessionId) {
        let mut m = self.lock();
        let request = Bootstrap { idler, session_id };
        if !matches!(m.owner, Owner::Stopped) && m.context.is_none_or(|ctx| ctx.session != session_id) && m.pending_bootstrap != Some(request) {
            m.pending_bootstrap = Some(request);
            self.worker.notify_all();
        }
    }

    pub(in crate::drawing) fn set_active_session(&self, session: Option<Session>) {
        let mut m = self.lock();
        if !matches!(m.owner, Owner::Stopped) {
            m.active_session = session;
            if session.is_none() {
                m.next_safe_point_due = None;
                m.next_place_due = None;
                m.safe_points = false;
            }
            self.worker.notify_all();
        }
    }

    pub(in crate::drawing) fn request_scene_sync(&self) {
        let mut m = self.lock();
        if m.drains == 0 && !matches!(m.owner, Owner::Stopped) && m.context.is_some() {
            m.pending_scene_sync = true;
            self.sync_wake(&m);
            self.worker.notify_all();
        }
    }

    #[cfg(test)]
    pub(in crate::drawing) fn defer_time_step(&self, session: Session, seconds: f32) {
        self.arm_time_step(session, seconds, false);
    }

    pub(in crate::drawing) fn request_unpaused_session_after_ordered(&self, session: Session) {
        self.arm_time_step(session, 0.0, true);
    }

    pub(in crate::drawing) fn request_paused_commands_after_ordered(&self, session: Session) {
        let mut m = self.lock();
        let cutoff = m.next_admission_order;
        m.arm_paused_commands(session, cutoff);
        self.worker.notify_all();
    }

    pub(super) fn arm_time_step(&self, session: Session, seconds: f32, check_session: bool) -> bool {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return false;
        }
        let through_admission = m.next_admission_order;
        match &mut m.due_time_step {
            Some(due) if due.session == session => {
                due.seconds += seconds;
                due.check_session |= check_session;
            }
            slot => *slot = Some(DueTimeStep { session, seconds, check_session, through_admission }),
        }
        self.worker.notify_all();
        true
    }

    #[cfg(test)]
    pub(super) fn mark_time_step_due(&self, session: Session) -> bool {
        self.arm_time_step(session, 0.0, true)
    }

    /// Waits under the mailbox lock for retirement, handed-off commands/saves,
    /// ordered inputs, pure-read demands, or a due unpaused time step.
    ///
    /// Blocks while the OS main thread holds an active [`NormalLease`], and
    /// reserves output event slots and any required publication build slot
    /// *before* transitioning into `Running` so `drain` never deadlocks on
    /// saturated queues.
    pub(in crate::drawing) fn receive_simulation(&self) -> Option<SimulationDispatch> {
        self.receive_simulation_locked(self.lock())
    }

    pub(super) fn receive_simulation_locked(&self, mut m: MutexGuard<'_, Mailbox>) -> Option<SimulationDispatch> {
        loop {
            if m.native_cleanups_in_flight != 0 {
                m = self.wait(m);
                continue;
            }
            match &m.owner {
                Owner::Stopped => return None,

                Owner::Queued(work) => {
                    let (kind, session) = match work {
                        Work::Commands(s) => (RunningKind::Commands, Some(*s)),
                        Work::Save(_) => (RunningKind::Save, None),
                    };
                    m.worker_wake = false;
                    let reserved_events = std::mem::take(&mut m.queued_reserved_events);
                    let (demands, build) = if matches!(kind, RunningKind::Commands) {
                        debug_assert_eq!(reserved_events, MAX_TASK_WRITEBACKS);
                        let DemandSnapshot { generation: demand_gen, queries } = m.demands.snapshot_queries();
                        let slot = m.context.and_then(|ctx| {
                            let mut root = ctx.root();
                            root.revision = ctx.revision.next();
                            m.ring.checkout_build(root, demand_gen)
                        });
                        (queries, slot)
                    } else {
                        debug_assert_eq!(reserved_events, 0);
                        (Vec::new(), None)
                    };
                    let checked_out_build = build.as_ref().map(CheckedOutBuildMeta::from);
                    let number = m.issue();
                    let task = RunningTask {
                        dispatched_epoch: m.ring.epoch(),
                        number,
                        kind,
                        session,
                        reserved_in_flight_events: reserved_events,
                        checked_out_build,
                        dispatched_items: Vec::new(),
                        had_deferred_native_posts: false,
                    };
                    let Owner::Queued(work) = std::mem::replace(&mut m.owner, Owner::Running(task)) else { unreachable!() };
                    self.sync_wake(&m);
                    let sim_work = match work {
                        Work::Commands(session) => {
                            SimulationWork::Commands(CommandsTask { session, demands, build, max_writebacks: reserved_events, deferred_from_ordered: false })
                        }
                        Work::Save(save) => SimulationWork::Save(save),
                    };
                    return Some(SimulationDispatch { token: TaskToken { number, kind }, work: sim_work });
                }

                Owner::Idle if m.drains == 0 && !m.exclusive_pending() => {
                    if let Some(dispatch) = Self::try_dispatch_idle(&mut m) {
                        m.worker_wake = false;
                        self.sync_wake(&m);
                        return Some(dispatch);
                    }
                    let deadline = m.next_day_due.filter(|_| {
                        m.may_advance()
                            && m.events.available_slots() >= MAX_TASK_WRITEBACKS
                            && !m.awaiting_dirty_capture()
                            && m.pending_gui_head_order.is_none()
                            && !m.has_ordered_prefix()
                            && m.pending_save.is_none()
                            && !m.is_paused()
                            && m.active_session.is_some()
                            && m.context.is_some()
                    });
                    let place_due = m.next_place_due.filter(|_| m.context.is_some() && m.ring.can_reserve_build());
                    let deadline = deadline.into_iter().chain(m.next_safe_point_due).chain(place_due).min();
                    if let Some(due) = deadline {
                        let wait_for = due.saturating_duration_since(Instant::now());
                        if !wait_for.is_zero() {
                            m = self.worker.wait_timeout(m, wait_for).unwrap_or_else(|e| e.into_inner()).0;
                            continue;
                        }
                        let now = Instant::now();
                        if m.safe_due(now) || m.autonomous_time_step_due(now) || m.place_due(now) {
                            continue;
                        }
                    }
                    m = self.wait(m);
                }

                _ => m = self.wait(m),
            }
        }
    }

    pub fn next_unpaused_day_due(&self) -> Option<Instant> {
        let m = self.lock();
        if m.is_paused() || m.has_ordered_work() || m.has_in_flight_ordered_prefix() {
            return None;
        }
        m.next_day_due
    }

    pub(in crate::drawing) fn set_next_unpaused_day_due(&self, due: Option<Instant>) {
        let mut m = self.lock();
        if m.drains == 0 && !matches!(m.owner, Owner::Stopped) {
            m.next_day_due = due;
            self.worker.notify_all();
        }
    }

    fn take_prefix(m: &mut Mailbox) -> Option<(RunningTask, OrderedBatchTask)> {
        if m.inputs_held() {
            return None;
        }
        let root = m.context?.root();
        // A live hover needs its matching publication in the same dispatch.
        let can_build = matches!(m.owner, Owner::Idle) && m.ring.can_reserve_build();
        let cutoff = m.ordered_cutoff();
        let prefix = m.inputs.take_dispatch_prefix(
            m.events.available_slots(),
            MAX_TASK_WRITEBACKS,
            !can_build || m.ring.is_pickup_pinned(),
            &mut m.tickets,
            m.inputs.count_through(cutoff),
        );
        let DispatchedPrefix { inputs: batch, reserved_in_flight } = match prefix {
            Some(prefix) => prefix,
            None if m.native_post_first() => DispatchedPrefix { inputs: Vec::new(), reserved_in_flight: 0 },
            None => return None,
        };
        assert!(m.events.reserve_in_flight(reserved_in_flight));
        let build = if can_build { m.ring.checkout_build(root, m.demands.generation()) } else { None };
        let demands = if build.is_some() { m.demands.snapshot_queries().queries } else { Vec::new() };
        let dispatched_items = batch
            .iter()
            .map(|item| DispatchedItemMeta {
                ticket: item.ticket,
                serial: item.serial,
                through_hold: item.through_hold,
                pause_attempted: false,
                pause_op: match item.payload {
                    InputPayload::Pause(op) => Some(op),
                    _ => None,
                },
                is_command: matches!(item.payload, InputPayload::Command { .. }),
                expected: match item.payload {
                    InputPayload::ConsoleCommand { .. } => Some(ExpectedResult::Console),
                    InputPayload::StoredGuiAction(_) => Some(ExpectedResult::Message),
                    InputPayload::SampleHeirName { window, .. } => Some(ExpectedResult::Heir(window)),
                    InputPayload::UpdateMessageSettings { .. } => Some(ExpectedResult::Settings),
                    _ => None,
                },
                hover: match &item.payload {
                    InputPayload::HoverScript(hover) => Some(DispatchedHoverMeta { target: hover.target, intent: hover.intent, binding: hover.binding }),
                    _ => None,
                },
                hover_obsolete_at_dispatch: item.display_obsolete,
            })
            .collect();

        let count = m
            .deferred_native_posts
            .iter()
            .take_while(|post| post.admission_order <= cutoff && m.inputs.head_admission_order().is_none_or(|head| post.admission_order < head))
            .count();
        let deferred_native_posts: VecDeque<_> = m.deferred_native_posts.drain(..count).collect();
        let task = RunningTask {
            dispatched_epoch: m.ring.epoch(),
            number: m.issue(),
            kind: RunningKind::OrderedInputs,
            session: None,
            reserved_in_flight_events: reserved_in_flight,
            checked_out_build: build.as_ref().map(CheckedOutBuildMeta::from),
            dispatched_items,
            had_deferred_native_posts: !deferred_native_posts.is_empty(),
        };
        let max_writebacks = if batch.is_empty() { 0 } else { MAX_TASK_WRITEBACKS };
        Some((task, OrderedBatchTask { inputs: batch, deferred_native_posts, demands, build, root, max_writebacks }))
    }

    pub(super) fn try_dispatch_idle(m: &mut Mailbox) -> Option<SimulationDispatch> {
        Self::dispatch_with_pressure(m, crate::drawing::meshes::mesh_backpressure)
    }

    pub(super) fn dispatch_with_pressure(m: &mut Mailbox, mesh_pressure: impl FnOnce() -> bool) -> Option<SimulationDispatch> {
        let priority = if let Some(Bootstrap { idler, session_id }) = m.pending_bootstrap {
            Some((RunningKind::Bootstrap { idler, session_id }, SimulationWork::Bootstrap { idler, session_id }))
        } else if m.safe_due(Instant::now()) {
            m.sim_safe_point_triggered = false;
            m.next_safe_point_due = None;
            Some((RunningKind::SimSafePoint, SimulationWork::SimSafePoint))
        } else {
            None
        };
        if let Some((kind, work)) = priority {
            let token = TaskToken { number: m.issue(), kind };
            m.owner = Owner::Running(RunningTask {
                number: token.number,
                kind: token.kind,
                dispatched_epoch: m.ring.epoch(),
                session: None,
                reserved_in_flight_events: 0,
                checked_out_build: None,
                dispatched_items: Vec::new(),
                had_deferred_native_posts: false,
            });
            return Some(SimulationDispatch { token, work });
        }
        // 1. Ordered inputs. A blocked prefix cannot be overtaken.
        let ready = m.may_advance_with(mesh_pressure);
        let mut ordered_prefix_blocked = false;
        if ready && m.has_ordered_prefix() {
            if let Some((task, batch)) = Self::take_prefix(m) {
                let token = TaskToken { number: task.number, kind: task.kind };
                m.owner = Owner::Running(task);
                return Some(SimulationDispatch { token, work: SimulationWork::OrderedInputs(batch) });
            }
            ordered_prefix_blocked = true;
        }

        // 2. Pending autosave.
        let can_advance = ready && m.pending_gui_head_order.is_none() && !ordered_prefix_blocked && !m.awaiting_dirty_capture();
        if can_advance && m.pending_save.is_some() {
            let save = m.pending_save.take().expect("checked is_some");
            let number = m.issue();
            let kind = RunningKind::Save;
            m.owner = Owner::Running(RunningTask {
                dispatched_epoch: m.ring.epoch(),
                number,
                kind,
                session: None,
                reserved_in_flight_events: 0,
                checked_out_build: None,
                dispatched_items: Vec::new(),
                had_deferred_native_posts: false,
            });
            return Some(SimulationDispatch { token: TaskToken { number, kind }, work: SimulationWork::Save(save) });
        }

        // Due sessions already capture outstanding demands. A changing read
        // must not postpone the session after its ordered prefix drains.
        if can_advance {
            if m.due_session_ready() {
                return Self::dispatch_due_session(m);
            }
            if m.autonomous_time_step_due(Instant::now()) {
                m.due_time_step =
                    Some(DueTimeStep { session: m.active_session?, seconds: 0.0, check_session: true, through_admission: m.next_admission_order });
                return Self::dispatch_due_session(m);
            }
        }

        // 3. Pure-read demand, coalesced dirty-revision capture, deferred native pause flush, or settling unit places.
        let place_due = m.place_due(Instant::now());
        let target_root = m.pending_pure_root().or_else(|| (m.pending_native_pause_flush || place_due).then(|| m.context.map(|c| c.root())).flatten());
        if let Some(root) = target_root {
            if m.ring.can_reserve_build() {
                m.pending_native_pause_flush = false;
                m.next_place_due = None;
                let DemandSnapshot { generation: demand_gen, queries } = m.demands.snapshot_queries();
                let build = m.ring.checkout_build(root, demand_gen).expect("checked can_reserve_build");
                let checked_out_build = Some(CheckedOutBuildMeta::from(&build));
                let number = m.issue();
                let kind = RunningKind::PureDemand;
                m.owner = Owner::Running(RunningTask {
                    dispatched_epoch: m.ring.epoch(),
                    number,
                    kind,
                    session: None,
                    reserved_in_flight_events: 0,
                    checked_out_build,
                    dispatched_items: Vec::new(),
                    had_deferred_native_posts: false,
                });
                return Some(SimulationDispatch { token: TaskToken { number, kind }, work: SimulationWork::PureDemand(PureDemandTask { build, queries }) });
            }
        }

        None
    }

    fn dispatch_due_session(m: &mut Mailbox) -> Option<SimulationDispatch> {
        let ctx = m.context?;
        let cutoff = m.ordered_cutoff();
        let due = if !m.is_paused() && m.due_time_step.as_ref().is_some_and(|step| step.through_admission == cutoff) { m.due_time_step.take() } else { None };
        let (kind, session) = match &due {
            Some(step) => (RunningKind::TimeStep, step.session),
            None => (RunningKind::Commands, m.due_paused_commands.take()?.session),
        };
        assert!(m.events.reserve_in_flight(MAX_TASK_WRITEBACKS));
        let mut root = ctx.root();
        root.revision = ctx.revision.next();
        let DemandSnapshot { generation, queries: demands } = m.demands.snapshot_queries();
        let build = m.ring.checkout_build(root, generation);
        let number = m.issue();
        m.owner = Owner::Running(RunningTask {
            dispatched_epoch: m.ring.epoch(),
            number,
            kind,
            session: Some(session),
            reserved_in_flight_events: MAX_TASK_WRITEBACKS,
            checked_out_build: build.as_ref().map(CheckedOutBuildMeta::from),
            dispatched_items: Vec::new(),
            had_deferred_native_posts: false,
        });
        let work = match due {
            Some(DueTimeStep { seconds, check_session, .. }) => {
                SimulationWork::TimeStep(TimeStepTask { session, seconds, check_session, demands, build, max_writebacks: MAX_TASK_WRITEBACKS })
            }
            None => SimulationWork::Commands(CommandsTask { session, demands, build, max_writebacks: MAX_TASK_WRITEBACKS, deferred_from_ordered: true }),
        };
        Some(SimulationDispatch { token: TaskToken { number, kind }, work })
    }
}

impl Executor {
    pub(in crate::drawing) fn in_safe_point(&self) -> bool {
        matches!(&self.lock().owner, Owner::Running(t) if t.kind == RunningKind::SimSafePoint)
    }

    pub(in crate::drawing) fn enable_safe_points(&self) {
        let mut m = self.lock();
        if !m.safe_points && m.active_session.is_some() && m.context.is_some() {
            m.safe_points = true;
            m.sim_safe_point_triggered = true;
            self.worker.notify_all();
        }
    }

    pub(in crate::drawing) fn trigger_safe_point(&self) {
        let mut m = self.lock();
        if m.safe_points {
            m.sim_safe_point_triggered = true;
            self.worker.notify_all();
        }
    }

    pub(in crate::drawing) fn pace_safe_points(&self, recurring: bool) {
        let mut m = self.lock();
        if m.safe_points {
            m.next_safe_point_due = recurring.then(|| Instant::now() + std::time::Duration::from_millis(16));
        }
    }

    pub(in crate::drawing) fn pace_place_settling(&self, settling: bool) {
        let mut m = self.lock();
        if m.drains == 0 && !matches!(m.owner, Owner::Stopped) && m.context.is_some() {
            m.next_place_due = settling.then(|| Instant::now() + std::time::Duration::from_millis(16));
            if m.next_place_due.is_some() {
                self.worker.notify_all();
            }
        }
    }
}
