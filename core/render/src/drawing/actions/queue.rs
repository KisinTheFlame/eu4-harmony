use super::{event, Binding};
use crate::drawing::{
    self, panels,
    publication::{
        self, world_executor, BindingLifetime, ClickCustomButton, InputPayload, OrderedCommand, OrderedInput, PressStamp, TicketDelivery, TicketOutcome,
        WarTaxesSnapshot,
    },
};
use eu4_harmony_core_native::{memory::Memory, objects::campaign::Tag};
use eu4_harmony_core_world::commands::{DecisionSeed, EventNumber, EventOptionIndex, QuestionId};
use publication::ScriptedName;
pub use publication::SubmitRefusal as Refusal;
use std::{collections::VecDeque, sync::Mutex};

#[cfg(test)]
mod tests;

const LIMIT: usize = 256;

/// Only these actions require an exclusive pass over native interface state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Navigate(panels::Intent),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Native(Order),
    Domain {
        binding: Binding,
        actor: Option<Tag>,
        command: publication::DomainCommand,
    },
    LocalGui {
        binding: Binding,
        id: panels::local_actions::LocalActionId,
    },
    Time {
        binding: Binding,
        control: super::TimeControl,
    },
    EventOption {
        binding: Binding,
        window_lifetime: BindingLifetime,
        actor: Tag,
        pending_id: QuestionId,
        event_id: EventNumber,
        seed: i32,
        option: EventOptionIndex,
    },
    Decision {
        binding: Binding,
        actor: Tag,
        decision_name: ScriptedName,
        seed: DecisionSeed,
    },
    WarTaxes {
        actor: Tag,
        raised: bool,
        lifetime: BindingLifetime,
    },
    CustomButton {
        command: ClickCustomButton,
        lifetime: BindingLifetime,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoundAction {
    generation: u64,
    pub(super) target: Target,
}

pub(super) fn bind(order: Order) -> BoundAction {
    QUEUE.lock().unwrap().bind(order)
}

pub(in crate::drawing) fn war_taxes_order(snap: &WarTaxesSnapshot, lifetime: BindingLifetime) -> BoundAction {
    BoundAction { generation: generation(), target: Target::WarTaxes { actor: snap.actor, raised: snap.raised, lifetime } }
}

pub(in crate::drawing) fn custom_button_order(command: ClickCustomButton, lifetime: BindingLifetime) -> BoundAction {
    BoundAction { generation: generation(), target: Target::CustomButton { command, lifetime } }
}

pub fn war_taxes(actor: Tag, raised: bool) -> BoundAction {
    BoundAction { generation: generation(), target: Target::WarTaxes { actor, raised, lifetime: BindingLifetime::NONE } }
}

pub(in crate::drawing) fn generation() -> u64 {
    QUEUE.lock().unwrap().generation
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    /// The native sender returned or navigation was reconciled. Only
    /// the simulation's subsequent publication can confirm the effect.
    Posted,
    Rejected,
    /// The world changed or the bounded receipt history rolled over.
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ticket {
    Native(u64),
    Ordered(publication::Ticket),
}

impl Ticket {
    pub(in crate::drawing) fn cancel_navigation(self) -> bool {
        let mut q = QUEUE.lock().unwrap();
        let Some(index) = q.pending.iter().position(|r| r.ticket == self && matches!(r.order, Order::Navigate(_))) else { return false };
        q.pending.remove(index);
        q.record_receipt(self, Status::Rejected);
        true
    }
    pub fn status(self) -> Status {
        let Self::Ordered(ticket) = self else { return QUEUE.lock().unwrap().status(self) };
        let Some(status) = world_executor().ticket_status(ticket) else { return Status::Expired };
        match status.outcome {
            Some(TicketOutcome::Revoked) => Status::Expired,
            Some(TicketOutcome::Rejected | TicketOutcome::Discarded) => Status::Rejected,
            Some(TicketOutcome::Executed | TicketOutcome::ExecutedDisplayDropped) => Status::Posted,
            None if matches!(status.delivery, TicketDelivery::Posted { .. }) => Status::Posted,
            None => Status::Pending,
        }
    }
}

// Keep the original GUI identity through Posted, even when Settled is
// already waiting in the same batch. Never look up a new row by name.
static PENDING: Mutex<Vec<(publication::Ticket, Target)>> = Mutex::new(Vec::new());

pub(in crate::drawing) fn posted(m: &Memory, ticket: publication::Ticket) {
    let target = PENDING.lock().unwrap().iter().find(|(t, _)| *t == ticket).map(|(_, target)| target.clone());
    if let Some(Target::EventOption { binding, window_lifetime, pending_id, .. }) = target {
        event::posted(m, binding.host, window_lifetime, pending_id);
    }
}

pub(in crate::drawing) fn settled(ticket: publication::Ticket) {
    PENDING.lock().unwrap().retain(|(t, _)| *t != ticket);
}

impl Target {
    pub(super) fn binding(&self) -> Option<Binding> {
        match self {
            Self::Domain { binding, .. }
            | Self::LocalGui { binding, .. }
            | Self::Time { binding, .. }
            | Self::EventOption { binding, .. }
            | Self::Decision { binding, .. } => Some(*binding),
            _ => None,
        }
    }

    fn conflicts(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::EventOption { pending_id, .. }, Self::EventOption { pending_id: other, .. }) => pending_id == other,
            (Self::Domain { binding, .. }, Self::Domain { binding: other, .. }) | (Self::Decision { binding, .. }, Self::Decision { binding: other, .. }) => {
                binding.stamp.binding == other.stamp.binding
            }
            (Self::WarTaxes { actor, raised, .. }, Self::WarTaxes { actor: a, raised: r, .. }) => actor == a && raised == r,
            _ => false,
        }
    }
}

impl BoundAction {
    pub(super) fn new(target: Target) -> Self {
        Self { generation: generation(), target }
    }

    fn live(&self) -> bool {
        self.target.binding().is_none_or(|b| world_executor().validate_press(b.stamp, b.stamp.binding) && super::published(b.owner).as_ref() == Some(self))
    }

    pub fn custom_button_command(&self) -> Option<&ClickCustomButton> {
        match &self.target {
            Target::CustomButton { command, .. } => Some(command),
            _ => None,
        }
    }

    pub fn is_war_taxes(&self) -> bool {
        matches!(self.target, Target::WarTaxes { .. })
    }

    pub(in crate::drawing) fn accepts_native(&self, current: Option<&Self>) -> bool {
        if current != Some(self) || self.generation != generation() {
            return false;
        }
        self.live() && !PENDING.lock().unwrap().iter().any(|(_, other)| self.target.conflicts(other))
    }

    pub(in crate::drawing) fn lifetime(&self) -> BindingLifetime {
        match self.target {
            Target::WarTaxes { lifetime, .. } | Target::CustomButton { lifetime, .. } => lifetime,
            Target::Native(_) => BindingLifetime::NONE,
            Target::Domain { binding, .. }
            | Target::LocalGui { binding, .. }
            | Target::Time { binding, .. }
            | Target::Decision { binding, .. }
            | Target::EventOption { binding, .. } => binding.stamp.binding,
        }
    }

    pub fn enqueue(&self) -> Result<Ticket, Refusal> {
        self.enqueue_with_press(world_executor().capture_press(self.lifetime()))
    }

    pub fn enqueue_with_press(&self, stamp: Option<PressStamp>) -> Result<Ticket, Refusal> {
        self.enqueue_serial(stamp, panels::next_input_serial())
    }

    pub(super) fn enqueue_serial(&self, stamp: Option<PressStamp>, serial: publication::InputSerial) -> Result<Ticket, Refusal> {
        if self.generation != generation() || !self.live() {
            return Err(Refusal::Expired);
        }
        if matches!(self.target, Target::Native(_)) {
            return QUEUE.lock().unwrap().enqueue(self.clone());
        }
        let press = stamp.filter(|s| world_executor().validate_press(*s, self.lifetime())).ok_or(Refusal::Expired)?;
        let command = match &self.target {
            Target::Time { control, .. } => return super::time::enqueue_serial(*control, press, serial).map(Ticket::Ordered),
            Target::LocalGui { .. } => return Err(Refusal::Expired),
            Target::Domain { actor, command, .. } => OrderedCommand::Domain { actor: *actor, command: command.clone() },
            Target::Native(_) => unreachable!(),
            Target::WarTaxes { actor, raised, .. } => OrderedCommand::WarTaxes { actor: *actor, expected_raised: *raised, target_raised: !*raised },
            Target::EventOption { actor, pending_id, event_id, seed, option, .. } => {
                OrderedCommand::SelectEventOption { actor: *actor, pending_id: *pending_id, event_id: *event_id, seed: *seed, option: *option }
            }
            Target::Decision { actor, decision_name, seed, .. } => {
                OrderedCommand::ExecuteDecision { actor: *actor, decision_name: decision_name.clone(), seed: *seed }
            }
            Target::CustomButton { command, .. } => OrderedCommand::CustomButton(command.clone()),
        };
        let payload = InputPayload::Command { binding: self.lifetime(), command };
        let input = OrderedInput::new(serial, press.session, press.incarnation, press.viewer_serial, payload).with_press(press);
        let mut pending = PENDING.lock().unwrap();
        if pending.iter().any(|(_, other)| self.target.conflicts(other)) {
            return Err(Refusal::Duplicate);
        }
        let result = world_executor().submit(input);
        #[cfg(feature = "dev")]
        if result == Err(Refusal::Full) {
            let kind = match &self.target {
                Target::WarTaxes { .. } => "war_taxes",
                Target::CustomButton { .. } => "custom_button",
                Target::EventOption { .. } => "event",
                Target::Decision { .. } => "decision",
                Target::Domain { .. } => "domain",
                Target::LocalGui { .. } | Target::Time { .. } | Target::Native(_) => unreachable!(),
            };
            log!("publication: input_refused kind={kind} reason=full");
        }
        let ticket = result?;
        if self.custom_button_command().is_some() {
            panels::scripted::count_click();
        } else {
            pending.push((ticket, self.target.clone()));
        }
        Ok(Ticket::Ordered(ticket))
    }
}

#[derive(Clone)]
struct Request {
    ticket: Ticket,
    order: Order,
}

struct Receipt {
    ticket: Ticket,
    status: Status,
}

struct Queue {
    generation: u64,
    last: u64,
    pending: VecDeque<Request>,
    sending: Option<Request>,
    history: VecDeque<Receipt>,
}

impl Queue {
    const fn new() -> Self {
        Self { generation: 0, last: 0, pending: VecDeque::new(), sending: None, history: VecDeque::new() }
    }

    fn bind(&self, order: Order) -> BoundAction {
        BoundAction { generation: self.generation, target: Target::Native(order) }
    }

    fn active_count(&self) -> usize {
        self.pending.len() + usize::from(self.sending.is_some())
    }

    fn enqueue(&mut self, action: BoundAction) -> Result<Ticket, Refusal> {
        if action.generation != self.generation {
            return Err(Refusal::Expired);
        }
        let Target::Native(order) = action.target else { return Err(Refusal::Expired) };

        if self.active_count() >= LIMIT {
            return Err(Refusal::Full);
        }
        self.last += 1;
        let ticket = Ticket::Native(self.last);
        self.pending.push_back(Request { ticket, order });
        Ok(ticket)
    }

    fn record_receipt(&mut self, ticket: Ticket, status: Status) {
        if self.history.len() == LIMIT {
            self.history.pop_front();
        }
        self.history.push_back(Receipt { ticket, status });
    }

    fn status(&self, ticket: Ticket) -> Status {
        if self.pending.iter().chain(&self.sending).any(|r| r.ticket == ticket) {
            return Status::Pending;
        }
        self.history.iter().find(|r| r.ticket == ticket).map_or(Status::Expired, |r| r.status)
    }

    fn reset(&mut self) {
        self.generation += 1;
        self.pending.clear();
        self.sending = None;
        self.history.clear();
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());

pub(super) fn reset() {
    QUEUE.lock().unwrap().reset();
    PENDING.lock().unwrap().clear();
}

#[derive(Default)]
pub(in crate::drawing) struct ReplayReport {
    pub attempted: bool,
    pub interface_changed: bool,
    pub lost_navigation: bool,
}

pub(in crate::drawing) fn replay(m: &Memory) -> ReplayReport {
    let _pass = panels::GuiPassGuard::enter(m, None);
    drain(&QUEUE, |Order::Navigate(intent)| panels::reconcile(m, panels::gui_idler_addr(), *intent), || drawing::TURN.with(drawing::Scheduler::cancelled))
}

fn drain(queue: &Mutex<Queue>, mut post: impl FnMut(&Order) -> eu4_harmony_core_base::Result<()>, cancelled: impl Fn() -> bool) -> ReplayReport {
    let mut q = queue.lock().unwrap();
    let mut report = ReplayReport::default();
    if q.sending.is_some() {
        return report;
    }
    let generation = q.generation;
    let through = q.last;
    loop {
        if !report.lost_navigation && cancelled() {
            break;
        }
        let Some(request) = q.pending.pop_front_if(|r| matches!(r.ticket, Ticket::Native(n) if n <= through)) else { break };
        report.attempted = true;
        q.sending = Some(request.clone());
        drop(q);
        let Ticket::Native(n) = request.ticket else { unreachable!() };
        report.interface_changed = true;
        let outcome = if report.lost_navigation { Err("previous navigation failed".into()) } else { post(&request.order) };
        let status = match &outcome {
            Ok(_) => {
                #[cfg(feature = "dev")]
                log!("drawing: GUI order {n} (navigation) posted");
                Status::Posted
            }
            Err(e) => {
                report.lost_navigation = true;
                log!("drawing: GUI order {n} (navigation) rejected: {e}");
                Status::Rejected
            }
        };
        q = queue.lock().unwrap();
        if generation != q.generation {
            return report;
        }
        q.sending = None;
        q.record_receipt(request.ticket, status);
    }
    report
}
