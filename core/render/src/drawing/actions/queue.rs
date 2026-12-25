use super::{event, Binding};
use crate::drawing::{
    panels,
    publication::{
        self, world_executor, BindingLifetime, ClickCustomButton, InputPayload, OrderedCommand, OrderedInput, PressStamp, TicketDelivery, TicketOutcome,
        WarTaxesSnapshot,
    },
};
use eu4_harmony_core_native::{memory::Memory, objects::campaign::Tag};
use eu4_harmony_core_world::commands::{DecisionSeed, EventNumber, EventOptionIndex, QuestionId};
use publication::ScriptedName;
pub use publication::SubmitRefusal as Refusal;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex,
};

#[cfg(test)]
mod tests;

static GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Domain {
        binding: Binding,
        actor: Option<Tag>,
        command: publication::DomainCommand,
    },
    LocalGui {
        binding: Binding,
        id: panels::local_actions::LocalAction,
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

#[derive(Clone, Debug)]
pub struct BoundAction {
    generation: u64,
    pub(super) target: Target,
    // A resolved receiver can be reached again through the same local click.
    // Its serial is not part of the published binding's identity.
    applied_serial: std::cell::Cell<Option<publication::InputSerial>>,
}

impl PartialEq for BoundAction {
    fn eq(&self, other: &Self) -> bool {
        self.generation == other.generation && self.target == other.target
    }
}
impl Eq for BoundAction {}

pub(in crate::drawing) fn war_taxes_order(snap: &WarTaxesSnapshot, lifetime: BindingLifetime) -> BoundAction {
    BoundAction::new(Target::WarTaxes { actor: snap.actor, raised: snap.raised, lifetime })
}

pub(in crate::drawing) fn custom_button_order(command: ClickCustomButton, lifetime: BindingLifetime) -> BoundAction {
    BoundAction::new(Target::CustomButton { command, lifetime })
}

pub fn war_taxes(actor: Tag, raised: bool) -> BoundAction {
    BoundAction::new(Target::WarTaxes { actor, raised, lifetime: BindingLifetime::NONE })
}

pub(in crate::drawing) fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pending,
    /// The native sender returned. Only
    /// the simulation's subsequent publication can confirm the effect.
    Posted,
    Rejected,
    /// The world changed or the bounded receipt history rolled over.
    Expired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ticket {
    Ordered(publication::Ticket),
}

impl Ticket {
    pub fn status(self) -> Status {
        let Self::Ordered(ticket) = self;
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
            (Self::Decision { binding, .. }, Self::Decision { binding: other, .. }) => binding.stamp.binding == other.stamp.binding,
            (Self::WarTaxes { actor, raised, .. }, Self::WarTaxes { actor: a, raised: r, .. }) => actor == a && raised == r,
            _ => false,
        }
    }
}

impl BoundAction {
    pub(super) fn new(target: Target) -> Self {
        Self { generation: generation(), target, applied_serial: Default::default() }
    }

    pub(super) fn remember_application(&self, serial: publication::InputSerial) {
        if matches!(self.target, Target::Domain { .. }) {
            self.applied_serial.set(Some(serial));
        }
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
            Target::Domain { binding, .. }
            | Target::LocalGui { binding, .. }
            | Target::Time { binding, .. }
            | Target::Decision { binding, .. }
            | Target::EventOption { binding, .. } => binding.stamp.binding,
        }
    }

    pub fn enqueue(&self) -> Result<Ticket, Refusal> {
        let serial = self.applied_serial.take().unwrap_or_else(panels::next_input_serial);
        self.enqueue_serial(world_executor().capture_press(self.lifetime()), serial)
    }

    pub fn enqueue_with_press(&self, stamp: Option<PressStamp>) -> Result<Ticket, Refusal> {
        self.enqueue_serial(stamp, panels::next_input_serial())
    }

    pub(super) fn enqueue_serial(&self, stamp: Option<PressStamp>, serial: publication::InputSerial) -> Result<Ticket, Refusal> {
        if self.generation != generation() || !self.live() {
            return Err(Refusal::Expired);
        }
        let press = stamp.filter(|s| world_executor().validate_press(*s, self.lifetime())).ok_or(Refusal::Expired)?;
        let command = match &self.target {
            Target::Time { control, .. } => return super::time::enqueue_serial(*control, press, serial).map(Ticket::Ordered),
            Target::LocalGui { .. } => return Err(Refusal::Expired),
            Target::Domain { actor, command, .. } => OrderedCommand::Domain { actor: *actor, command: command.clone() },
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
                Target::LocalGui { .. } | Target::Time { .. } => unreachable!(),
            };
            log!("publication: input_refused kind={kind} reason=full");
        }
        let ticket = result?;
        if self.custom_button_command().is_some() {
            panels::scripted::count_click();
        } else if !matches!(self.target, Target::Domain { .. }) {
            pending.push((ticket, self.target.clone()));
        }
        Ok(Ticket::Ordered(ticket))
    }
}

pub(super) fn reset() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
    PENDING.lock().unwrap().clear();
}
