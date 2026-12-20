use super::{decision, event, Binding};
use crate::drawing::{
    self, panels,
    publication::{
        self, world_executor, BindingLifetime, ClickCustomButton, InputPayload, OrderedCommand, OrderedInput, PressStamp, TicketDelivery, TicketOutcome,
        WarTaxesSnapshot,
    },
};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::Tag, World},
};
pub use publication::SubmitRefusal as Refusal;
use std::{collections::VecDeque, sync::Mutex};

#[cfg(test)]
mod tests;

const LIMIT: usize = 256;

/// Only these actions require an exclusive pass over native interface state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Answer { binding: Binding, pending: i32, option: u32 },
    Decision(Binding),
    Navigate(panels::Intent),
}
impl Order {
    fn conflicts(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Answer { pending, .. }, Self::Answer { pending: id, .. }) => pending == id,
            (Self::Navigate(_), _) => false,
            _ => self == other,
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Self::Answer { .. } => "event",
            Self::Decision(_) => "decision",
            Self::Navigate(_) => "navigation",
        }
    }

    fn post(&self, m: &Memory, changed: &mut bool) -> eu4_harmony_core_base::Result<()> {
        if let Self::Navigate(intent) = self {
            return panels::reconcile(m, panels::gui_idler_addr(), *intent);
        }
        let world = World::current(m)?.ok_or("no active world")?;
        let idler = world.map_manager(m)?.ok_or("no map manager")?.addr();
        let session = drawing::live_single_player_session(m, idler).ok_or("no local session")?;
        if !drawing::owns_paused_session(m, idler, session) || m.u8(session.session + drawing::SESSION_ACTIVE_B)? == 0 {
            return Err("inactive command receiver".into());
        }
        match *self {
            Self::Answer { binding, pending, option } => event::post(m, binding, pending, option, || *changed = true),
            Self::Decision(binding) => decision::post(m, binding, || *changed = true),
            Self::Navigate(_) => unreachable!(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Native(Order),
    WarTaxes { actor: Tag, raised: bool, lifetime: BindingLifetime },
    CustomButton { command: ClickCustomButton, lifetime: BindingLifetime },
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

// Repeated clicks are distinct for scripted buttons. A war taxes command
// already awaiting settlement would request the very same transition.
static TOGGLES: Mutex<Vec<(publication::Ticket, OrderedCommand)>> = Mutex::new(Vec::new());

pub(in crate::drawing) fn settled(ticket: publication::Ticket) {
    TOGGLES.lock().unwrap().retain(|(t, _)| *t != ticket);
}

fn duplicate(command: &OrderedCommand, toggles: &mut Vec<(publication::Ticket, OrderedCommand)>) -> bool {
    toggles.retain(|(ticket, _)| world_executor().ticket_status(*ticket).is_some_and(|status| status.outcome.is_none()));
    toggles.iter().any(|(_, other)| command == other)
}

impl BoundAction {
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
        match &self.target {
            Target::Native(order) => !QUEUE.lock().unwrap().conflicts(order),
            Target::WarTaxes { actor, raised, .. } => {
                !duplicate(&OrderedCommand::WarTaxes { actor: *actor, expected_raised: *raised, target_raised: !*raised }, &mut TOGGLES.lock().unwrap())
            }
            Target::CustomButton { .. } => true,
        }
    }

    fn lifetime(&self) -> BindingLifetime {
        match self.target {
            Target::WarTaxes { lifetime, .. } | Target::CustomButton { lifetime, .. } => lifetime,
            Target::Native(_) => BindingLifetime::NONE,
        }
    }

    pub fn enqueue(&self) -> Result<Ticket, Refusal> {
        self.enqueue_with_press(world_executor().capture_press(self.lifetime()))
    }

    pub fn enqueue_with_press(&self, stamp: Option<PressStamp>) -> Result<Ticket, Refusal> {
        if self.generation != generation() {
            return Err(Refusal::Expired);
        }
        let command = match &self.target {
            Target::Native(_) => return QUEUE.lock().unwrap().enqueue(self.clone()),
            Target::WarTaxes { actor, raised, .. } => OrderedCommand::WarTaxes { actor: *actor, expected_raised: *raised, target_raised: !*raised },
            Target::CustomButton { command, .. } => OrderedCommand::CustomButton(command.clone()),
        };
        let press = stamp.filter(|s| world_executor().validate_press(*s, self.lifetime())).ok_or(Refusal::Expired)?;
        let payload = InputPayload::Command { binding: self.lifetime(), command: command.clone() };
        let input = OrderedInput::new(panels::next_input_serial(), press.session, press.incarnation, press.viewer_serial, payload).with_press(press);
        let ticket = if self.is_war_taxes() {
            let mut toggles = TOGGLES.lock().unwrap();
            if duplicate(&command, &mut toggles) {
                return Err(Refusal::Duplicate);
            }
            let result = world_executor().submit(input);
            #[cfg(feature = "dev")]
            if result == Err(Refusal::Full) {
                log!("publication: input_refused kind=war_taxes reason=full");
            }
            let ticket = result?;
            toggles.push((ticket, command));
            ticket
        } else {
            let result = world_executor().submit(input);
            #[cfg(feature = "dev")]
            if result == Err(Refusal::Full) {
                log!("publication: input_refused kind=custom_button reason=full");
            }
            let ticket = result?;
            panels::scripted::count_click();
            ticket
        };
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

    fn conflicts(&self, order: &Order) -> bool {
        self.pending.iter().chain(&self.sending).any(|r| r.order.conflicts(order))
    }

    fn enqueue(&mut self, action: BoundAction) -> Result<Ticket, Refusal> {
        if action.generation != self.generation {
            return Err(Refusal::Expired);
        }
        let Target::Native(order) = action.target else { return Err(Refusal::Expired) };
        if self.conflicts(&order) {
            return Err(Refusal::Duplicate);
        }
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
    TOGGLES.lock().unwrap().clear();
}

pub(super) fn pending_decision(binding: Binding) -> bool {
    QUEUE.lock().unwrap().conflicts(&Order::Decision(binding))
}

#[derive(Default)]
pub(in crate::drawing) struct ReplayReport {
    pub attempted: bool,
    pub interface_changed: bool,
    pub lost_navigation: bool,
}

pub(in crate::drawing) fn replay(m: &Memory) -> ReplayReport {
    let _pass = panels::GuiPassGuard::enter(m, None);
    drain(&QUEUE, |order, changed| order.post(m, changed), || drawing::TURN.with(drawing::Scheduler::cancelled))
}

fn drain(queue: &Mutex<Queue>, mut post: impl FnMut(&Order, &mut bool) -> eu4_harmony_core_base::Result<()>, cancelled: impl Fn() -> bool) -> ReplayReport {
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
        report.interface_changed |= matches!(request.order, Order::Navigate(_));
        let outcome = if report.lost_navigation { Err("previous navigation failed".into()) } else { post(&request.order, &mut report.interface_changed) };
        let status = match &outcome {
            Ok(_) => {
                #[cfg(feature = "dev")]
                log!("drawing: GUI order {n} ({}) posted", request.order.name());
                Status::Posted
            }
            Err(e) => {
                report.lost_navigation |= matches!(request.order, Order::Navigate(_));
                log!("drawing: GUI order {n} ({}) rejected: {e}", request.order.name());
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
