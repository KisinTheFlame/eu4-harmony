//! Reserve build and event capacity before handing work to the simulation thread.
use super::*;

impl Executor {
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
                    m = self.wait(m);
                }

                _ => m = self.wait(m),
            }
        }
    }

    /// A day is due only when the time step would run it: `BEFORE_TIME_STEP_HOOK`
    /// skips `0x757ad0` while paused or while a still-admitted input waits, so
    /// the main loop then sleeps to its visual deadline instead of spinning.
    pub fn next_unpaused_day_due(&self) -> Option<Instant> {
        let m = self.lock();
        if m.is_paused() || m.has_ordered_work() || m.has_in_flight_ordered_prefix() {
            return None;
        }
        m.next_day_due
    }

    pub(in crate::drawing) fn set_next_unpaused_day_due(&self, due: Option<Instant>) {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Normal(_) | Owner::Running(_)) {
            m.next_day_due = due;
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
                hover: match &item.payload {
                    InputPayload::HoverScript(hover) => Some(DispatchedHoverMeta { target: hover.target, intent: hover.intent, binding: hover.binding }),
                    _ => None,
                },
                hover_obsolete_at_dispatch: item.display_obsolete,
            })
            .collect();

        let task = RunningTask {
            dispatched_epoch: m.ring.epoch(),
            number: m.issue(),
            kind: RunningKind::OrderedInputs,
            session: None,
            reserved_in_flight_events: reserved_in_flight,
            checked_out_build: build.as_ref().map(CheckedOutBuildMeta::from),
            dispatched_items,
        };
        let count = m
            .deferred_native_posts
            .iter()
            .take_while(|post| post.admission_order <= cutoff && m.inputs.head_admission_order().is_none_or(|head| post.admission_order < head))
            .count();
        let max_writebacks = if batch.is_empty() { 0 } else { MAX_TASK_WRITEBACKS };
        let deferred_native_posts = m.deferred_native_posts.drain(..count).collect();
        Some((task, OrderedBatchTask { inputs: batch, deferred_native_posts, demands, build, root, max_writebacks }))
    }

    pub(super) fn try_dispatch_idle(m: &mut Mailbox) -> Option<SimulationDispatch> {
        // 1. Ordered inputs (when no previous session completion awaits main-thread pickup).
        let mut ordered_prefix_blocked = false;
        if m.pending_completion.is_none() && m.has_ordered_prefix() {
            if let Some((task, batch)) = Self::take_prefix(m) {
                let token = TaskToken { number: task.number, kind: task.kind };
                m.owner = Owner::Running(task);
                return Some(SimulationDispatch { token, work: SimulationWork::OrderedInputs(batch) });
            }
            ordered_prefix_blocked = true;
        }

        // 2. Pending autosave.
        if !ordered_prefix_blocked && m.pending_completion.is_none() && m.pending_save.is_some() {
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
            });
            return Some(SimulationDispatch { token: TaskToken { number, kind }, work: SimulationWork::Save(save) });
        }

        // Due sessions already capture outstanding demands. A changing read
        // must not postpone the session after its ordered prefix drains.
        if !ordered_prefix_blocked && m.pending_completion.is_none() && m.due_session_ready() {
            return Self::dispatch_due_session(m);
        }

        // 3. Pure-read demand, coalesced dirty-revision capture, or deferred native pause flush.
        let target_root = m.pending_pure_root().or_else(|| m.pending_native_pause_flush.then(|| m.context.map(|c| c.root())).flatten());
        if let Some(root) = target_root {
            if m.ring.can_reserve_build() {
                m.pending_native_pause_flush = false;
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
