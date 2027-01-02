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

use super::publication::queues::{Admission, DispatchedInput, DispatchedPrefix, EventAck, EventBatch, OrderedInputQueue, OutputEventQueue, TicketLedger};
use super::publication::{demand::handle_demand_request, DemandEvaluation, DemandHandle, DemandSnapshot, DemandTable};
use super::publication::{AcquiredSlot, CheckedOutBuild, LeaseOwner, PinnedHoverItem, PublicationLease, PublicationRing, SlotIndex};
use super::publication::{
    BindingEpoch, BindingLifetime, CommandReceipt, DemandError, DemandKey, DemandOutcome, DemandRequest, DeviceGeneration, GameSpeedStep, HoverRouteOutcome,
    HoverTargetId, InputPayload, InputSerial, IntentSerial, OrderedInput, PauseInput, PauseSnapshot, PressStamp, PublicationEvent, PublicationRoot,
    PublicationSeq, Revision, SessionId, SimulationWriteback, SubmitRefusal, Ticket, TicketOutcome, TicketStatus, Viewer, ViewerSerial, WindowHoldId,
    WorldContext, WorldIncarnation, MAX_OUTPUT_EVENTS, MAX_TASK_WRITEBACKS, MAX_WINDOW_HOLDS,
};
use std::collections::{BTreeSet, VecDeque};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

#[cfg(test)]
mod tests;

mod completion;
mod dispatch;
mod handoff;
use handoff::HandoffFrame;
mod exclusive;
mod lifecycle;
pub use lifecycle::DeviceResetHold;
mod mailbox;
mod pause;
pub(in crate::drawing) use exclusive::{ExplicitAccess, NormalLease};
#[cfg(any(test, feature = "testing"))]
mod testing;
#[cfg(any(test, feature = "testing"))]
use super::publication::{CapacityError, DemandWriteError, PublicationBuilder};
#[cfg(any(test, feature = "testing"))]
pub use testing::PublishError;

/// Native single-player world and session addresses for an active batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pub world: usize,
    pub session: usize,
}

enum Work {
    Commands(Session),
    Save(super::Autosave),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunningKind {
    Bootstrap { idler: usize, session_id: SessionId },
    SimSafePoint,
    PureDemand,
    OrderedInputs,
    Save,
    TimeStep,
    Commands,
}

/// Token identifying one in-flight simulation dispatch from [`Executor::receive_simulation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::drawing) struct TaskToken {
    number: u64,
    kind: RunningKind,
}

/// Pure-read evaluation task dispatched without advancing time, transferring
/// native commands, or manufacturing a session completion.
pub(in crate::drawing) struct PureDemandTask {
    pub build: CheckedOutBuild,
    pub queries: Vec<DemandKey>,
}

pub(in crate::drawing) const MAX_DEFERRED_NATIVE_POSTS: usize = 4096;

pub(super) struct DeferredNativePost {
    pub admission_order: u64,
    pub cmd: eu4_harmony_core_world::commands::OwnedNativeCommand,
}

/// A live hover requires a build. Native posts need no tickets or output slots.
pub(in crate::drawing) struct OrderedBatchTask {
    pub inputs: Vec<DispatchedInput>,
    pub(super) deferred_native_posts: VecDeque<DeferredNativePost>,
    pub demands: Vec<DemandKey>,
    pub root: PublicationRoot,
    pub build: Option<CheckedOutBuild>,
    pub max_writebacks: usize,
}

/// A due step runs even while hover pickup prevents publication.
pub(in crate::drawing) struct TimeStepTask {
    pub seconds: f32,
    pub check_session: bool,
    pub session: Session,
    pub demands: Vec<DemandKey>,
    pub build: Option<CheckedOutBuild>,
    pub max_writebacks: usize,
}

/// Handed-off native session command batch task.
pub(in crate::drawing) struct CommandsTask {
    pub deferred_from_ordered: bool,
    pub session: Session,
    pub demands: Vec<DemandKey>,
    pub build: Option<CheckedOutBuild>,
    pub max_writebacks: usize,
}

/// Full simulation work variants returned by [`Executor::receive_simulation`].
pub(in crate::drawing) enum SimulationWork {
    Bootstrap { idler: usize, session_id: SessionId },
    SimSafePoint,
    PureDemand(PureDemandTask),
    OrderedInputs(OrderedBatchTask),
    Save(super::Autosave),
    TimeStep(TimeStepTask),
    Commands(CommandsTask),
}

/// One dispatched simulation task and its matching [`TaskToken`].
pub(in crate::drawing) struct SimulationDispatch {
    pub token: TaskToken,
    pub work: SimulationWork,
}

/// Per-input execution report returned by the simulation thread inside
/// [`SimulationCompletion`].
pub(in crate::drawing) enum OrderedInputReport {
    /// The result and its terminal receipt share the same input reservation.
    PostedMessage {
        ticket: Ticket,
        writeback: SimulationWriteback,
    },
    ResultWriteback {
        ticket: Ticket,
        writeback: SimulationWriteback,
    },
    /// Command pushed into the native local handler queue (settled later via
    /// [`PostedTicketUpdate`] / [`Executor::settle_posted_ticket`] or immediately
    /// within the same batch).
    CommandPosted {
        ticket: Ticket,
        postponements: u32,
        settled: Option<TicketOutcome>,
    },
    /// A confirmation may already have posted cancellation commands before asking about transport.
    MovementPrompt {
        ticket: Ticket,
        writeback: SimulationWriteback,
        posted: bool,
    },
    /// Command or ordered input refused before native push.
    RefusedBeforePost {
        ticket: Ticket,
        outcome: TicketOutcome,
    },
    /// Non-command input (economy preview, pause control) or immediate command
    /// settled directly.
    Settled {
        ticket: Ticket,
        outcome: TicketOutcome,
    },
    /// Side-effecting ordered hover script evaluated in native order.
    HoverEvaluated {
        ticket: Ticket,
        target: HoverTargetId,
        intent: IntentSerial,
        binding: BindingLifetime,
        outcome: HoverRouteOutcome,
    },
}

/// Asynchronous lifecycle update for a previously `Posted` command ticket
/// observed during a later `TimeStep` or `Commands` batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::drawing) enum PostedTicketUpdate {
    Postponed { ticket: Ticket, count: u32 },
    Settled { ticket: Ticket, outcome: TicketOutcome, settled_speed: Option<GameSpeedStep> },
}

/// Completion payload handed to [`Executor::complete_simulation`].
#[derive(Default)]
pub(in crate::drawing) struct SimulationCompletion {
    pub ran_session: bool,
    pub switched_viewer: Option<Viewer>,
    pub build: Option<CheckedOutBuild>,
    pub unused_build: Option<CheckedOutBuild>,
    pub advanced_revision: Option<Revision>,
    pub input_reports: Vec<OrderedInputReport>,
    pub posted_updates: Vec<PostedTicketUpdate>,
    pub writebacks: Vec<SimulationWriteback>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExpectedResult {
    Console,
    Message,
    Settings,
    Heir(super::panels::HostWindowId),
}

#[derive(Clone, Copy, Debug)]
struct DispatchedItemMeta {
    ticket: Ticket,
    serial: InputSerial,
    pause_op: Option<PauseInput>,
    pause_attempted: bool,
    through_hold: WindowHoldId,
    is_command: bool,
    expected: Option<ExpectedResult>,
    hover: Option<DispatchedHoverMeta>,
    hover_obsolete_at_dispatch: bool,
}

impl DispatchedItemMeta {
    fn accepts(&self, report: &OrderedInputReport) -> bool {
        match *report {
            OrderedInputReport::PostedMessage { ticket, ref writeback } => {
                self.expected == Some(ExpectedResult::Message)
                    && ticket == self.ticket
                    && matches!(writeback.kind, super::publication::WritebackKind::MessageAction { .. })
            }
            OrderedInputReport::ResultWriteback { ticket, ref writeback } => {
                use super::publication::WritebackKind as W;
                ticket == self.ticket
                    && self.expected
                        == Some(match writeback.kind {
                            W::ConsoleOutput { .. } => ExpectedResult::Console,
                            W::MessageAction { .. } => ExpectedResult::Message,
                            W::HeirNameSample { window, .. } => ExpectedResult::Heir(window),
                            W::MessageSettingsSaved => ExpectedResult::Settings,
                            _ => return false,
                        })
            }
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
    had_deferred_native_posts: bool,
}

enum Owner {
    Idle,
    Normal(u64),
    Queued(Work),
    Running(RunningTask),
    MainHandoff { task: RunningTask, main_active: bool },
    Stopped,
}

impl Owner {
    fn busy(&self) -> bool {
        matches!(self, Self::Queued(_) | Self::Running(_) | Self::MainHandoff { main_active: false, .. })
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

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bootstrap {
    idler: usize,
    session_id: SessionId,
}

struct Mailbox {
    refused_full_inputs: u64,
    next_admission_order: u64,
    pending_gui_head_order: Option<u64>,
    retired_receipts: VecDeque<CommandReceipt>,
    native_cleanups_in_flight: usize,
    due_paused_commands: Option<DuePausedCommands>,
    owner: Owner,
    handoffs: Vec<HandoffFrame>,
    pending_bootstrap: Option<Bootstrap>,
    safe_points: bool,
    sim_safe_point_triggered: bool,
    next_safe_point_due: Option<Instant>,
    next_place_due: Option<Instant>,
    active_session: Option<Session>,
    // Coalesced GUI work. Ordered inputs retain individual FIFO receipts.
    pending_scene_sync: bool,
    pending_completion: Option<Session>,
    queued_reserved_events: usize,
    worker_wake: bool,
    pending_native_pause_flush: bool,
    unseen_by_main_poll: bool,
    next: u64,
    drains: usize,
    sim_transition_in_progress: bool,
    #[cfg(any(test, feature = "testing"))]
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

/// Coordinates world ownership, immutable publications, ordered inputs,
/// and FIFO notifications across the process.
pub struct Executor {
    mailbox: Mutex<Mailbox>,
    worker: Condvar,
    wake: OnceLock<isize>,
    sim_transition: AtomicBool,
    next_binding: AtomicU64,
    next_serial: AtomicU64,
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
            sim_transition: AtomicBool::new(false),
            next_binding: AtomicU64::new(0),
            next_serial: AtomicU64::new(1),
        }
    }

    pub(in crate::drawing) fn sim_transition_in_progress(&self) -> bool {
        self.sim_transition.load(Ordering::Acquire)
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
        let busy = m.owner.busy() || m.exclusive_pending();
        let ready = self.poll_dispatch(&mut m, !signal_active && !busy);
        let should_wait_on_event = m.main_requested() || (m.unseen_by_main_poll && signal_active) || (!signal_active && (busy || ready));
        if m.drains == 0 && !matches!(m.owner, Owner::Stopped | Owner::Normal(_)) && should_wait_on_event {
            self.event(&m)
        } else {
            0
        }
    }

    /// An occluded display can skip the GUI pass. Stop waiting on the same
    /// wake without consuming its publication or a required normal frame.
    pub(in crate::drawing) fn acknowledge_display_poll(&self) {
        let mut m = self.lock();
        if (m.safe_points || !m.awaiting_scene()) && m.unseen_by_main_poll {
            m.unseen_by_main_poll = false;
            self.sync_wake(&m);
        }
    }

    fn event(&self, m: &Mailbox) -> isize {
        let signaled = m.should_signal_wake();
        *self.wake.get_or_init(|| {
            use windows_sys::Win32::System::Threading::CreateEventW;
            unsafe { CreateEventW(std::ptr::null(), 1, i32::from(signaled), std::ptr::null()) as isize }
        })
    }

    pub(super) fn capacity_released(&self) {
        // Pair the notification with the readiness check before worker.wait.
        let _mailbox = self.lock();
        self.worker.notify_all();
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

    /// Reserve the GUI head and its contiguous range together so dispatch
    /// cannot pass it while native code runs or the GUI waits for capacity.
    pub(in crate::drawing) fn reserve_admission_orders(&self, count: usize) -> Option<u64> {
        let mut m = self.lock();
        if count == 0 || m.drains != 0 || matches!(m.owner, Owner::Stopped) || m.context.is_none() {
            return None;
        }
        let last = m.next_admission_order.checked_add(count as u64)?;
        let first = m.next_admission_order + 1;
        m.next_admission_order = last;
        m.pending_gui_head_order.get_or_insert(first);
        self.sync_wake(&m);
        Some(first)
    }

    pub(in crate::drawing) fn set_pending_gui_head_order(&self, order: Option<u64>) {
        let mut m = self.lock();
        if m.pending_gui_head_order != order {
            m.pending_gui_head_order = order;
            self.sync_wake(&m);
            self.worker.notify_all();
        }
    }

    /// Admits one ordered input into the bounded FIFO stream or refuses it
    /// explicitly (`Full`, `Duplicate`, or `Expired`).
    pub fn submit(&self, input: OrderedInput) -> Result<Ticket, SubmitRefusal> {
        let order = if std::ptr::eq(self, &super::WORLD_EXECUTOR) { super::panels::GuiInputs::reserved_order(input.serial) } else { None };
        self.submit_with_order(input, order)
    }

    pub(in crate::drawing) fn submit_with_order(&self, input: OrderedInput, reserved_order: Option<u64>) -> Result<Ticket, SubmitRefusal> {
        let mut tickets = self.submit_batch_with_first_order(vec![input], reserved_order)?;
        Ok(tickets.pop().expect("single input admitted"))
    }

    /// Atomically admits an ordered batch of inputs (such as the 1..=4 native
    /// maintenance and corruption commands of an economy slider commit) in FIFO
    /// order, giving each item its own 1:1 [`Ticket`] and permanent terminal
    /// receipt slot, or refusing the entire batch without partial admission.
    pub fn submit_batch(&self, inputs_batch: Vec<OrderedInput>) -> Result<Vec<Ticket>, SubmitRefusal> {
        self.submit_batch_with_first_order(inputs_batch, None)
    }

    pub(in crate::drawing) fn submit_batch_with_first_order(
        &self,
        inputs_batch: Vec<OrderedInput>,
        first_order: Option<u64>,
    ) -> Result<Vec<Ticket>, SubmitRefusal> {
        let mut m = self.lock();
        if matches!(m.owner, Owner::Stopped) {
            return Err(SubmitRefusal::Expired);
        }
        let ctx = m.context;
        let epoch = m.ring.epoch();
        let through_hold = WindowHoldId::new(m.next_window_hold);
        let Mailbox { inputs, next_admission_order, tickets, events, in_flight_speed_tickets, .. } = &mut *m;
        let admission = Admission { first_order, context: ctx, binding_epoch: epoch, through_hold, in_flight_speed_tickets };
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

    /// Take the most recent outgoing worlds' receipts independently of live event capacity.
    pub fn take_retired_receipts(&self) -> Vec<CommandReceipt> {
        std::mem::take(&mut self.lock().retired_receipts).into()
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

    /// Wake the simulation thread to flush deferred native window pause removals
    /// without advancing `WorldContext::revision` on the GUI thread.
    pub fn request_native_pause_flush(&self) {
        let mut m = self.lock();
        if m.drains == 0 && !matches!(m.owner, Owner::Stopped) && m.context.is_some() {
            m.pending_native_pause_flush = true;
            self.sync_wake(&m);
            self.worker.notify_all();
        }
    }

    pub(in crate::drawing) fn clear_native_pause_flush(&self) {
        self.lock().pending_native_pause_flush = false;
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

    #[cfg(feature = "dev")]
    pub(in crate::drawing) fn active_world_addr(&self) -> Option<usize> {
        self.lock().active_session.map(|s| s.world)
    }

    pub fn active_context(&self) -> Option<WorldContext> {
        self.lock().context
    }

    pub fn world_incarnation(&self) -> WorldIncarnation {
        self.lock().incarnation
    }

    pub fn device_generation(&self) -> DeviceGeneration {
        self.lock().device_generation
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

    #[cfg(feature = "dev")]
    pub(super) fn latest_published_sequence(&self) -> Option<u64> {
        let m = self.lock();
        let ctx = m.context?;
        m.ring.latest_published_sequence(&ctx)
    }

    pub(super) fn needs_capture(&self) -> bool {
        let m = self.lock();
        m.ring.dirty_revision().is_some() || m.demands.is_dirty()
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

    pub(super) fn ordered_inputs_drained(&self) -> bool {
        let m = self.lock();
        !m.has_ordered_work() && !m.has_in_flight_ordered_prefix()
    }

    pub fn busy(&self) -> bool {
        self.lock().owner.busy()
    }

    #[cfg(any(test, feature = "dev"))]
    pub fn sim_active(&self) -> bool {
        let mut m = self.lock();
        m.owner.busy() || m.has_ready_sim_only_work()
    }

    #[cfg(feature = "dev")]
    pub(super) fn running_batch(&self) -> Option<u64> {
        self.running_request(false)
    }

    #[cfg(feature = "dev")]
    fn current_running_request(m: &Mailbox, save: bool) -> Option<u64> {
        let matches_kind = match &m.owner {
            Owner::Running(task) if save => matches!(task.kind, RunningKind::Save),
            Owner::Running(task) => task.session.is_some(),
            _ => false,
        };
        (m.drains == 0 && matches_kind).then_some(m.next)
    }

    #[cfg(feature = "dev")]
    pub(super) fn running_request(&self, save: bool) -> Option<u64> {
        let m = self.lock();
        Self::current_running_request(&m, save)
    }

    #[cfg(feature = "dev")]
    pub(super) fn with_running_request<R>(&self, save: bool, f: impl FnOnce(u64, Option<u64>) -> R) -> Option<R> {
        let m = self.lock();
        let batch = Self::current_running_request(&m, save)?;
        let sequence = m.context.and_then(|ctx| m.ring.latest_published_sequence(&ctx));
        Some(f(batch, sequence))
    }

    pub fn can_pace_idle(&self) -> bool {
        let mut m = self.lock();
        let idle = m.drains == 0 && matches!(m.owner, Owner::Idle) && m.pending_completion.is_none() && !(m.unseen_by_main_poll && m.should_signal_wake());
        let ready = self.poll_dispatch(&mut m, idle);
        idle && !ready
    }
}

impl super::publication::queues::EventOwner for Executor {
    fn acknowledge_events(&self, ack: EventAck) -> bool {
        Executor::acknowledge_events(self, ack)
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
