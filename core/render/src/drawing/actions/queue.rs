use super::{decision, event, taxes, Binding};
use crate::drawing::{self, panels};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::Tag, World},
};
use std::{collections::VecDeque, sync::Mutex};

#[cfg(test)]
mod tests;

const LIMIT: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Order {
    Answer { binding: Binding, pending: i32, option: u32 },
    Decision(Binding),
    WarTaxes { player: Tag, raised: bool },
    Navigate(panels::Intent),
}

impl Order {
    fn conflicts(self, other: Self) -> bool {
        match (self, other) {
            (Self::Answer { pending, .. }, Self::Answer { pending: id, .. }) => pending == id,
            (Self::Navigate(_), _) => false,
            _ => self == other,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Answer { .. } => "event",
            Self::Decision(_) => "decision",
            Self::WarTaxes { .. } => "war_taxes",
            Self::Navigate(_) => "navigation",
        }
    }

    fn post(self, m: &Memory) -> eu4_harmony_core_base::Result<Option<Tail>> {
        let world = World::current(m)?.ok_or("no active world")?;
        let idler = world.map_manager(m)?.ok_or("no map manager")?.addr();
        let session = drawing::live_single_player_session(m, idler).ok_or("no local session")?;
        if !drawing::owns_paused_session(m, idler, session) || m.u8(session.session + drawing::SESSION_ACTIVE_B)? == 0 {
            return Err("inactive command receiver".into());
        }
        if let Self::Navigate(intent) = self {
            panels::reconcile(m, idler, intent)?;
            return Ok(None);
        }
        let handler = m.ptr(session.session + drawing::SESSION_HANDLER)?;
        let queue = m.ptr(handler + drawing::LOCAL_HANDLER_QUEUE)?;
        let before = m.u64(queue + drawing::TBB_QUEUE_TAIL)?;
        match self {
            Self::Answer { binding, pending, option } => event::post(m, binding, pending, option),
            Self::Decision(binding) => decision::post(m, binding),
            Self::WarTaxes { player, raised } => taxes::post(m, world, player, raised),
            Self::Navigate(_) => unreachable!(),
        }?;
        if drawing::TURN.with(drawing::Scheduler::cancelled)
            || drawing::live_single_player_session(m, idler) != Some(session)
            || m.ptr(session.session + drawing::SESSION_HANDLER)? != handler
            || m.ptr(handler + drawing::LOCAL_HANDLER_QUEUE)? != queue
        {
            return Err("command receiver retired".into());
        }
        let after = m.u64(queue + drawing::TBB_QUEUE_TAIL)?;
        if before == after {
            return Err("native sender did not enqueue the order".into());
        }
        Ok(Some(Tail(after)))
    }
}

/// Identifies an action as it was published, including the lifetime of
/// the original control. Never resolve a new binding at mouse release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundAction {
    generation: u64,
    order: Order,
}

/// Capture at publication. The button address stays in the binding index.
pub fn bound_action(button: usize) -> Option<BoundAction> {
    if button == 0 {
        return None;
    }
    let generation = QUEUE.lock().unwrap().generation;
    let order = if let Some(answer) = event::bound(button) {
        Order::Answer { binding: answer.binding, pending: answer.pending, option: answer.option }
    } else {
        Order::Decision(decision::bound(button)?)
    };
    Some(BoundAction { generation, order })
}

/// Capture the *current* setting so a stale toggle cannot reverse a
/// more recent change.
pub fn war_taxes(player: Tag, raised: bool) -> BoundAction {
    QUEUE.lock().unwrap().bind(Order::WarTaxes { player, raised })
}

pub fn navigate(intent: panels::Intent) -> Result<Ticket, Refusal> {
    let action = QUEUE.lock().unwrap().bind(Order::Navigate(intent));
    action.enqueue()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Full,
    Duplicate,
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    /// The native sender returned, or navigation was reconciled. Only
    /// the simulation's subsequent publication can confirm the effect.
    Posted,
    Rejected,
    /// The world changed or the bounded receipt history rolled over.
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticket(u64);

impl Ticket {
    pub fn status(self) -> Status {
        QUEUE.lock().unwrap().status(self)
    }
}

impl BoundAction {
    pub(in crate::drawing) fn accepts_native(self, current: Option<Self>) -> bool {
        current == Some(self) && !QUEUE.lock().unwrap().conflicts(self.order)
    }

    /// Called only during exclusive native dispatch. The caller also
    /// checks that the captured button still belongs to the same panel.
    pub fn still_bound(self, m: &Memory, button: usize) -> eu4_harmony_core_base::Result<bool> {
        let current = match self.order {
            Order::WarTaxes { .. } => taxes::current_war_taxes(m)?,
            _ => bound_action(button),
        };
        Ok(self.accepts_native(current))
    }

    pub fn enqueue(self) -> Result<Ticket, Refusal> {
        let result = QUEUE.lock().unwrap().enqueue(self);
        match result {
            #[cfg(feature = "dev")]
            Ok(Ticket(n)) => log!("drawing: queued GUI order {n} ({})", self.order.name()),
            #[cfg(not(feature = "dev"))]
            Ok(_) => {}
            Err(reason) => log!("drawing: refused GUI order ({}): {reason:?}", self.order.name()),
        }
        result
    }
}

#[derive(Clone, Copy)]
struct Request {
    ticket: Ticket,
    order: Order,
}

struct Receipt {
    ticket: Ticket,
    status: Status,
}

/// Native local handler ticket just after the sender returned. A loan
/// can post during a batch whose transfer already ran, so completion
/// of that batch alone does not retire this order.
#[derive(Clone, Copy)]
struct Tail(u64);

struct Posted {
    order: Order,
    tail: Tail,
}

struct Queue {
    generation: u64,
    last: u64,
    pending: VecDeque<Request>,
    sending: Option<Request>,
    outstanding: Vec<Posted>,
    history: VecDeque<Receipt>,
}

impl Queue {
    const fn new() -> Self {
        Self { generation: 0, last: 0, pending: VecDeque::new(), sending: None, outstanding: Vec::new(), history: VecDeque::new() }
    }

    fn bind(&self, order: Order) -> BoundAction {
        BoundAction { generation: self.generation, order }
    }

    fn conflicts(&self, order: Order) -> bool {
        self.pending.iter().chain(&self.sending).any(|r| r.order.conflicts(order)) || self.outstanding.iter().any(|r| r.order.conflicts(order))
    }

    fn complete_through(&mut self, head: u64) {
        self.outstanding.retain(|r| head.wrapping_sub(r.tail.0) > i64::MAX as u64);
    }

    fn enqueue(&mut self, action: BoundAction) -> Result<Ticket, Refusal> {
        if action.generation != self.generation {
            return Err(Refusal::Expired);
        }
        if self.conflicts(action.order) {
            return Err(Refusal::Duplicate);
        }
        if self.pending.len() + self.outstanding.len() + usize::from(self.sending.is_some()) >= LIMIT {
            return Err(Refusal::Full);
        }
        self.last += 1;
        let ticket = Ticket(self.last);
        self.pending.push_back(Request { ticket, order: action.order });
        Ok(ticket)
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
        self.outstanding.clear();
        self.history.clear();
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());

pub(super) fn reset() {
    QUEUE.lock().unwrap().reset();
}

pub(super) fn pending_decision(binding: Binding) -> bool {
    QUEUE.lock().unwrap().conflicts(Order::Decision(binding))
}

#[derive(Default)]
pub(in crate::drawing) struct ReplayReport {
    pub attempted: bool,
    pub lost_navigation: bool,
}

pub(in crate::drawing) fn replay(m: &Memory) -> ReplayReport {
    if !drawing::TURN.with(drawing::Scheduler::borrowed) && !QUEUE.lock().unwrap().outstanding.is_empty() {
        if let Some(head) = completed_head(m) {
            QUEUE.lock().unwrap().complete_through(head);
        }
    }
    drain(&QUEUE, |order| order.post(m), || drawing::TURN.with(drawing::Scheduler::cancelled))
}

fn completed_head(m: &Memory) -> Option<u64> {
    let idler = World::current(m).ok()??.map_manager(m).ok()??.addr();
    let session = drawing::live_single_player_session(m, idler)?;
    if drawing::GameSession::from_addr(session.session)?.executing(m).ok()? {
        return None;
    }
    let handler = m.ptr(session.session + drawing::SESSION_HANDLER).ok()?;
    if m.u32(handler + drawing::LOCAL_HANDLER_LIST_COUNT).ok()? != 0 {
        return None;
    }
    let queue = m.ptr(handler + drawing::LOCAL_HANDLER_QUEUE).ok()?;
    m.u64(queue + drawing::TBB_QUEUE_HEAD).ok()
}

/// Take one prefix in input order. Never hold a queue or binding lock
/// across native callbacks. A recursive pass cannot resend the active
/// click, and a reset inside the sender invalidates even its receipt.
fn drain(queue: &Mutex<Queue>, mut post: impl FnMut(Order) -> eu4_harmony_core_base::Result<Option<Tail>>, cancelled: impl Fn() -> bool) -> ReplayReport {
    let mut q = queue.lock().unwrap();
    let mut report = ReplayReport::default();
    if q.sending.is_some() {
        return report;
    }
    let generation = q.generation;
    for _ in 0..q.pending.len() {
        if !report.lost_navigation && cancelled() {
            break;
        }
        let request = q.pending.pop_front().unwrap();
        report.attempted = true;
        q.sending = Some(request);
        drop(q);
        let Ticket(n) = request.ticket;
        let outcome = if report.lost_navigation { Err("previous navigation failed".into()) } else { post(request.order) };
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
        if let Ok(Some(tail)) = outcome {
            q.outstanding.push(Posted { order: request.order, tail });
        }
        if q.history.len() == LIMIT {
            q.history.pop_front();
        }
        q.history.push_back(Receipt { ticket: request.ticket, status });
    }
    report
}
