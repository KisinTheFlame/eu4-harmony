//! Readiness, wake conditions and task ordering under the executor lock.
use super::*;

impl Mailbox {
    pub(super) const fn new() -> Self {
        Self {
            owner: Owner::Idle,
            handoffs: Vec::new(),
            pending_bootstrap: None,
            safe_points: false,
            sim_safe_point_triggered: false,
            next_safe_point_due: None,
            next_place_due: None,
            next_admission_order: 0,
            pending_gui_head_order: None,
            retired_receipts: VecDeque::new(),
            refused_full_inputs: 0,
            native_cleanups_in_flight: 0,
            due_paused_commands: None,
            active_session: None,
            pending_scene_sync: false,
            pending_completion: None,
            queued_reserved_events: 0,
            worker_wake: false,
            pending_native_pause_flush: false,
            unseen_by_main_poll: false,
            next: 0,
            drains: 0,
            sim_transition_in_progress: false,
            #[cfg(any(test, feature = "testing"))]
            initial_publishes_in_flight: 0,
            last_pure_attempt: None,
            deferred_native_posts: VecDeque::new(),
            next_day_due: None,
            context: None,
            incarnation: WorldIncarnation::new(0),
            viewer_serial: ViewerSerial::new(0),
            device_generation: DeviceGeneration::new(0),
            player_paused: false,
            next_window_hold: 0,
            cleared_window_hold_through: 0,
            native_resumed_at_revision: None,
            pause_settled_through: None,
            in_flight_speed_tickets: BTreeSet::new(),
            max_settled_speed_ticket: None,
            last_executed_pause_ticket: None,
            native_resumed_after_ticket: None,
            window_holds: Vec::new(),
            due_time_step: None,
            pending_save: None,
            ring: PublicationRing::new(),
            demands: DemandTable::new(),
            inputs: OrderedInputQueue::new(),
            #[cfg(any(feature = "dev", test))]
            hold_inputs_file: None,
            tickets: TicketLedger::new(),
            events: OutputEventQueue::new(),
        }
    }

    pub(super) fn issue(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1);
        if self.next == 0 {
            self.next = 1;
        }
        self.next
    }

    pub(super) fn speed_settled_through(&self) -> Option<Ticket> {
        let max = self.max_settled_speed_ticket?;
        match self.in_flight_speed_tickets.first() {
            Some(first) if *first <= max => (first.get() > 1).then(|| Ticket::new(first.get() - 1)),
            _ => Some(max),
        }
    }

    pub(super) fn finish_speed(&mut self, ticket: Ticket) {
        if self.in_flight_speed_tickets.remove(&ticket) {
            self.max_settled_speed_ticket = self.max_settled_speed_ticket.max(Some(ticket));
        }
    }

    pub(super) fn settle_command(
        &mut self,
        ticket: Ticket,
        outcome: TicketOutcome,
        speed: Option<GameSpeedStep>,
    ) -> Option<crate::drawing::publication::queues::SettledTicket> {
        let executed = matches!(outcome, TicketOutcome::Executed | TicketOutcome::ExecutedDisplayDropped);
        let revision = self.context.filter(|_| executed).map(|ctx| ctx.revision);
        let settled = self.tickets.settle_posted(ticket, outcome, revision, speed.filter(|_| executed))?;
        self.finish_speed(ticket);
        Some(settled)
    }

    /// Wake only when the main thread can act on a completed task.
    pub(super) fn should_signal_wake(&self) -> bool {
        if self.main_requested() {
            return true;
        }
        self.drains == 0
            && !self.exclusive_pending()
            && matches!(self.owner, Owner::Idle)
            && (self.pending_scene_sync || self.pending_completion.is_some() || self.ring.publication_ready() || self.events.has_unread() || self.worker_wake)
    }

    /// A failed or incomplete capture must leave room for the next time step.
    /// Both the wait predicate and dispatch use the same target and retry rule.
    pub(super) fn pending_pure_root(&self) -> Option<PublicationRoot> {
        let mut root = self.context?.root();
        if let Some(dirty) = self.ring.dirty_revision() {
            root.revision = root.revision.max(dirty);
        } else if !self.demands.is_dirty() {
            return None;
        }
        let attempt = PureAttempt { epoch: self.ring.epoch(), root, generation: self.demands.generation() };
        (self.last_pure_attempt != Some(attempt)).then_some(root)
    }

    // A main-thread change needs a publication before the next save or day.
    // An unsuccessful attempt at this root and demand generation yields to both.
    pub(super) fn awaiting_dirty_capture(&self) -> bool {
        self.ring.dirty_revision().is_some() && self.pending_pure_root().is_some()
    }

    pub(super) fn is_active_context_publication_current_or_pending(&self) -> bool {
        self.context.is_some_and(|ctx| {
            (self.ring.dirty_revision().is_none() && !self.demands.is_dirty() && self.ring.has_publication(&ctx))
                || matches!(&self.owner, Owner::Running(task) if task.checked_out_build.is_some())
                || self.pending_completion.is_some()
                || self.pending_pure_root().is_some()
        })
    }

    #[inline]
    pub(super) fn inputs_held(&self) -> bool {
        #[cfg(any(feature = "dev", test))]
        {
            self.hold_inputs_file.as_ref().is_some_and(|p| p.is_file())
        }
        #[cfg(not(any(feature = "dev", test)))]
        {
            false
        }
    }

    pub(super) fn has_in_flight_ordered_prefix(&self) -> bool {
        matches!(&self.owner, Owner::Running(task) if task.kind == RunningKind::OrderedInputs)
    }

    pub(super) fn has_ordered_work(&self) -> bool {
        self.pending_gui_head_order.is_some() || !self.inputs.is_empty() || !self.deferred_native_posts.is_empty()
    }

    pub(super) fn arm_paused_commands(&mut self, session: Session, through_admission: u64) {
        if self.due_paused_commands.as_ref().is_none_or(|due| due.session != session || due.through_admission > through_admission) {
            self.due_paused_commands = Some(DuePausedCommands { session, through_admission });
        }
    }

    // Coalescing later frames must never extend the prefix ahead of a due session.
    pub(super) fn ordered_cutoff(&self) -> u64 {
        let step = self.due_time_step.as_ref().filter(|_| !self.is_paused()).map(|due| due.through_admission);
        let paused = self.due_paused_commands.as_ref().map(|due| due.through_admission);
        let gui = self.pending_gui_head_order.map(|head| head.saturating_sub(1));
        step.into_iter().chain(paused).chain(gui).min().unwrap_or(u64::MAX)
    }

    pub(super) fn has_ordered_prefix(&self) -> bool {
        let cutoff = self.ordered_cutoff();
        self.inputs.head_admission_order().is_some_and(|head| head <= cutoff)
            || self.deferred_native_posts.front().is_some_and(|post| post.admission_order <= cutoff)
    }

    pub(super) fn native_post_first(&self) -> bool {
        self.deferred_native_posts.front().is_some_and(|post| self.inputs.head_admission_order().is_none_or(|head| post.admission_order < head))
    }

    pub(super) fn ordered_head_ready(&mut self) -> bool {
        self.has_ordered_prefix()
            && !self.inputs_held()
            && self.context.is_some()
            && (self.native_post_first()
                || self.inputs.head_requirements().is_some_and(|head| {
                    head.extra_events.saturating_add(MAX_TASK_WRITEBACKS) <= self.events.available_slots()
                        && (!head.needs_unpinned_pickup || (self.ring.can_reserve_build() && !self.ring.is_pickup_pinned()))
                }))
    }

    pub(super) fn awaiting_scene(&self) -> bool {
        self.pending_scene_sync || self.pending_completion.is_some()
    }

    // The native path hands the world back after each session. In ordered
    // play only a pinned or full ring and outstanding deliveries limit progress.
    pub(super) fn may_advance(&mut self) -> bool {
        self.may_advance_with(crate::drawing::meshes::mesh_backpressure)
    }

    pub(super) fn may_advance_with(&mut self, mesh_pressure: impl FnOnce() -> bool) -> bool {
        if self.safe_points {
            !mesh_pressure() && !crate::drawing::gui_queue::backpressure() && self.ring.can_reserve_build()
        } else {
            !self.awaiting_scene()
        }
    }

    pub(super) fn autonomous_time_step_due(&self, now: Instant) -> bool {
        !self.is_paused()
            && self.active_session.is_some()
            && self.context.is_some()
            && self.next_day_due.is_some_and(|due| now >= due)
            && self.events.available_slots() >= MAX_TASK_WRITEBACKS
    }

    // A blocked prefix allows pure reads while holding back saves and days.
    pub(super) fn has_ready_sim_only_work(&mut self) -> bool {
        if self.drains != 0 || self.exclusive_pending() || !matches!(self.owner, Owner::Idle) {
            return false;
        }
        if self.pending_bootstrap.is_some() {
            return true;
        }
        if !self.may_advance() {
            return self.safe_points && self.pure_ready();
        }
        self.ordered_head_ready()
            || (self.pending_gui_head_order.is_none()
                && !self.has_ordered_prefix()
                && !self.awaiting_dirty_capture()
                && (self.pending_save.is_some() || self.due_session_ready() || self.autonomous_time_step_due(Instant::now())))
            || self.pure_ready()
    }

    fn pure_ready(&mut self) -> bool {
        (self.pending_pure_root().is_some() || self.pending_native_pause_flush || self.place_due(Instant::now())) && self.ring.can_reserve_build()
    }

    pub(super) fn place_due(&self, now: Instant) -> bool {
        self.context.is_some() && self.next_place_due.is_some_and(|due| due <= now)
    }

    pub(super) fn due_session_ready(&self) -> bool {
        ((!self.is_paused() && self.due_time_step.is_some()) || self.due_paused_commands.is_some())
            && self.context.is_some()
            && self.events.available_slots() >= MAX_TASK_WRITEBACKS
    }

    pub(super) fn safe_due(&self, now: Instant) -> bool {
        self.safe_points
            && self.context.is_some()
            && self.active_session.is_some()
            && (self.sim_safe_point_triggered || self.next_safe_point_due.is_some_and(|due| due <= now))
    }

    pub(super) fn can_dispatch_now(&mut self) -> bool {
        if !matches!(self.owner, Owner::Idle) || self.drains != 0 || self.exclusive_pending() {
            return false;
        }
        if self.pending_bootstrap.is_some() || self.safe_due(Instant::now()) {
            return true;
        }
        if !self.safe_points && self.awaiting_scene() {
            return self.pure_ready();
        }
        self.has_ready_sim_only_work()
    }

    pub(super) fn exclusive_pending(&self) -> bool {
        #[cfg(any(test, feature = "testing"))]
        if self.initial_publishes_in_flight != 0 {
            return true;
        }
        self.native_cleanups_in_flight != 0
    }
}
