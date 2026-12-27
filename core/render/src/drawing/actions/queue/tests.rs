use super::*;
#[test]
fn a_full_queue_rejects_each_click_without_recording_a_pending_order() {
    use publication::{ScriptedProvince, SessionId, Viewer, MAX_ORDERED_INPUTS};
    let _lock = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    let button = custom_button_order(ClickCustomButton::for_host(actor, "test_button", actor, ScriptedProvince::NONE), bus.next_binding_lifetime());
    for _ in 0..MAX_ORDERED_INPUTS {
        button.enqueue().unwrap();
    }
    let id = panels::DisplayedObjectId::from_addr(2);
    let _receiver = super::super::PublishedReceiver::publish(
        panels::HostWindowId::from_addr(1),
        id,
        Some(actor),
        publication::DomainCommand::Development(eu4_harmony_core_world::domain::development::Command::TakeLoan),
    )
    .unwrap();
    let order = super::super::published(id).unwrap();
    assert_eq!(order.enqueue(), Err(Refusal::Full));
    assert!(order.accepts_native(Some(&order)));
    assert_eq!(button.enqueue(), Err(Refusal::Full));
    assert_eq!(bus.metrics().pending_ordered_inputs, MAX_ORDERED_INPUTS);
}

#[test]
fn a_press_from_the_previous_viewer_is_rejected_before_reading_the_button() {
    use publication::{SessionId, Viewer};
    let _lock = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    let action = super::super::Action::from(custom_button_order(
        ClickCustomButton::for_host(actor, "test", actor, publication::ScriptedProvince::NONE),
        bus.next_binding_lifetime(),
    ));
    let m = Memory { base: 0 };
    let credential = action.credential(&m, panels::DisplayedObjectId::NONE).unwrap();
    assert!(credential.valid_stamp());
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45))).unwrap();
    assert!(!credential.valid_stamp());
    assert!(!action.still_bound(&m, 0, &credential).unwrap());
}

#[test]
fn reset_retires_orders_from_the_previous_generation() {
    let _lock = panels::test_publication_lock();
    let action = custom_button_order(ClickCustomButton::for_host(Tag(1), "test", Tag(1), publication::ScriptedProvince::NONE), BindingLifetime::NONE);
    reset_queue();
    assert_eq!(action.enqueue(), Err(Refusal::Expired));
}

#[test]
fn choices_require_the_original_stamp_even_after_switching_back() {
    use publication::{SessionId, Viewer};
    let _lock = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
    let binding = Binding::new(panels::DisplayedObjectId::from_addr(5), panels::HostWindowId::from_addr(10), root).unwrap();
    let action = BoundAction::new(Target::Decision { binding, actor, decision_name: "test".into(), seed: DecisionSeed(2) });
    let _receiver = super::super::Receiver::publish(binding.owner, action.clone());
    assert_eq!(action.enqueue_with_press(None), Err(Refusal::Expired));
    assert_eq!(action.enqueue_with_press(bus.capture_press(bus.next_binding_lifetime())), Err(Refusal::Expired));
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45)));
    bus.switch_viewer(true, Viewer::Player(actor));
    assert_eq!(action.enqueue(), Err(Refusal::Expired));
    assert_eq!(action.enqueue_with_press(Some(binding.stamp)), Err(Refusal::Expired));
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
}
