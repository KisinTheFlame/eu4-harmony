//! Temporary main-thread ownership for native frames and viewer changes.
use super::*;

/// RAII lease representing explicit `Normal` main-thread world ownership.
///
/// While alive, `receive_simulation` blocks so simulation never
/// races main-thread exclusive work (including across re-entrant device resets
/// inside a `Normal` frame). Dropping the lease without handing off work
/// automatically releases `Owner::Normal` back to `Owner::Idle` under the
/// mailbox lock and wakes the simulation thread.
#[must_use = "hold NormalLease for the duration of the main-thread normal pass or hand it off"]
pub(in crate::drawing) struct NormalLease<'a> {
    executor: &'a Executor,
    id: u64,
    active: bool,
}

impl<'a> NormalLease<'a> {
    const fn new(executor: &'a Executor, id: u64) -> Self {
        Self { executor, id, active: true }
    }

    /// Explicitly releases `Normal` world ownership under the mailbox lock.
    pub fn release(self) {
        drop(self);
    }

    pub fn request_scene_sync(&self) {
        self.executor.request_scene_sync();
    }

    /// Hands off `Normal` ownership directly into a queued session command batch.
    ///
    /// On refusal (for example when an unconsumed session completion is still
    /// pending), returns `Err(self)` so the caller retains `Normal` ownership.
    pub fn handoff_commands(mut self, session: Session) -> Result<(), Self> {
        if self.executor.try_handoff_commands_id(self.id, session) {
            self.active = false;
            Ok(())
        } else {
            Err(self)
        }
    }

    pub(in crate::drawing) fn enqueue_autosave(&self, save: crate::drawing::Autosave) {
        if self.executor.enqueue_autosave(save).is_err() {
            eu4_harmony_core_base::log_once!("drawing: autosave already pending or executor stopped");
        }
    }

    /// Hands off `Normal` ownership directly into a queued autosave when
    /// `allow_dispatch` is true and the mailbox accepts it; otherwise runs
    /// `save()` inline outside the mailbox lock while `self` continues holding
    /// `Normal` ownership, returning `Err(self)` for normal exit release.
    pub fn handoff_autosave(mut self, save: crate::drawing::Autosave, allow_dispatch: bool) -> Result<(), Self> {
        if !allow_dispatch {
            save();
            return Err(self);
        }
        match self.executor.try_handoff_autosave_id(self.id, save) {
            Ok(()) => {
                self.active = false;
                Ok(())
            }
            Err(rejected) => {
                rejected();
                Err(self)
            }
        }
    }
}

impl fmt::Debug for NormalLease<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NormalLease").field("id", &self.id).field("active", &self.active).finish()
    }
}

impl Drop for NormalLease<'_> {
    fn drop(&mut self) {
        if self.active {
            self.executor.release_normal_id(self.id);
        }
    }
}

/// Frame access returned with an RAII [`NormalLease`] guard.
#[derive(Debug)]
pub(in crate::drawing) enum ExplicitAccess<'a> {
    Normal { lease: NormalLease<'a>, completion: Option<Session> },
    Display,
    Unavailable,
}

impl Executor {
    pub(in crate::drawing) fn has_pending_save(&self) -> bool {
        let m = self.lock();
        m.pending_save.is_some() || matches!(&m.owner, Owner::Queued(Work::Save(_)) | Owner::Running(RunningTask { kind: RunningKind::Save, .. }))
    }

    /// Enqueues one pending autosave outside `Queued`/`Running` and wakes the
    /// simulation thread once `Normal` ownership and ordered prefixes clear.
    pub fn enqueue_autosave(&self, save: crate::drawing::Autosave) -> Result<(), crate::drawing::Autosave> {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) || m.pending_save.is_some() {
            return Err(save);
        }
        m.pending_save = Some(save);
        self.sync_wake(&m);
        self.worker.notify_all();
        Ok(())
    }

    // =========================================================================
    // Explicit RAII ownership & full simulation dispatch protocol
    // =========================================================================

    #[cfg(any(test, feature = "testing"))]
    pub(in crate::drawing) fn acquire_normal(&self) -> ExplicitAccess<'_> {
        self.acquire_normal_if(true)
    }

    pub(in crate::drawing) fn acknowledge_published_scene(&self, root: PublicationRoot) -> bool {
        let mut m = self.lock();
        if m.drains != 0 || m.exclusive_pending() || !matches!(m.owner, Owner::Idle) || m.worker_wake || m.context.map(|c| c.root()) != Some(root) {
            return false;
        }
        m.pending_scene_sync = false;
        m.pending_completion = None;
        m.unseen_by_main_poll = false;
        self.sync_wake(&m);
        self.worker.notify_all();
        true
    }

    #[cfg(test)]
    pub(in crate::drawing) fn idle_session_needs_normal_sync(&self, current_idler: usize) -> bool {
        let m = self.lock();
        if !matches!(m.owner, Owner::Idle) || m.drains != 0 || m.exclusive_pending() {
            return false;
        }
        current_idler == 0 || m.worker_wake || m.active_session.is_none() || m.context.is_none()
    }

    #[cfg(test)]
    // Native pause queries may reenter the mailbox while we own the world.
    pub(in crate::drawing) fn idle_session_needs_sync(&self, check: impl FnOnce(Session, WorldContext) -> bool) -> bool {
        let mut m = self.lock();
        if !matches!(m.owner, Owner::Idle) || m.drains != 0 || m.exclusive_pending() {
            return false;
        }
        let Some((session, context)) = m.active_session.zip(m.context) else { return true };
        if m.awaiting_scene() || m.worker_wake {
            return true;
        }
        if m.has_ready_sim_only_work() {
            return false;
        }
        let id = m.issue();
        m.owner = Owner::Normal(id);
        self.sync_wake(&m);
        let lease = NormalLease::new(self, id);
        drop(m);
        let needs = check(session, context);
        drop(lease);
        needs
    }

    #[cfg(any(test, feature = "testing"))]
    pub(in crate::drawing) fn acquire_normal_if(&self, needs_normal: bool) -> ExplicitAccess<'_> {
        self.acquire_normal_with(needs_normal, false)
    }

    pub(in crate::drawing) fn acquire_normal_with(&self, needs_normal: bool, main_priority: bool) -> ExplicitAccess<'_> {
        let mut m = self.lock();
        if m.drains != 0 || m.exclusive_pending() {
            return ExplicitAccess::Unavailable;
        }
        match m.owner {
            Owner::Idle => {
                if !needs_normal && !main_priority && (m.safe_points || m.pending_bootstrap.is_some()) {
                    if m.can_dispatch_now() {
                        self.worker.notify_all();
                    }
                    return ExplicitAccess::Display;
                }
                if !main_priority && (m.safe_due(Instant::now()) || (m.safe_points && m.awaiting_dirty_capture() && m.ring.can_reserve_build())) {
                    self.worker.notify_all();
                    return ExplicitAccess::Display;
                }
                let must_sync = m.awaiting_scene() || m.worker_wake;
                if !main_priority && !must_sync && m.has_ready_sim_only_work() {
                    m.unseen_by_main_poll = false;
                    self.worker.notify_all();
                    return ExplicitAccess::Display;
                }
                if !must_sync && !needs_normal {
                    m.unseen_by_main_poll = false;
                    self.sync_wake(&m);
                    return ExplicitAccess::Display;
                }
                let id = m.issue();
                m.owner = Owner::Normal(id);
                let completion = m.pending_completion.take();
                m.pending_scene_sync = false;
                m.worker_wake = false;
                m.unseen_by_main_poll = false;
                self.sync_wake(&m);
                ExplicitAccess::Normal { lease: NormalLease::new(self, id), completion }
            }
            Owner::Queued(_) | Owner::Running(_) | Owner::MainHandoff { .. } => {
                m.unseen_by_main_poll = false;
                ExplicitAccess::Display
            }
            Owner::Normal(_) | Owner::Stopped => ExplicitAccess::Unavailable,
        }
    }

    fn release_normal_id(&self, lease_id: u64) {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Normal(current) if current == lease_id) {
            m.owner = Owner::Idle;
            self.sync_wake(&m);
            self.worker.notify_all();
        }
    }

    fn try_handoff_commands_id(&self, lease_id: u64, session: Session) -> bool {
        let mut m = self.lock();
        if m.drains != 0
            || m.exclusive_pending()
            || m.has_ordered_work()
            || m.due_time_step.is_some()
            || m.due_paused_commands.is_some()
            || m.awaiting_scene()
            || !matches!(m.owner, Owner::Normal(current) if current == lease_id)
            || !m.events.reserve_in_flight(MAX_TASK_WRITEBACKS)
        {
            return false;
        }
        m.queued_reserved_events = MAX_TASK_WRITEBACKS;
        m.worker_wake = false;
        m.pending_scene_sync = false;
        m.owner = Owner::Queued(Work::Commands(session));
        self.sync_wake(&m);
        self.worker.notify_all();
        true
    }

    fn try_handoff_autosave_id(&self, lease_id: u64, save: crate::drawing::Autosave) -> Result<(), crate::drawing::Autosave> {
        let mut m = self.lock();
        if m.drains != 0
            || m.exclusive_pending()
            || m.has_ordered_work()
            || m.awaiting_scene()
            || !matches!(m.owner, Owner::Normal(current) if current == lease_id)
        {
            return Err(save);
        }
        m.worker_wake = false;
        m.pending_scene_sync = false;
        m.owner = Owner::Queued(Work::Save(save));
        self.sync_wake(&m);
        self.worker.notify_all();
        Ok(())
    }

    pub(in crate::drawing) fn active_normal_lease_id(&self) -> Option<u64> {
        let m = self.lock();
        match m.owner {
            Owner::Normal(id) if m.drains == 0 => Some(id),
            _ => None,
        }
    }

    /// A main-thread setter can also run between frames. Preserve any session
    /// receipt for the frame that will actually consume it. During a capture
    /// or prefix the enclosing task checks the viewer before publication.
    pub(in crate::drawing) fn with_viewer_access(&self, f: impl FnOnce()) {
        let mut m = self.lock();
        if m.drains != 0 || m.context.is_none() || m.exclusive_pending() {
            return;
        }
        let lease = match m.owner {
            Owner::Normal(_) => None,
            Owner::Idle => {
                let id = m.issue();
                m.owner = Owner::Normal(id);
                self.sync_wake(&m);
                Some(NormalLease::new(self, id))
            }
            _ => return,
        };
        drop(m);
        f();
        drop(lease);
    }

    /// Initial page construction can precede the first single-player frame.
    #[cfg(test)]
    pub fn main_owns(&self) -> bool {
        let m = self.lock();
        m.drains == 0
            && (matches!(m.owner, Owner::Normal(_))
                || (m.context.is_none() && matches!(m.owner, Owner::Idle) && m.pending_completion.is_none() && m.pending_save.is_none()))
    }
}
