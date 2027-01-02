//! Validate and settle a task under one mailbox lock. Drop native posts after unlocking.
use super::*;

impl Executor {
    /// Completes an in-flight simulation dispatch from [`Self::receive_simulation`],
    /// rolling back any omitted [`CheckedOutBuild`], committing any completed
    /// publication and hover root pins, emitting FIFO receipts and writebacks
    /// into their pre-reserved slots, updating `pending_completion` only for
    /// real session/time-step batches, and updating the Win32 `wake` event.
    pub(in crate::drawing) fn complete_simulation(&self, token: TaskToken, completion: SimulationCompletion) {
        let mut m = self.lock();
        let Owner::Running(task) = std::mem::replace(&mut m.owner, Owner::Idle) else {
            panic!("complete_simulation called without matching Running task");
        };
        assert!(task.number == token.number && task.kind == token.kind, "mismatched simulation task token");

        let was_transitioning = std::mem::replace(&mut m.sim_transition_in_progress, false);
        if was_transitioning {
            self.sim_transition.store(false, Ordering::Release);
        }
        let mut dropped_posts = VecDeque::new();
        self.finish_task(&mut m, task, completion, &mut dropped_posts);
        let wake = m.unseen_by_main_poll || was_transitioning;
        self.destroy_posts(m, dropped_posts);
        if wake && std::ptr::eq(self, &crate::drawing::WORLD_EXECUTOR) {
            crate::drawing::wake_main_loop();
        }
    }

    pub(super) fn destroy_posts(&self, mut m: MutexGuard<'_, Mailbox>, posts: VecDeque<DeferredNativePost>) {
        if posts.is_empty() {
            return;
        }
        m.native_cleanups_in_flight += 1;
        let _guard = NativeCleanupGuard(self);
        self.sync_wake(&m);
        drop(m);
        drop(posts);
    }

    pub(super) fn finish_task(
        &self,
        m: &mut Mailbox,
        task: RunningTask,
        mut completion: SimulationCompletion,
        dropped_posts: &mut VecDeque<DeferredNativePost>,
    ) {
        if matches!(task.kind, RunningKind::Commands | RunningKind::TimeStep | RunningKind::OrderedInputs) && m.safe_points {
            m.sim_safe_point_triggered = true;
        }
        if let RunningKind::Bootstrap { idler, session_id } = task.kind {
            // A failed session lookup may be retried by a later GUI frame.
            if m.pending_bootstrap == Some(Bootstrap { idler, session_id }) {
                m.pending_bootstrap = None;
            }
        }
        let task_epoch_valid = task.dispatched_epoch == m.ring.epoch();
        if !task_epoch_valid {
            if let Some(expected) = task.checked_out_build {
                m.ring.abort_missing_build(expected.slot, expected.epoch, expected.sequence);
            }
            self.sync_wake(m);
            self.worker.notify_all();
            return;
        }

        let prev_rev = m.context.map(|c| c.revision);
        let had_dirty_revision = m.ring.dirty_revision().is_some();
        let cancelled_unused = Self::validate_build(m, &task, &mut completion);
        let applied_revision = Self::apply_pause_reports(m, &task, &mut completion);
        Self::recover_missing_build(m, &task, &completion, cancelled_unused, applied_revision);
        let posted_to_session = Self::publish_results(m, &task, &mut completion, applied_revision);
        // Settle native posts before revoking unposted work. The old build
        // cannot represent the new viewer, even at the same revision.
        if let Some(viewer) = completion.switched_viewer {
            if let Some(ctx) = self.change_viewer(m, viewer) {
                *dropped_posts = std::mem::take(&mut m.deferred_native_posts);
                m.ring.remember_dirty_revision(ctx.revision.max(Revision::new(1)));
            }
        }
        // A save or safe point can retire meshes without producing a scene.
        // Allow a pure capture to cover them even while batches are paused.
        if m.safe_points && crate::drawing::meshes::mesh_backpressure() {
            if let Some(ctx) = m.context {
                if !m.ring.covers_retirements(&ctx, crate::drawing::meshes::mesh_stamp()) {
                    m.ring.remember_dirty_revision(ctx.revision);
                }
            }
        }
        if let Some(session) = task.session.filter(|_| completion.ran_session) {
            m.pending_completion = Some(session);
        } else if !m.safe_points && matches!(task.kind, RunningKind::Save) {
            m.worker_wake = true;
        }

        m.pending_scene_sync |= completion.ran_session
            || (had_dirty_revision && m.ring.dirty_revision().is_none())
            || matches!(task.kind, RunningKind::Save)
            || completion.switched_viewer.is_some()
            || m.context.map(|c| c.revision) != prev_rev;
        if posted_to_session && m.is_paused() {
            if let Some(session) = m.active_session {
                m.arm_paused_commands(session, m.next_admission_order);
            }
        }
        if m.should_signal_wake() {
            m.unseen_by_main_poll = true;
        }
        self.sync_wake(m);
        self.worker.notify_all();
    }

    fn validate_build(m: &mut Mailbox, task: &RunningTask, completion: &mut SimulationCompletion) -> bool {
        if completion.switched_viewer.is_some() {
            completion.build = None;
            completion.unused_build = None;
        }
        let mut cancelled_unused = false;
        if let Some(expected) = task.checked_out_build {
            completion.build =
                completion.build.take().filter(|build| build.slot == expected.slot && build.epoch == expected.epoch && build.sequence() == expected.sequence);
            if completion.build.is_none() {
                if let Some(unused) = completion
                    .unused_build
                    .take()
                    .filter(|build| build.slot == expected.slot && build.epoch == expected.epoch && build.sequence() == expected.sequence)
                {
                    m.ring.cancel_build(unused);
                    cancelled_unused = true;
                }
            } else {
                completion.unused_build = None;
            }
        } else {
            completion.build = None;
            completion.unused_build = None;
        }

        if let Some(rev) = completion.advanced_revision {
            if let Some(ctx) = &mut m.context {
                if rev > ctx.revision {
                    ctx.revision = rev;
                }
            }
            if let Some(build) = &mut completion.build {
                build.buffer.set_root_revision(rev);
            }
        } else if matches!(task.kind, RunningKind::TimeStep | RunningKind::Commands) {
            if let Some(build) = completion.build.as_ref().filter(|b| b.epoch == m.ring.epoch()) {
                let rev = build.root().revision;
                if let Some(ctx) = &mut m.context {
                    if rev > ctx.revision {
                        ctx.revision = rev;
                    }
                }
            }
        }
        cancelled_unused
    }

    fn apply_pause_reports(m: &mut Mailbox, task: &RunningTask, completion: &mut SimulationCompletion) -> Option<Revision> {
        // Pause receipts can precede publication. Give the whole batch one new
        // revision, including when a checked out build cannot be published.
        let mut applied_revision = None;
        for item in &task.dispatched_items {
            let Some(op) = item.pause_op else { continue };
            let report = completion.input_reports.iter().find(|report| item.accepts(report));
            if !matches!(report, Some(OrderedInputReport::Settled { outcome: TicketOutcome::Executed | TicketOutcome::ExecutedDisplayDropped, .. })) {
                continue;
            }
            if applied_revision.is_none() {
                if let Some(ctx) = &mut m.context {
                    if completion.advanced_revision.is_none() {
                        ctx.revision = ctx.revision.next();
                    }
                    applied_revision = Some(ctx.revision);
                    if let Some(build) = &mut completion.build {
                        build.buffer.set_root_revision(ctx.revision);
                    }
                }
            }
            // Report-only hosts have not applied the operation at dispatch.
            if !item.pause_attempted {
                m.apply_pause(op, item.through_hold);
                m.last_executed_pause_ticket = Some(item.ticket);
                if let Some(build) = &mut completion.build {
                    build.builder().apply_pause(op);
                }
            }
        }

        applied_revision
    }

    fn recover_missing_build(
        m: &mut Mailbox,
        task: &RunningTask,
        completion: &SimulationCompletion,
        cancelled_unused: bool,
        applied_revision: Option<Revision>,
    ) {
        match (task.checked_out_build, completion.build.as_ref()) {
            (_, Some(_)) => {}
            (Some(_), None) if cancelled_unused && !completion.ran_session && completion.advanced_revision.is_none() && applied_revision.is_none() => {}
            (Some(expected), None) if task.session.is_some() && !completion.ran_session => {
                // Sub-day accumulation leaves the published revision unchanged.
                m.ring.abort_missing_build(expected.slot, expected.epoch, expected.sequence);
            }
            (Some(expected), None) => {
                // Caller dropped or aborted `CheckedOutBuild`: recover `Building` slot so the ring never wedges.
                m.ring.abort_missing_build(expected.slot, expected.epoch, expected.sequence);
                let mut dirty_rev = expected.root.revision;
                if let Some(ctx) = &mut m.context {
                    ctx.revision = ctx.revision.max(dirty_rev);
                    dirty_rev = ctx.revision;
                }
                m.ring.remember_dirty_revision(dirty_rev);
                m.demands.mark_all_uncaptured();
            }
            (None, None) => {
                if matches!(task.kind, RunningKind::Commands | RunningKind::OrderedInputs) || completion.ran_session || completion.advanced_revision.is_some() {
                    let next_rev = if let Some(ctx) = &mut m.context {
                        if (task.kind == RunningKind::Commands || completion.ran_session) && completion.advanced_revision.is_none() {
                            ctx.revision = ctx.revision.next();
                        }
                        Some(ctx.revision)
                    } else {
                        None
                    };
                    if let Some(rev) = next_rev {
                        m.ring.remember_dirty_revision(rev);
                        m.demands.mark_all_uncaptured();
                    }
                }
            }
        }
    }

    fn publish_results(m: &mut Mailbox, task: &RunningTask, completion: &mut SimulationCompletion, applied_revision: Option<Revision>) -> bool {
        let mut posted_to_session = task.had_deferred_native_posts;
        // No slot can change while we hold the mailbox. Settle receipts
        // first so the same publication can carry their ticket and hover pins.
        let publishing_root = completion.build.as_ref().filter(|build| m.ring.can_commit(build)).map(CheckedOutBuild::root);
        let mut used_in_flight = 0usize;
        let mut pinned_hovers = Vec::new();

        // Use the same first matching report as the pause fold. Missing
        // reports settle in place, and the usual FIFO case pops the front.
        let mut reports = VecDeque::from(std::mem::take(&mut completion.input_reports));
        for item in &task.dispatched_items {
            let ticket = item.ticket;
            let report = reports.iter().position(|report| item.accepts(report)).and_then(|index| reports.remove(index));
            let terminal = match report {
                None => m.tickets.mark_refused_before_post(ticket, TicketOutcome::Discarded),
                Some(OrderedInputReport::PostedMessage { writeback, .. } | OrderedInputReport::MovementPrompt { writeback, posted: true, .. }) => {
                    let Some(receipt) = m.tickets.mark_posted(ticket) else { continue };
                    posted_to_session = true;
                    m.events.push_posted_receipt_reserved(receipt);
                    m.events.push_from_in_flight(PublicationEvent::Writeback(writeback));
                    used_in_flight += 2;
                    None
                }
                Some(OrderedInputReport::ResultWriteback { writeback: wb, .. } | OrderedInputReport::MovementPrompt { writeback: wb, .. }) => {
                    let settled = m.tickets.settle_dispatched(ticket, TicketOutcome::Executed, None);
                    if settled.is_some() {
                        m.events.push_from_in_flight(PublicationEvent::Writeback(wb));
                        used_in_flight += 1;
                    }
                    settled
                }
                Some(OrderedInputReport::CommandPosted { postponements, settled, .. }) => {
                    let Some(receipt) = m.tickets.mark_posted(ticket) else {
                        continue;
                    };
                    m.events.push_posted_receipt_reserved(receipt);
                    used_in_flight += 1;
                    m.tickets.record_postponed(ticket, postponements);
                    posted_to_session |= settled.is_none();
                    settled.and_then(|outcome| m.settle_command(ticket, outcome, None))
                }
                Some(OrderedInputReport::RefusedBeforePost { outcome, .. }) => m.tickets.mark_refused_before_post(ticket, outcome),
                Some(OrderedInputReport::Settled { outcome, .. }) => {
                    let revision = if item.pause_op.is_some() && matches!(outcome, TicketOutcome::Executed | TicketOutcome::ExecutedDisplayDropped) {
                        applied_revision
                    } else {
                        None
                    };
                    m.tickets.settle_dispatched(ticket, outcome, revision)
                }
                Some(OrderedInputReport::HoverEvaluated { target, intent, binding, outcome: hover_outcome, .. }) => {
                    let obsolete = item.hover_obsolete_at_dispatch || m.inputs.is_in_flight_hover_obsolete(target, binding);
                    let outcome = if !obsolete && publishing_root.is_none() { TicketOutcome::ExecutedDisplayDropped } else { TicketOutcome::Executed };
                    let settled = m.tickets.settle_dispatched(ticket, outcome, None);
                    if settled.is_some() && !obsolete {
                        if let Some(root) = publishing_root {
                            let event_id = m.events.push_hover_reserved(ticket, item.serial, target, intent, binding, root, hover_outcome);
                            used_in_flight += 1;
                            pinned_hovers.push(PinnedHoverItem { event_id, target, binding, event_acknowledged: false });
                        }
                    }
                    settled
                }
            };
            if let Some(settled) = terminal {
                if item.pause_op.is_some() {
                    m.pause_settled_through = Some(ticket);
                } else {
                    m.finish_speed(ticket);
                }
                m.events.push_settled(settled);
            }
        }

        for update in completion.posted_updates.drain(..) {
            match update {
                PostedTicketUpdate::Postponed { ticket, count } => {
                    m.tickets.record_postponed(ticket, count);
                }
                PostedTicketUpdate::Settled { ticket, outcome, settled_speed } => {
                    if let Some(settled) = m.settle_command(ticket, outcome, settled_speed) {
                        m.events.push_settled(settled);
                    }
                }
            }
        }

        if let Some(mut checked_out) = completion.build.take() {
            checked_out.buffer.stamp_time(m.window_holds.len(), m.pause_settled_through, m.speed_settled_through());
            let demand_gen = checked_out.demand_generation;
            if let Some(published) = m.ring.commit_build(checked_out, pinned_hovers) {
                m.demands.note_published(demand_gen, &published);
            }
        }

        // Only an incomplete pure capture suppresses a retry. Ordered work can
        // dirty the same root without advancing the revision or demand generation.
        m.last_pure_attempt = if task.kind == RunningKind::PureDemand && (m.demands.is_dirty() || m.ring.dirty_revision().is_some()) {
            task.checked_out_build.map(|build| PureAttempt { epoch: build.epoch, root: build.root, generation: build.demand_generation })
        } else {
            None
        };

        for wb in completion.writebacks.drain(..) {
            assert!(used_in_flight < task.reserved_in_flight_events, "simulation task exceeded its pre-reserved writeback capacity ({MAX_TASK_WRITEBACKS})");
            m.events.push_from_in_flight(PublicationEvent::Writeback(wb));
            used_in_flight += 1;
        }

        let unused = task.reserved_in_flight_events.saturating_sub(used_in_flight);
        if unused > 0 {
            m.events.release_unused_in_flight(unused);
        }

        if matches!(task.kind, RunningKind::OrderedInputs) {
            m.inputs.finish_in_flight_batch();
        }
        posted_to_session
    }
    /// Accumulates one native session-check postponement on an asynchronously
    /// tracked `Posted` command [`Ticket`] without pushing unreserved events
    /// or signaling `progress_event` during a running day.
    pub fn note_posted_ticket_postponed(&self, ticket: Ticket) -> bool {
        self.lock().tickets.record_postponed(ticket, 1)
    }

    /// Settles the single terminal [`TicketOutcome`] of an asynchronously
    /// tracked `Posted` command [`Ticket`] into its dedicated pre-reserved
    /// terminal event slot (never dropping the receipt even when the event
    /// queue is otherwise full, and never signaling `progress_event` while a
    /// simulation task is still `Running`).
    pub fn settle_posted_ticket(&self, ticket: Ticket, outcome: TicketOutcome, settled_speed: Option<GameSpeedStep>) -> bool {
        let mut m = self.lock();
        let Some(settled) = m.settle_command(ticket, outcome, settled_speed) else {
            return false;
        };
        m.events.push_settled(settled);
        if m.should_signal_wake() {
            m.unseen_by_main_poll = true;
        }
        self.sync_wake(&m);
        if m.unseen_by_main_poll && std::ptr::eq(self, &crate::drawing::WORLD_EXECUTOR) {
            crate::drawing::wake_main_loop();
        }
        true
    }
}
