//! Track admission, transfer, postponements and final receipts by ticket.
use super::*;
/// Bounded capacity for in-flight tickets plus unconsumed terminal receipts.
pub const MAX_TRACKED_TICKETS: usize = 4096;

/// Unique handle identifying one command admitted and pushed to the local
/// handler's incoming queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandTicket(pub(super) u64);

impl CommandTicket {
    /// Numeric identifier of this ticket (nonzero, monotonically increasing).
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Immediate admission verdict of [`post_session_command`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandSubmission {
    /// Admitted by `CSession::Post` and pushed into the session's local handler
    /// incoming queue (`0x1580ff0` completed).
    Posted(CommandTicket),
    /// Refused by `CSession::Post` (`0x14ca2d0` returned `0`) and destroyed locally.
    Refused,
    /// Accepted by `CSession::Post` without pushing an incoming command to the
    /// session's local handler (for example when the factory produced none).
    Unqueued,
}

/// Unique terminal outcome reached by a [`CommandTicket`] upon final removal and
/// destruction of its native command instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandOutcome {
    /// Passed its session check, executed (`0x14caf49`), and was destroyed (`0x14cb13d`).
    Executed,
    /// Failed its session check (`+0x40` at `0x14cab33`), was removed, and destroyed (`0x14cab1f`).
    Rejected,
    /// Discarded during an ongoing hot-join (`0x14caae9`), removed, and destroyed (`0x14cab1f`).
    Discarded,
    /// Cleared or destroyed before reaching a session batch outcome (handler teardown or world reset).
    Revoked,
}

/// Current lifecycle stage of a tracked [`CommandTicket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketStatus {
    /// Pushed to the local handler's incoming queue, awaiting transfer (`0x15801c0`).
    Queued,
    /// Cloned into the execution list (`0x15802eb`), awaiting a session check pass.
    Transferred { postponements: u32 },
    /// Reached its unique terminal outcome and had all native pointer associations removed.
    Settled { outcome: CommandOutcome, postponements: u32 },
}

/// FIFO terminal receipt emitted once per [`CommandTicket`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommandReceipt {
    pub ticket: CommandTicket,
    pub outcome: CommandOutcome,
    pub postponements: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TracedCommandReceipt {
    pub receipt: CommandReceipt,
    pub trace: CommandObjectTrace,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandObjectTrace {
    pub orig_cmd: usize,
    pub incoming_cmd: usize,
    pub exec_cmd: usize,
    pub orig_destroyed: bool,
    pub incoming_destroyed: bool,
    pub exec_destroyed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ActiveStage {
    Admitting,
    Queued,
    Transferred,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ActiveEntry {
    pub(super) trace: CommandObjectTrace,
    pub(super) session: usize,
    pub(super) stage: ActiveStage,
    pub(super) postponements: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ExecAssoc {
    pub(super) ticket: CommandTicket,
    pub(super) pending_terminal: Option<CommandOutcome>,
}

pub(super) struct SettledEntry {
    pub(super) trace: CommandObjectTrace,
    pub(super) session: usize,
    pub(super) receipt: CommandReceipt,
}

#[derive(Default)]
pub(super) struct Tracker {
    pub(super) pending_handler_pushes: HashMap<usize, u64>,
    pub(super) active: BTreeMap<CommandTicket, ActiveEntry>,
    pub(super) settled: BTreeMap<CommandTicket, SettledEntry>,
    pub(super) receipt_fifo: VecDeque<CommandTicket>,
    pub(super) orig_to_ticket: HashMap<usize, CommandTicket>,
    pub(super) incoming_to_ticket: HashMap<usize, (CommandTicket, usize)>,
    pub(super) exec_to_ticket: HashMap<usize, ExecAssoc>,
}

impl Tracker {
    pub(super) fn used_capacity(&self) -> usize {
        self.active.len() + self.settled.len()
    }

    pub(super) fn settle_ticket(&mut self, ticket: CommandTicket, outcome: CommandOutcome) {
        let Some(entry) = self.active.remove(&ticket) else {
            return;
        };
        if entry.stage == ActiveStage::Admitting || self.settled.contains_key(&ticket) {
            return;
        }
        let receipt = CommandReceipt { ticket, outcome, postponements: entry.postponements };
        self.settled.insert(ticket, SettledEntry { session: entry.session, receipt, trace: entry.trace });
        self.receipt_fifo.push_back(receipt.ticket);
    }

    // The caller owns the receipts. Only native teardown queues them.
    pub(super) fn revoke_into(&mut self, session: Option<usize>, receipts: &mut Vec<CommandReceipt>) {
        self.active.retain(|&ticket, entry| {
            if entry.stage == ActiveStage::Admitting || session.is_some_and(|s| entry.session != s) {
                return true;
            }
            receipts.push(CommandReceipt { ticket, outcome: CommandOutcome::Revoked, postponements: entry.postponements });
            false
        });
        self.orig_to_ticket.retain(|_, ticket| self.active.contains_key(ticket));
        self.incoming_to_ticket.retain(|_, (ticket, _)| self.active.contains_key(ticket));
        self.exec_to_ticket.retain(|_, assoc| self.active.contains_key(&assoc.ticket));
    }

    pub(super) fn drain(&mut self, max: usize) -> Vec<CommandReceipt> {
        self.receipt_fifo.drain(..max.min(self.receipt_fifo.len())).filter_map(|ticket| self.settled.remove(&ticket).map(|entry| entry.receipt)).collect()
    }

    pub(super) fn retire_incoming(&mut self, cmd: usize) {
        if let Some((ticket, _)) = self.incoming_to_ticket.remove(&cmd) {
            if let Some(entry) = self.active.get_mut(&ticket) {
                entry.trace.incoming_destroyed = true;
            }
        }
    }

    pub(super) fn retire_exec(&mut self, ticket: CommandTicket, outcome: CommandOutcome) {
        if let Some(entry) = self.active.get_mut(&ticket) {
            entry.trace.exec_destroyed = true;
        }
        self.settle_ticket(ticket, outcome);
    }

    pub(super) fn abort_unposted(&mut self, ticket: CommandTicket, orig_cmd: usize) {
        self.orig_to_ticket.remove(&orig_cmd);
        self.active.remove(&ticket);
    }
}

pub(super) static EXECUTED_COMMANDS_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn executed_commands_seq() -> u64 {
    EXECUTED_COMMANDS_SEQ.load(Ordering::Relaxed)
}

pub fn ticket_object_trace(ticket: CommandTicket) -> Option<CommandObjectTrace> {
    with_tracker(|t| t.active.get(&ticket).map(|e| e.trace).or_else(|| t.settled.get(&ticket).map(|e| e.trace)))
}

pub fn take_settled_traced_receipts() -> Vec<TracedCommandReceipt> {
    with_tracker(|t| {
        t.receipt_fifo
            .drain(..)
            .filter_map(|ticket| t.settled.remove(&ticket))
            .map(|entry| TracedCommandReceipt { receipt: entry.receipt, trace: entry.trace })
            .collect()
    })
}

pub(super) static NEXT_TICKET: AtomicU64 = AtomicU64::new(1);
pub(super) static TRACKER: Mutex<Option<Tracker>> = Mutex::new(None);

pub(super) fn with_tracker<R>(f: impl FnOnce(&mut Tracker) -> R) -> R {
    let mut guard = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Tracker::default))
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PendingAdmission {
    pub(super) ticket: CommandTicket,
    pub(super) expected_handler: usize,
    pub(super) orig_cmd: usize,
    pub(super) claimed_by_handler: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct HandlerPostFrame {
    pub(super) ticket: Option<CommandTicket>,
    pub(super) expected_handler: usize,
    pub(super) orig_cmd: usize,
}

thread_local! {
    pub(super) static ADMISSION_STACK: RefCell<Vec<PendingAdmission>> = const { RefCell::new(Vec::new()) };
    pub(super) static HANDLER_POST_STACK: RefCell<Vec<HandlerPostFrame>> = const { RefCell::new(Vec::new()) };
    pub(super) static TRANSFER_DESTROYED_STACK: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    pub(super) static CLEARING_EXEC_STACK: RefCell<Vec<Vec<usize>>> = const { RefCell::new(Vec::new()) };
}

pub(super) struct AdmissionGuard {
    pub(super) admission_depth: usize,
    pub(super) post_depth: usize,
    pub(super) orig_cmd: usize,
}

impl Drop for AdmissionGuard {
    fn drop(&mut self) {
        ADMISSION_STACK.with(|stack| stack.borrow_mut().truncate(self.admission_depth));
        HANDLER_POST_STACK.with(|stack| stack.borrow_mut().truncate(self.post_depth));
        with_tracker(|tracker| {
            tracker.orig_to_ticket.remove(&self.orig_cmd);
        });
    }
}

/// Non-destructively inspects the current stage of `ticket`, returning `None`
/// for an unknown or already-consumed ticket.
pub fn ticket_status(ticket: CommandTicket) -> Option<TicketStatus> {
    with_tracker(|tracker| {
        if let Some(entry) = tracker.active.get(&ticket) {
            return match entry.stage {
                ActiveStage::Admitting => None,
                ActiveStage::Queued => Some(TicketStatus::Queued),
                ActiveStage::Transferred => Some(TicketStatus::Transferred { postponements: entry.postponements }),
            };
        }
        tracker.settled.get(&ticket).map(|entry| TicketStatus::Settled { outcome: entry.receipt.outcome, postponements: entry.receipt.postponements })
    })
}

/// Consumes and returns the unique terminal receipt for `ticket` once it has
/// settled, releasing its tracking slot. Subsequent calls for the same ticket
/// return `None`.
pub fn take_ticket_outcome(ticket: CommandTicket) -> Option<CommandReceipt> {
    with_tracker(|tracker| {
        let receipt = tracker.settled.remove(&ticket)?.receipt;
        if let Some(pos) = tracker.receipt_fifo.iter().position(|&t| t == ticket) {
            tracker.receipt_fifo.remove(pos);
        }
        Some(receipt)
    })
}

/// Drains up to `max` settled command receipts in FIFO completion order,
/// releasing their tracking capacity.
pub fn drain_settled_receipts(max: usize) -> Vec<CommandReceipt> {
    with_tracker(|tracker| tracker.drain(max))
}

/// Drains all currently settled command receipts in FIFO completion order.
pub fn take_settled_receipts() -> Vec<CommandReceipt> {
    drain_settled_receipts(usize::MAX)
}

/// Revokes all posted commands still in flight and consumes their receipts.
/// Previously settled receipts stay queued. Native session, execution-list
/// and incoming-queue teardown instead enqueue revocations for
/// [`take_settled_receipts`] or [`take_ticket_outcome`].
pub fn revoke_pending_tickets() -> Vec<CommandReceipt> {
    with_tracker(|tracker| {
        let mut receipts = Vec::new();
        tracker.revoke_into(None, &mut receipts);
        receipts
    })
}

pub(super) fn on_local_post_pushed(receiving_handler: usize, incoming_cmd: usize) {
    if incoming_cmd == 0 || receiving_handler == 0 {
        return;
    }
    let frame = HANDLER_POST_STACK.with(|stack| stack.borrow().last().copied());
    if let Some(post) = frame {
        observe_choice_push(post, receiving_handler);
    }
    with_tracker(|tracker| {
        *tracker.pending_handler_pushes.entry(receiving_handler).or_default() += 1;
        let Some(HandlerPostFrame { ticket: Some(ticket), expected_handler, orig_cmd }) = frame else {
            return;
        };
        if receiving_handler != expected_handler {
            return;
        }
        if tracker.orig_to_ticket.get(&orig_cmd).copied() != Some(ticket) {
            return;
        }
        if let Some(entry) = tracker.active.get_mut(&ticket) {
            if entry.stage == ActiveStage::Admitting {
                entry.stage = ActiveStage::Queued;
                entry.trace.incoming_cmd = incoming_cmd;
                tracker.incoming_to_ticket.insert(incoming_cmd, (ticket, receiving_handler));
            }
        }
    });
}

pub(super) fn on_local_post_destroyed(orig_cmd: usize) {
    let popped = HANDLER_POST_STACK.with(|stack| stack.borrow_mut().pop());
    let key = if orig_cmd != 0 { orig_cmd } else { popped.map_or(0, |f| f.orig_cmd) };
    if key != 0 {
        with_tracker(|tracker| {
            if let Some(ticket) = tracker.orig_to_ticket.remove(&key) {
                if let Some(entry) = tracker.active.get_mut(&ticket) {
                    entry.trace.orig_destroyed = true;
                }
            }
        });
    }
}

pub(super) fn retire_destroyed_incoming() {
    let destroyed = TRANSFER_DESTROYED_STACK.with(|stack| {
        let mut s = stack.borrow_mut();
        s.last_mut().map(|slot| std::mem::replace(slot, 0)).unwrap_or(0)
    });
    if destroyed != 0 {
        with_tracker(|tracker| {
            tracker.retire_incoming(destroyed);
        });
    }
}

pub(super) fn on_transfer_cloned(handler: usize, incoming_cmd: usize, exec_cmd: usize) {
    retire_destroyed_incoming();
    if exec_cmd == 0 {
        return;
    }
    let mut reused = false;
    let tracked = with_tracker(|tracker| {
        // Even an untracked native command may reuse a freed clone's address.
        if let Some(stale) = tracker.exec_to_ticket.remove(&exec_cmd) {
            tracker.orig_to_ticket.retain(|_, ticket| *ticket != stale.ticket);
            tracker.incoming_to_ticket.retain(|_, (ticket, _)| *ticket != stale.ticket);
            tracker.settle_ticket(stale.ticket, CommandOutcome::Revoked);
            reused = true;
        }
        let Some(&(ticket, expected_handler)) = tracker.incoming_to_ticket.get(&incoming_cmd) else {
            return false;
        };
        if expected_handler != handler {
            return false;
        }
        if let Some(entry) = tracker.active.get_mut(&ticket) {
            entry.stage = ActiveStage::Transferred;
            entry.trace.exec_cmd = exec_cmd;
            tracker.exec_to_ticket.insert(exec_cmd, ExecAssoc { ticket, pending_terminal: None });
            return true;
        }
        false
    });
    if reused {
        pub(super) static REPORTED: AtomicBool = AtomicBool::new(false);
        eu4_harmony_core_base::broken_invariant(&REPORTED, "execution clone reused a tracked command address");
    }
    if tracked {
        TRANSFER_DESTROYED_STACK.with(|stack| {
            let mut s = stack.borrow_mut();
            if let Some(slot) = s.last_mut() {
                *slot = incoming_cmd;
            } else {
                s.push(incoming_cmd);
            }
        });
    }
}

pub(super) fn on_batch_postponed(exec_cmd: usize) {
    if exec_cmd == 0 {
        return;
    }
    with_tracker(|tracker| {
        let Some(assoc) = tracker.exec_to_ticket.get(&exec_cmd) else {
            return;
        };
        if let Some(entry) = tracker.active.get_mut(&assoc.ticket) {
            entry.postponements = entry.postponements.saturating_add(1);
        }
    });
}

pub(super) fn on_batch_marked_terminal(exec_cmd: usize, outcome: CommandOutcome) {
    if outcome == CommandOutcome::Executed {
        EXECUTED_COMMANDS_SEQ.fetch_add(1, Ordering::Relaxed);
    }
    if exec_cmd == 0 {
        return;
    }
    with_tracker(|tracker| {
        if let Some(assoc) = tracker.exec_to_ticket.get_mut(&exec_cmd) {
            assoc.pending_terminal = Some(outcome);
        }
    });
}

pub(super) fn on_batch_command_destroyed(exec_cmd: usize, fallback: CommandOutcome) {
    if exec_cmd == 0 {
        return;
    }
    with_tracker(|tracker| {
        let Some(assoc) = tracker.exec_to_ticket.remove(&exec_cmd) else {
            return;
        };
        tracker.retire_exec(assoc.ticket, assoc.pending_terminal.unwrap_or(fallback));
    });
}
