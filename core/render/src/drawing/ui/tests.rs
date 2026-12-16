use super::{frame, reset, suspend, Page, Worker, FRAME, GENERATION};
use std::sync::atomic::Ordering;
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

#[test]
fn same_values_share_one_calculation_and_repeated_refreshes_can_use_it() {
    let page = Page::<Vec<u8>, u8>::new();
    let submit = |input| page.submit(input, || true, || {});
    assert_eq!(submit(vec![3, 1]), None);
    assert_eq!(page.submit(vec![3, 1], || true, || panic!("duplicate request")), None);
    page.compute(|input| input[0]);
    page.compute(|_| panic!("already complete"));
    let a = submit(vec![3, 1]).unwrap();
    let b = submit(vec![3, 1]).unwrap();
    assert_eq!(*a, 3);
    assert!(Arc::ptr_eq(&a, &b));
    assert_eq!(page.submit(vec![3, 1], || false, || panic!("invalid frame")), None);
    assert_eq!(submit(vec![1, 3]), None);
    page.compute(|input| input[0]);
    assert_eq!(submit(vec![1, 3]).as_deref(), Some(&1));
}

#[test]
fn reset_during_work_detaches_even_an_identical_input_and_coalesces_changes() {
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
    let submit = |input| page.submit(input, || true, || worker.notify());
    let timeout = Duration::from_secs(5);
    assert_eq!(submit(7), None);
    let (thread, input) = receive.recv_timeout(timeout).unwrap();
    assert_ne!(thread, thread::current().id());
    assert_eq!(input, 7);
    // Native refreshes and reset must never wait for the busy worker.
    assert_eq!(submit(7), None);
    page.clear();
    for i in 10..1000 {
        assert_eq!(submit(i), None);
    }
    assert_eq!(submit(7), None);
    release.send(100).unwrap();
    done.recv_timeout(timeout).unwrap();
    assert_eq!(receive.recv_timeout(timeout).unwrap(), (thread, 7));
    assert_eq!(submit(7), None);
    release.send(200).unwrap();
    done.recv_timeout(timeout).unwrap();
    assert_eq!(submit(7).as_deref(), Some(&200));
    worker.stop();
    assert!(done.try_recv().is_err());
}

#[test]
fn nested_native_frame_cannot_inherit_page_access_or_restore_a_revoked_generation() {
    assert!(FRAME.get().is_none());
    {
        let _outer = frame();
        let generation = FRAME.get().unwrap();
        {
            let _inner = suspend();
            assert!(FRAME.get().is_none());
        }
        assert_eq!(FRAME.get(), Some(generation));
        {
            let _inner = suspend();
            reset();
        }
        assert_ne!(FRAME.get(), Some(GENERATION.load(Ordering::Acquire)));
    }
    assert!(FRAME.get().is_none());
    let _next = frame();
    assert_eq!(FRAME.get(), Some(GENERATION.load(Ordering::Acquire)));
}
