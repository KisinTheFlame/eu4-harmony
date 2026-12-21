//! Simulation-to-interface publication bus and explicit-ownership simulation
//! executor.
//!
//! One mailbox lock coordinates:
//! - RAII [`NormalLease`] main-thread world ownership and independent session receipts,
//! - the three-slot immutable [`Publication`] ring with hover root pinning and
//!   pure-read demand coalescing;
//! - bounded FIFO ordered input admission, per-ticket permanent terminal-receipt
//!   reservation, and acknowledged FIFO output events;
//! - pre-dispatch output and root-slot reservation so running tasks never wait
//!   on GUI consumption and `drain` never deadlocks;
//! - the Win32 manual-reset `wake` event kept unsignaled whenever simulation or
//!   main-thread exclusive ownership is active, signaled while idle with
//!   unconsumed outputs/completions, and reset once consumed.

use super::publication::demand::{handle_demand_request, DemandEvaluation, DemandHandle, DemandSnapshot, DemandTable};
use super::publication::queues::{Admission, DispatchedInput, DispatchedPrefix, EventAck, EventBatch, OrderedInputQueue, OutputEventQueue, TicketLedger};
use super::publication::ring::{AcquiredSlot, CheckedOutBuild, LeaseOwner, PinnedHoverItem, PublicationLease, PublicationRing, SlotIndex};
use super::publication::{
    BindingEpoch, BindingLifetime, CapacityError, DemandError, DemandKey, DemandOutcome, DemandRequest, DemandWriteError, DeviceGeneration, GameSpeedStep,
    HoverRouteOutcome, HoverTargetId, InputPayload, InputSerial, IntentSerial, OrderedInput, PauseInput, PauseSnapshot, PressStamp, PublicationBuilder,
    PublicationEvent, PublicationRoot, PublicationSeq, Revision, SessionId, SimulationWriteback, SubmitRefusal, Ticket, TicketOutcome, TicketStatus, Viewer,
    ViewerSerial, WindowHoldId, WorldContext, WorldIncarnation, MAX_TASK_WRITEBACKS, MAX_WINDOW_HOLDS,
};
use std::collections::{BTreeSet, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

#[cfg(test)]
mod tests;

/// Native single-player world and session addresses for an active batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pub world: usize,
    pub session: usize,
}

/// RAII lease representing explicit `Normal` main-thread world ownership.
///
/// While alive, `receive_simulation` blocks so simulation never
/// races main-thread exclusive work (including across re-entrant device resets
/// inside a `Normal` frame). Dropping the lease without handing off work
/// automatically releases `Owner::Normal` back to `Owner::Idle` under the
/// mailbox lock and wakes the simulation thread.
#[must_use = "hold NormalLease for the duration of the main-thread normal pass or hand it off"]
pub struct NormalLease<'a> {
    executor: &'a Executor,
    id: u64,
    active: bool,
}

impl<'a> NormalLease<'a> {
    const fn new(executor: &'a Executor, id: u64) -> Self {
        Self { executor, id, active: true }
    }

    pub const fn id(&self) -> u64 {
        self.id
    }

    /// Explicitly releases `Normal` world ownership under the mailbox lock.
    pub fn release(self) {
        drop(self);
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

    pub(super) fn enqueue_autosave(&self, save: super::Autosave) {
        if self.executor.enqueue_autosave(save).is_err() {
            eu4_harmony_core_base::log_once!("drawing: autosave already pending or executor stopped");
        }
    }

    /// Hands off `Normal` ownership directly into a queued autosave when
    /// `allow_dispatch` is true and the mailbox accepts it; otherwise runs
    /// `save()` inline outside the mailbox lock while `self` continues holding
    /// `Normal` ownership, returning `Err(self)` for normal exit release.
    pub fn handoff_autosave(mut self, save: super::Autosave, allow_dispatch: bool) -> Result<(), Self> {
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
pub enum ExplicitAccess<'a> {
    Normal { lease: NormalLease<'a>, completion: Option<Session> },
    Display,
    Unavailable,
}

enum Work {
    Commands(Session),
    Save(super::Autosave),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunningKind {
    PureDemand,
    OrderedInputs,
    Save,
    TimeStep,
    Commands,
}

/// Token identifying one in-flight simulation dispatch from [`Executor::receive_simulation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskToken {
    number: u64,
    kind: RunningKind,
}

/// Pure-read evaluation task dispatched without advancing time, transferring
/// native commands, or manufacturing a session completion.
pub struct PureDemandTask {
    pub build: CheckedOutBuild,
    pub queries: Vec<DemandKey>,
}

const MAX_DEFERRED_NATIVE_POSTS: usize = 256;

pub(super) struct DeferredNativePost {
    pub admission_order: u64,
    pub cmd: eu4_harmony_core_world::commands::OwnedNativeCommand,
}

/// A live hover requires a build. Native posts need no tickets or output slots.
pub struct OrderedBatchTask {
    pub inputs: Vec<DispatchedInput>,
    pub(super) deferred_native_posts: VecDeque<DeferredNativePost>,
    pub demands: Vec<DemandKey>,
    pub root: PublicationRoot,
    pub build: Option<CheckedOutBuild>,
    pub max_writebacks: usize,
}

/// A due step runs even while hover pickup prevents publication.
pub struct TimeStepTask {
    pub seconds: f32,
    pub check_session: bool,
    pub session: Session,
    pub demands: Vec<DemandKey>,
    pub build: Option<CheckedOutBuild>,
    pub max_writebacks: usize,
}

/// Handed-off native session command batch task.
pub struct CommandsTask {
    pub deferred_from_ordered: bool,
    pub session: Session,
    pub demands: Vec<DemandKey>,
    pub build: Option<CheckedOutBuild>,
    pub max_writebacks: usize,
}

/// Full simulation work variants returned by [`Executor::receive_simulation`].
pub enum SimulationWork {
    PureDemand(PureDemandTask),
    OrderedInputs(OrderedBatchTask),
    Save(super::Autosave),
    TimeStep(TimeStepTask),
    Commands(CommandsTask),
}

/// One dispatched simulation task and its matching [`TaskToken`].
pub struct SimulationDispatch {
    pub token: TaskToken,
    pub work: SimulationWork,
}

/// Per-input execution report returned by the simulation thread inside
/// [`SimulationCompletion`].
pub enum OrderedInputReport {
    /// Command pushed into the native local handler queue (settled later via
    /// [`PostedTicketUpdate`] / [`Executor::settle_posted_ticket`] or immediately
    /// within the same batch).
    CommandPosted { ticket: Ticket, postponements: u32, settled: Option<TicketOutcome> },
    /// A confirmation may already have posted cancellation commands before asking about transport.
    MovementPrompt { ticket: Ticket, writeback: SimulationWriteback, posted: bool },
    /// Command or ordered input refused before native push.
    RefusedBeforePost { ticket: Ticket, outcome: TicketOutcome },
    /// Non-command input (economy preview, pause control) or immediate command
    /// settled directly.
    Settled { ticket: Ticket, outcome: TicketOutcome },
    /// Side-effecting ordered hover script evaluated in native order.
    HoverEvaluated { ticket: Ticket, target: HoverTargetId, intent: IntentSerial, binding: BindingLifetime, outcome: HoverRouteOutcome },
}

/// Asynchronous lifecycle update for a previously `Posted` command ticket
/// observed during a later `TimeStep` or `Commands` batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostedTicketUpdate {
    Postponed { ticket: Ticket, count: u32 },
    Settled { ticket: Ticket, outcome: TicketOutcome, settled_speed: Option<GameSpeedStep> },
}

/// Completion payload handed to [`Executor::complete_simulation`].
#[derive(Default)]
pub struct SimulationCompletion {
    pub ran_session: bool,
    pub switched_viewer: Option<Viewer>,
    pub build: Option<CheckedOutBuild>,
    pub advanced_revision: Option<Revision>,
    pub input_reports: Vec<OrderedInputReport>,
    pub posted_updates: Vec<PostedTicketUpdate>,
    pub writebacks: Vec<SimulationWriteback>,
}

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

/// Bounded slot and queue occupancy across the publication bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusMetrics {
    pub refused_full_inputs: u64,
    pub occupied_publication_slots: usize,
    pub pickup_pinned: bool,
    pub tracked_demands: usize,
    pub pending_ordered_inputs: usize,
    pub unread_events: usize,
    pub occupied_event_slots: usize,
    pub event_variable_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DispatchedHoverMeta {
    target: HoverTargetId,
    intent: IntentSerial,
    binding: BindingLifetime,
}

#[derive(Clone, Copy, Debug)]
struct DispatchedItemMeta {
    ticket: Ticket,
    serial: InputSerial,
    pause_op: Option<PauseInput>,
    pause_attempted: bool,
    through_hold: WindowHoldId,
    is_command: bool,
    hover: Option<DispatchedHoverMeta>,
    hover_obsolete_at_dispatch: bool,
}

impl DispatchedItemMeta {
    fn accepts(&self, report: &OrderedInputReport) -> bool {
        match *report {
            OrderedInputReport::MovementPrompt { ticket, ref writeback, .. } => {
                use super::publication::WritebackKind;
                self.is_command
                    && ticket == self.ticket
                    && match writeback.kind {
                        WritebackKind::MissionCancelPrompt(_) => true,
                        WritebackKind::AutoTransportPrompt { ticket: original, .. } => original == ticket,
                        _ => false,
                    }
            }
            OrderedInputReport::CommandPosted { ticket, .. } => self.ticket == ticket && self.is_command,
            OrderedInputReport::RefusedBeforePost { ticket, .. } | OrderedInputReport::Settled { ticket, .. } => self.ticket == ticket,
            OrderedInputReport::HoverEvaluated { ticket, target, intent, binding, .. } => {
                self.ticket == ticket && self.hover == Some(DispatchedHoverMeta { target, intent, binding })
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct CheckedOutBuildMeta {
    slot: SlotIndex,
    epoch: BindingEpoch,
    sequence: PublicationSeq,
    root: PublicationRoot,
    demand_generation: u64,
}

impl From<&CheckedOutBuild> for CheckedOutBuildMeta {
    fn from(build: &CheckedOutBuild) -> Self {
        Self { slot: build.slot, epoch: build.epoch, sequence: build.sequence(), root: build.root(), demand_generation: build.demand_generation }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PureAttempt {
    epoch: BindingEpoch,
    root: PublicationRoot,
    generation: u64,
}

#[derive(Clone, Debug)]
struct RunningTask {
    dispatched_epoch: BindingEpoch,
    number: u64,
    kind: RunningKind,
    session: Option<Session>,
    reserved_in_flight_events: usize,
    checked_out_build: Option<CheckedOutBuildMeta>,
    dispatched_items: Vec<DispatchedItemMeta>,
}

enum Owner {
    Idle,
    Normal(u64),
    Queued(Work),
    Running(RunningTask),
    Stopped,
}

impl Owner {
    fn busy(&self) -> bool {
        matches!(self, Self::Queued(_) | Self::Running(_))
    }
}

struct DuePausedCommands {
    session: Session,
    through_admission: u64,
}

struct DueTimeStep {
    through_admission: u64,
    session: Session,
    seconds: f32,
    check_session: bool,
}

// Read both boundaries under the same lock so an old hold cannot survive
// alongside a newly observed native resume.
pub(super) struct ResumeState {
    pub cleared_through: u64,
    pub native_resumed_through: Option<Revision>,
    pub native_resumed_after_ticket: Option<Ticket>,
}

struct Mailbox {
    refused_full_inputs: u64,
    next_admission_order: u64,
    native_cleanups_in_flight: usize,
    due_paused_commands: Option<DuePausedCommands>,
    owner: Owner,
    pending_completion: Option<Session>,
    queued_reserved_events: usize,
    worker_wake: bool,
    unseen_by_main_poll: bool,
    next: u64,
    drains: usize,
    initial_publishes_in_flight: usize,
    last_pure_attempt: Option<PureAttempt>,
    deferred_native_posts: VecDeque<DeferredNativePost>,
    next_day_due: Option<Instant>,

    context: Option<WorldContext>,
    incarnation: WorldIncarnation,
    viewer_serial: ViewerSerial,
    device_generation: DeviceGeneration,

    player_paused: bool,
    next_window_hold: u64,
    cleared_window_hold_through: u64,
    native_resumed_at_revision: Option<Revision>,
    pause_settled_through: Option<Ticket>,
    in_flight_speed_tickets: BTreeSet<Ticket>,
    max_settled_speed_ticket: Option<Ticket>,
    last_executed_pause_ticket: Option<Ticket>,
    native_resumed_after_ticket: Option<Ticket>,
    window_holds: Vec<WindowHoldId>,
    due_time_step: Option<DueTimeStep>,
    pending_save: Option<super::Autosave>,

    ring: PublicationRing,
    demands: DemandTable,
    inputs: OrderedInputQueue,
    #[cfg(any(feature = "dev", test))]
    hold_inputs_file: Option<std::path::PathBuf>,
    tickets: TicketLedger,
    events: OutputEventQueue,
}

impl Mailbox {
    const fn new() -> Self {
        Self {
            owner: Owner::Idle,
            next_admission_order: 0,
            refused_full_inputs: 0,
            native_cleanups_in_flight: 0,
            due_paused_commands: None,
            pending_completion: None,
            queued_reserved_events: 0,
            worker_wake: false,
            unseen_by_main_poll: false,
            next: 0,
            drains: 0,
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

    fn issue(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1);
        if self.next == 0 {
            self.next = 1;
        }
        self.next
    }

    fn is_paused(&self) -> bool {
        self.player_paused || !self.window_holds.is_empty()
    }

    fn pause_snapshot(&self) -> PauseSnapshot {
        PauseSnapshot { player_paused: self.player_paused, native_window_holds: 0, ordered_window_holds: self.window_holds.len() as u32 }
    }

    // Refusals can settle ahead of a speed change already in the session.
    // Never let a publication acknowledge a ticket beyond the first gap.
    fn speed_settled_through(&self) -> Option<Ticket> {
        let max = self.max_settled_speed_ticket?;
        match self.in_flight_speed_tickets.first() {
            Some(first) if *first <= max => (first.get() > 1).then(|| Ticket::new(first.get() - 1)),
            _ => Some(max),
        }
    }

    fn finish_speed(&mut self, ticket: Ticket) {
        if self.in_flight_speed_tickets.remove(&ticket) {
            self.max_settled_speed_ticket = self.max_settled_speed_ticket.max(Some(ticket));
        }
    }

    fn settle_command(&mut self, ticket: Ticket, outcome: TicketOutcome, speed: Option<GameSpeedStep>) -> Option<super::publication::queues::SettledTicket> {
        let executed = matches!(outcome, TicketOutcome::Executed | TicketOutcome::ExecutedDisplayDropped);
        let revision = self.context.filter(|_| executed).map(|ctx| ctx.revision);
        let settled = self.tickets.settle_posted(ticket, outcome, revision, speed.filter(|_| executed))?;
        self.finish_speed(ticket);
        Some(settled)
    }

    fn apply_pause(&mut self, op: PauseInput, through_hold: WindowHoldId) {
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

    fn discard_paused_interval(&mut self) {
        if self.is_paused() {
            if let Some(due) = self.due_time_step.take().filter(|due| due.check_session) {
                self.arm_paused_commands(due.session, due.through_admission);
            }
        }
    }

    /// Wake only when the main thread can act on a completed task.
    fn should_signal_wake(&self) -> bool {
        self.drains == 0
            && self.initial_publishes_in_flight == 0
            && self.native_cleanups_in_flight == 0
            && matches!(self.owner, Owner::Idle)
            && (self.pending_completion.is_some() || self.ring.publication_ready() || self.events.has_unread() || self.worker_wake)
    }

    /// A failed or incomplete capture must leave room for the next time step.
    /// Both the wait predicate and dispatch use the same target and retry rule.
    fn pending_pure_root(&self) -> Option<PublicationRoot> {
        let mut root = self.context?.root();
        if let Some(dirty) = self.ring.dirty_revision() {
            root.revision = root.revision.max(dirty);
        } else if !self.demands.is_dirty() {
            return None;
        }
        let attempt = PureAttempt { epoch: self.ring.epoch(), root, generation: self.demands.generation() };
        (self.last_pure_attempt != Some(attempt)).then_some(root)
    }

    fn is_active_context_publication_current_or_pending(&self) -> bool {
        self.context.is_some_and(|ctx| {
            (self.ring.dirty_revision().is_none() && !self.demands.is_dirty() && self.ring.has_publication(&ctx))
                || matches!(&self.owner, Owner::Running(task) if task.checked_out_build.is_some())
                || self.pending_completion.is_some()
                || self.pending_pure_root().is_some()
        })
    }

    #[inline]
    fn inputs_held(&self) -> bool {
        #[cfg(any(feature = "dev", test))]
        {
            self.hold_inputs_file.as_ref().is_some_and(|p| p.is_file())
        }
        #[cfg(not(any(feature = "dev", test)))]
        {
            false
        }
    }

    fn has_in_flight_ordered_prefix(&self) -> bool {
        matches!(&self.owner, Owner::Running(task) if task.kind == RunningKind::OrderedInputs)
    }

    fn has_ordered_work(&self) -> bool {
        !self.inputs.is_empty() || !self.deferred_native_posts.is_empty()
    }

    fn arm_paused_commands(&mut self, session: Session, through_admission: u64) {
        if self.due_paused_commands.as_ref().is_none_or(|due| due.session != session || due.through_admission > through_admission) {
            self.due_paused_commands = Some(DuePausedCommands { session, through_admission });
        }
    }

    // Coalescing later frames must never extend the prefix ahead of a due session.
    fn ordered_cutoff(&self) -> u64 {
        let step = self.due_time_step.as_ref().filter(|_| !self.is_paused()).map(|due| due.through_admission);
        let paused = self.due_paused_commands.as_ref().map(|due| due.through_admission);
        step.into_iter().chain(paused).min().unwrap_or(u64::MAX)
    }

    fn has_ordered_prefix(&self) -> bool {
        let cutoff = self.ordered_cutoff();
        self.inputs.head_admission_order().is_some_and(|head| head <= cutoff)
            || self.deferred_native_posts.front().is_some_and(|post| post.admission_order <= cutoff)
    }

    fn native_post_first(&self) -> bool {
        self.deferred_native_posts.front().is_some_and(|post| self.inputs.head_admission_order().is_none_or(|head| post.admission_order < head))
    }

    fn ordered_head_ready(&mut self) -> bool {
        self.has_ordered_prefix()
            && !self.inputs_held()
            && self.context.is_some()
            && (self.native_post_first()
                || self.inputs.head_requirements().is_some_and(|head| {
                    head.extra_events.saturating_add(MAX_TASK_WRITEBACKS) <= self.events.available_slots()
                        && (!head.needs_unpinned_pickup || (self.ring.can_reserve_build() && !self.ring.is_pickup_pinned()))
                }))
    }

    // A blocked prefix allows pure reads while holding back saves and days.
    fn has_ready_sim_only_work(&mut self) -> bool {
        if self.drains != 0
            || self.initial_publishes_in_flight != 0
            || self.native_cleanups_in_flight != 0
            || !matches!(self.owner, Owner::Idle)
            || self.pending_completion.is_some()
        {
            return false;
        }
        self.ordered_head_ready()
            || (!self.has_ordered_prefix() && (self.pending_save.is_some() || self.due_session_ready()))
            || (self.pending_pure_root().is_some() && self.ring.can_reserve_build())
    }

    fn due_session_ready(&self) -> bool {
        ((!self.is_paused() && self.due_time_step.is_some()) || self.due_paused_commands.is_some())
            && self.context.is_some()
            && self.events.available_slots() >= MAX_TASK_WRITEBACKS
    }

    fn can_dispatch_now(&mut self) -> bool {
        if matches!(self.owner, Owner::Queued(_)) {
            return true;
        }
        if !matches!(self.owner, Owner::Idle) || self.drains != 0 || self.initial_publishes_in_flight != 0 || self.native_cleanups_in_flight != 0 {
            return false;
        }
        // Pure reads can run while a session receipt awaits pickup.
        if self.pending_completion.is_some() {
            return self.pending_pure_root().is_some() && self.ring.can_reserve_build();
        }
        self.has_ready_sim_only_work()
    }

    /// The caller must drop the save after unlocking. Captured guards may reenter the executor.
    fn reset_session_fields(&mut self) -> Option<super::Autosave> {
        self.pending_completion = None;
        self.next_day_due = None;
        self.queued_reserved_events = 0;
        self.worker_wake = false;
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

/// Coordinates world ownership, immutable publications, ordered inputs,
/// and FIFO notifications across the process.
pub struct Executor {
    mailbox: Mutex<Mailbox>,
    worker: Condvar,
    wake: OnceLock<isize>,
    next_binding: AtomicU64,
    next_serial: AtomicU64,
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

struct NativeCleanupGuard<'a>(&'a Executor);

impl Drop for NativeCleanupGuard<'_> {
    fn drop(&mut self) {
        let mut m = self.0.lock();
        m.native_cleanups_in_flight -= 1;
        self.0.sync_wake(&m);
        self.0.worker.notify_all();
    }
}

impl Default for Executor {
    fn default() -> Self {
        Self::new()
    }
}

impl Executor {
    pub const fn new() -> Self {
        Self {
            mailbox: Mutex::new(Mailbox::new()),
            worker: Condvar::new(),
            wake: OnceLock::new(),
            next_binding: AtomicU64::new(0),
            next_serial: AtomicU64::new(1),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Mailbox> {
        self.mailbox.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(&self, mailbox: MutexGuard<'a, Mailbox>) -> MutexGuard<'a, Mailbox> {
        self.worker.wait(mailbox).unwrap_or_else(|e| e.into_inner())
    }

    #[cfg(any(feature = "dev", test))]
    pub fn set_test_hold_inputs_file(&self, path: Option<std::path::PathBuf>) {
        let mut m = self.lock();
        m.hold_inputs_file = path;
        self.sync_wake(&m);
        self.worker.notify_all();
    }

    #[inline]
    fn poll_dispatch(&self, m: &mut Mailbox, needs_readiness: bool) -> bool {
        // Removing hold_inputs can make work ready without a new submission,
        // even when the main loop already has a reason to skip its wait.
        // Without a hold file, dev builds wake exactly as player builds.
        #[cfg(any(feature = "dev", test))]
        if m.hold_inputs_file.is_some() && matches!(m.owner, Owner::Idle) {
            let ready = m.can_dispatch_now();
            if ready {
                self.worker.notify_all();
            }
            return ready;
        }
        needs_readiness && m.can_dispatch_now()
    }

    pub fn next_input_serial(&self) -> InputSerial {
        InputSerial::new(self.next_serial.fetch_add(1, Ordering::Relaxed))
    }

    pub(super) fn defer_native_post(&self, cmd: eu4_harmony_core_world::commands::OwnedNativeCommand) -> bool {
        let mut m = self.lock();
        if m.drains != 0 || matches!(m.owner, Owner::Stopped) || m.context.is_none() || m.deferred_native_posts.len() >= MAX_DEFERRED_NATIVE_POSTS {
            return false;
        }
        m.next_admission_order += 1;
        let admission_order = m.next_admission_order;
        m.deferred_native_posts.push_back(DeferredNativePost { admission_order, cmd });
        self.worker.notify_all();
        true
    }

    /// Issues a fresh, strictly monotonic [`BindingLifetime`] for a newly bound
    /// or rebound GUI host window or element instance.
    pub fn next_binding_lifetime(&self) -> BindingLifetime {
        BindingLifetime::new(self.next_binding.fetch_add(1, Ordering::Relaxed).saturating_add(1))
    }

    /// Returns the Win32 manual-reset wakeup event handle, initializing its
    /// initial state under the mailbox lock so no wakeup can be lost.
    pub fn progress_event(&self) -> isize {
        if let Some(&handle) = self.wake.get() {
            return handle;
        }
        self.event(&self.lock())
    }

    /// Returns the Win32 wakeup event handle whenever simulation work is
    /// holding newly completed outputs not yet seen by
    /// a main-thread poll, or actively running / immediately dispatchable while
    /// the event is currently unsignaled; returns `0` when idle, held by main,
    /// or whenever the event is already signaled from an earlier polled output
    /// (preventing 0 ns spins during D3D9 device loss or full draw queues).
    pub fn pending_progress_event(&self) -> isize {
        let mut m = self.lock();
        let signal_active = m.should_signal_wake();
        let busy = m.owner.busy() || m.initial_publishes_in_flight != 0 || m.native_cleanups_in_flight != 0;
        let ready = self.poll_dispatch(&mut m, !signal_active && !busy);
        let should_wait_on_event = (m.unseen_by_main_poll && signal_active) || (!signal_active && (busy || ready));
        if m.drains == 0 && !matches!(m.owner, Owner::Stopped | Owner::Normal(_)) && should_wait_on_event {
            self.event(&m)
        } else {
            0
        }
    }

    fn event(&self, m: &Mailbox) -> isize {
        let signaled = m.should_signal_wake();
        *self.wake.get_or_init(|| {
            use windows_sys::Win32::System::Threading::CreateEventW;
            unsafe { CreateEventW(std::ptr::null(), 1, i32::from(signaled), std::ptr::null()) as isize }
        })
    }

    fn sync_wake(&self, m: &Mailbox) {
        let signaled = m.should_signal_wake();
        if let Some(&handle) = self.wake.get() {
            if handle != 0 {
                use windows_sys::Win32::System::Threading::{ResetEvent, SetEvent};
                unsafe {
                    if signaled {
                        let _ = SetEvent(handle as _);
                    } else {
                        let _ = ResetEvent(handle as _);
                    }
                }
            }
        }
    }

    // =========================================================================
    // Four-operation host contract: acquire / request / submit / take_events
    // =========================================================================

    /// Pins one immutable [`Publication`] for a GUI pass.
    ///
    /// Nested leases share the same publication root. Once the last lease
    /// drops, the next `acquire()` can switch atomically to `pickup`.
    pub fn acquire(&self) -> Option<PublicationLease<'_>> {
        let mut m = self.lock();
        m.worker_wake = false;
        let acquired = m.context.and_then(|ctx| m.ring.acquire_slot(&ctx));
        if !m.should_signal_wake() {
            m.unseen_by_main_poll = false;
        }
        self.sync_wake(&m);
        let AcquiredSlot { slot, epoch, data, opened_build_space } = acquired?;
        if opened_build_space {
            self.worker.notify_all();
        }
        Some(PublicationLease::new(self, slot, epoch, data))
    }

    /// Replaces the desired set of pure reads by scope and operation, returning
    /// [`DemandOutcome::Ready`] on an exact current-revision hit,
    /// [`DemandOutcome::Pending`] on a miss (waking the simulation thread
    /// immediately even while paused), or an explicit [`DemandError`] on
    /// capacity overflow or revocation.
    pub fn request(&self, demand: DemandRequest) -> Result<DemandOutcome, DemandError> {
        self.request_locked(&mut self.lock(), demand)
    }

    /// Bind a single live target, rejecting context changes during extraction.
    pub fn register_demand(
        &self,
        context: PublicationRoot,
        key: DemandKey,
        binding: BindingLifetime,
        intent: IntentSerial,
    ) -> Result<DemandHandle, DemandError> {
        let mut m = self.lock();
        if m.context.is_none_or(|ctx| !ctx.root().same_context(&context)) {
            return Err(DemandError::Revoked);
        }
        self.request_locked(&mut m, DemandRequest::replace_binding(binding, intent, [key.clone()]))?;
        m.demands.handle(context, &key, binding).ok_or(DemandError::Revoked)
    }

    fn request_locked(&self, m: &mut Mailbox, demand: DemandRequest) -> Result<DemandOutcome, DemandError> {
        if matches!(m.owner, Owner::Stopped) {
            return Err(DemandError::Revoked);
        }
        let ctx = m.context;
        let Mailbox { ring, demands, .. } = &mut *m;
        let DemandEvaluation { outcome, wake_worker } = handle_demand_request(ring, demands, ctx.as_ref(), demand)?;
        self.sync_wake(m);
        if wake_worker && m.pending_pure_root().is_some() {
            self.worker.notify_all();
        }
        Ok(outcome)
    }

    /// Admits one ordered input into the bounded FIFO stream or refuses it
    /// explicitly (`Full`, `Duplicate`, or `Expired`).
    pub fn submit(&self, input: OrderedInput) -> Result<Ticket, SubmitRefusal> {
        let mut tickets = self.submit_batch(vec![input])?;
        Ok(tickets.pop().expect("single input admitted"))
    }

    /// Atomically admits an ordered batch of inputs (such as the 1..=4 native
    /// maintenance and corruption commands of an economy slider commit) in FIFO
    /// order, giving each item its own 1:1 [`Ticket`] and permanent terminal
    /// receipt slot, or refusing the entire batch without partial admission.
    pub fn submit_batch(&self, inputs_batch: Vec<OrderedInput>) -> Result<Vec<Ticket>, SubmitRefusal> {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return Err(SubmitRefusal::Expired);
        }
        let ctx = m.context;
        let epoch = m.ring.epoch();
        let through_hold = WindowHoldId::new(m.next_window_hold);
        let Mailbox { inputs, next_admission_order, tickets, events, in_flight_speed_tickets, .. } = &mut *m;
        let admission = Admission { context: ctx, binding_epoch: epoch, through_hold, in_flight_speed_tickets };
        let issued = inputs.admit_batch(inputs_batch, next_admission_order, admission, tickets, events).inspect_err(|reason| {
            if *reason == SubmitRefusal::Full {
                m.refused_full_inputs += 1;
            }
        })?;
        self.sync_wake(&m);
        if !issued.is_empty() {
            self.worker.notify_all();
        }
        Ok(issued)
    }

    /// Consumes all currently unread FIFO notifications, command receipts, and
    /// root-bound ordered hover results once.
    ///
    /// Call [`EventBatch::acknowledge`] (or let the returned [`EventBatch`] drop)
    /// after absorbing the batch to release its bounded queue capacity and
    /// complete the event half of any hover root pin.
    pub fn take_events(&self) -> EventBatch<'_> {
        let mut m = self.lock();
        m.worker_wake = false;
        let batch = m.events.take_events(self);
        if !m.should_signal_wake() {
            m.unseen_by_main_poll = false;
        }
        self.sync_wake(&m);
        batch
    }

    /// Internal acknowledgment entry invoked by [`EventBatch::acknowledge`].
    pub(crate) fn acknowledge_events(&self, ack: EventAck) -> bool {
        let mut m = self.lock();
        let Some(hover_ids) = m.events.acknowledge(ack) else {
            return false;
        };
        let _ = m.ring.acknowledge_hover_events(&hover_ids);
        self.sync_wake(&m);
        self.worker.notify_all();
        true
    }

    /// Invalidates an obsolete hover target on cursor leave.
    ///
    /// Releases any root pin held for `target` and discards any unread obsolete
    /// hover display result from the event queue, while preserving the script
    /// execution effect of any already-admitted [`InputPayload::HoverScript`].
    pub fn invalidate_hover(&self, target: HoverTargetId) {
        let mut m = self.lock();
        let marked_pending = m.inputs.mark_hover_target_obsolete(target);
        let removed = m.events.discard_hover_target(target);
        let unpinned = m.ring.invalidate_hover_target(target);
        if !m.should_signal_wake() {
            m.unseen_by_main_poll = false;
        }
        self.sync_wake(&m);
        if marked_pending || removed > 0 || unpinned {
            self.worker.notify_all();
        }
    }

    /// Invalidates a destroyed or rebound [`BindingLifetime`], immediately
    /// releasing any hover root pin or unread hover text for that binding,
    /// marking any queued hover script display-obsolete, removing its pure-read
    /// demands, and waking waiting simulation work.
    pub fn invalidate_binding(&self, binding: BindingLifetime) {
        let mut m = self.lock();
        let marked_pending = m.inputs.mark_hover_binding_obsolete(binding);
        m.demands.remove_binding(binding);
        let removed = m.events.discard_hover_binding(binding);
        let unpinned = m.ring.invalidate_hover_binding(binding);
        if !m.should_signal_wake() {
            m.unseen_by_main_poll = false;
        }
        self.sync_wake(&m);
        if marked_pending || removed > 0 || unpinned || m.pending_pure_root().is_some() {
            self.worker.notify_all();
        }
    }

    /// Queries the current delivery and terminal outcome state of `ticket`.
    pub fn ticket_status(&self, ticket: Ticket) -> Option<TicketStatus> {
        self.lock().tickets.status(ticket)
    }

    pub(super) fn note_full_input(&self) {
        self.lock().refused_full_inputs += 1;
    }

    /// Returns bounded occupancy metrics across publication slots and FIFO queues.
    pub fn metrics(&self) -> BusMetrics {
        let m = self.lock();
        BusMetrics {
            refused_full_inputs: m.refused_full_inputs,
            occupied_publication_slots: m.ring.occupied_slots(),
            pickup_pinned: m.ring.is_pickup_pinned(),
            tracked_demands: m.demands.demand_count(),
            pending_ordered_inputs: m.inputs.len(),
            unread_events: m.events.unread_len(),
            occupied_event_slots: m.events.occupied_slots(),
            event_variable_bytes: m.events.variable_bytes(),
        }
    }

    // =========================================================================
    // Lifecycle, context, presses, and window pause holds
    // =========================================================================

    /// Quiesces active simulation work and installs `(session, viewer)` for a
    /// new session, clearing stale session state, advancing [`WorldIncarnation`]
    /// and [`ViewerSerial`], and requiring a fresh publication before
    /// [`Self::acquire`] returns data. Returns `None` if already `Stopped`.
    pub fn install_world(&self, on_main: bool, session: SessionId, viewer: Viewer) -> Option<WorldContext> {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        m = self.quiesce_locked(m, on_main, true);
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        m.incarnation = m.incarnation.next();
        m.viewer_serial = m.viewer_serial.next();
        self.clear_context_callbacks();
        let dropped_save = m.reset_session_fields();
        let worker_active = m.owner.busy();
        m.ring.revoke_all_and_release_storage(worker_active);
        let next_epoch = m.ring.epoch();
        m.demands.revoke_and_release();
        m.inputs.clear_and_release();
        m.tickets.revoke_all_for_world_reset();
        m.events.revoke_and_release(next_epoch);
        let ctx = WorldContext { session, incarnation: m.incarnation, viewer, viewer_serial: m.viewer_serial, revision: Revision::new(0) };
        m.context = Some(ctx);
        self.sync_wake(&m);
        drop(m);
        drop(dropped_save);
        Some(ctx)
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
        let result = super::sim_loop::populate_build(&mut checked_out, populate);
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

    /// Request a capture after a write or a change of viewer.
    pub fn note_world_dirty(&self, revision: Revision) {
        let mut m = self.lock();
        let updated_rev = if let Some(ctx) = &mut m.context {
            if revision > ctx.revision {
                ctx.revision = revision;
            }
            Some(ctx.revision)
        } else {
            None
        };
        if let Some(rev) = updated_rev {
            // A failed pure capture waits for a new request, even at the same revision.
            if !matches!(&m.owner, Owner::Running(task) if task.kind == RunningKind::PureDemand) {
                m.last_pure_attempt = None;
            }
            m.ring.remember_dirty_revision(rev);
            m.demands.mark_all_uncaptured();
            self.worker.notify_all();
        }
    }

    pub fn is_active_context_publication_current_or_pending(&self) -> bool {
        self.lock().is_active_context_publication_current_or_pending()
    }

    /// Recheck under the mailbox lock in case the simulation caught up between frames.
    pub fn retry_stalled_capture(&self) {
        let mut m = self.lock();
        if m.context.is_some() && !m.is_active_context_publication_current_or_pending() {
            m.last_pure_attempt = None;
            self.worker.notify_all();
        }
    }

    pub fn active_context(&self) -> Option<WorldContext> {
        self.lock().context
    }

    pub fn world_incarnation(&self) -> WorldIncarnation {
        self.lock().incarnation
    }

    pub fn viewer_serial(&self) -> ViewerSerial {
        self.lock().viewer_serial
    }

    pub fn device_generation(&self) -> DeviceGeneration {
        self.lock().device_generation
    }

    pub fn binding_epoch(&self) -> BindingEpoch {
        self.lock().ring.epoch()
    }

    /// Captures a [`PressStamp`] on button press for later verification on
    /// release and submission (paired with `current_live_binding == stamp.binding`).
    pub fn capture_press(&self, binding: BindingLifetime) -> Option<PressStamp> {
        let m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        let ctx = m.context?;
        Some(PressStamp { session: ctx.session, incarnation: ctx.incarnation, viewer_serial: ctx.viewer_serial, binding_epoch: m.ring.epoch(), binding })
    }

    /// Checks whether a [`PressStamp`] captured on press still matches the
    /// active session, world incarnation, viewer serial, binding epoch, and
    /// `current_live_binding` of the element on release.
    pub fn validate_press(&self, stamp: PressStamp, current_live_binding: BindingLifetime) -> bool {
        if stamp.binding != current_live_binding {
            return false;
        }
        let m = self.lock();
        let Some(ctx) = m.context else {
            return false;
        };
        !matches!(m.owner, Owner::Stopped)
            && stamp.session == ctx.session
            && stamp.incarnation == ctx.incarnation
            && stamp.viewer_serial == ctx.viewer_serial
            && stamp.binding_epoch == m.ring.epoch()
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
        m = self.quiesce_locked(m, on_main, true);
        if matches!(m.owner, Owner::Stopped) {
            return None;
        }
        let ctx = self.change_viewer(&mut m, new_viewer)?;
        self.sync_wake(&m);
        self.worker.notify_all();
        drop(m);
        Some(ctx)
    }

    fn clear_context_callbacks(&self) {
        if std::ptr::eq(self, &super::WORLD_EXECUTOR) {
            super::sim_loop::confirmation::reset();
            super::panels::clear_button_retries();
        }
    }

    fn change_viewer(&self, m: &mut Mailbox, new_viewer: Viewer) -> Option<WorldContext> {
        let mut ctx = m.context?;
        m.viewer_serial = m.viewer_serial.next();
        self.clear_context_callbacks();
        ctx.viewer = new_viewer;
        ctx.viewer_serial = m.viewer_serial;
        m.context = Some(ctx);
        m.last_pure_attempt = None;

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
        let _ = m.events.discard_all_hovers();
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
        self.drain(on_main, false, false);
        self.device_generation()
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
    pub(super) fn apply_dispatched_pause(&self, ticket: Ticket, apply_native: impl FnOnce(PauseInput) -> bool) -> bool {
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
    pub(super) fn has_window_hold(&self, id: WindowHoldId) -> bool {
        self.lock().window_holds.contains(&id)
    }

    pub fn cleared_window_hold_watermark(&self) -> u64 {
        self.lock().cleared_window_hold_through
    }

    pub(super) fn resume_state(&self) -> ResumeState {
        let m = self.lock();
        ResumeState {
            cleared_through: m.cleared_window_hold_through,
            native_resumed_through: m.native_resumed_at_revision,
            native_resumed_after_ticket: m.native_resumed_after_ticket,
        }
    }

    pub(super) fn native_resume(&self) {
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

    pub(super) fn defer_time_step(&self, session: Session, seconds: f32) {
        self.arm_time_step(session, seconds, false);
    }

    pub(super) fn request_unpaused_session_after_ordered(&self, session: Session) {
        self.arm_time_step(session, 0.0, true);
    }

    pub(super) fn request_paused_commands_after_ordered(&self, session: Session) {
        let mut m = self.lock();
        let cutoff = m.next_admission_order;
        m.arm_paused_commands(session, cutoff);
        self.worker.notify_all();
    }

    fn arm_time_step(&self, session: Session, seconds: f32, check_session: bool) -> bool {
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
    fn mark_time_step_due(&self, session: Session) -> bool {
        self.arm_time_step(session, 0.0, true)
    }

    pub(super) fn needs_capture(&self) -> bool {
        let m = self.lock();
        m.ring.dirty_revision().is_some() || m.demands.is_dirty()
    }

    /// Enqueues one pending autosave outside `Queued`/`Running` and wakes the
    /// simulation thread once `Normal` ownership and ordered prefixes clear.
    pub fn enqueue_autosave(&self, save: super::Autosave) -> Result<(), super::Autosave> {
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

    /// Acquires main-thread frame access returning an RAII [`NormalLease`] guard
    /// when `Owner::Idle`. Dropping `NormalLease` automatically releases
    /// ownership under the mailbox lock and wakes the simulation thread.
    pub fn acquire_normal(&self) -> ExplicitAccess<'_> {
        let mut m = self.lock();
        if m.drains != 0 || m.initial_publishes_in_flight != 0 || m.native_cleanups_in_flight != 0 {
            return ExplicitAccess::Unavailable;
        }
        match m.owner {
            Owner::Idle => {
                if m.has_ready_sim_only_work() {
                    m.unseen_by_main_poll = false;
                    self.worker.notify_all();
                    return ExplicitAccess::Display;
                }
                let id = m.issue();
                m.owner = Owner::Normal(id);
                let completion = m.pending_completion.take();
                m.worker_wake = false;
                m.unseen_by_main_poll = false;
                self.sync_wake(&m);
                ExplicitAccess::Normal { lease: NormalLease::new(self, id), completion }
            }
            Owner::Queued(_) | Owner::Running(_) => {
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
            || m.initial_publishes_in_flight != 0
            || m.native_cleanups_in_flight != 0
            || m.has_ordered_work()
            || m.due_time_step.is_some()
            || m.due_paused_commands.is_some()
            || m.pending_completion.is_some()
            || !matches!(m.owner, Owner::Normal(current) if current == lease_id)
            || !m.events.reserve_in_flight(MAX_TASK_WRITEBACKS)
        {
            return false;
        }
        m.queued_reserved_events = MAX_TASK_WRITEBACKS;
        m.worker_wake = false;
        m.owner = Owner::Queued(Work::Commands(session));
        self.sync_wake(&m);
        self.worker.notify_all();
        true
    }

    fn try_handoff_autosave_id(&self, lease_id: u64, save: super::Autosave) -> Result<(), super::Autosave> {
        let mut m = self.lock();
        if m.drains != 0
            || m.initial_publishes_in_flight != 0
            || m.native_cleanups_in_flight != 0
            || m.has_ordered_work()
            || m.pending_completion.is_some()
            || !matches!(m.owner, Owner::Normal(current) if current == lease_id)
        {
            return Err(save);
        }
        m.worker_wake = false;
        m.owner = Owner::Queued(Work::Save(save));
        self.sync_wake(&m);
        self.worker.notify_all();
        Ok(())
    }

    /// Waits under the mailbox lock for retirement, handed-off commands/saves,
    /// ordered inputs, pure-read demands, or a due unpaused time step.
    ///
    /// Blocks while the OS main thread holds an active [`NormalLease`], and
    /// reserves output event slots and any required publication build slot
    /// *before* transitioning into `Running` so `drain` never deadlocks on
    /// saturated queues.
    pub fn receive_simulation(&self) -> Option<SimulationDispatch> {
        self.receive_simulation_locked(self.lock())
    }

    fn receive_simulation_locked(&self, mut m: MutexGuard<'_, Mailbox>) -> Option<SimulationDispatch> {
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

                Owner::Idle if m.drains == 0 && m.initial_publishes_in_flight == 0 && m.native_cleanups_in_flight == 0 => {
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

    #[cfg(test)]
    pub(super) fn pending_input_count(&self) -> usize {
        self.lock().inputs.len()
    }

    pub(super) fn has_pending_ordered_or_deferred_session(&self) -> bool {
        let m = self.lock();
        m.has_ordered_work()
            || m.has_in_flight_ordered_prefix()
            || m.due_time_step.is_some()
            || m.due_paused_commands.is_some()
            || matches!(&m.owner, Owner::Queued(Work::Commands(_)) | Owner::Running(RunningTask { kind: RunningKind::TimeStep | RunningKind::Commands, .. }))
    }

    #[cfg(test)]
    pub(super) fn ordered_inputs_drained(&self) -> bool {
        let m = self.lock();
        !m.has_ordered_work() && !m.has_in_flight_ordered_prefix()
    }

    pub fn active_normal_lease_id(&self) -> Option<u64> {
        let m = self.lock();
        match m.owner {
            Owner::Normal(id) if m.drains == 0 => Some(id),
            _ => None,
        }
    }

    /// A main-thread setter can also run between frames. Preserve any session
    /// receipt for the frame that will actually consume it. During a capture
    /// or prefix the enclosing task checks the viewer before publication.
    pub(super) fn with_viewer_access(&self, f: impl FnOnce()) {
        let mut m = self.lock();
        if m.drains != 0 || m.context.is_none() || m.initial_publishes_in_flight != 0 || m.native_cleanups_in_flight != 0 {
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

    pub(super) fn set_next_unpaused_day_due(&self, due: Option<Instant>) {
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

    fn try_dispatch_idle(m: &mut Mailbox) -> Option<SimulationDispatch> {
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

        // 3. Pure-read demand or coalesced dirty-revision capture.
        if let Some(root) = m.pending_pure_root() {
            if m.ring.can_reserve_build() {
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

    /// Completes an in-flight simulation dispatch from [`Self::receive_simulation`],
    /// rolling back any omitted [`CheckedOutBuild`], committing any completed
    /// publication and hover root pins, emitting FIFO receipts and writebacks
    /// into their pre-reserved slots, updating `pending_completion` only for
    /// real session/time-step batches, and updating the Win32 `wake` event.
    pub fn complete_simulation(&self, token: TaskToken, completion: SimulationCompletion) {
        let mut m = self.lock();
        let Owner::Running(task) = std::mem::replace(&mut m.owner, Owner::Idle) else {
            panic!("complete_simulation called without matching Running task");
        };
        assert!(task.number == token.number && task.kind == token.kind, "mismatched simulation task token");

        let mut dropped_posts = VecDeque::new();
        self.finish_task(&mut m, task, completion, &mut dropped_posts);
        self.destroy_posts(m, dropped_posts);
    }

    fn destroy_posts(&self, mut m: MutexGuard<'_, Mailbox>, posts: VecDeque<DeferredNativePost>) {
        if posts.is_empty() {
            return;
        }
        m.native_cleanups_in_flight += 1;
        let _guard = NativeCleanupGuard(self);
        self.sync_wake(&m);
        drop(m);
        drop(posts);
    }

    fn finish_task(&self, m: &mut Mailbox, task: RunningTask, mut completion: SimulationCompletion, dropped_posts: &mut VecDeque<DeferredNativePost>) {
        let task_epoch_valid = task.dispatched_epoch == m.ring.epoch();
        if !task_epoch_valid {
            if let Some(expected) = task.checked_out_build {
                m.ring.abort_missing_build(expected.slot, expected.epoch, expected.sequence);
            }
            self.sync_wake(m);
            self.worker.notify_all();
            return;
        }

        if completion.switched_viewer.is_some() {
            completion.build = None;
        }
        if let Some(expected) = task.checked_out_build {
            completion.build =
                completion.build.filter(|build| build.slot == expected.slot && build.epoch == expected.epoch && build.sequence() == expected.sequence);
        } else {
            completion.build = None;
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

        match (task.checked_out_build, completion.build.as_ref()) {
            (_, Some(_)) => {}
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

        // No slot can change while we hold the mailbox. Settle receipts
        // first so the same publication can carry their ticket and hover pins.
        let publishing_root = completion.build.as_ref().filter(|build| m.ring.can_commit(build)).map(CheckedOutBuild::root);
        let mut used_in_flight = 0usize;
        let mut pinned_hovers = Vec::new();

        // Use the same first matching report as the pause fold. Missing
        // reports settle in place, and the usual FIFO case pops the front.
        let mut reports = VecDeque::from(completion.input_reports);
        for item in &task.dispatched_items {
            let ticket = item.ticket;
            let report = reports.iter().position(|report| item.accepts(report)).and_then(|index| reports.remove(index));
            let terminal = match report {
                None => m.tickets.mark_refused_before_post(ticket, TicketOutcome::Discarded),
                Some(OrderedInputReport::MovementPrompt { writeback, posted: true, .. }) => {
                    let Some(receipt) = m.tickets.mark_posted(ticket) else { continue };
                    m.events.push_posted_receipt_reserved(receipt);
                    m.events.push_from_in_flight(PublicationEvent::Writeback(writeback));
                    used_in_flight += 2;
                    None
                }
                Some(OrderedInputReport::MovementPrompt { writeback: wb, .. }) => {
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

        for update in completion.posted_updates {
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

        for wb in completion.writebacks {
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

        // Settle native posts before revoking unposted work. The old build
        // cannot represent the new viewer, even at the same revision.
        if let Some(viewer) = completion.switched_viewer {
            if let Some(ctx) = self.change_viewer(m, viewer) {
                *dropped_posts = std::mem::take(&mut m.deferred_native_posts);
                m.ring.remember_dirty_revision(ctx.revision.max(Revision::new(1)));
            }
        }
        if let Some(session) = task.session.filter(|_| completion.ran_session) {
            m.pending_completion = Some(session);
        } else if matches!(task.kind, RunningKind::Save) {
            m.worker_wake = true;
        }

        if m.should_signal_wake() {
            m.unseen_by_main_poll = true;
        }
        self.sync_wake(m);
        self.worker.notify_all();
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
        true
    }

    pub fn busy(&self) -> bool {
        self.lock().owner.busy()
    }

    pub fn sim_active(&self) -> bool {
        let mut m = self.lock();
        m.owner.busy() || m.has_ready_sim_only_work()
    }

    /// Initial page construction can precede the first single-player frame.
    pub fn main_owns(&self) -> bool {
        let m = self.lock();
        m.drains == 0
            && (matches!(m.owner, Owner::Normal(_))
                || (m.context.is_none() && matches!(m.owner, Owner::Idle) && m.pending_completion.is_none() && m.pending_save.is_none()))
    }

    #[cfg(feature = "dev")]
    pub(super) fn running_batch(&self) -> Option<u64> {
        self.running_request(false)
    }

    #[cfg(feature = "dev")]
    pub(super) fn running_request(&self, save: bool) -> Option<u64> {
        let m = self.mailbox.try_lock().ok()?;
        let matches_kind = match &m.owner {
            Owner::Running(task) if save => matches!(task.kind, RunningKind::Save),
            Owner::Running(task) => task.session.is_some(),
            _ => false,
        };
        (m.drains == 0 && matches_kind).then_some(m.next)
    }

    pub fn can_pace_idle(&self) -> bool {
        let mut m = self.lock();
        let idle = m.drains == 0 && matches!(m.owner, Owner::Idle) && m.pending_completion.is_none() && !(m.unseen_by_main_poll && m.should_signal_wake());
        let ready = self.poll_dispatch(&mut m, idle);
        idle && !ready
    }

    fn quiesce_locked<'a>(&'a self, mut m: MutexGuard<'a, Mailbox>, on_main: bool, revoke_posts: bool) -> MutexGuard<'a, Mailbox> {
        m.drains += 1;
        self.sync_wake(&m);
        #[cfg(feature = "dev")]
        super::display_test::cancel();
        loop {
            match &m.owner {
                // Re-entrant transition inside a main-thread `Normal` frame:
                // the background simulation thread is already idle, and `Owner::Normal`
                // MUST remain held until the enclosing `NormalLease` drops on frame exit
                // so simulation cannot start concurrently with inline fallback work.
                Owner::Normal(_) if on_main && m.initial_publishes_in_flight == 0 && m.native_cleanups_in_flight == 0 => break,
                Owner::Idle | Owner::Stopped if m.initial_publishes_in_flight == 0 && m.native_cleanups_in_flight == 0 => break,
                _ if on_main => m = crate::window_input::wait_for_worker(&self.worker, m, || self.lock()),
                // Non-main callers must wait for `Owner::Normal` as well as simulation states.
                _ => m = self.wait(m),
            }
        }
        if revoke_posts && !m.deferred_native_posts.is_empty() {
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
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return;
        }
        m = self.quiesce_locked(m, on_main, reset_world || stop);

        let dropped_save = if reset_world || stop {
            m.incarnation = m.incarnation.next();
            m.viewer_serial = m.viewer_serial.next();
            self.clear_context_callbacks();
            let dropped_save = m.reset_session_fields();
            m.context = None;
            let worker_active = m.owner.busy();
            m.ring.revoke_all_and_release_storage(worker_active);
            let next_epoch = m.ring.epoch();
            m.demands.revoke_and_release();
            m.inputs.clear_and_release();
            m.tickets.revoke_all_for_world_reset();
            m.events.revoke_and_release(next_epoch);
            if stop {
                m.owner = Owner::Stopped;
            }
            dropped_save
        } else {
            m.device_generation = m.device_generation.next();
            None
        };

        self.sync_wake(&m);
        self.worker.notify_all();
        drop(m);
        drop(dropped_save);
    }
}

impl LeaseOwner for Executor {
    fn accepts_demand(&self, epoch: BindingEpoch, handle: &DemandHandle, generation: u64) -> bool {
        let m = self.lock();
        m.ring.epoch() == epoch && m.demands.accepts(handle, generation)
    }

    fn is_epoch_current(&self, epoch: BindingEpoch) -> bool {
        self.lock().ring.epoch() == epoch
    }

    fn release_publication_lease(&self, slot: SlotIndex, epoch: BindingEpoch) {
        let mut m = self.lock();
        let freed = m.ring.release_lease(slot, epoch);
        self.sync_wake(&m);
        if freed {
            self.worker.notify_all();
        }
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        if let Some(&handle) = self.wake.get() {
            if handle != 0 {
                unsafe {
                    let _ = windows_sys::Win32::Foundation::CloseHandle(handle as _);
                }
            }
        }
    }
}

#[cfg(test)]
impl Executor {
    pub(super) fn saturate_events(&self) -> usize {
        let mut m = self.lock();
        let slots = m.events.available_slots();
        assert!(m.events.reserve_in_flight(slots));
        slots
    }

    pub(super) fn release_events(&self, slots: usize) {
        let mut m = self.lock();
        assert!(!m.ordered_head_ready());
        m.events.release_unused_in_flight(slots);
    }
}
