//! Bounded FIFO ordered input queue, per-ticket delivery/outcome ledger, and
//! acknowledged FIFO output event queue.
//!
//! Invariants:
//! - Duplicate submissions carrying an already-seen [`InputSerial`] in the
//!   current world/viewer context are refused as [`SubmitRefusal::Duplicate`],
//!   while distinct native repeats with distinct [`InputSerial`]s are preserved
//!   in arrival order.
//! - Every admitted [`Ticket`] reserves its single terminal `Settled` receipt
//!   slot in [`OutputEventQueue`] at admission time and holds it across batches
//!   until settled or revoked, while batch-immediate events (`Posted`,
//!   `HoverResolved`, and task writebacks) reserve their slots *before*
//!   simulation dispatch. Unread results and terminal receipts are never
//!   dropped or evicted.
//! - [`TicketLedger`] never evicts an unsettled ticket; when all ledger slots
//!   hold unsettled tickets, new submissions refuse with [`SubmitRefusal::Full`].
//! - Hover invalidation never drops an already-admitted [`InputPayload::HoverScript`]
//!   effect; it marks only its display output obsolete and removes any unread
//!   display result from the event queue.

use super::{
    BindingEpoch, BindingLifetime, CommandReceipt, GameSpeedStep, HoverRouteOutcome, HoverTargetId, InputPayload, InputSerial, IntentSerial, OrderedCommand,
    OrderedInput, PublicationEvent, PublicationRoot, ReceiptTransition, ResolvedHoverEvent, Revision, SubmitRefusal, Ticket, TicketDelivery, TicketOutcome,
    TicketStatus, WindowHoldId, WorldContext, MAX_EXTRA_EVENTS_PER_INPUT, MAX_INPUT_BATCH_PREFIX, MAX_ORDERED_INPUTS, MAX_OUTPUT_EVENTS,
    MAX_RECENT_INPUT_SERIALS, MAX_TRACKED_TICKETS,
};
use std::collections::VecDeque;

/// One admitted ordered input dispatched to the simulation thread as part of a
/// prefix batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DispatchedInput {
    pub admission_order: u64,
    /// All inputs admitted together share the first ticket's number.
    pub submission_group: u64,
    pub through_hold: WindowHoldId,
    pub ticket: Ticket,
    pub serial: InputSerial,
    pub payload: InputPayload,
    /// True if the hover target or binding was invalidated before dispatch; the
    /// simulation thread still runs the script for its side effects, and the
    /// bus suppresses only the obsolete display event and root pin.
    pub display_obsolete: bool,
}

#[derive(Clone, Debug)]
struct QueuedInput {
    admission_order: u64,
    through_hold: WindowHoldId,
    submission_group: u64,
    keep_together: bool,
    ticket: Ticket,
    input: OrderedInput,
    display_obsolete: bool,
}

impl QueuedInput {
    const fn batch_extra_event_slots(&self) -> usize {
        match &self.input.payload {
            // A movement confirmation or message action can both post and return a result.
            InputPayload::Command { command: OrderedCommand::ConfirmMissionCancelMove(_), .. } | InputPayload::StoredGuiAction(_) => MAX_EXTRA_EVENTS_PER_INPUT,
            InputPayload::Command { .. }
            | InputPayload::SampleHeirName { .. }
            | InputPayload::UpdateMessageSettings { .. }
            | InputPayload::ConsoleCommand { .. } => 1,
            InputPayload::HoverScript(_) => {
                if self.display_obsolete {
                    0
                } else {
                    1
                }
            }
            InputPayload::SyncMapSelection { .. }
            | InputPayload::SetMapMode { .. }
            | InputPayload::EconomyPreview(_)
            | InputPayload::Pause(_)
            | InputPayload::ClearCountryInView
            | InputPayload::SetCountryInView { .. } => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LedgerEntry {
    ticket: Ticket,
    serial: InputSerial,
    status: TicketStatus,
    holds_terminal_slot: bool,
}

enum Settlement {
    Posted,
    Dispatched,
    RefusedBeforePost,
}

pub struct SettledTicket {
    pub receipt: CommandReceipt,
    pub had_terminal_slot: bool,
}

pub struct HeadRequirements {
    count: usize,
    pub extra_events: usize,
    pub needs_unpinned_pickup: bool,
}

pub struct DispatchedPrefix {
    pub inputs: Vec<DispatchedInput>,
    pub reserved_in_flight: usize,
}

/// Bounded ledger tracking [`TicketDelivery`] separately from the single
/// terminal [`TicketOutcome`] of each ticket.
pub struct TicketLedger {
    next_id: u64,
    unsettled_count: usize,
    entries: VecDeque<LedgerEntry>,
}

impl Default for TicketLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl TicketLedger {
    pub const fn new() -> Self {
        Self { next_id: 0, unsettled_count: 0, entries: VecDeque::new() }
    }

    pub const fn can_allocate(&self, count: usize) -> bool {
        self.unsettled_count.saturating_add(count) <= MAX_TRACKED_TICKETS
    }

    pub fn issue_with_terminal_slot(&mut self, serial: InputSerial) -> Ticket {
        debug_assert!(self.can_allocate(1), "checked can_allocate before issuing ticket");
        self.next_id = self.next_id.saturating_add(1);
        let ticket = Ticket::new(self.next_id);
        if self.entries.len() >= MAX_TRACKED_TICKETS {
            let pos = self.entries.iter().position(|e| e.status.outcome.is_some()).expect("can_allocate guarantees at least one settled slot");
            self.entries.remove(pos);
        }
        self.unsettled_count += 1;
        self.entries.push_back(LedgerEntry {
            ticket,
            serial,
            status: TicketStatus { serial, delivery: TicketDelivery::Queued, outcome: None },
            holds_terminal_slot: true,
        });
        ticket
    }

    pub fn status(&self, ticket: Ticket) -> Option<TicketStatus> {
        self.entries.iter().find(|e| e.ticket == ticket).map(|e| e.status)
    }

    pub fn mark_dispatched(&mut self, ticket: Ticket) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.ticket == ticket) {
            if entry.status.outcome.is_none() && matches!(entry.status.delivery, TicketDelivery::Queued) {
                entry.status.delivery = TicketDelivery::Dispatched;
            }
        }
    }

    pub fn mark_posted(&mut self, ticket: Ticket) -> Option<CommandReceipt> {
        let entry = self.entries.iter_mut().find(|e| e.ticket == ticket)?;
        if entry.status.outcome.is_some() || entry.status.delivery != TicketDelivery::Dispatched {
            return None;
        }
        entry.status.delivery = TicketDelivery::Posted { postponed_count: 0 };
        Some(CommandReceipt { ticket, serial: entry.serial, transition: ReceiptTransition::Posted })
    }

    /// Increments the postponement counter on an unsettled `Posted` ticket
    /// without spamming unbounded unreserved events into the output queue.
    pub fn record_postponed(&mut self, ticket: Ticket, additional: u32) -> bool {
        if additional == 0 {
            return false;
        }
        let Some(entry) = self.entries.iter_mut().find(|e| e.ticket == ticket) else {
            return false;
        };
        if entry.status.outcome.is_some() {
            return false;
        }
        let TicketDelivery::Posted { postponed_count } = &mut entry.status.delivery else {
            return false;
        };
        *postponed_count = postponed_count.saturating_add(additional);
        true
    }

    pub fn settle_posted(
        &mut self,
        ticket: Ticket,
        outcome: TicketOutcome,
        revision: Option<Revision>,
        settled_speed: Option<GameSpeedStep>,
    ) -> Option<SettledTicket> {
        self.settle(ticket, outcome, Settlement::Posted, revision, settled_speed)
    }

    pub fn settle_dispatched(&mut self, ticket: Ticket, outcome: TicketOutcome, applied_revision: Option<Revision>) -> Option<SettledTicket> {
        self.settle(ticket, outcome, Settlement::Dispatched, applied_revision, None)
    }

    pub fn mark_refused_before_post(&mut self, ticket: Ticket, outcome: TicketOutcome) -> Option<SettledTicket> {
        self.settle(ticket, outcome, Settlement::RefusedBeforePost, None, None)
    }

    fn settle(
        &mut self,
        ticket: Ticket,
        outcome: TicketOutcome,
        transition: Settlement,
        applied_revision: Option<Revision>,
        settled_speed: Option<GameSpeedStep>,
    ) -> Option<SettledTicket> {
        let entry = self.entries.iter_mut().find(|e| e.ticket == ticket)?;
        if entry.status.outcome.is_some() {
            return None;
        }
        let postponed_count = match (entry.status.delivery, transition) {
            (TicketDelivery::Posted { postponed_count }, Settlement::Posted) => postponed_count,
            (TicketDelivery::Dispatched, Settlement::Dispatched) => 0,
            (TicketDelivery::Dispatched, Settlement::RefusedBeforePost) => {
                entry.status.delivery = TicketDelivery::RefusedBeforePost;
                0
            }
            _ => return None,
        };
        entry.status.outcome = Some(outcome);
        self.unsettled_count -= 1;
        Some(SettledTicket {
            receipt: CommandReceipt {
                ticket,
                serial: entry.serial,
                transition: ReceiptTransition::Settled { outcome, postponed_count, applied_revision, settled_speed },
            },
            had_terminal_slot: std::mem::take(&mut entry.holds_terminal_slot),
        })
    }

    /// Settles every unposted unsettled ticket as [`TicketOutcome::Revoked`]
    /// on a viewer switch within the same world, preserving already-`Posted`
    /// tickets and returning the terminal receipts to emit into their reserved
    /// slots.
    pub fn revoke_unposted_for_viewer_switch(&mut self) -> Vec<SettledTicket> {
        self.revoke(false)
    }

    pub fn revoke_all_for_world_reset(&mut self) -> Vec<SettledTicket> {
        self.revoke(true)
    }

    fn revoke(&mut self, include_posted: bool) -> Vec<SettledTicket> {
        let mut receipts = Vec::new();
        for entry in &mut self.entries {
            if entry.status.outcome.is_some() {
                continue;
            }
            let postponed_count = match entry.status.delivery {
                TicketDelivery::Posted { .. } if !include_posted => continue,
                TicketDelivery::Posted { postponed_count } => postponed_count,
                _ => {
                    entry.status.delivery = TicketDelivery::RefusedBeforePost;
                    0
                }
            };
            self.unsettled_count -= 1;
            entry.status.outcome = Some(TicketOutcome::Revoked);
            receipts.push(SettledTicket {
                receipt: CommandReceipt {
                    ticket: entry.ticket,
                    serial: entry.serial,
                    transition: ReceiptTransition::Settled { outcome: TicketOutcome::Revoked, postponed_count, applied_revision: None, settled_speed: None },
                },
                had_terminal_slot: std::mem::take(&mut entry.holds_terminal_slot),
            });
        }
        receipts
    }
}

/// Bounded FIFO ordered input queue.
pub struct OrderedInputQueue {
    pending: VecDeque<QueuedInput>,
    recent_serials: VecDeque<InputSerial>,
    in_flight_hovers: Vec<(HoverTargetId, BindingLifetime, bool)>,
}

pub struct Admission<'a> {
    pub first_order: Option<u64>,
    pub in_flight_speed_tickets: &'a mut std::collections::BTreeSet<Ticket>,
    pub context: Option<WorldContext>,
    pub binding_epoch: BindingEpoch,
    pub through_hold: WindowHoldId,
}

impl Default for OrderedInputQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl OrderedInputQueue {
    pub const fn new() -> Self {
        Self { pending: VecDeque::new(), recent_serials: VecDeque::new(), in_flight_hovers: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn has_pending_pause(&self) -> bool {
        self.pending.iter().any(|item| matches!(item.input.payload, InputPayload::Pause(_)))
    }

    pub fn count_through(&self, cutoff: u64) -> usize {
        self.pending.partition_point(|item| item.admission_order <= cutoff)
    }

    pub fn head_admission_order(&self) -> Option<u64> {
        self.pending.front().map(|item| item.admission_order)
    }

    /// An entire movement submission must fit, including any live hover
    /// that needs a matching publication. Other inputs may run individually.
    pub fn head_requirements(&self) -> Option<HeadRequirements> {
        let head = self.pending.front()?;
        let mut requirements = HeadRequirements { count: 0, extra_events: 0, needs_unpinned_pickup: false };
        for item in self.pending.iter().take_while(|item| item.submission_group == head.submission_group) {
            requirements.count += 1;
            requirements.extra_events += item.batch_extra_event_slots();
            requirements.needs_unpinned_pickup |= item.input.payload.may_pin_hover_root() && !item.display_obsolete;
            if !head.keep_together {
                break;
            }
        }
        Some(requirements)
    }

    /// Atomically validates and admits `inputs` in FIFO order (all-or-nothing),
    /// reserving one terminal receipt slot per ticket in `events`.
    pub fn admit_batch(
        &mut self,
        inputs: Vec<OrderedInput>,
        next_admission_order: &mut u64,
        admission: Admission<'_>,
        ledger: &mut TicketLedger,
        events: &mut OutputEventQueue,
    ) -> Result<Vec<Ticket>, SubmitRefusal> {
        let Admission { first_order, context, binding_epoch, through_hold, in_flight_speed_tickets } = admission;
        let Some(ctx) = context else {
            return Err(SubmitRefusal::Expired);
        };
        if inputs.is_empty() {
            return Ok(Vec::new());
        }

        // 1. Validate context & press stamps across every item first (`Expired`).
        for input in &inputs {
            if input.session != ctx.session || input.incarnation != ctx.incarnation || input.viewer_serial != ctx.viewer_serial {
                return Err(SubmitRefusal::Expired);
            }
            match &input.payload {
                InputPayload::Command { command: OrderedCommand::ExecuteDecision { decision_name, .. }, .. } => {
                    decision_name.validate().map_err(|_| SubmitRefusal::InvalidName)?;
                }
                InputPayload::Command { command: OrderedCommand::CustomButton(click), .. } => {
                    click.button_name.validate().map_err(|_| SubmitRefusal::InvalidName)?;
                }
                InputPayload::Command { command: OrderedCommand::ConfirmMissionCancelMove(confirm), .. }
                    if confirm.armies.len() > crate::commands::movement::MAX_GROUP =>
                {
                    return Err(SubmitRefusal::Full);
                }
                InputPayload::HoverScript(hover) if !hover.scope.valid_name() || !hover.hit.valid_names() => return Err(SubmitRefusal::InvalidName),
                _ => {}
            }
            if let Some(press) = input.press {
                let payload_binding = match &input.payload {
                    InputPayload::Command { binding, .. } => Some(*binding),
                    InputPayload::HoverScript(hover) => Some(hover.binding),
                    InputPayload::EconomyPreview(_)
                    | InputPayload::Pause(_)
                    | InputPayload::ClearCountryInView
                    | InputPayload::SetCountryInView { .. }
                    | InputPayload::SyncMapSelection { .. }
                    | InputPayload::SetMapMode { .. }
                    | InputPayload::StoredGuiAction(_)
                    | InputPayload::SampleHeirName { .. }
                    | InputPayload::UpdateMessageSettings { .. }
                    | InputPayload::ConsoleCommand { .. } => None,
                };
                if press.session != ctx.session
                    || press.incarnation != ctx.incarnation
                    || press.viewer_serial != ctx.viewer_serial
                    || press.binding_epoch != binding_epoch
                    || payload_binding.is_some_and(|b| press.binding != b)
                {
                    return Err(SubmitRefusal::Expired);
                }
            }
        }

        // 2. Validate serial uniqueness against history, queue, and siblings in this batch (`Duplicate`).
        for (idx, input) in inputs.iter().enumerate() {
            if self.recent_serials.contains(&input.serial)
                || self.pending.iter().any(|q| q.input.serial == input.serial)
                || inputs[..idx].iter().any(|earlier| earlier.serial == input.serial)
            {
                return Err(SubmitRefusal::Duplicate);
            }
        }

        // 3. Validate input queue, ticket ledger, and terminal receipt slot capacities (`Full`).
        let count = inputs.len();
        if self.pending.len().saturating_add(count) > MAX_ORDERED_INPUTS || !ledger.can_allocate(count) || !events.reserve_ticket_terminal_slots(count) {
            return Err(SubmitRefusal::Full);
        }

        let keep_together = inputs.iter().any(|input| {
            matches!(
                input.payload,
                InputPayload::Command {
                    command: OrderedCommand::ConfirmMissionCancelMove(_) | OrderedCommand::CancelUnitMission { .. } | OrderedCommand::MoveUnits { .. },
                    ..
                }
            )
        });
        let mut tickets = Vec::with_capacity(count);
        let mut first_ticket = None;
        let first = first_order.unwrap_or_else(|| {
            *next_admission_order += count as u64;
            *next_admission_order - count as u64 + 1
        });
        let start = self.pending.partition_point(|item| item.admission_order < first);
        for (offset, input) in inputs.into_iter().enumerate() {
            let ticket = ledger.issue_with_terminal_slot(input.serial);
            if matches!(input.payload, InputPayload::Command { command: OrderedCommand::ChangeSpeed(_), .. }) {
                in_flight_speed_tickets.insert(ticket);
            }
            if self.recent_serials.len() >= MAX_RECENT_INPUT_SERIALS {
                self.recent_serials.pop_front();
            }
            self.recent_serials.push_back(input.serial);
            let submission_group = *first_ticket.get_or_insert(ticket.get());
            self.pending.insert(
                start + offset,
                QueuedInput { admission_order: first + offset as u64, through_hold, submission_group, keep_together, ticket, input, display_obsolete: false },
            );
            tickets.push(ticket);
        }
        Ok(tickets)
    }

    /// Takes a finite prefix in FIFO order whose extra batch events + `writeback_budget`
    /// fit within `available_event_slots`. Never skips past a blocked prefix item.
    pub fn take_dispatch_prefix(
        &mut self,
        available_event_slots: usize,
        writeback_budget: usize,
        pickup_pinned: bool,
        ledger: &mut TicketLedger,
        remaining_at_entry: usize,
    ) -> Option<DispatchedPrefix> {
        if self.pending.is_empty() || available_event_slots < writeback_budget {
            return None;
        }
        let max_extra = available_event_slots - writeback_budget;
        let mut batch = Vec::new();
        let mut extra_events = 0usize;

        let max_items = MAX_INPUT_BATCH_PREFIX.min(remaining_at_entry);
        while batch.len() < max_items {
            let Some(HeadRequirements { count, extra_events: needed_extra, needs_unpinned_pickup }) = self.head_requirements() else { break };
            if pickup_pinned && needs_unpinned_pickup {
                break;
            }
            // Only the first submission may exceed the usual prefix.
            let limit = if batch.is_empty() { remaining_at_entry } else { max_items };
            if batch.len() + count > limit || extra_events + needed_extra > max_extra {
                break;
            }
            extra_events += needed_extra;
            for _ in 0..count {
                let item = self.pending.pop_front().expect("checked front");
                ledger.mark_dispatched(item.ticket);
                if let InputPayload::HoverScript(hover) = &item.input.payload {
                    self.in_flight_hovers.push((hover.target, hover.binding, false));
                }
                batch.push(DispatchedInput {
                    admission_order: item.admission_order,
                    submission_group: item.submission_group,
                    through_hold: item.through_hold,
                    ticket: item.ticket,
                    serial: item.input.serial,
                    payload: item.input.payload,
                    display_obsolete: item.display_obsolete,
                });
            }
        }

        if batch.is_empty() {
            return None;
        }
        Some(DispatchedPrefix { inputs: batch, reserved_in_flight: extra_events + writeback_budget })
    }

    pub fn finish_in_flight_batch(&mut self) {
        self.in_flight_hovers = Vec::new();
    }

    pub fn is_in_flight_hover_obsolete(&self, target: HoverTargetId, binding: BindingLifetime) -> bool {
        self.in_flight_hovers.contains(&(target, binding, true))
    }

    pub fn mark_hover_target_obsolete(&mut self, target: HoverTargetId) -> bool {
        self.mark_hover_obsolete(|id, _| id == target)
    }

    pub fn mark_hover_binding_obsolete(&mut self, binding: BindingLifetime) -> bool {
        self.mark_hover_obsolete(|_, lifetime| lifetime == binding)
    }

    /// Only pending changes can lower the event capacity required for dispatch.
    fn mark_hover_obsolete(&mut self, matches: impl Fn(HoverTargetId, BindingLifetime) -> bool) -> bool {
        let mut marked_pending = false;
        for item in &mut self.pending {
            if let InputPayload::HoverScript(hover) = &item.input.payload {
                if !item.display_obsolete && matches(hover.target, hover.binding) {
                    item.display_obsolete = true;
                    marked_pending = true;
                }
            }
        }
        for (target, binding, obsolete) in &mut self.in_flight_hovers {
            if matches(*target, *binding) {
                *obsolete = true;
            }
        }
        marked_pending
    }

    pub fn clear_and_release(&mut self) {
        *self = Self::new();
    }
}

#[derive(Clone, Debug)]
struct UnacknowledgedBatch {
    variable_bytes: usize,
    ack_id: u64,
    slot_count: usize,
    hover_event_ids: Vec<u64>,
}

/// Internal token acknowledging that a consumed [`EventBatch`] has been
/// absorbed by the GUI thread, releasing its reserved FIFO event queue capacity
/// and completing the event half of any hover root pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EventAck {
    pub ack_id: u64,
    pub epoch: BindingEpoch,
}

pub trait EventOwner: Sync {
    fn acknowledge_events(&self, ack: EventAck) -> bool;
}

/// Batch of FIFO notifications, command receipts, and root-bound hover results
/// returned once by `Executor::take_events`.
///
/// Calling [`Self::acknowledge`] (or dropping the batch) releases its bounded
/// event queue capacity under the mailbox lock, completes the event half of any
/// hover root pin, and wakes waiting simulation work.
#[must_use = "process events before acknowledging or dropping the batch"]
pub struct EventBatch<'a> {
    executor: Option<&'a dyn EventOwner>,
    events: Vec<PublicationEvent>,
    ack: Option<EventAck>,
}

impl<'a> EventBatch<'a> {
    pub fn empty() -> Self {
        Self { executor: None, events: Vec::new(), ack: None }
    }

    pub fn new(executor: &'a dyn EventOwner, events: Vec<PublicationEvent>, ack: Option<EventAck>) -> Self {
        Self { executor: Some(executor), events, ack }
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn events(&self) -> &[PublicationEvent] {
        &self.events
    }

    /// Acknowledges consumption of this batch, releasing bounded event queue
    /// capacity and waking waiting simulation work.
    pub fn acknowledge(mut self) -> bool {
        self.events.clear();
        match (self.executor.take(), self.ack.take()) {
            (Some(executor), Some(ack)) => executor.acknowledge_events(ack),
            _ => false,
        }
    }
}

impl std::fmt::Debug for EventBatch<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EventBatch").field("events", &self.events).field("ack", &self.ack).finish()
    }
}

impl Drop for EventBatch<'_> {
    fn drop(&mut self) {
        if let (Some(executor), Some(ack)) = (self.executor.take(), self.ack.take()) {
            let _ = executor.acknowledge_events(ack);
        }
    }
}

/// Bounded FIFO output event queue that never evicts unread results or loses
/// pre-reserved terminal receipts.
pub struct OutputEventQueue {
    variable_bytes: usize,
    epoch: BindingEpoch,
    next_event_id: u64,
    next_ack_id: u64,
    unread: VecDeque<(u64, PublicationEvent)>,
    unacknowledged: Vec<UnacknowledgedBatch>,
    unacknowledged_slots: usize,
    reserved_in_flight: usize,
    reserved_ticket_terminals: usize,
}

impl Default for OutputEventQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputEventQueue {
    pub const fn new() -> Self {
        Self {
            epoch: BindingEpoch::new(1),
            next_event_id: 0,
            next_ack_id: 0,
            unread: VecDeque::new(),
            unacknowledged: Vec::new(),
            unacknowledged_slots: 0,
            variable_bytes: 0,
            reserved_in_flight: 0,
            reserved_ticket_terminals: 0,
        }
    }

    pub fn has_unread(&self) -> bool {
        !self.unread.is_empty()
    }

    /// Includes batches held by the interface until their acknowledgment.
    pub fn variable_bytes(&self) -> usize {
        self.variable_bytes
    }

    pub fn unread_len(&self) -> usize {
        self.unread.len()
    }

    pub fn occupied_slots(&self) -> usize {
        self.unread.len().saturating_add(self.unacknowledged_slots).saturating_add(self.reserved_in_flight).saturating_add(self.reserved_ticket_terminals)
    }

    pub fn available_slots(&self) -> usize {
        MAX_OUTPUT_EVENTS.saturating_sub(self.occupied_slots())
    }

    pub fn reserve_ticket_terminal_slots(&mut self, slots: usize) -> bool {
        if slots > self.available_slots() {
            return false;
        }
        self.reserved_ticket_terminals += slots;
        true
    }

    pub fn push_settled(&mut self, settled: SettledTicket) {
        if settled.had_terminal_slot {
            self.push_ticket_terminal_receipt(settled.receipt);
        }
    }

    /// Pushes a terminal [`CommandReceipt`] using the ticket's permanent
    /// pre-reserved terminal slot (guaranteed never to overflow or drop).
    fn push_ticket_terminal_receipt(&mut self, receipt: CommandReceipt) -> u64 {
        debug_assert!(self.reserved_ticket_terminals > 0, "terminal receipt pushed without ticket reservation");
        self.reserved_ticket_terminals = self.reserved_ticket_terminals.saturating_sub(1);
        self.next_event_id = self.next_event_id.saturating_add(1);
        let id = self.next_event_id;
        self.unread.push_back((id, PublicationEvent::Receipt(receipt)));
        id
    }

    pub fn reserve_in_flight(&mut self, slots: usize) -> bool {
        if slots > self.available_slots() {
            return false;
        }
        self.reserved_in_flight += slots;
        true
    }

    pub fn release_unused_in_flight(&mut self, unused_slots: usize) {
        self.reserved_in_flight = self.reserved_in_flight.saturating_sub(unused_slots);
    }

    /// Pushes one event using a pre-reserved in-flight batch slot.
    pub fn push_from_in_flight(&mut self, event: PublicationEvent) -> u64 {
        debug_assert!(self.reserved_in_flight > 0, "output event pushed without pre-reserved in-flight slot");
        self.reserved_in_flight = self.reserved_in_flight.saturating_sub(1);
        self.next_event_id = self.next_event_id.saturating_add(1);
        let id = self.next_event_id;
        self.variable_bytes += event.variable_bytes();
        self.unread.push_back((id, event));
        id
    }

    pub fn push_posted_receipt_reserved(&mut self, receipt: CommandReceipt) -> u64 {
        self.push_from_in_flight(PublicationEvent::Receipt(receipt))
    }

    #[expect(clippy::too_many_arguments, reason = "constructs complete hover resolution record in one atomic reservation step")]
    pub fn push_hover_reserved(
        &mut self,
        ticket: Ticket,
        serial: InputSerial,
        target: HoverTargetId,
        intent: IntentSerial,
        binding: BindingLifetime,
        root: PublicationRoot,
        outcome: HoverRouteOutcome,
    ) -> u64 {
        self.push_from_in_flight(PublicationEvent::HoverResolved(Box::new(ResolvedHoverEvent { ticket, serial, target, intent, binding, root, outcome })))
    }

    /// Consumes all currently unread FIFO events once, retaining their slot
    /// count in `unacknowledged` until [`Self::acknowledge`] runs.
    pub fn take_events<'a>(&mut self, executor: &'a dyn EventOwner) -> EventBatch<'a> {
        if self.unread.is_empty() {
            return EventBatch::empty();
        }
        let slot_count = self.unread.len();
        let mut events = Vec::with_capacity(slot_count);
        let mut hover_event_ids = Vec::new();
        let mut variable_bytes = 0;
        while let Some((id, ev)) = self.unread.pop_front() {
            if matches!(ev, PublicationEvent::HoverResolved(_)) {
                hover_event_ids.push(id);
            }
            variable_bytes += ev.variable_bytes();
            events.push(ev);
        }
        self.next_ack_id = self.next_ack_id.saturating_add(1);
        let ack_id = self.next_ack_id;
        let epoch = self.epoch;
        self.unacknowledged_slots += slot_count;
        self.unacknowledged.push(UnacknowledgedBatch { ack_id, slot_count, variable_bytes, hover_event_ids });
        EventBatch::new(executor, events, Some(EventAck { ack_id, epoch }))
    }

    /// Acknowledges consumption of an [`EventBatch`], releasing its reserved
    /// capacity and returning any hover event IDs whose event-side pin is now satisfied.
    pub fn acknowledge(&mut self, ack: EventAck) -> Option<Vec<u64>> {
        if ack.epoch != self.epoch {
            return None;
        }
        let pos = self.unacknowledged.iter().position(|b| b.ack_id == ack.ack_id)?;
        let record = self.unacknowledged.remove(pos);
        self.variable_bytes -= record.variable_bytes;
        self.unacknowledged_slots = self.unacknowledged_slots.saturating_sub(record.slot_count);
        Some(record.hover_event_ids)
    }

    fn discard_hovers(&mut self, discard: impl Fn(&ResolvedHoverEvent) -> bool) -> usize {
        let before = self.unread.len();
        self.unread.retain(|(_, ev)| {
            if matches!(ev, PublicationEvent::HoverResolved(h) if discard(h)) {
                self.variable_bytes -= ev.variable_bytes();
                return false;
            }
            true
        });
        before - self.unread.len()
    }

    pub fn discard_hover_target(&mut self, target: HoverTargetId) -> usize {
        self.discard_hovers(|h| h.target == target)
    }

    pub fn discard_hover_binding(&mut self, binding: BindingLifetime) -> usize {
        self.discard_hovers(|h| h.binding == binding)
    }

    pub fn discard_viewer_outputs(&mut self, root: PublicationRoot) {
        self.unread.retain(|(_, ev)| {
            let keep = match ev {
                PublicationEvent::Receipt(_) => true,
                PublicationEvent::HoverResolved(_) => false,
                PublicationEvent::Writeback(w) => w.root.is_some_and(|r| {
                    r.same_context(&root)
                        || (matches!(w.kind, super::WritebackKind::ConsoleOutput { .. }) && r.incarnation == root.incarnation && r.session == root.session)
                }),
            };
            if !keep {
                self.variable_bytes -= ev.variable_bytes();
            }
            keep
        });
    }

    pub fn unread_receipts(&self) -> impl Iterator<Item = CommandReceipt> + '_ {
        self.unread.iter().filter_map(|(_, ev)| match ev {
            PublicationEvent::Receipt(r) => Some(*r),
            _ => None,
        })
    }

    pub fn revoke_and_release(&mut self, next_epoch: BindingEpoch) {
        self.epoch = next_epoch;
        self.unread = VecDeque::new();
        self.unacknowledged = Vec::new();
        self.unacknowledged_slots = 0;
        self.variable_bytes = 0;
        self.reserved_in_flight = 0;
        self.reserved_ticket_terminals = 0;
    }
}
