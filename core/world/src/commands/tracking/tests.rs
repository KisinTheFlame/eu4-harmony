use super::*;
use eu4_harmony_core_native::{
    hooks::HookFrame,
    objects::campaign::tag,
    test_image::{Image, Object as TestObject},
};
use std::sync::atomic::AtomicUsize;

fn reset_tracker_for_test() {
    with_tracker(|tracker| *tracker = Tracker::default());
    ADMISSION_STACK.with(|s| s.borrow_mut().clear());
    HANDLER_POST_STACK.with(|s| s.borrow_mut().clear());
    TRANSFER_DESTROYED_STACK.with(|s| s.borrow_mut().clear());
    CLEARING_EXEC_STACK.with(|s| s.borrow_mut().clear());
}

fn sample_tag(letters: &[u8; 3], index: i16, valid: bool) -> Tag {
    let mut bytes = [0u8; 8];
    bytes[..3].copy_from_slice(letters);
    let raw = u64::from_le_bytes(bytes) | (index as u16 as u64) << tag::INDEX | (u64::from(valid)) << tag::VALID;
    Tag(raw)
}

static DESTROYED_COUNT: AtomicUsize = AtomicUsize::new(0);
static LAST_DESTROYED_CMD: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn eu4h_test_access_violation() -> usize;
}

extern "C" fn fake_cmd_destroy(cmd: usize, _flags: usize) -> usize {
    DESTROYED_COUNT.fetch_add(1, Ordering::SeqCst);
    LAST_DESTROYED_CMD.store(cmd, Ordering::SeqCst);
    0
}

#[derive(Clone, Copy)]
enum FakePostMode {
    Refuse,
    AcceptWithoutPush,
    Push { incoming_cmd: usize },
}

thread_local! {
    static FAKE_POST_MODE: std::cell::Cell<FakePostMode> = const { std::cell::Cell::new(FakePostMode::Refuse) };
}

extern "C" fn fake_session_post_raw(session: usize, cmd: usize) -> usize {
    let handler = unsafe { *((session + SESSION_HANDLER) as *const usize) };
    match FAKE_POST_MODE.with(|m| m.get()) {
        FakePostMode::Refuse => 0,
        FakePostMode::AcceptWithoutPush => {
            on_local_post_enter(handler, cmd);
            fake_cmd_destroy(cmd, FREE);
            on_local_post_destroyed(cmd);
            1
        }
        FakePostMode::Push { incoming_cmd } => {
            on_local_post_enter(handler, cmd);
            on_local_post_pushed(handler, incoming_cmd);
            fake_cmd_destroy(cmd, FREE);
            on_local_post_destroyed(cmd);
            1
        }
    }
}

pub(in crate::commands) fn assert_posted_in_order(image: &Image, commands: [NativeCommand<'_>; 2]) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
    let handler = TestObject::new(0x130);
    let session = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session.at()).unwrap();
    let mut tickets = Vec::new();
    for (index, cmd) in commands.into_iter().enumerate() {
        let incoming_cmd = 0x1001 + index;
        FAKE_POST_MODE.set(FakePostMode::Push { incoming_cmd });
        let raw = cmd.raw;
        let CommandSubmission::Posted(ticket) = post_session_command(image.memory(), session, cmd).unwrap() else { panic!() };
        let trace = ticket_object_trace(ticket).unwrap();
        assert_eq!(trace.orig_cmd, raw);
        assert_eq!(trace.incoming_cmd, incoming_cmd);
        tickets.push(ticket);
    }
    assert_ne!(tickets[0], tickets[1]);
    for ticket in tickets {
        assert_eq!(ticket_status(ticket), Some(TicketStatus::Queued));
    }
    reset_tracker_for_test();
}

pub(in crate::commands) fn assert_posted_and_executed(image: &Image, cmd: NativeCommand<'_>) {
    assert_posted_and_settled(image, cmd, CommandOutcome::Executed);
}

pub(in crate::commands) fn assert_posted_and_settled(image: &Image, cmd: NativeCommand<'_>, outcome: CommandOutcome) {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
    let m = image.memory();
    let handler = TestObject::new(0x130);
    let session = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let raw = cmd.raw;
    FAKE_POST_MODE.set(FakePostMode::Push { incoming_cmd: 0x1001 });
    let CommandSubmission::Posted(ticket) = post_session_command(m, GameSession::from_addr(session.at()).unwrap(), cmd).unwrap() else {
        panic!("missing movement ticket");
    };
    assert_eq!(ticket_status(ticket), Some(TicketStatus::Queued));
    let mut frame = HookFrame::new(&[handler.at()]);
    let mut transfer = Call::new(&mut frame, *m);
    before_local_transfer(&mut transfer);
    on_transfer_cloned(handler.at(), 0x1001, 0x2001);
    after_local_transfer(&mut transfer);
    on_batch_marked_terminal(0x2001, outcome);
    assert_eq!(ticket_status(ticket), Some(TicketStatus::Transferred { postponements: 0 }));
    on_batch_command_destroyed(0x2001, outcome);
    assert_eq!(
        ticket_object_trace(ticket),
        Some(CommandObjectTrace {
            orig_cmd: raw,
            incoming_cmd: 0x1001,
            exec_cmd: 0x2001,
            orig_destroyed: true,
            incoming_destroyed: true,
            exec_destroyed: true,
        })
    );
    assert_eq!(take_ticket_outcome(ticket).unwrap().outcome, outcome);
    assert!(take_ticket_outcome(ticket).is_none());
    assert!(take_settled_receipts().is_empty());
}

fn build_fake_cmd(vtable: &TestObject) -> TestObject {
    TestObject::new(CLICK_CUSTOM_BUTTON_SIZE).u64(0, vtable.at() as u64)
}

type TestFlush = fn(&Memory) -> bool;
thread_local! {
    static TEST_FLUSH: Cell<Option<TestFlush>> = const { Cell::new(None) };
}

fn test_barrier(m: &Memory) -> bool {
    TEST_FLUSH.get().is_none_or(|flush| flush(m))
}

#[test]
fn held_inputs_refuse_and_destroy_an_untracked_post_without_a_handler_frame() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    set_before_untracked_post(test_barrier);
    TEST_FLUSH.set(Some(|_| false));
    let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let cmd = build_fake_cmd(&vtable);
    DESTROYED_COUNT.store(0, Ordering::SeqCst);
    assert!(!on_local_post_enter(1, cmd.at()));
    TEST_FLUSH.set(None);
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
    assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), cmd.at());
    assert!(HANDLER_POST_STACK.with_borrow(Vec::is_empty));
    with_tracker(|t| assert!(t.pending_handler_pushes.is_empty()));
}

#[test]
fn refused_and_unqueued_posts_never_report_posted_and_clean_up_locally() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    DESTROYED_COUNT.store(0, Ordering::SeqCst);

    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
    let m = image.memory();

    let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let handler = TestObject::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session_obj.at()).unwrap();

    // 1. Refused by `0x14ca2d0`: destroyed locally by `post_session_command`, not Posted.
    let cmd1 = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Refuse));
    let res1 = post_session_command(m, session, NativeCommand { m, raw: cmd1.at() }).unwrap();
    assert_eq!(res1, CommandSubmission::Refused);
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
    assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), cmd1.at());

    // 2. Admitted by `0x14ca2d0` but dropped before `0x1580ff0` push: Unqueued, not Posted.
    let cmd2 = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::AcceptWithoutPush));
    let res2 = post_session_command(m, session, NativeCommand { m, raw: cmd2.at() }).unwrap();
    assert_eq!(res2, CommandSubmission::Unqueued);
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 2);
    with_tracker(|t| {
        assert!(t.active.is_empty());
        assert!(t.orig_to_ticket.is_empty());
    });
}

#[test]
fn a_failed_destructor_lookup_keeps_ownership_for_drop() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    DESTROYED_COUNT.store(0, Ordering::SeqCst);
    let image = Image::new();
    let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let object = TestObject::new(8);
    let mut command = NativeCommand { m: image.memory(), raw: object.at() };
    assert!(command.destroy_owned().is_err());
    assert_eq!(command.raw, object.at());
    object.set(0, &vtable.at().to_le_bytes());
    drop(command);
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
}

#[test]
fn a_fault_after_handler_entry_does_not_destroy_the_original_twice() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    DESTROYED_COUNT.store(0, Ordering::SeqCst);
    extern "C" fn fault_after_handoff(_: usize, cmd: usize) -> usize {
        on_local_post_enter(1, cmd);
        fake_cmd_destroy(cmd, FREE);
        on_local_post_destroyed(cmd);
        unsafe { eu4h_test_access_violation() }
    }
    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fault_after_handoff as *const ());
    let m = image.memory();
    let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let object = build_fake_cmd(&vtable);
    for handler in [1, 2] {
        let session = TestObject::new(0x850).u64(SESSION_HANDLER, handler);
        let result = post_session_command(m, GameSession::from_addr(session.at()).unwrap(), NativeCommand { m, raw: object.at() });
        assert!(result.unwrap_err().message.contains("c0000005"));
        with_tracker(|tracker| assert!(tracker.active.is_empty() && tracker.orig_to_ticket.is_empty()));
    }
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 2);
}

#[test]
fn cleanup_fault_after_push_preserves_the_ticket_and_event_claim() {
    use crate::{commands::EventClaim, NativeWorld};
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    DESTROYED_COUNT.store(0, Ordering::SeqCst);
    extern "C" fn fault_after_push(_: usize, cmd: usize) -> usize {
        on_local_post_enter(1, cmd);
        on_local_post_pushed(1, 0x7001);
        fake_cmd_destroy(cmd, FREE);
        unsafe { eu4h_test_access_violation() }
    }
    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fault_after_push as *const ());
    let m = image.memory();
    let session = TestObject::new(0x60).u64(SESSION_HANDLER, 1);
    let vtable = TestObject::new(8).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let object = build_fake_cmd(&vtable);
    let reserve = || EventClaim::reserve(NativeWorld::from_addr(1).unwrap(), QuestionId::new(22));
    let posted = reserve().unwrap().post_command(m, GameSession::from_addr(session.at()).unwrap(), NativeCommand { m, raw: object.at() }).unwrap();
    assert_eq!(ticket_status(posted.ticket), Some(TicketStatus::Queued));
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 1);
    assert!(reserve().is_none());
    on_transfer_cloned(1, 0x7001, 0x7002);
    assert_eq!(ticket_object_trace(posted.ticket).unwrap().exec_cmd, 0x7002);
    drop(posted);
    reset_tracker_for_test();
}

#[test]
fn only_the_window_answer_push_counts_even_when_cleanup_fails() {
    use crate::{
        commands::{retire_event, EventClaim},
        NativeWorld,
    };
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    let world = NativeWorld::from_addr(1).unwrap();
    let pending = QuestionId::new(22);
    let reserve = || EventClaim::reserve(world, pending);
    assert!(observe_event_choice(reserve().unwrap(), pending, || {
        choice_constructed(pending, Some(11));
        on_local_post_enter(1, 11);
        on_local_post_enter(1, 12);
        on_local_post_pushed(1, 13);
        on_local_post_destroyed(12);
        on_local_post_pushed(2, 14);
        on_local_post_destroyed(11);
        Ok(0)
    })
    .is_err());
    observe_event_choice(reserve().unwrap(), pending, || {
        choice_constructed(pending, Some(11));
        on_local_post_enter(1, 11);
        on_local_post_pushed(1, 13);
        Err("cleanup failed".into())
    })
    .unwrap();
    assert!(reserve().is_none());
    assert!(HANDLER_POST_STACK.with_borrow(Vec::is_empty));
    retire_event(world, pending);
    reset_tracker_for_test();
}

#[test]
fn batch_fault_preserves_the_posted_prefix_and_destroys_the_suffix() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    DESTROYED_COUNT.store(0, Ordering::SeqCst);
    static POSTS: AtomicUsize = AtomicUsize::new(0);
    extern "C" fn fault_on_second_post(session: usize, cmd: usize) -> usize {
        if POSTS.fetch_add(1, Ordering::SeqCst) == 1 {
            return unsafe { eu4h_test_access_violation() };
        }
        fake_session_post_raw(session, cmd)
    }
    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fault_on_second_post as *const ());
    let m = image.memory();
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, 1);
    let session = GameSession::from_addr(session_obj.at()).unwrap();
    let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let objects = [build_fake_cmd(&vtable), build_fake_cmd(&vtable), build_fake_cmd(&vtable)];
    let commands = objects.iter().map(|obj| NativeCommand { m, raw: obj.at() }).collect();
    FAKE_POST_MODE.set(FakePostMode::Push { incoming_cmd: 0x7001 });
    let err = post_session_command_batch(m, session, commands).unwrap_err();
    assert!(err.error.message.contains("c0000005"), "{err:?}");
    let first = with_tracker(|t| {
        assert_eq!(t.active.len(), 1);
        assert_eq!(t.incoming_to_ticket.len(), 1);
        assert!(t.orig_to_ticket.is_empty());
        t.incoming_to_ticket[&0x7001].0
    });
    assert_eq!(err.committed, vec![CommandSubmission::Posted(first)]);
    assert_eq!(ticket_status(first), Some(TicketStatus::Queued));
    assert_eq!(POSTS.load(Ordering::SeqCst), 2);
    assert_eq!(DESTROYED_COUNT.load(Ordering::SeqCst), 3);
    assert_eq!(LAST_DESTROYED_CMD.load(Ordering::SeqCst), objects[2].at());
    reset_tracker_for_test();
}

#[test]
fn ticket_tracks_all_terminal_outcomes_and_removes_private_associations_on_destruction() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();

    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
    let m = image.memory();
    let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let handler = TestObject::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session_obj.at()).unwrap();

    // Case A: Postponed twice, then Executed.
    let cmd_a = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1001 }));
    let CommandSubmission::Posted(t_a) = post_session_command(m, session, NativeCommand { m, raw: cmd_a.at() }).unwrap() else {
        panic!("expected Posted");
    };
    assert_eq!(ticket_status(t_a), Some(TicketStatus::Queued));
    assert!(session_has_pending_commands(m, session));
    assert_eq!(ticket_object_trace(t_a), Some(CommandObjectTrace { orig_cmd: cmd_a.at(), incoming_cmd: 0x1001, orig_destroyed: true, ..Default::default() }));
    let mut dummy_frame = HookFrame::new(&[handler.at()]);
    let mut transfer_call = Call::new(&mut dummy_frame, *m);
    before_local_transfer(&mut transfer_call);
    on_transfer_cloned(handler.at(), 0x1001, 0x2001);
    retire_destroyed_incoming();
    after_local_transfer(&mut transfer_call);
    assert_eq!(ticket_status(t_a), Some(TicketStatus::Transferred { postponements: 0 }));
    assert!(!session_has_pending_commands(m, session));
    on_local_post_pushed(handler.at(), 0x1234);
    assert!(session_has_pending_commands(m, session));
    before_local_transfer(&mut transfer_call);
    after_local_transfer(&mut transfer_call);
    assert!(!session_has_pending_commands(m, session));
    handler.set(HANDLER_EXEC_HEAD, &0x2001usize.to_le_bytes());
    assert!(session_has_pending_commands(m, session));
    handler.set(HANDLER_EXEC_HEAD, &0usize.to_le_bytes());
    assert!(!session_has_pending_commands(m, session));
    with_tracker(|tr| assert!(!tr.incoming_to_ticket.contains_key(&0x1001)));

    on_batch_postponed(0x2001);
    on_batch_postponed(0x2001);
    assert_eq!(ticket_status(t_a), Some(TicketStatus::Transferred { postponements: 2 }));
    on_batch_marked_terminal(0x2001, CommandOutcome::Executed);
    // Not settled until destruction!
    assert_eq!(ticket_status(t_a), Some(TicketStatus::Transferred { postponements: 2 }));
    on_batch_command_destroyed(0x2001, CommandOutcome::Executed);
    assert_eq!(ticket_status(t_a), Some(TicketStatus::Settled { outcome: CommandOutcome::Executed, postponements: 2 }));
    assert_eq!(
        ticket_object_trace(t_a),
        Some(CommandObjectTrace {
            orig_cmd: cmd_a.at(),
            incoming_cmd: 0x1001,
            exec_cmd: 0x2001,
            orig_destroyed: true,
            incoming_destroyed: true,
            exec_destroyed: true
        })
    );
    with_tracker(|tr| assert!(!tr.exec_to_ticket.contains_key(&0x2001)));

    // Case B: Failed check -> Rejected.
    let cmd_b = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1002 }));
    let CommandSubmission::Posted(t_b) = post_session_command(m, session, NativeCommand { m, raw: cmd_b.at() }).unwrap() else {
        panic!("expected Posted");
    };
    on_transfer_cloned(handler.at(), 0x1002, 0x2002);
    retire_destroyed_incoming();
    on_batch_marked_terminal(0x2002, CommandOutcome::Rejected);
    on_batch_command_destroyed(0x2002, CommandOutcome::Rejected);

    // Case C: Hot-join discard -> Discarded.
    let cmd_c = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1003 }));
    let CommandSubmission::Posted(t_c) = post_session_command(m, session, NativeCommand { m, raw: cmd_c.at() }).unwrap() else {
        panic!("expected Posted");
    };
    on_transfer_cloned(handler.at(), 0x1003, 0x2003);
    retire_destroyed_incoming();
    on_batch_marked_terminal(0x2003, CommandOutcome::Discarded);
    on_batch_command_destroyed(0x2003, CommandOutcome::Discarded);

    // Case D: Queued command revoked on queue destruction -> Revoked.
    let cmd_d = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1004 }));
    let CommandSubmission::Posted(t_d) = post_session_command(m, session, NativeCommand { m, raw: cmd_d.at() }).unwrap() else {
        panic!("expected Posted");
    };
    let mut q_frame = HookFrame::new(&[handler.at() + HANDLER_QUEUE_OBJ]);
    let mut q_call = Call::new(&mut q_frame, *m);
    after_destroy_queue(&mut q_call);

    // Drain FIFO receipts and verify unique terminal outcomes.
    let traced = take_settled_traced_receipts();
    assert!(traced[0].trace.exec_destroyed);
    assert!(traced[3].trace.incoming_destroyed);
    assert!(!session_has_pending_commands(m, session));
    let receipts: Vec<_> = traced.into_iter().map(|entry| entry.receipt).collect();
    assert_eq!(
        receipts,
        vec![
            CommandReceipt { ticket: t_a, outcome: CommandOutcome::Executed, postponements: 2 },
            CommandReceipt { ticket: t_b, outcome: CommandOutcome::Rejected, postponements: 0 },
            CommandReceipt { ticket: t_c, outcome: CommandOutcome::Discarded, postponements: 0 },
            CommandReceipt { ticket: t_d, outcome: CommandOutcome::Revoked, postponements: 0 },
        ]
    );
    // Consumed once only.
    assert_eq!(take_ticket_outcome(t_a), None);
    assert!(take_settled_receipts().is_empty());
}

#[test]
fn session_destruction_revokes_postponed_commands_before_clone_address_reuse() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
    let m = image.memory();
    let handler = TestObject::new(0x130);
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session_obj.at()).unwrap();
    let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let cmd = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x1001 }));
    let CommandSubmission::Posted(ticket) = post_session_command(m, session, NativeCommand { m, raw: cmd.at() }).unwrap() else {
        panic!("expected a posted command");
    };
    on_transfer_cloned(handler.at(), 0x1001, 0x2001);
    retire_destroyed_incoming();
    on_batch_postponed(0x2001);
    let mut frame = HookFrame::new(&[session.addr()]);
    with_tracker(|t| {
        let admitting = CommandTicket(0);
        t.active
            .insert(admitting, ActiveEntry { trace: CommandObjectTrace::default(), session: session.addr(), stage: ActiveStage::Admitting, postponements: 0 });
        t.orig_to_ticket.insert(cmd.at(), admitting);
    });
    before_session_destroy(&mut Call::new(&mut frame, *m));
    with_tracker(|t| assert!(t.orig_to_ticket.is_empty() && t.incoming_to_ticket.is_empty() && t.exec_to_ticket.is_empty()));
    assert_eq!(take_settled_receipts(), [CommandReceipt { ticket, outcome: CommandOutcome::Revoked, postponements: 1 }]);
    on_transfer_cloned(handler.at(), 0x1002, 0x2001);
    on_batch_marked_terminal(0x2001, CommandOutcome::Executed);
    on_batch_command_destroyed(0x2001, CommandOutcome::Executed);
    assert!(take_settled_receipts().is_empty());
    assert_eq!(take_ticket_outcome(ticket), None);
    assert_eq!(with_tracker(|t| t.used_capacity()), 0);
}

fn queued(session: usize, id: u64) -> CommandTicket {
    let ticket = CommandTicket(id);
    with_tracker(|t| {
        t.active.insert(ticket, ActiveEntry { trace: CommandObjectTrace::default(), session, stage: ActiveStage::Queued, postponements: 0 });
        t.incoming_to_ticket.insert(id as usize, (ticket, 1));
    });
    ticket
}

#[test]
fn even_an_untracked_clone_revokes_a_stale_address_before_reporting_it() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    let ticket = queued(10, 1);
    on_transfer_cloned(1, 1, 42);
    retire_destroyed_incoming();
    with_tracker(|t| {
        t.orig_to_ticket.insert(11, ticket);
        t.incoming_to_ticket.insert(12, (ticket, 1));
    });
    // The testing build panics on a broken invariant.
    assert!(std::panic::catch_unwind(|| on_transfer_cloned(1, 2, 42)).is_err());
    with_tracker(|t| {
        assert!(t.orig_to_ticket.is_empty());
        assert!(t.incoming_to_ticket.is_empty());
        assert!(t.exec_to_ticket.is_empty());
    });
    on_batch_command_destroyed(42, CommandOutcome::Rejected);
    assert_eq!(take_ticket_outcome(ticket).unwrap().outcome, CommandOutcome::Revoked);
    assert!(take_settled_receipts().is_empty());
}

#[test]
fn clearing_exec_list_finds_a_tracked_command_after_thousands_of_native_commands() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    let ticket = queued(10, 1);
    on_transfer_cloned(1, 1, 42);
    retire_destroyed_incoming();
    let image = Image::new();
    let mut nodes = vec![TestObject::new(0x20).u64(EXEC_NODE_ITEM, 42)];
    for i in 0..4200 {
        let next = nodes.last().unwrap().at() as u64;
        nodes.push(TestObject::new(0x20).u64(EXEC_NODE_ITEM, 100 + i).u64(EXEC_NODE_NEXT, next));
    }
    let handler = TestObject::new(0x130).u64(HANDLER_EXEC_HEAD, nodes.last().unwrap().at() as u64);
    let mut frame = HookFrame::new(&[handler.at()]);
    let mut call = Call::new(&mut frame, *image.memory());
    before_clear_exec_list(&mut call);
    after_clear_exec_list(&mut call);
    assert_eq!(take_ticket_outcome(ticket).unwrap().outcome, CommandOutcome::Revoked);
    with_tracker(|t| {
        assert_eq!(t.used_capacity(), 0);
        assert!(t.exec_to_ticket.is_empty());
    });
}

#[test]
fn explicit_revocation_drains_once_and_preserves_unrelated_receipts() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    let session = GameSession::from_addr(0x1000).unwrap();
    let first = queued(session.addr(), 1);
    let other = queued(0x2000, 2);
    let last = queued(session.addr(), 3);
    with_tracker(|t| {
        t.settle_ticket(other, CommandOutcome::Executed);
        t.settle_ticket(first, CommandOutcome::Rejected);
    });
    assert_eq!(
        revoke_session_tickets(session),
        [
            CommandReceipt { ticket: first, outcome: CommandOutcome::Rejected, postponements: 0 },
            CommandReceipt { ticket: last, outcome: CommandOutcome::Revoked, postponements: 0 },
        ]
    );
    assert!(revoke_session_tickets(session).is_empty());
    assert_eq!(take_ticket_outcome(other).unwrap().outcome, CommandOutcome::Executed);
    let pending = queued(session.addr(), 4);
    assert_eq!(revoke_pending_tickets(), [CommandReceipt { ticket: pending, outcome: CommandOutcome::Revoked, postponements: 0 }]);
    assert!(revoke_pending_tickets().is_empty());
    assert!(take_settled_receipts().is_empty());
    assert_eq!(with_tracker(|t| t.used_capacity()), 0);
}

#[test]
fn world_reset_consumes_fifo_then_pending_and_releases_inputs() {
    use crate::economy::{self, setup_pricing_world, ECON_TEST_LOCK};
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _economy = ECON_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();
    let (image, _holder, world, _) = setup_pricing_world();
    assert!(economy::initialize_economy_inputs(image.memory(), &world, economy::CountryPageSelection::OPEN_ECONOMY).unwrap().substitute_active);
    let a = queued(10, 1);
    let b = queued(10, 2);
    let c = queued(10, 3);
    with_tracker(|t| {
        t.settle_ticket(b, CommandOutcome::Executed);
        t.settle_ticket(a, CommandOutcome::Rejected);
    });
    on_transfer_cloned(1, 3, 42);
    on_batch_postponed(42);
    let handler = TestObject::new(0x130).u64(0, image.memory().at(LOCAL_HANDLER_VTABLE) as u64);
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session_obj.at()).unwrap();
    on_local_post_pushed(handler.at(), 0x9001);
    assert!(session_has_pending_commands(image.memory(), session));
    assert_eq!(
        crate::on_world_reset(),
        [
            CommandReceipt { ticket: b, outcome: CommandOutcome::Executed, postponements: 0 },
            CommandReceipt { ticket: a, outcome: CommandOutcome::Rejected, postponements: 0 },
            CommandReceipt { ticket: c, outcome: CommandOutcome::Revoked, postponements: 1 },
        ]
    );
    // Same-session world resets neither drain nor destroy the native local
    // handler's incoming queue, so pending push counts must survive until
    // transfer or queue destruction.
    assert!(session_has_pending_commands(image.memory(), session));
    let mut q_frame = HookFrame::new(&[handler.at() + HANDLER_QUEUE_OBJ]);
    let mut q_call = Call::new(&mut q_frame, *image.memory());
    after_destroy_queue(&mut q_call);
    assert!(!session_has_pending_commands(image.memory(), session));
    assert_eq!(economy::current_economy_snapshot(), economy::EconomyPriceSnapshot::default());
    assert_eq!(with_tracker(|t| t.used_capacity()), 0);
    assert_eq!(TRANSFER_DESTROYED_STACK.with_borrow(Vec::capacity), 0);
    assert!(crate::on_world_reset().is_empty());
}

#[test]
fn nested_sends_receive_independent_associations_without_replaying_outer_active_item() {
    let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    reset_tracker_for_test();

    let image = Image::new();
    image.function(SESSION_POST_RAW.rva(), fake_session_post_raw as *const ());
    let m = image.memory();

    let vtable = TestObject::new(0x60).u64(DESTROY, fake_cmd_destroy as *const () as usize as u64);
    let handler = TestObject::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
    let session_obj = TestObject::new(0x850).u64(SESSION_HANDLER, handler.at() as u64);
    let session = GameSession::from_addr(session_obj.at()).unwrap();

    let outer_cmd = build_fake_cmd(&vtable);
    let nested_cmd = build_fake_cmd(&vtable);

    // `fake_session_post_raw` uses `Memory { base: 0 }` for the nested call, so
    // also point `0` lookup by calling through the same `Image` helper:
    // let's test nested tracked `post_session_command` directly with `m`!
    on_local_post_enter(handler.at(), outer_cmd.at());
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x3302 }));
    let CommandSubmission::Posted(inner_ticket) = post_session_command(m, session, NativeCommand { m, raw: nested_cmd.at() }).unwrap() else {
        panic!("nested post should succeed");
    };
    HANDLER_POST_STACK.with(|s| s.borrow_mut().clear());

    // Now test full re-entrant outer + nested tracked & untracked sends via closure:
    reset_tracker_for_test();
    let outer_ticket = CommandTicket(NEXT_TICKET.fetch_add(1, Ordering::Relaxed));
    with_tracker(|tr| {
        tr.active.insert(
            outer_ticket,
            ActiveEntry { trace: CommandObjectTrace::default(), session: session_obj.at(), stage: ActiveStage::Admitting, postponements: 0 },
        );
    });
    ADMISSION_STACK.with(|s| {
        s.borrow_mut().push(PendingAdmission { ticket: outer_ticket, expected_handler: handler.at(), orig_cmd: outer_cmd.at(), claimed_by_handler: false });
    });
    on_local_post_enter(handler.at(), outer_cmd.at());
    // Untracked native send nested inside outer `0x1580370`: must not steal `outer_ticket`.
    set_before_untracked_post(test_barrier);
    let untracked = build_fake_cmd(&vtable);
    assert!(on_local_post_enter(handler.at(), untracked.at()));
    on_local_post_pushed(handler.at(), 0xbeef_2222);
    on_local_post_destroyed(untracked.at());
    assert_eq!(HANDLER_POST_STACK.with_borrow(Vec::len), 1);
    assert_eq!(ticket_status(outer_ticket), None, "untracked nested push must not mark outer ticket Posted");

    // Tracked nested send inside outer `0x1580370`:
    let nested_cmd2 = build_fake_cmd(&vtable);
    FAKE_POST_MODE.with(|mode| mode.set(FakePostMode::Push { incoming_cmd: 0x4402 }));
    let CommandSubmission::Posted(nested_ticket2) = post_session_command(m, session, NativeCommand { m, raw: nested_cmd2.at() }).unwrap() else {
        panic!("expected nested Posted");
    };
    assert_ne!(outer_ticket, nested_ticket2);
    assert_ne!(inner_ticket, nested_ticket2);
    assert_eq!(ticket_status(nested_ticket2), Some(TicketStatus::Queued));
    assert_eq!(ticket_status(outer_ticket), None, "outer ticket still awaiting its own push");

    // Outer push finally happens:
    on_local_post_pushed(handler.at(), 0x4401);
    on_local_post_destroyed(outer_cmd.at());
    ADMISSION_STACK.with(|s| s.borrow_mut().pop());
    assert_eq!(ticket_status(outer_ticket), Some(TicketStatus::Queued));

    // Settle both independently:
    on_transfer_cloned(handler.at(), 0x4402, 0x5502);
    retire_destroyed_incoming();
    on_transfer_cloned(handler.at(), 0x4401, 0x5501);
    retire_destroyed_incoming();
    on_batch_marked_terminal(0x5502, CommandOutcome::Executed);
    on_batch_command_destroyed(0x5502, CommandOutcome::Executed);
    on_batch_marked_terminal(0x5501, CommandOutcome::Rejected);
    on_batch_command_destroyed(0x5501, CommandOutcome::Rejected);

    assert_eq!(take_ticket_outcome(nested_ticket2), Some(CommandReceipt { ticket: nested_ticket2, outcome: CommandOutcome::Executed, postponements: 0 }));
    assert_eq!(take_ticket_outcome(outer_ticket), Some(CommandReceipt { ticket: outer_ticket, outcome: CommandOutcome::Rejected, postponements: 0 }));
}

mod construction;
