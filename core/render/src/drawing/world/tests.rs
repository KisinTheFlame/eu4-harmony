use super::*;
use crate::drawing::presentation::SimCrossing;
use std::sync::{Arc, Barrier};
use std::thread;

const SESSION: Session = Session { world: 1, session: 2 };

fn assert_ready(executor: &Executor, ready: bool) {
    use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let handle = executor.progress_event();
    assert_ne!(handle, 0);
    for _ in 0..2 {
        let status = unsafe { WaitForSingleObject(handle as _, if ready { 2000 } else { 0 }) };
        assert_eq!(status, if ready { WAIT_OBJECT_0 } else { WAIT_TIMEOUT });
    }
}

#[test]
fn a_quick_batch_wakes_the_main_thread_even_before_the_first_wait() {
    let world = Executor::new();
    assert!(world.main_owns());
    assert_eq!(world.pending_progress_event(), 0);
    assert!(world.submit_commands(SESSION));
    assert!(!world.main_owns());
    world.complete(world.receive().unwrap().request);
    assert!(!world.main_owns());
    let ready = world.pending_progress_event();
    assert_ne!(ready, 0);
    assert_ready(&world, true);
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
    assert!(world.main_owns());
    assert_eq!(world.pending_progress_event(), 0);
    assert!(world.submit_commands(SESSION));
    assert_eq!(world.pending_progress_event(), ready);
    let batch = world.receive().unwrap().request;
    assert_eq!(world.pending_progress_event(), ready);
    assert_ready(&world, false);
    world.complete(batch);
    world.drain(true, true, true);
    assert!(!world.main_owns());
    assert_eq!(world.pending_progress_event(), 0);
}

#[test]
fn autosave_runs_once_on_handoff_inline_or_rejection() {
    let main = thread::current().id();
    for (dispatch, reject) in [(true, false), (false, false), (true, true)] {
        let world = Executor::new();
        if reject {
            // Leave a receipt outstanding so the executor cannot accept work.
            assert!(world.submit_commands(SESSION));
            world.complete(world.receive().unwrap().request);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        world.run_autosave(Box::new(move || tx.send(thread::current().id()).unwrap()), dispatch);
        if dispatch && !reject {
            assert!(rx.try_recv().is_err());
            thread::scope(|scope| {
                scope.spawn(|| {
                    let dispatch = world.receive().unwrap();
                    let Work::Save(save) = dispatch.work else { panic!("expected a save") };
                    save();
                    world.complete(dispatch.request);
                });
                world.drain(true, false, false);
                assert_ne!(rx.try_recv().unwrap(), main);
            });
        } else {
            assert_eq!(rx.try_recv().unwrap(), main);
        }
        assert!(matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected)));
        assert_eq!(world.poll(false), Access::Normal(reject.then_some(SESSION)));
    }
}

#[test]
fn an_uninterrupted_batch_acknowledges_once_and_never_overwrites_a_completion() {
    let world = Executor::new();
    assert!(world.can_pace_idle());
    assert_eq!(world.poll(false), Access::Normal(None));
    assert!(world.submit_commands(SESSION));
    assert!(!world.can_pace_idle());
    assert_ready(&world, false);
    assert!(world.can_lend());
    assert!(world.submit(Work::Save(Box::new(|| {}))).is_err());
    let request = world.receive().unwrap().request;
    world.request_input();
    assert!(world.pending_input());
    for _ in 0..8 {
        assert_eq!(world.poll(false), Access::Display);
        assert!(!world.pending_input());
        assert!(world.requested.load(Ordering::Acquire));
    }
    world.complete(request);
    assert_ready(&world, true);
    assert!(!world.can_pace_idle());
    assert!(world.submit(Work::Save(Box::new(|| {}))).is_err());
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
    assert!(world.can_pace_idle());
    assert_eq!(world.poll(false), Access::Normal(None));
    assert_eq!(world.take_yield_stats(), (0, Duration::ZERO));
    world.run_autosave(Box::new(|| {}), true);
    world.request_input();
    assert_eq!(world.poll(true), Access::Display);
    assert!(!world.can_lend());
    assert!(!world.requested.load(Ordering::Acquire));
    let save = world.receive().unwrap().request;
    assert_ne!(save.number, request.number);
    world.complete(save);
    assert_eq!(world.poll(false), Access::Normal(None));
    world.drain(true, true, true);
    assert!(world.receive().is_none());
    assert!(!world.submit_commands(SESSION));
    assert_eq!(world.poll(false), Access::Unavailable);
}

#[test]
fn input_survives_a_save_and_the_command_only_turn_until_the_first_checkpoint() {
    let world = Executor::new();
    let pres = Presentation::new();
    world.run_autosave(Box::new(|| {}), true);
    world.request_input();
    assert_eq!(world.poll(false), Access::Display);
    let save = world.receive().unwrap().request;
    for _ in 0..4 {
        assert_eq!(world.poll(true), Access::Display);
        assert!(!world.pending_input(), "a save cannot interrupt the display wait for a loan");
        assert!(!world.requested.load(Ordering::Acquire));
        assert_ready(&world, false);
    }
    world.complete(save);

    // The queued tick goes first. No native frame or second poll in between.
    assert_eq!(world.poll(false), Access::Normal(None));
    assert!(world.submit_commands(SESSION));
    assert!(world.requested.load(Ordering::Acquire));
    assert!(!world.pending_input(), "the worker already knows about this request");
    thread::scope(|scope| {
        scope.spawn(|| {
            let batch = world.receive().unwrap().request;
            pres.enter_simulation();
            world.checkpoint(&pres);
            pres.leave_simulation();
            world.complete(batch);
        });
        assert_ready(&world, true);
        assert!(!world.can_pace_idle());
        assert_ne!(world.pending_progress_event(), 0);
        assert!(!world.main_owns());
        let Access::Interface(loan) = world.poll(false) else { panic!("missed the first checkpoint") };
        assert!(world.main_owns());
        assert_eq!(world.pending_progress_event(), 0);
        assert!(!world.can_pace_idle());
        world.begin_input_pass();
        world.return_loan(loan);
        assert!(!world.main_owns());
    });
    assert_eq!(world.take_yield_stats().0, 1);
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
    assert!(world.submit_commands(SESSION));
    assert_eq!(world.poll(false), Access::Display);
    assert!(!world.requested.load(Ordering::Acquire));
}

#[test]
fn a_display_request_arms_the_next_checkpoint_without_another_os_poll() {
    let world = Executor::new();
    let pres = Presentation::new();
    assert!(world.submit_commands(SESSION));
    let request = world.receive().unwrap().request;
    assert_eq!(world.poll(false), Access::Display);
    #[cfg(feature = "dev")]
    let before = world.running_batch().unwrap();
    world.request_from_display();
    assert!(world.requested.load(Ordering::Acquire));
    assert!(!world.pending_input());
    thread::scope(|scope| {
        scope.spawn(|| {
            pres.enter_simulation();
            world.checkpoint(&pres);
            pres.leave_simulation();
        });
        assert_ready(&world, true);
        let Access::Interface(loan) = world.poll(false) else { panic!("missing loan") };
        #[cfg(feature = "dev")]
        assert!(world.running_batch().is_none());
        world.begin_input_pass();
        world.return_loan(loan);
    });
    #[cfg(feature = "dev")]
    assert_ne!(before, world.running_batch().unwrap());
    world.complete(request);
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
}

#[test]
#[cfg(feature = "dev")]
fn a_save_hold_and_the_next_command_hold_identify_different_requests() {
    let world = Executor::new();
    world.run_autosave(Box::new(|| {}), true);
    assert_eq!(world.running_request(true), None);
    let save = world.receive().unwrap().request;
    assert_eq!(world.running_request(true), Some(save.number));
    assert_eq!(world.running_batch(), None);
    world.complete(save);
    assert_eq!(world.running_request(true), None);
    assert_eq!(world.poll(false), Access::Normal(None));
    assert!(world.submit_commands(SESSION));
    let batch = world.receive().unwrap().request;
    assert_ne!(save.number, batch.number);
    assert_eq!(world.running_batch(), Some(batch.number));
    assert_eq!(world.running_request(true), None);
    world.complete(batch);
}

#[test]
fn a_normal_input_pass_after_a_save_leaves_no_loan_for_the_next_batch() {
    let world = Executor::new();
    world.run_autosave(Box::new(|| {}), true);
    let save = world.receive().unwrap().request;
    world.request_input();
    world.complete(save);
    assert_eq!(world.poll(false), Access::Normal(None));
    world.begin_input_pass();
    assert!(world.submit_commands(SESSION));
    assert_eq!(world.poll(false), Access::Display);
    assert!(!world.requested.load(Ordering::Acquire));
}

#[test]
fn input_during_an_interface_pass_gets_a_distinct_loan() {
    let world = Executor::new();
    let pres = Presentation::new();
    let next = Barrier::new(2);
    assert!(world.submit_commands(SESSION));
    world.request_input();
    assert_eq!(world.poll(false), Access::Display);
    thread::scope(|scope| {
        scope.spawn(|| {
            let r = world.receive().unwrap().request;
            pres.enter_simulation();
            assert_eq!(pres.sim_cross_presentation(), SimCrossing::Acquired);
            world.checkpoint(&pres);
            assert_eq!(pres.sim_cross_presentation(), SimCrossing::Acquired);
            next.wait();
            world.checkpoint(&pres);
            assert_eq!(pres.sim_cross_presentation(), SimCrossing::Acquired);
            pres.leave_simulation();
            world.complete(r);
        });
        assert_ready(&world, true);
        let Access::Interface(first) = world.poll(false) else { panic!("missing first loan") };
        assert!(!pres.is_sim_running());
        assert_eq!(pres.sim_cross_presentation(), SimCrossing::NotInJob);
        assert!(!pres.sim_holds_presentation());
        assert!(pres.try_present().is_some());
        assert_eq!(world.poll(false), Access::Unavailable);
        world.begin_input_pass();
        world.request_input();
        assert_eq!(world.poll(false), Access::Unavailable);
        world.return_loan(first);
        assert_ready(&world, false);
        assert_eq!(world.poll(false), Access::Display);
        next.wait();
        assert_ready(&world, true);
        let Access::Interface(second) = world.poll(false) else { panic!("missing second loan") };
        assert_ne!(first, second);
        world.return_loan(first);
        assert_eq!(world.poll(false), Access::Unavailable);
        world.return_loan(second);
    });
    assert_ready(&world, true);
    assert_eq!(world.take_yield_stats().0, 2);
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
}

#[test]
fn reset_load_and_stop_recall_offered_or_borrowed_worlds() {
    for borrowed in [true, false] {
        for (reset, stop) in [(false, false), (true, false), (true, true)] {
            let world = Executor::new();
            let pres = Presentation::new();
            assert!(world.submit_commands(SESSION));
            assert_eq!(world.poll(true), Access::Display);
            thread::scope(|scope| {
                scope.spawn(|| {
                    let r = world.receive().unwrap().request;
                    pres.enter_simulation();
                    world.checkpoint(&pres);
                    assert!(pres.is_sim_running());
                    pres.leave_simulation();
                    world.complete(r);
                });
                assert_ready(&world, true);
                if borrowed {
                    assert!(matches!(world.poll(false), Access::Interface(_)));
                }
                world.drain(true, reset, stop);
            });
            assert_ready(&world, true);
            let expected = if stop { Access::Unavailable } else { Access::Normal((!reset).then_some(SESSION)) };
            assert_eq!(world.poll(false), expected);
        }
    }
}

#[test]
fn draining_world_services_synchronous_device_messages_but_preserves_posted_input() {
    use std::ptr::null_mut;
    use windows_sys::core::w;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    // A message-only window gives the test its own Win32 queue and needs
    // neither an interactive desktop nor the game's window procedure.
    let hwnd = unsafe { CreateWindowExW(0, w!("STATIC"), w!("test"), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null_mut()) };
    assert!(!hwnd.is_null());
    assert_ne!(unsafe { PostMessageW(hwnd, WM_KEYDOWN, 65, 0) }, 0);
    let world = Executor::new();
    assert!(world.submit_commands(SESSION));
    let window = hwnd as usize;
    let sent = thread::scope(|scope| {
        // The simulation needs a free queue slot. Present cannot free it
        // until the window thread has serviced its synchronous request.
        let (release, slot) = std::sync::mpsc::channel();
        let simulation = &world;
        scope.spawn(move || {
            let request = simulation.receive().unwrap().request;
            slot.recv().unwrap();
            simulation.complete(request);
        });
        let drawing = scope.spawn(move || {
            let mut length = 0;
            let sent = unsafe { SendMessageTimeoutW(window as _, WM_GETTEXTLENGTH, 0, 0, SMTO_BLOCK, 2000, &mut length) };
            release.send(()).unwrap();
            sent != 0 && length == 4
        });
        world.drain(true, false, false);
        drawing.join().unwrap()
    });
    let mut message = std::mem::MaybeUninit::<MSG>::uninit();
    let posted = unsafe { PeekMessageW(message.as_mut_ptr(), hwnd, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE) };
    unsafe { DestroyWindow(hwnd) };
    assert!(sent, "the drawing thread timed out waiting for the window thread");
    assert_ne!(posted, 0);
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
}

#[test]
fn cancellation_before_checkpoint_keeps_worker_crossings_live_until_completion() {
    let world = Executor::new();
    let pres = Presentation::new();
    assert!(world.submit_commands(SESSION));
    let batch = world.receive().unwrap().request;
    pres.enter_simulation();
    assert_eq!(world.poll(true), Access::Display);
    thread::scope(|scope| {
        scope.spawn(|| world.drain(true, false, false));
        let deadline = Instant::now() + Duration::from_secs(2);
        while world.lock().drains == 0 {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        assert_eq!(world.poll(false), Access::Unavailable);
        assert_eq!(world.pending_progress_event(), 0);
        world.checkpoint(&pres);
        assert_eq!(pres.sim_cross_presentation(), SimCrossing::Acquired);
        assert!(pres.try_present().is_none());
        pres.leave_simulation();
        world.complete(batch);
    });
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
}

#[test]
fn missing_display_requests_one_retry_but_never_suppresses_input() {
    let world = Executor::new();
    let pres = Presentation::new();
    let resume = Barrier::new(2);
    assert!(world.submit_commands(SESSION));
    assert_eq!(world.poll(true), Access::Display);
    thread::scope(|scope| {
        scope.spawn(|| {
            let request = world.receive().unwrap().request;
            pres.enter_simulation();
            world.checkpoint(&pres);
            resume.wait();
            world.checkpoint(&pres);
            pres.leave_simulation();
            world.complete(request);
        });
        assert_ready(&world, true);
        let Access::Interface(first) = world.poll(true) else { panic!("retry not offered") };
        world.return_loan(first);
        for _ in 0..4 {
            assert_eq!(world.poll(true), Access::Display);
        }
        assert!(!world.requested.load(Ordering::Acquire));
        world.request_input();
        assert_eq!(world.poll(true), Access::Display);
        resume.wait();
        assert_ready(&world, true);
        let Access::Interface(second) = world.poll(true) else { panic!("input missed") };
        world.return_loan(second);
    });
    assert_eq!(world.poll(true), Access::Normal(Some(SESSION)));
}

#[test]
fn nested_device_reset_drops_presentation_before_waiting_for_the_worker() {
    let world = Executor::new();
    let pres = Presentation::new();
    let ready = Barrier::new(2);
    assert!(world.submit_commands(SESSION));
    let outer = pres.acquire_presentation();
    let inner = pres.acquire_presentation();
    thread::scope(|scope| {
        scope.spawn(|| {
            let req = world.receive().unwrap().request;
            pres.enter_simulation();
            ready.wait();
            assert_eq!(pres.sim_cross_presentation(), SimCrossing::Acquired);
            pres.leave_simulation();
            world.complete(req);
        });
        ready.wait();
        pres.with_main_presentation_suspended(true, || world.drain(true, false, false));
    });
    assert!(pres.main_holds_presentation());
    drop(inner);
    assert!(pres.main_holds_presentation());
    drop(outer);
    assert!(!pres.main_holds_presentation());
    assert_eq!(world.poll(false), Access::Normal(Some(SESSION)));
}

#[test]
fn simulated_pool_workers_do_not_take_the_ticket_while_loaned() {
    let pres = Arc::new(Presentation::new());
    pres.enter_simulation();
    let outer = pres.acquire_presentation();
    let inner = pres.acquire_presentation();
    let worker = pres.clone();
    let job = thread::spawn(move || worker.sim_cross_presentation());
    drop(inner);
    assert!(!pres.sim_holds_presentation());
    drop(outer);
    assert_eq!(job.join().unwrap(), SimCrossing::Acquired);
    assert!(pres.try_present().is_none());
    assert_eq!(pres.sim_cross_presentation(), SimCrossing::AlreadyHeld);
    pres.leave_simulation();
    let worker = pres.clone();
    assert_eq!(thread::spawn(move || worker.sim_cross_presentation()).join().unwrap(), SimCrossing::NotInJob);
    assert!(pres.try_present().is_some());
    pres.enter_simulation();
    assert_eq!(pres.sim_cross_presentation(), SimCrossing::Acquired);
    pres.leave_simulation();
}
