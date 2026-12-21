//! Track window holds and their ordered releases across both threads.
use super::{
    panels::{self, world_executor, BusTicket, InputPayload, OrderedInput, PauseInput, PublicationRoot, WindowHoldId},
    Refusal,
};
use std::{
    collections::BTreeSet,
    sync::{LazyLock, Mutex},
};

struct Prediction {
    ticket: BusTicket,
    input: PauseInput,
    through: Option<WindowHoldId>,
}

#[derive(Default)]
struct Pending {
    root: Option<PublicationRoot>,
    inputs: Vec<Prediction>,
    holds: BTreeSet<WindowHoldId>,
}

impl Pending {
    fn update(&mut self, root: PublicationRoot) {
        if self.root.is_none_or(|previous| !previous.same_context(&root)) {
            *self = Self::default();
        }
        self.root = Some(root);
        let cleared = world_executor().cleared_window_hold_watermark();
        self.holds.retain(|id| id.get() > cleared);
    }
}

// Event windows can close on the simulation thread. Serialize submission
// and prediction together so even an immediate receipt finds its matching ticket.
static PENDING: LazyLock<Mutex<Pending>> = LazyLock::new(|| Mutex::new(Pending::default()));

pub(super) fn reset() {
    *PENDING.lock().unwrap() = Pending::default();
}

pub(in crate::drawing) fn settled(ticket: BusTicket, outcome: panels::TicketOutcome) {
    let mut pending = PENDING.lock().unwrap();
    let Some(index) = pending.inputs.iter().position(|p| p.ticket == ticket) else { return };
    let prediction = pending.inputs.remove(index);
    match prediction.input {
        PauseInput::ReleaseWindowHold(id) => {
            pending.holds.remove(&id);
        }
        PauseInput::ResumeAll if matches!(outcome, panels::TicketOutcome::Executed | panels::TicketOutcome::ExecutedDisplayDropped) => {
            pending.holds.retain(|id| Some(*id) > prediction.through);
        }
        _ => {}
    }
}

pub(super) fn reserve() -> Option<WindowHoldId> {
    let mut pending = PENDING.lock().unwrap();
    let bus = world_executor();
    let root = bus.active_context()?.root();
    let id = bus.reserve_window_hold()?;
    pending.update(root);
    pending.holds.insert(id);
    Some(id)
}

pub(super) fn replace(reclaimed: WindowHoldId) -> Option<WindowHoldId> {
    let mut pending = PENDING.lock().unwrap();
    pending.holds.remove(&reclaimed);
    let bus = world_executor();
    let root = bus.active_context()?.root();
    let id = bus.replace_window_hold(reclaimed)?;
    pending.update(root);
    pending.holds.insert(id);
    Some(id)
}

pub(super) fn cancel(id: WindowHoldId) {
    let mut pending = PENDING.lock().unwrap();
    world_executor().release_window_hold(id);
    pending.holds.remove(&id);
}

pub(super) fn release(id: WindowHoldId) -> Result<(), Refusal> {
    let mut pending = PENDING.lock().unwrap();
    let bus = world_executor();
    let root = bus.active_context().ok_or(Refusal::Expired)?.root();
    let op = PauseInput::ReleaseWindowHold(id);
    let ticket = bus.submit(OrderedInput::new(panels::next_input_serial(), root.session, root.incarnation, root.viewer_serial, InputPayload::Pause(op)))?;
    pending.update(root);
    pending.inputs.push(Prediction { ticket, input: op, through: None });
    Ok(())
}
