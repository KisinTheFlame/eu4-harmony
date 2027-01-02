mod decision;
mod event;
#[cfg(test)]
mod panel_tests;
pub use event::defer_native_pause_removal;
pub(crate) use event::event_retirement_point;
pub(super) use event::posted as event_posted;
pub(super) use event::{clear_deferred_native_removals, clear_world_event_state, flush_deferred_native_removals, maintain_windows};
pub(super) use event::{is_question_retired, mark_question_retired, release_window_pause_hold, reserve_window_pause_hold, OPTION_INDEX};
#[cfg(test)]
mod queue {
    use super::*;
    use crate::drawing::publication::{self, ClickCustomButton};
    use eu4_harmony_core_domain::commands::DecisionSeed;
    mod tests;
}
pub(super) mod time;

use super::panels::{self, DisplayedObjectId, HostWindowId};
#[cfg(test)]
use super::{
    panels::{BindingLifetime, GameText},
    publication::world_executor,
};
use eu4_harmony_core_native::points::Point;
#[cfg(test)]
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::Tag, GuiButton, GuiElement, GuiWindow},
};
pub use eu4_harmony_core_panels::actions::*;

#[test]
fn single_use_targets_stay_claimed_while_their_tickets_are_pending() {
    use super::publication::{DecisionSeed, EventNumber, EventOptionIndex, QuestionId, SessionId, Viewer};
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
    let binding = |id| Binding::new(DisplayedObjectId::from_addr(id), HostWindowId::from_addr(1), root).unwrap();
    let decision = BoundAction::new(Target::Decision { binding: binding(2), actor, decision_name: "test".into(), seed: DecisionSeed(2) });
    let _decision = Receiver::publish(DisplayedObjectId::from_addr(2), decision.clone());
    let window_lifetime = bus.next_binding_lifetime();
    let option = |index| {
        BoundAction::new(Target::EventOption {
            binding: binding(3 + index as usize),
            actor,
            window_lifetime,
            pending_id: QuestionId::new(7),
            event_id: EventNumber(42),
            seed: 1,
            option: EventOptionIndex(index),
        })
    };
    let first = option(0);
    let second = option(1);
    let _first = Receiver::publish(DisplayedObjectId::from_addr(3), first.clone());
    let _second = Receiver::publish(DisplayedObjectId::from_addr(4), second.clone());
    for (order, duplicate) in [(&first, &second), (&decision, &decision)] {
        order.enqueue().unwrap();
        assert_eq!(duplicate.enqueue(), Err(Refusal::Duplicate));
    }
    assert_eq!(bus.pending_input_count(), 2);
}

#[test]
fn repeated_domain_clicks_share_a_binding_but_dispatch_each_serial_in_order() {
    use super::publication::{DomainCommand, InputPayload, OrderedCommand, SessionId, SimulationCompletion, SimulationWork, Viewer};
    use eu4_harmony_core_world::domain::development;
    let _guard = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    let button = DisplayedObjectId::from_addr(5);
    let command = DomainCommand::Development(development::Command::Written(GameText::from_bytes(b"test={ }").unwrap()));
    let _receiver = PublishedReceiver::publish(HostWindowId::from_addr(1), button, Some(actor), command.clone()).unwrap();
    let order = published(button).unwrap();
    let mut clicks = Vec::new();
    for _ in 0..10 {
        assert!(order.accepts_native(Some(&order)));
        let serial = panels::next_input_serial();
        let stamp = bus.capture_press(order.lifetime());
        let Ticket::Ordered(ticket) = order.enqueue_serial(stamp, serial).unwrap();
        assert_eq!(order.enqueue_serial(stamp, serial), Err(Refusal::Duplicate));
        clicks.push((serial, ticket));
    }
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert!(batch.inputs.iter().map(|input| (input.serial, input.ticket)).eq(clicks));
    for input in &batch.inputs {
        assert_eq!(
            input.payload,
            InputPayload::Command { binding: order.lifetime(), command: OrderedCommand::Domain { actor: Some(actor), command: command.clone() } }
        );
    }
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

pub(super) fn points() -> Vec<Point> {
    let mut points = event::points();
    points.extend(decision::points());
    points.extend(time::points());
    points
}

pub(super) fn revoke_shared() {
    reset_queue();
    time::reset();
    event::reset();
    decision::reset();
    panels::revoke_shared_on_world_reset();
}

pub(super) fn reset_gui_thread() {
    reset_queue();
    time::reset();
    event::reset();
    decision::reset();
    panels::reset_gui_thread_state();
}

pub(super) fn reset() {
    reset_queue();
    time::reset();
    event::reset();
    decision::reset();
    panels::on_world_reset();
}

fn take_decision(row: HostWindowId) -> bool {
    choice(row, None, || decision::lookup(row))
}
fn answer(window: HostWindowId, button: DisplayedObjectId) -> bool {
    choice(window, Some(button), || event::lookup(window, button))
}
