use super::{super::Worker, Page};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

#[test]
fn same_values_share_one_calculation_and_repeated_refreshes_can_use_it() {
    let page = Page::<Vec<u8>, u8>::new();
    let submit = |input| page.lookup(input, || true, Some(|| {}));
    assert_eq!(submit(vec![3, 1]), None);
    assert_eq!(page.lookup(vec![3, 1], || true, Some(|| panic!("duplicate request"))), None);
    page.compute(|input| input[0]);
    page.compute(|_| panic!("already complete"));
    let a = submit(vec![3, 1]).unwrap();
    let b = submit(vec![3, 1]).unwrap();
    assert_eq!(*a, 3);
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(page.lookup(vec![3, 1], || false, Some(|| panic!("invalid frame"))), None);
    assert_eq!(submit(vec![1, 3]), None);
    page.compute(|input| input[0]);
    assert_eq!(submit(vec![1, 3]).as_deref(), Some(&1));
}

#[test]
fn reset_discards_pending_and_ready_answers_even_when_the_input_repeats() {
    let page = Page::new();
    page.prefetch(7, || true);
    page.compute(|&input| {
        page.clear();
        page.prefetch(input, || true);
        100
    });
    assert_eq!(page.ready_only(7, || true), None);
    page.compute(|_| 200);
    assert_eq!(page.ready_only(7, || true).as_deref(), Some(&200));
    page.clear();
    assert_eq!(page.request(7, || true), None);
}

#[test]
fn only_refreshes_without_an_answer_count_as_misses() {
    let page = Page::new();
    page.prefetch(7, || true);
    assert_eq!(page.missed.load(Ordering::Relaxed), 0);
    assert_eq!(page.ready_only(7, || true), None);
    assert_eq!(page.missed.load(Ordering::Relaxed), 1);
    assert_eq!(page.request(8, || true), None);
    assert_eq!(page.missed.load(Ordering::Relaxed), 2);
    page.compute(|&input| input);
    assert_eq!(page.request(8, || true).as_deref(), Some(&8));
    assert_eq!(page.ready_only(8, || true).as_deref(), Some(&8));
    assert_eq!(page.missed.load(Ordering::Relaxed), 2);
}

#[test]
fn a_busy_worker_coalesces_changes_even_when_the_first_input_returns() {
    let page = Arc::new(Page::<u32, u32>::new());
    let (started, receive) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let (finished, done) = mpsc::channel();
    let consumer = page.clone();
    let worker = Worker::start(move || {
        consumer.compute(|&input| {
            let _ = started.send((thread::current().id(), input));
            resume.recv().unwrap_or_default()
        });
        let _ = finished.send(());
    })
    .unwrap();
    let submit = |input| page.lookup(input, || true, Some(|| worker.notify()));
    let timeout = Duration::from_secs(5);
    assert_eq!(submit(7), None);
    let (thread, input) = receive.recv_timeout(timeout).unwrap();
    assert_ne!(thread, thread::current().id());
    assert_eq!(input, 7);
    // Native refreshes must never wait for the busy worker.
    assert_eq!(submit(7), None);
    for i in 10..1000 {
        assert_eq!(submit(i), None);
    }
    assert_eq!(submit(7), None);
    release.send(100).unwrap();
    done.recv_timeout(timeout).unwrap();
    assert_eq!(receive.recv_timeout(timeout).unwrap(), (thread, 7));
    assert_eq!(page.request(7, || true), None);
    release.send(200).unwrap();
    done.recv_timeout(timeout).unwrap();
    assert_eq!(page.request(7, || true).as_deref(), Some(&200));
    worker.stop();
    assert!(done.try_recv().is_err());
}
