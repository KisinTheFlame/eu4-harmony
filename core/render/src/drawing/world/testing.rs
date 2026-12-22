//! Synchronous test captures and helpers for interface tests outside the render crate.
use super::*;

/// Failure when attempting a synchronous initial or exclusive publication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishError {
    Revoked,
    NoSlotAvailable,
    Capacity(CapacityError),
    InvalidDemand(DemandWriteError),
}

impl From<DemandWriteError> for PublishError {
    fn from(error: DemandWriteError) -> Self {
        match error {
            DemandWriteError::Capacity(err) => Self::Capacity(err),
            other => Self::InvalidDemand(other),
        }
    }
}

/// Keeps lifecycle transitions out of the unlocked population phase, including
/// while unwinding a failed population closure.
struct InitialPublish<'a> {
    executor: &'a Executor,
    pending: Option<CheckedOutBuildMeta>,
}

impl InitialPublish<'_> {
    fn finish(&mut self, m: &mut Mailbox) {
        self.pending = None;
        m.initial_publishes_in_flight -= 1;
        self.executor.sync_wake(m);
        self.executor.worker.notify_all();
    }
}

impl Drop for InitialPublish<'_> {
    fn drop(&mut self) {
        if let Some(meta) = self.pending {
            let mut m = self.executor.lock();
            m.ring.abort_missing_build(meta.slot, meta.epoch, meta.sequence);
            self.finish(&mut m);
        }
    }
}

impl Executor {
    pub(in crate::drawing) fn test_sync_scene(&self) {
        if self.lock().pending_scene_sync {
            assert!(matches!(self.acquire_normal_if(false), ExplicitAccess::Normal { completion: None, .. }));
        }
    }

    /// Builds and commits a publication synchronously under exclusive world
    /// ownership, for example just after setting the world and viewer.
    /// Lifecycle transitions wait for population, so the closure must not
    /// initiate a transition on this executor.
    pub fn publish_initial(
        &self,
        revision: Revision,
        populate: impl FnOnce(&mut PublicationBuilder<'_>) -> Result<(), DemandWriteError>,
    ) -> Result<PublicationRoot, PublishError> {
        let mut checked_out = {
            let mut m = self.lock();
            if m.drains != 0 || m.native_cleanups_in_flight != 0 || matches!(m.owner, Owner::Stopped) {
                return Err(PublishError::Revoked);
            }
            let Some(ctx) = &mut m.context else {
                return Err(PublishError::Revoked);
            };
            if revision > ctx.revision {
                ctx.revision = revision;
            }
            let root = ctx.root();
            let demand_gen = m.demands.generation();
            let Some(slot) = (!m.owner.busy()).then(|| m.ring.checkout_build(root, demand_gen)).flatten() else {
                m.ring.remember_dirty_revision(root.revision);
                m.demands.mark_all_uncaptured();
                return Err(PublishError::NoSlotAvailable);
            };
            m.initial_publishes_in_flight += 1;
            self.sync_wake(&m);
            slot
        };

        let mut guard = InitialPublish { executor: self, pending: Some(CheckedOutBuildMeta::from(&checked_out)) };
        let result = crate::drawing::sim_loop::populate_build(&mut checked_out, populate);
        let population_failed = result.is_err();
        let mut m = self.lock();
        let root = checked_out.root();
        let demand_gen = checked_out.demand_generation;
        checked_out.buffer.stamp_time(m.window_holds.len(), m.pause_settled_through, m.speed_settled_through());
        let result = if let Err(err) = result {
            m.ring.cancel_build(checked_out);
            Err(err.into())
        } else if let Some(published) = m.ring.commit_build(checked_out, Vec::new()) {
            m.demands.note_published(demand_gen, &published);
            if !matches!(m.owner, Owner::Normal(_)) {
                m.unseen_by_main_poll = true;
            }
            Ok(root)
        } else {
            Err(PublishError::Revoked)
        };
        // Retry failed reads, but never reintroduce a revoked revision.
        if population_failed {
            m.ring.remember_dirty_revision(root.revision);
            m.demands.mark_all_uncaptured();
        }
        guard.finish(&mut m);
        result
    }

    #[cfg(feature = "testing")]
    pub fn test_native_frame(&self) -> impl Drop + '_ {
        let ExplicitAccess::Normal { lease, .. } = self.acquire_normal() else { panic!("expected native frame") };
        lease
    }

    #[cfg(feature = "testing")]
    pub fn test_take_inputs(&self) -> Vec<DispatchedInput> {
        let dispatch = self.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!("expected ordered inputs") };
        self.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
        batch.inputs
    }

    #[cfg(feature = "testing")]
    pub fn test_post_command(&self) -> DispatchedInput {
        let dispatch = self.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(mut batch) = dispatch.work else { panic!("expected a command") };
        assert_eq!(batch.inputs.len(), 1);
        let item = batch.inputs.pop().unwrap();
        let report = OrderedInputReport::CommandPosted { ticket: item.ticket, postponements: 0, settled: Some(TicketOutcome::Executed) };
        self.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], ..Default::default() });
        item
    }

    #[cfg(feature = "testing")]
    pub fn test_resolve_demand(&self, answer: crate::drawing::publication::ResolvedDemand) {
        let dispatch = self.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected a pure read") };
        assert_eq!(task.queries.len(), 1);
        task.build.builder().insert_demand(task.queries.pop().unwrap(), answer).unwrap();
        self.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        // A preceding test command can leave its revision uncaptured. Model
        // the normal frame before the next scripted control is pressed.
        self.test_sync_scene();
    }
}
