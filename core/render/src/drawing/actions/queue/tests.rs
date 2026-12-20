use super::*;
use std::cell::Cell;

fn sample_decision() -> Order {
    Order::Decision(Binding::new())
}

#[test]
fn a_full_queue_rejects_each_click_without_recording_a_pending_toggle() {
    use publication::{ScriptedProvince, SessionId, Viewer, MAX_ORDERED_INPUTS};
    let _lock = panels::test_publication_lock();
    let bus = world_executor();
    let actor = Tag(0x0100_0001_0041_5246);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
    let button = custom_button_order(ClickCustomButton::for_host(actor, "test_button", actor, ScriptedProvince::NONE), bus.next_binding_lifetime());
    for _ in 0..MAX_ORDERED_INPUTS {
        button.enqueue().unwrap();
    }
    let taxes = war_taxes(actor, false);
    assert_eq!(taxes.enqueue(), Err(Refusal::Full));
    assert!(taxes.accepts_native(Some(&taxes)));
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
    let action = super::super::Action::from(war_taxes(actor, false));
    let m = Memory { base: 0 };
    let credential = action.credential(&m, panels::DisplayedObjectId::NONE).unwrap();
    assert!(credential.valid_stamp());
    bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0047_4e45))).unwrap();
    assert!(!credential.valid_stamp());
    assert!(!action.still_bound(&m, 0, &credential).unwrap());
}

fn push(queue: &Mutex<Queue>, order: Order) -> Ticket {
    let mut q = queue.lock().unwrap();
    let action = q.bind(order);
    q.enqueue(action).unwrap()
}

#[test]
fn navigation_and_legacy_orders_replay_in_click_order_and_lost_navigation_rejects_the_suffix() {
    let navigate = Order::Navigate(panels::Intent::test());
    for fail in [false, true] {
        let queue = Mutex::new(Queue::new());
        let decision = sample_decision();
        let expected = [navigate.clone(), decision.clone(), navigate.clone()];
        let tickets = [push(&queue, expected[0].clone()), push(&queue, expected[1].clone()), push(&queue, expected[2].clone())];
        let mut sent = Vec::new();
        let report = drain(
            &queue,
            |order, _| {
                sent.push(order.clone());
                if fail {
                    return Err("retired panel".into());
                }
                Ok(())
            },
            || false,
        );
        assert!(report.attempted && report.interface_changed);
        assert_eq!(report.lost_navigation, fail);
        let q = queue.lock().unwrap();
        assert_eq!(sent, &expected[..if fail { 1 } else { 3 }]);
        for ticket in tickets {
            assert_eq!(q.status(ticket), if fail { Status::Rejected } else { Status::Posted });
        }
    }
}

#[test]
fn a_reentrant_send_cannot_duplicate_the_active_order() {
    let queue = Mutex::new(Queue::new());
    let order = sample_decision();
    let click = queue.lock().unwrap().bind(order);
    let enqueue = || queue.lock().unwrap().enqueue(click.clone());
    let first = enqueue().unwrap();
    assert_eq!(enqueue(), Err(Refusal::Duplicate));
    drain(
        &queue,
        |_, _| {
            assert_eq!(queue.lock().unwrap().status(first), Status::Pending);
            assert_eq!(enqueue(), Err(Refusal::Duplicate));
            drain(&queue, |_, _| unreachable!(), || false);
            Ok(())
        },
        || false,
    );
    assert_eq!(queue.lock().unwrap().status(first), Status::Posted);

    assert_ne!(enqueue().unwrap(), first);
}

#[test]
fn a_nested_device_reset_leaves_only_the_untouched_suffix_for_the_next_pass() {
    let queue = Mutex::new(Queue::new());
    let first_order = sample_decision();
    let first = push(&queue, first_order.clone());
    let second = push(&queue, sample_decision());
    crate::drawing::TURN.with(|s| s.set_test_cancelled(false));
    let cancelled = Cell::new(false);
    drain(
        &queue,
        |order, _| {
            assert_eq!(order, &first_order);
            crate::drawing::TURN.with(|s| s.set_test_cancelled(true));
            cancelled.set(crate::drawing::TURN.with(crate::drawing::Scheduler::cancelled));
            Ok(())
        },
        || cancelled.get(),
    );
    crate::drawing::TURN.with(|s| s.set_test_cancelled(false));
    assert_eq!(queue.lock().unwrap().status(first), Status::Posted);
    assert_eq!(queue.lock().unwrap().status(second), Status::Pending);
    drain(&queue, |_, _| Err("retired".into()), || false);
    assert_eq!(queue.lock().unwrap().status(second), Status::Rejected);
}

#[test]
fn a_world_reset_inside_the_sender_revokes_even_the_active_ticket() {
    let queue = Mutex::new(Queue::new());
    let order = sample_decision();
    let old = queue.lock().unwrap().bind(order.clone());
    let first = push(&queue, order);
    let second = push(&queue, sample_decision());
    drain(
        &queue,
        |_, _| {
            queue.lock().unwrap().reset();
            push(&queue, sample_decision());
            Ok(())
        },
        || false,
    );
    let mut q = queue.lock().unwrap();
    assert_eq!(q.status(first), Status::Expired);
    assert_eq!(q.status(second), Status::Expired);
    assert_eq!(q.enqueue(old), Err(Refusal::Expired));
    assert_eq!(q.pending.len(), 1);
}
