//! Quiesce and revoke the appropriate resources for each kind of transition.
use super::*;

/// Keeps simulation dispatch suspended through the final device resource release.
#[must_use]
pub struct DeviceResetHold<'a> {
    executor: Option<&'a Executor>,
    generation: DeviceGeneration,
}

impl DeviceResetHold<'_> {
    pub fn generation(&self) -> DeviceGeneration {
        self.generation
    }
}

impl Drop for DeviceResetHold<'_> {
    fn drop(&mut self) {
        if let Some(executor) = self.executor {
            let mut m = executor.lock();
            m.drains -= 1;
            executor.sync_wake(&m);
            executor.worker.notify_all();
        }
    }
}

impl Mailbox {
    fn retire_events(&mut self, stop: bool) {
        let revoked = self.tickets.revoke_all_for_world_reset();
        if stop {
            self.retired_receipts = VecDeque::new();
        } else {
            for receipt in self.events.unread_receipts().chain(revoked.into_iter().map(|s| s.receipt)) {
                if self.retired_receipts.len() == MAX_OUTPUT_EVENTS {
                    self.retired_receipts.pop_front();
                }
                self.retired_receipts.push_back(receipt);
            }
        }
        self.events.revoke_and_release(self.ring.epoch());
    }

    /// The caller must drop the save after unlocking. Captured guards may reenter the executor.
    pub(super) fn reset_session_fields(&mut self) -> Option<crate::drawing::Autosave> {
        self.pending_bootstrap = None;
        self.active_session = None;
        self.safe_points = false;
        self.sim_safe_point_triggered = false;
        self.next_safe_point_due = None;
        self.next_place_due = None;
        self.pending_gui_head_order = None;
        self.pending_scene_sync = false;
        self.pending_completion = None;
        self.next_day_due = None;
        self.queued_reserved_events = 0;
        self.worker_wake = false;
        self.pending_native_pause_flush = false;
        self.unseen_by_main_poll = false;
        self.last_pure_attempt = None;
        self.due_time_step = None;
        self.due_paused_commands = None;
        self.player_paused = false;
        self.window_holds.clear();
        self.cleared_window_hold_through = 0;
        self.native_resumed_at_revision = None;
        self.pause_settled_through = None;
        self.in_flight_speed_tickets.clear();
        self.max_settled_speed_ticket = None;
        self.last_executed_pause_ticket = None;
        self.native_resumed_after_ticket = None;
        self.pending_save.take()
    }
}
impl Executor {
    /// Quiesces active simulation work and installs `(session, viewer)` for a
    /// new session, clearing stale session state, advancing [`WorldIncarnation`]
    /// and [`ViewerSerial`], and requiring a fresh publication before
    /// [`Self::acquire`] returns data. Returns `None` if already `Stopped`.
    pub fn install_world(&self, on_main: bool, session: SessionId, viewer: Viewer) -> Option<WorldContext> {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        m = self.quiesce_locked(m, on_main);
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        let dropped_save = self.replace_context(&mut m, session, viewer, Revision::new(0));
        let ctx = m.context.unwrap();
        self.sync_wake(&m);
        drop(m);
        drop(dropped_save);
        Some(ctx)
    }

    fn replace_context(&self, m: &mut Mailbox, session: SessionId, viewer: Viewer, revision: Revision) -> Option<crate::drawing::Autosave> {
        m.sim_transition_in_progress = false;
        self.sim_transition.store(false, Ordering::Release);
        m.incarnation = m.incarnation.next();
        m.viewer_serial = m.viewer_serial.next();
        self.clear_context_callbacks();
        let dropped_save = m.reset_session_fields();
        let worker_active = m.owner.busy();
        m.ring.revoke_all_and_release_storage(worker_active);
        m.demands.revoke_and_release();
        m.inputs.clear_and_release();
        m.retire_events(false);
        let ctx = WorldContext { session, incarnation: m.incarnation, viewer, viewer_serial: m.viewer_serial, revision };
        m.context = Some(ctx);
        dropped_save
    }

    // Bootstrap already owns the world. Waiting for Idle here would wait for this very task.
    pub(in crate::drawing) fn install_on_sim(&self, idler: usize, session_id: SessionId, viewer: Viewer, session: Session) -> Option<PureDemandTask> {
        let mut m = self.lock();
        let request = Bootstrap { idler, session_id };
        if m.pending_bootstrap != Some(request) || !matches!(&m.owner, Owner::Running(t) if t.kind == (RunningKind::Bootstrap { idler, session_id })) {
            return None;
        }
        let posts = std::mem::take(&mut m.deferred_native_posts);
        let dropped_save = self.replace_context(&mut m, session_id, viewer, Revision::new(1));
        m.active_session = Some(session);
        m.safe_points = true;
        m.sim_safe_point_triggered = true;
        let root = m.context.unwrap().root();
        let DemandSnapshot { generation, queries } = m.demands.snapshot_queries();
        let build = m.ring.checkout_build(root, generation);
        if build.is_none() {
            m.ring.remember_dirty_revision(root.revision);
        }
        let epoch = m.ring.epoch();
        let Owner::Running(task) = &mut m.owner else { unreachable!() };
        task.dispatched_epoch = epoch;
        task.checked_out_build = build.as_ref().map(CheckedOutBuildMeta::from);
        self.sync_wake(&m);
        self.destroy_posts(m, posts);
        drop(dropped_save);
        build.map(|build| PureDemandTask { build, queries })
    }

    /// Quiesces active simulation work and switches to `new_viewer`, bumping
    /// [`ViewerSerial`] even when switching back to an earlier country or mode,
    /// revoking readers, presses, hover pins, pending demands, and unposted
    /// ordered inputs while preserving already-`Posted` same-world ticket
    /// receipts and emitting `Settled(Revoked)` receipts for unposted tickets.
    pub fn switch_viewer(&self, on_main: bool, new_viewer: Viewer) -> Option<WorldContext> {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        m = self.quiesce_locked(m, on_main);
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        let ctx = self.change_viewer(&mut m, new_viewer)?;
        self.sync_wake(&m);
        self.worker.notify_all();
        drop(m);
        Some(ctx)
    }

    pub(super) fn clear_context_callbacks(&self) {
        if std::ptr::eq(self, &crate::drawing::WORLD_EXECUTOR) {
            crate::drawing::sim_loop::confirmation::reset();
            crate::drawing::panels::GuiInputs::clear();
        }
    }

    pub(super) fn change_viewer(&self, m: &mut Mailbox, new_viewer: Viewer) -> Option<WorldContext> {
        let mut ctx = m.context?;
        m.viewer_serial = m.viewer_serial.next();
        self.clear_context_callbacks();
        ctx.viewer = new_viewer;
        ctx.viewer_serial = m.viewer_serial;
        m.context = Some(ctx);
        m.pending_gui_head_order = None;
        m.last_pure_attempt = None;
        m.next_place_due = None;

        let worker_active = m.owner.busy();
        m.ring.revoke_all_and_release_storage(worker_active);
        m.demands.revoke_and_release();
        m.inputs.clear_and_release();
        // A revoked close may have been the only remaining owner of its release.
        // Holds belong to the old viewer, unlike the player's pause.
        m.window_holds.clear();
        m.cleared_window_hold_through = m.next_window_hold;
        m.pause_settled_through = None;
        m.last_executed_pause_ticket = None;
        m.native_resumed_after_ticket = None;
        m.events.discard_viewer_outputs(ctx.root());
        let revoked_receipts = m.tickets.revoke_unposted_for_viewer_switch();
        if !revoked_receipts.is_empty() {
            for settled in revoked_receipts {
                m.finish_speed(settled.receipt.ticket);
                m.events.push_settled(settled);
            }
            m.unseen_by_main_poll = true;
        }
        Some(ctx)
    }

    /// Quiesces active simulation work for a Direct3D 9 device `Reset`,
    /// advancing [`DeviceGeneration`] while preserving same-world undispatched
    /// work, pending saves, and unconsumed session completion receipts.
    pub fn device_reset(&self, on_main: bool) -> DeviceGeneration {
        self.begin_device_reset(on_main).generation()
    }

    // Preserve the device generation, ordered inputs and all outstanding publications.
    pub(in crate::drawing) fn suspend_dispatch(&self) -> DeviceResetHold<'_> {
        let m = self.begin_drain_locked(self.lock(), true);
        DeviceResetHold { executor: Some(self), generation: m.device_generation }
    }

    pub fn begin_device_reset(&self, on_main: bool) -> DeviceResetHold<'_> {
        let m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return DeviceResetHold { executor: None, generation: m.device_generation };
        }
        let mut m = self.begin_drain_locked(m, on_main);
        m.device_generation = m.device_generation.next();
        self.sync_wake(&m);
        DeviceResetHold { executor: Some(self), generation: m.device_generation }
    }

    /// Quiesces active simulation work and revokes all readers, presses,
    /// demands, tickets, completions, and storage for a world reset, advancing
    /// [`WorldIncarnation`].
    pub fn reset_world(&self, on_main: bool) -> WorldIncarnation {
        self.drain(on_main, true, false);
        self.world_incarnation()
    }

    /// Quiesces and revokes the outgoing world for an in-game load, advancing
    /// [`WorldIncarnation`], then installs `(new_session, viewer)`. Returns
    /// `None` if the executor has been stopped.
    pub fn load_world(&self, on_main: bool, new_session: SessionId, viewer: Viewer) -> Option<WorldContext> {
        self.drain(on_main, true, false);
        self.install_world(on_main, new_session, viewer)
    }

    /// Quiesces and revokes the outgoing world on idler replacement, advancing
    /// [`WorldIncarnation`].
    pub fn replace_idler(&self, on_main: bool) -> WorldIncarnation {
        self.drain(on_main, true, false);
        self.world_incarnation()
    }

    /// Permanently stops the executor on shutdown, revoking all state and
    /// waking the simulation thread to exit cleanly.
    pub fn shutdown(&self, on_main: bool) {
        self.drain(on_main, true, true);
    }

    fn begin_drain_locked<'a>(&'a self, mut m: MutexGuard<'a, Mailbox>, on_main: bool) -> MutexGuard<'a, Mailbox> {
        m.drains += 1;
        if on_main && m.handoffs.len() == 1 && m.main_requested() {
            let frame = m.handoffs.last_mut().unwrap();
            frame.cancelled = true;
            frame.done = true;
            let cancelled = frame.job.take();
            self.worker.notify_all();
            drop(m);
            drop(cancelled);
            m = self.lock();
        }
        self.sync_wake(&m);
        #[cfg(feature = "dev")]
        crate::drawing::display_test::cancel();
        loop {
            match &m.owner {
                // Re-entrant transition inside a main-thread `Normal` frame:
                // the background simulation thread is already idle, and `Owner::Normal`
                // MUST remain held until the enclosing `NormalLease` drops on frame exit
                // so simulation cannot start concurrently with inline fallback work.
                Owner::Normal(_) | Owner::MainHandoff { main_active: true, .. } if on_main && !m.exclusive_pending() => break,
                Owner::Idle | Owner::Stopped if !m.exclusive_pending() => break,
                _ if on_main => m = crate::window_input::wait_for_worker(&self.worker, m, || self.lock()),
                // Non-main callers must wait for `Owner::Normal` as well as simulation states.
                _ => m = self.wait(m),
            }
        }
        m
    }

    fn quiesce_locked<'a>(&'a self, m: MutexGuard<'a, Mailbox>, on_main: bool) -> MutexGuard<'a, Mailbox> {
        let mut m = self.begin_drain_locked(m, on_main);
        if !m.deferred_native_posts.is_empty() {
            let posts = std::mem::take(&mut m.deferred_native_posts);
            self.destroy_posts(m, posts);
            m = self.lock();
        }
        m.drains -= 1;
        self.sync_wake(&m);
        m
    }

    /// Quiesces any running simulation work and applies the requested lifecycle
    /// transition:
    /// - `reset_world = false, stop = false`: Direct3D 9 device `Reset` —
    ///   advances [`DeviceGeneration`] while preserving same-world pending work,
    ///   active main-thread [`NormalLease`] ownership, and session completion receipts;
    /// - `reset_world = true, stop = false`: world reset, in-game load, or idler
    ///   switch — advances [`WorldIncarnation`], revokes all readers, presses,
    ///   demands, tickets, and completions, and releases storage (while preserving
    ///   any enclosing main-thread [`NormalLease`] until its stack frame unwinds);
    /// - `stop = true`: shutdown — performs full revocation and enters `Stopped`.
    pub fn drain(&self, on_main: bool, reset_world: bool, stop: bool) {
        if !reset_world && !stop {
            self.device_reset(on_main);
            return;
        }
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return;
        }
        m = self.quiesce_locked(m, on_main);
        if matches!(m.owner, Owner::Stopped) {
            return;
        }
        m.sim_transition_in_progress = false;
        self.sim_transition.store(false, Ordering::Release);
        m.incarnation = m.incarnation.next();
        m.viewer_serial = m.viewer_serial.next();
        self.clear_context_callbacks();
        let dropped_save = m.reset_session_fields();
        m.context = None;
        let worker_active = m.owner.busy();
        m.ring.revoke_all_and_release_storage(worker_active);
        m.demands.revoke_and_release();
        m.inputs.clear_and_release();
        m.retire_events(stop);
        if stop {
            m.owner = Owner::Stopped;
        }
        self.sync_wake(&m);
        self.worker.notify_all();
        drop(m);
        drop(dropped_save);
    }
}

impl Executor {
    /// Immediately revokes the active world context, publications, demands, inputs,
    /// and tickets from inside an active simulation task without self-deadlocking
    /// on `Owner::Running`, while fencing main-thread unified GUI frames until the
    /// simulation task completes and Phase 2 drains on the OS main thread.
    pub(in crate::drawing) fn revoke_world_from_sim(&self) {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return;
        }
        m.sim_transition_in_progress = true;
        self.sim_transition.store(true, Ordering::Release);
        m.incarnation = m.incarnation.next();
        m.viewer_serial = m.viewer_serial.next();
        self.clear_context_callbacks();
        let posts = std::mem::take(&mut m.deferred_native_posts);
        let dropped_save = m.reset_session_fields();
        m.context = None;
        let worker_active = m.owner.busy();
        m.ring.revoke_all_and_release_storage(worker_active);
        m.demands.revoke_and_release();
        m.inputs.clear_and_release();
        m.retire_events(false);
        self.sync_wake(&m);
        self.worker.notify_all();
        self.destroy_posts(m, posts);
        drop(dropped_save);
    }

    pub(in crate::drawing) fn transition_session_on_sim(&self, session: SessionId, viewer: Viewer) {
        let mut m = self.lock();
        let Some(ctx) = m.context.as_mut() else { return };
        ctx.session = session;
        let ctx = self.change_viewer(&mut m, viewer).unwrap();
        let epoch = m.ring.epoch();
        if let Owner::Running(task) = &mut m.owner {
            task.dispatched_epoch = epoch;
        }
        m.ring.remember_dirty_revision(ctx.revision.max(Revision::new(1)));
        let posts = std::mem::take(&mut m.deferred_native_posts);
        self.sync_wake(&m);
        self.destroy_posts(m, posts);
    }
}
