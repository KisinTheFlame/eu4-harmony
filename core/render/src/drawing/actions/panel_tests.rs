use super::*;
use crate::drawing::{
    panels::{local_actions, DomainCommand, InputPayload, OrderedCommand, SessionId, Viewer},
    world::{SimulationCompletion, SimulationWork},
};
use eu4_harmony_core_native::{objects::gui::classes, points::register_checked, test_image::Object};
use eu4_harmony_core_world::domain::development;
use std::{cell::Cell, rc::Rc};

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
const HOST: HostWindowId = HostWindowId::from_addr(1);
const M: Memory = Memory { base: 0 };

fn button() -> Object {
    world_executor().install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    register_checked(&crate::drawing::tests::declared());
    Object::new(0x400).u64(0, M.at(classes::BUTTON) as u64)
}

#[test]
fn deferred_receiver_requires_a_live_enabled_button_and_host() {
    let _guard = panels::test_publication_lock();
    let live = button();
    let host = Object::new(0x400);
    let owner = DisplayedObjectId::from_addr(live.at());
    let command = DomainCommand::Development(development::Command::Written(GameText::from_bytes(b"test={ }").unwrap()));
    let _receiver = PublishedReceiver::publish(HostWindowId::from_addr(host.at()), owner, Some(ACTOR), command).unwrap();
    let bus = world_executor();
    let order = published(owner).unwrap();
    for (object, field) in [(&live, BUTTON_DISABLED), (&live, GuiElement::DEAD), (&live, panels::scripted::BUTTON_PROHIBIT_SHOW), (&host, GuiWindow::DEAD)] {
        let slots = bus.saturate_events();
        order.clone().submit_receiver_with_slot(&M, owner, bus.capture_press(order.lifetime()), 0, None);
        assert!(panels::GuiInputs::has_pending());
        object.set(field, &[1]);
        bus.release_events(slots);
        panels::GuiInputs::retry(&M, 0);
        assert!(!panels::GuiInputs::has_pending());
        assert_eq!(bus.pending_input_count(), 0);
        object.set(field, &[0]);
    }
    order.clone().submit_receiver(&M, owner, bus.capture_press(order.lifetime()), 0);
    assert_eq!(bus.pending_input_count(), 1);
}

#[test]
fn panel_orders_are_bound_to_a_press_and_only_admitted_once() {
    let _guard = panels::test_publication_lock();
    let live = button();
    let button = DisplayedObjectId::from_addr(live.at());
    let command = DomainCommand::Development(development::Command::Written(GameText::from_bytes(b"test={ }").unwrap()));
    let publish = || PublishedReceiver::publish(HOST, button, Some(ACTOR), command.clone()).unwrap();
    let first = publish();
    let stale = Action::resolve(0, live.at()).unwrap();
    let held = stale.credential(&M, button).unwrap();
    let receiver = publish();
    assert!(!held.valid_stamp());
    drop(first);
    assert!(!stale.still_bound(&M, live.at(), &held).unwrap());
    let local = Action::resolve(0, live.at()).unwrap();
    let press = local.credential(&M, button).unwrap();
    assert!(local.still_bound(&M, live.at(), &press).unwrap());
    assert_eq!(local.apply(&M, 0, press.press_stamp), Ok(ApplyOutcome::Handled));
    assert_eq!(local.receiver_order().unwrap().enqueue(), Err(Refusal::Duplicate));
    drop(receiver);
    assert!(Action::resolve(0, live.at()).is_none());
    assert!(!local.still_bound(&M, live.at(), &press).unwrap());
    let receiver = publish();
    let native = Action::resolve(0, live.at()).unwrap();
    let credential = native.credential(&M, button).unwrap();
    let order = native.receiver_order().unwrap().clone();
    with_admitted_receiver(order.clone(), credential, || {
        assert!(consume_panel(HOST, button, &M));
        assert!(consume_panel(HOST, button, &M));
    });
    drop(receiver);
    assert_eq!(order.enqueue(), Err(Refusal::Expired));
    let bus = world_executor();
    assert_eq!(bus.metrics().pending_ordered_inputs, 2);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!("expected ordered commands") };
    assert_eq!(batch.inputs.len(), 2);
    for (input, action) in batch.inputs.iter().zip([local, native]) {
        assert_eq!(
            input.payload,
            InputPayload::Command { binding: action.lifetime(), command: OrderedCommand::Domain { actor: Some(ACTOR), command: command.clone() } }
        );
    }
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

#[test]
fn local_buttons_validate_the_fingerprint_and_retire_without_submitting_input() {
    let _guard = panels::test_publication_lock();
    let live = button();
    let button = DisplayedObjectId::from_addr(live.at());
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    let registration = local_actions::register(HOST, button, move |_, _| {
        count.set(count.get() + 1);
        Ok(ApplyOutcome::Rebuild)
    })
    .unwrap();
    let action = Action::resolve(0, live.at()).unwrap();
    let held = action.credential(&M, button).unwrap();
    live.set(GuiButton::INDEX, &1i32.to_ne_bytes());
    assert!(!action.still_bound(&M, live.at(), &held).unwrap());
    let held = action.credential(&M, button).unwrap();
    assert!(action.still_bound(&M, live.at(), &held).unwrap());
    assert_eq!(action.apply(&M, 0, held.press_stamp), Ok(ApplyOutcome::Rebuild));
    with_admitted_receiver(action.receiver_order().unwrap().clone(), held.clone(), || {
        assert!(consume_panel(HOST, button, &M));
        assert!(consume_panel(HOST, button, &M));
    });
    drop(registration);
    assert!(!held.valid_stamp());
    assert!(Action::resolve(0, live.at()).is_none());
    assert!(!action.still_bound(&M, live.at(), &held).unwrap());
    assert_eq!(action.apply(&M, 0, held.press_stamp), Ok(ApplyOutcome::Handled));
    assert_eq!(calls.get(), 2);
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
}

#[test]
fn destroying_a_button_retires_its_press_before_the_panel_drops_the_handle() {
    let _guard = panels::test_publication_lock();
    let live = button();
    let button = DisplayedObjectId::from_addr(live.at());
    let publish = || local_actions::register(HOST, button, |_, _| Ok(ApplyOutcome::Handled)).unwrap();
    let old = publish();
    let action = Action::resolve(0, live.at()).unwrap();
    let held = action.credential(&M, button).unwrap();
    panels::scripted_control_destroyed(button);
    assert!(!held.valid_stamp());
    assert!(published(button).is_none());
    let _new = publish();
    drop(old);
    assert!(!action.still_bound(&M, live.at(), &held).unwrap());
    assert!(published(button).is_some());
    panels::on_world_reset();
    assert!(published(button).is_none());
}
