//! Coordinate native pause, ordered inputs and sequenced window holds.
use super::*;

impl Mailbox {
    pub(super) fn is_paused(&self) -> bool {
        self.player_paused || !self.window_holds.is_empty()
    }

    pub(super) fn pause_snapshot(&self) -> PauseSnapshot {
        PauseSnapshot { player_paused: self.player_paused, native_window_holds: 0, ordered_window_holds: self.window_holds.len() as u32 }
    }

    // Refusals can settle ahead of a speed change already in the session.
    // Never let a publication acknowledge a ticket beyond the first gap.
    pub(super) fn apply_pause(&mut self, op: PauseInput, through_hold: WindowHoldId) {
        let was_paused = self.is_paused();
        match op {
            PauseInput::SetPlayerPaused(paused) => self.player_paused = paused,
            PauseInput::ReleaseWindowHold(hold) => self.window_holds.retain(|h| *h != hold),
            PauseInput::ResumeAll => {
                self.player_paused = false;
                self.cleared_window_hold_through = self.cleared_window_hold_through.max(through_hold.get());
                self.window_holds.retain(|h| *h > through_hold);
            }
        }
        if !was_paused {
            self.discard_paused_interval();
        }
    }

    pub(super) fn discard_paused_interval(&mut self) {
        if self.is_paused() {
            if let Some(due) = self.due_time_step.take().filter(|due| due.check_session) {
                self.arm_paused_commands(due.session, due.through_admission);
            }
        }
    }
}
impl Executor {
    pub(in crate::drawing) fn sync_native_player_paused(&self, player_paused: bool) {
        let mut m = self.lock();
        if m.drains != 0
            || matches!(m.owner, Owner::Stopped)
            || m.context.is_none()
            || m.inputs.has_pending_pause()
            || matches!(&m.owner, Owner::Running(task) if task.dispatched_items.iter().any(|i| i.pause_op.is_some()))
        {
            return;
        }
        if m.player_paused != player_paused {
            m.player_paused = player_paused;
            if player_paused {
                m.discard_paused_interval();
            }
            self.worker.notify_all();
        }
    }

    /// Reserves a sequenced [`WindowHoldId`] before GUI window construction when
    /// a window must pause play, distinct from player pause and speed commands.
    pub fn reserve_window_hold(&self) -> Option<WindowHoldId> {
        self.allocate_window_hold(None)
    }

    /// Reclaim an unsent release and reserve its successor without exposing
    /// an unpaused gap or reusing a number covered by a queued resume.
    pub fn replace_window_hold(&self, reclaimed: WindowHoldId) -> Option<WindowHoldId> {
        self.allocate_window_hold(Some(reclaimed))
    }

    fn allocate_window_hold(&self, reclaimed: Option<WindowHoldId>) -> Option<WindowHoldId> {
        let mut m = self.lock();
        if let Some(index) = reclaimed.and_then(|old| m.window_holds.iter().position(|h| *h == old)) {
            m.window_holds.swap_remove(index);
            self.holds_changed(&mut m);
        }
        m.context?;
        if m.drains != 0 || matches!(m.owner, Owner::Stopped) || m.window_holds.len() >= MAX_WINDOW_HOLDS {
            return None;
        }
        m.next_window_hold = m.next_window_hold.checked_add(1)?;
        let id = WindowHoldId::new(m.next_window_hold);
        m.window_holds.push(id);
        m.discard_paused_interval();
        self.holds_changed(&mut m);
        Some(id)
    }

    fn holds_changed(&self, m: &mut Mailbox) {
        if let Some(ctx) = m.context {
            m.last_pure_attempt = None;
            m.ring.remember_dirty_revision(ctx.revision);
            self.worker.notify_all();
        }
    }

    /// Cancel a hold when construction fails. Window closes use ordered release.
    pub fn release_window_hold(&self, hold: WindowHoldId) -> bool {
        let mut m = self.lock();
        let Some(index) = m.window_holds.iter().position(|h| *h == hold) else { return false };
        m.window_holds.swap_remove(index);
        self.holds_changed(&mut m);
        true
    }

    /// Apply once at the native input position, before any later input or capture.
    /// Hosts that only supply reports apply at settlement instead.
    pub(in crate::drawing) fn apply_dispatched_pause(&self, ticket: Ticket, apply_native: impl FnOnce(PauseInput) -> bool) -> bool {
        let mut m = self.lock();
        let task = match &mut *m {
            Mailbox { owner: Owner::Running(task), .. } => task,
            _ => return false,
        };
        let Some(item) = task.dispatched_items.iter_mut().find(|item| item.ticket == ticket) else { return false };
        let Some(op) = item.pause_op else { return false };
        if std::mem::replace(&mut item.pause_attempted, true) {
            return false;
        }
        let through_hold = item.through_hold;
        let incarnation = m.incarnation;
        if let PauseInput::ReleaseWindowHold(id) = op {
            if !m.window_holds.contains(&id) {
                return false;
            }
            m.apply_pause(op, through_hold);
            m.last_executed_pause_ticket = Some(ticket);
            return true;
        }
        // Native calls can reenter the mailbox. Keep the admission watermark.
        drop(m);
        if !apply_native(op) {
            return false;
        }
        let mut m = self.lock();
        if m.incarnation != incarnation {
            return false;
        }
        m.apply_pause(op, through_hold);
        m.last_executed_pause_ticket = Some(ticket);
        true
    }

    #[cfg(test)]
    pub(in crate::drawing) fn has_window_hold(&self, id: WindowHoldId) -> bool {
        self.lock().window_holds.contains(&id)
    }

    pub fn cleared_window_hold_watermark(&self) -> u64 {
        self.lock().cleared_window_hold_through
    }

    pub(in crate::drawing) fn resume_state(&self) -> ResumeState {
        let m = self.lock();
        ResumeState {
            cleared_through: m.cleared_window_hold_through,
            native_resumed_through: m.native_resumed_at_revision,
            native_resumed_after_ticket: m.native_resumed_after_ticket,
        }
    }

    pub(in crate::drawing) fn native_resume(&self) {
        let mut m = self.lock();
        m.cleared_window_hold_through = m.next_window_hold;
        m.player_paused = false;
        m.window_holds.clear();
        m.native_resumed_at_revision = m.context.map(|ctx| ctx.revision);
        m.native_resumed_after_ticket = m.last_executed_pause_ticket;
        if let Some(ctx) = &mut m.context {
            ctx.revision = ctx.revision.next();
            m.demands.mark_all_uncaptured();
            self.holds_changed(&mut m);
        }
    }

    pub fn pause_snapshot(&self) -> PauseSnapshot {
        self.lock().pause_snapshot()
    }
}
