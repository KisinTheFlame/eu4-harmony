use super::*;
use std::sync::{mpsc, Arc};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, S_OK};

fn run<D: Sync>(device: &D, submit: impl FnOnce(&Queue<D>)) {
    let queue = Queue::new();
    queue.open();
    std::thread::scope(|scope| {
        scope.spawn(|| queue.replay(device, || {}));
        submit(&queue);
        queue.drain();
        queue.close();
    });
}

#[test]
fn producer_advances_while_replay_is_held_and_never_rewrites_a_pending_frame() {
    let order = Mutex::new(Vec::new());
    let (started, captured) = mpsc::sync_channel(1);
    let (resume, hold) = mpsc::sync_channel(1);
    run(&order, |queue| {
        queue.record(0, move |device| {
            started.send(std::thread::current().id()).unwrap();
            hold.recv_timeout(Duration::from_secs(5)).unwrap();
            device.lock().unwrap().push(1);
            S_OK
        });
        let first = queue.publish(Origin::Main, |device| {
            device.lock().unwrap().push(2);
            S_OK
        });
        assert_ne!(captured.recv_timeout(Duration::from_secs(5)).unwrap(), std::thread::current().id());
        let mut source = vec![3];
        let owned = source.clone();
        queue.record(owned.len(), move |device| {
            device.lock().unwrap().extend(owned);
            S_OK
        });
        source[0] = 5;
        let second = queue.publish(Origin::Main, |device| {
            device.lock().unwrap().push(4);
            S_OK
        });
        assert!(queue.full());
        assert!(queue.take_receipt().is_none());
        queue.record(source.len(), move |device| {
            device.lock().unwrap().extend(source);
            S_OK
        });
        resume.send(()).unwrap();
        queue.drain();
        assert_eq!(queue.take_receipt().unwrap().sequence, first);
        assert_eq!(queue.take_receipt().unwrap().sequence, second);
        assert!(queue.take_receipt().is_none());
        assert_eq!(*order.lock().unwrap(), [1, 2, 3, 4, 5]);
    });
}

#[test]
fn errors_cross_large_uploads_and_nonpresenting_drains_once() {
    run(&(), |queue| {
        queue.record(usize::MAX, |_| E_INVALIDARG);
        queue.record(0, |_| E_FAIL);
        queue.flush();
        queue.drain();
        assert!(queue.take_receipt().is_none());
        let seq = queue.publish(Origin::Shadow, |_| HRESULT(0x08760878));
        queue.publish(Origin::Main, |_| S_OK);
        queue.drain();
        let shadow = queue.take_receipt().unwrap();
        assert_eq!(shadow.sequence, seq);
        assert_eq!(shadow.origin, Origin::Shadow);
        assert_eq!(shadow.failure, Some(E_INVALIDARG));
        assert_eq!(shadow.present, HRESULT(0x08760878));
        let next = queue.take_receipt().unwrap();
        assert!(next.failure.is_none());
        assert_eq!(next.present, S_OK);
    });
}

#[test]
fn delayed_receipts_preserve_errors_without_retagging_a_shadow_or_loading_frame() {
    run(&(), |queue| {
        queue.publish(Origin::Shadow, |_| E_FAIL);
        queue.publish(Origin::Main, |_| E_INVALIDARG);
        for _ in 0..100 {
            queue.publish(Origin::Loading, |_| S_OK);
            queue.publish(Origin::Main, |_| S_OK);
        }
        queue.drain();
        let receipts: Vec<_> = std::iter::from_fn(|| queue.take_receipt()).collect();
        assert!(receipts.len() <= 8);
        assert!(receipts.iter().all(|r| r.origin != Origin::Loading || r.present == S_OK));
        assert!(receipts.iter().any(|r| r.origin == Origin::Shadow && r.present == E_FAIL));
        assert!(receipts.iter().any(|r| r.origin == Origin::Main && r.present == E_INVALIDARG));
        assert!(receipts.windows(2).all(|r| r[0].sequence < r[1].sequence));
    });
}

#[test]
fn close_releases_retained_data_and_reopen_discards_old_results() {
    let queue = Queue::new();
    let lifetime = Arc::new(());
    for round in 0..3 {
        queue.open();
        std::thread::scope(|scope| {
            scope.spawn(|| queue.replay(&(), || {}));
            assert!(queue.take_receipt().is_none());
            queue.publish(Origin::Main, |_| E_FAIL);
            let value = lifetime.clone();
            queue.record(0, move |_| {
                drop(value);
                S_OK
            });
            queue.drain();
            assert_eq!(Arc::strong_count(&lifetime), 1, "round {round}");
            queue.close();
        });
    }
}

#[test]
fn heterogeneous_captures_survive_reallocation_and_drop_once_on_unwind() {
    let lifetime = Arc::new(());
    let mut calls = calls::Calls::new();
    let received = Mutex::new(0_u128);
    for i in 0..4096_u128 {
        let payload = lifetime.clone();
        calls.push(0, move |device: &Mutex<u128>| {
            drop(payload);
            *device.lock().unwrap() += i;
            S_OK
        });
        calls.push(0, |_| S_OK);
    }
    calls.push(0, |_| panic!("abort replay"));
    let last = lifetime.clone();
    calls.push(0, move |_| {
        drop(last);
        S_OK
    });
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| calls.execute(&received)));
    assert!(result.is_err());
    assert_eq!(Arc::strong_count(&lifetime), 2);
    drop(calls);
    assert_eq!(Arc::strong_count(&lifetime), 1);
    assert_eq!(*received.lock().unwrap(), (0..4096_u128).sum::<u128>());
}

#[test]
fn close_flushes_work_recorded_during_its_wait_and_only_joins_once() {
    let queue = Arc::new(Queue::new());
    let calls = Mutex::new(Vec::new());
    queue.open();
    std::thread::scope(|scope| {
        scope.spawn(|| queue.replay(&calls, || {}));
        let producer = queue.clone();
        queue.record(0, move |device| {
            device.lock().unwrap().push(1);
            // The draft is sealed only by close. Simulate another command
            // recorded by synchronous message handling while close waits.
            producer.record(0, |device| {
                device.lock().unwrap().push(2);
                S_OK
            });
            S_OK
        });
        assert!(queue.close());
        assert!(!queue.close());
    });
    assert_eq!(*calls.lock().unwrap(), [1, 2]);
}

#[test]
fn a_full_queue_seals_the_third_draft_before_the_next_producer() {
    let queue = Queue::new();
    let calls = Mutex::new(Vec::new());
    queue.open();
    for i in 0..3 {
        queue.publish(Origin::Main, move |device: &Mutex<Vec<_>>| {
            device.lock().unwrap().push(i);
            S_OK
        });
    }
    assert!(queue.full());
    std::thread::scope(|scope| {
        scope.spawn(|| queue.replay(&calls, || {}));
        queue.pace();
        queue.record(0, |device| {
            device.lock().unwrap().push(3);
            S_OK
        });
        assert!(queue.close());
    });
    assert_eq!(*calls.lock().unwrap(), [0, 1, 2, 3]);
}
