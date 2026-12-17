use super::*;
use std::cell::Cell;

const CLICK: Order = Order::WarTaxes { player: Tag(0x0100_0001_0041_5246), raised: false };

fn push(queue: &Mutex<Queue>, order: Order) -> Ticket {
    let mut q = queue.lock().unwrap();
    let action = q.bind(order);
    q.enqueue(action).unwrap()
}

#[test]
fn navigation_and_taxes_replay_in_click_order_and_lost_navigation_rejects_the_suffix() {
    let navigate = Order::Navigate(panels::Intent::test());
    for fail in [false, true] {
        let queue = Mutex::new(Queue::new());
        let expected = [navigate, CLICK, navigate];
        let tickets = expected.map(|order| push(&queue, order));
        let mut sent = Vec::new();
        let report = drain(
            &queue,
            |order, _| {
                sent.push(order);
                if fail {
                    return Err("retired panel".into());
                }
                Ok((order == CLICK).then_some(Tail(5)))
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
fn an_order_posted_during_a_loan_waits_for_the_next_native_transfer() {
    let queue = Mutex::new(Queue::new());
    let click = queue.lock().unwrap().bind(CLICK);
    let enqueue = || queue.lock().unwrap().enqueue(click);
    let first = enqueue().unwrap();
    assert_eq!(enqueue(), Err(Refusal::Duplicate));
    drain(
        &queue,
        |_, _| {
            assert_eq!(queue.lock().unwrap().status(first), Status::Pending);
            assert_eq!(enqueue(), Err(Refusal::Duplicate));
            drain(&queue, |_, _| unreachable!(), || false);
            Ok(Some(Tail(18)))
        },
        || false,
    );
    assert_eq!(queue.lock().unwrap().status(first), Status::Posted);
    queue.lock().unwrap().complete_through(17);
    assert_eq!(enqueue(), Err(Refusal::Duplicate));
    queue.lock().unwrap().complete_through(18);
    assert_ne!(enqueue().unwrap(), first);
}

#[test]
fn a_nested_device_reset_leaves_only_the_untouched_suffix_for_the_next_pass() {
    let queue = Mutex::new(Queue::new());
    let first = push(&queue, CLICK);
    let second = push(&queue, Order::Decision(Binding::new()));
    let cancelled = Cell::new(false);
    drain(
        &queue,
        |order, _| {
            assert_eq!(order, CLICK);
            cancelled.set(true);
            Ok(Some(Tail(7)))
        },
        || cancelled.get(),
    );
    assert_eq!(queue.lock().unwrap().status(first), Status::Posted);
    assert_eq!(queue.lock().unwrap().status(second), Status::Pending);
    drain(&queue, |_, _| Err("retired".into()), || false);
    assert_eq!(queue.lock().unwrap().status(second), Status::Rejected);
}

#[test]
fn a_world_reset_inside_the_sender_revokes_even_the_active_ticket() {
    let queue = Mutex::new(Queue::new());
    let old = queue.lock().unwrap().bind(CLICK);
    let first = push(&queue, CLICK);
    let second = push(&queue, Order::Decision(Binding::new()));
    drain(
        &queue,
        |_, _| {
            queue.lock().unwrap().reset();
            push(&queue, CLICK);
            Ok(Some(Tail(9)))
        },
        || false,
    );
    let mut q = queue.lock().unwrap();
    assert_eq!(q.status(first), Status::Expired);
    assert_eq!(q.status(second), Status::Expired);
    assert_eq!(q.enqueue(old), Err(Refusal::Expired));
    assert_eq!(q.pending.len(), 1);
    assert!(q.outstanding.is_empty());
}

#[test]
fn a_full_queue_refuses_without_replacing_a_click_and_receipts_expire() {
    let mut q = Queue::new();
    let answer = |option| Order::Answer { binding: Binding::new(), pending: 7, option };
    let first = q.enqueue(q.bind(answer(3))).unwrap();
    assert_eq!(q.enqueue(q.bind(answer(4))), Err(Refusal::Duplicate));
    for _ in 1..LIMIT {
        q.enqueue(q.bind(Order::Decision(Binding::new()))).unwrap();
    }
    assert_eq!(q.enqueue(q.bind(CLICK)), Err(Refusal::Full));
    assert_eq!(q.status(first), Status::Pending);
    let queue = Mutex::new(q);
    drain(&queue, |_, _| Ok(None), || false);
    assert_eq!(queue.lock().unwrap().status(first), Status::Posted);
    push(&queue, CLICK);
    drain(&queue, |_, _| Ok(None), || false);
    assert_eq!(queue.lock().unwrap().status(first), Status::Expired);
}
