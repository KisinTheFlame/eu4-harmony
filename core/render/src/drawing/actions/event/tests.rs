use super::*;
use eu4_harmony_core_native::{
    objects::campaign::globals::WORLD,
    test_image::{Image, Object},
};
use eu4_harmony_core_world::commands::simulate_event_choice_push;
use std::cell::RefCell;

struct Choice {
    binding: Binding,
    pending: i32,
    option: u32,
}

fn bound(button: usize) -> Option<Choice> {
    let super::super::Target::Native(Order::Answer { binding, pending, option }) = crate::drawing::actions::published(button)?.target else { return None };
    Some(Choice { binding, pending, option })
}

const PLAYER: u64 = u64::from_le_bytes(*b"FRA\0\x01\0\0\x01");

thread_local! {
    static SENT: RefCell<Vec<(usize, usize)>> = const { RefCell::new(Vec::new()) };
}

extern "C" fn choose(window: usize, index: usize) -> usize {
    let pending = unsafe { *((window + EventWindow::PENDING) as *const i32) };
    simulate_event_choice_push(QuestionId::new(pending));
    SENT.with_borrow_mut(|calls| calls.push((window, index)));
    close(window)
}

fn timeout(m: &Memory, address: usize) -> bool {
    automatic(m, address, || {
        let pending = unsafe { *((address + EventWindow::PENDING) as *const i32) };
        simulate_event_choice_push(QuestionId::new(pending));
        Ok(0)
    })
    .transpose()
    .unwrap()
    .unwrap_or(true)
}

extern "C" fn close(window: usize) -> usize {
    unsafe { *((window + EventWindow::OPEN) as *mut u8) = 0 };
    0
}

struct Game {
    image: Image,
    m: &'static Memory,
    world: Object,
    event: Object,
    pending: Object,
}

impl Game {
    fn new() -> Self {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        reset();
        SENT.take();
        let image = Image::new();
        let m = image.memory();
        let event = Object::new(Event::NUMBER + 4).u32(Event::NUMBER, 42);
        let pending = Object::new(2 * PendingEvent::SIZE)
            .u64(PendingEvent::EVENT, event.at() as u64)
            .i32(PendingEvent::ID, 11)
            .u64(PendingEvent::SIZE + PendingEvent::EVENT, event.at() as u64)
            .i32(PendingEvent::SIZE + PendingEvent::ID, 12);
        let world =
            Object::new(World::MULTIPLAYER + 4).u64(World::PLAYER, PLAYER).u64(World::PENDING_EVENTS, pending.at() as u64).i32(World::PENDING_EVENT_COUNT, 2);
        image.u64(WORLD, world.at() as u64).function(EventWindow::CHOOSE.rva(), choose as *const ()).function(CLOSE.rva(), close as *const ());
        for id in [11, 12] {
            retire_event(World::from_addr(world.at()).unwrap(), QuestionId::new(id));
        }
        Self { image, m, world, event, pending }
    }

    fn window(&self, id: i32) -> Object {
        Object::new(EventWindow::OPEN + 1).u64(EventWindow::EVENT, self.event.at() as u64).i32(EventWindow::PENDING, id).u8(EventWindow::OPEN, 1)
    }
}

#[test]
fn a_sender_returning_without_a_push_releases_the_claim_and_all_windows() {
    extern "C" fn refused(window: usize, _: usize) -> usize {
        close(window)
    }
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    game.image.function(EventWindow::CHOOSE.rva(), refused as *const ());
    let window = game.window(11);
    let duplicate = game.window(11);
    bind(game.m, window.at(), 500, 1).unwrap();
    bind(game.m, duplicate.at(), 501, 1).unwrap();
    let world = World::from_addr(game.world.at()).unwrap();
    let released = || {
        assert!(EventClaim::reserve(world, Tag(PLAYER), QuestionId::new(11)).is_some());
        assert!(WINDOWS.lock().unwrap().values().all(|w| !w.answered));
    };
    assert!(lookup(window.at(), 500).unwrap().submit(game.m).is_err());
    released();
    assert!(automatic(game.m, duplicate.at(), || Ok(0)).unwrap().is_err());
    released();
    assert!(timeout(game.m, duplicate.at()));
}

#[test]
fn a_fault_after_the_push_keeps_manual_and_automatic_answers_claimed() {
    extern "C" fn fault_after_push(window: usize, index: usize) -> usize {
        unsafe extern "C" {
            fn eu4h_test_access_violation() -> usize;
        }
        choose(window, index);
        unsafe { eu4h_test_access_violation() }
    }
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    game.image.function(EventWindow::CHOOSE.rva(), fault_after_push as *const ());
    let manual = game.window(11);
    let expired = game.window(12);
    bind(game.m, manual.at(), 500, 1).unwrap();
    bind(game.m, expired.at(), 501, 1).unwrap();
    lookup(manual.at(), 500).unwrap().submit(game.m).unwrap();
    assert!(automatic(game.m, expired.at(), || {
        simulate_event_choice_push(QuestionId::new(12));
        Err("cleanup failed".into())
    })
    .unwrap()
    .unwrap());
    let world = World::from_addr(game.world.at()).unwrap();
    for id in [11, 12] {
        assert!(EventClaim::reserve(world, Tag(PLAYER), QuestionId::new(id)).is_none());
    }
    assert!(WINDOWS.lock().unwrap().values().all(|w| w.answered));
    assert!(!timeout(game.m, manual.at()));
    assert!(!timeout(game.m, expired.at()));
}

#[test]
fn an_expired_click_leaves_the_first_automatic_answer_to_the_game() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let window = game.window(11);
    game.pending.set(PendingEvent::DEADLINE, &100i32.to_le_bytes());
    bind(game.m, window.at(), 500, 1).unwrap();
    let choice = bound(500).unwrap();
    game.world.set(World::DATE, &101i32.to_le_bytes());
    assert!(post(game.m, choice.binding, choice.pending, choice.option, || panic!("expired answer wrote to the GUI")).is_err());
    assert!(lookup(window.at(), 500).unwrap().submit(game.m).is_err());
    assert_eq!(game.m.u8(window.at() + EventWindow::OPEN).unwrap(), 1);
    assert!(SENT.take().is_empty());
    assert!(timeout(game.m, window.at()));
    assert!(!timeout(game.m, window.at()));
    assert!(timeout(game.m, 0));
}

#[test]
fn a_choice_on_the_last_day_blocks_timeout_until_the_command_runs() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let window = game.window(11);
    let duplicate = game.window(11);
    let other = game.window(12);
    game.pending.set(PendingEvent::DEADLINE, &100i32.to_le_bytes());
    game.world.set(World::DATE, &100i32.to_le_bytes());
    bind(game.m, window.at(), 500, 1).unwrap();
    bind(game.m, duplicate.at(), 501, 1).unwrap();
    bind(game.m, other.at(), 502, 1).unwrap();
    let choice = bound(500).unwrap();
    post(game.m, choice.binding, choice.pending, choice.option, || {}).unwrap();
    game.world.set(World::DATE, &101i32.to_le_bytes());
    assert!(!timeout(game.m, window.at()));
    assert!(!timeout(game.m, duplicate.at()));
    assert!(timeout(game.m, other.at()));
    assert_eq!(SENT.take(), [(window.at(), 1)]);
}

#[test]
fn a_published_answer_cannot_switch_to_a_rebuilt_window_or_a_new_player() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let window = game.window(11);
    let answer = |choice: Choice| post(game.m, choice.binding, choice.pending, choice.option, || {});
    bind(game.m, window.at(), 500, 1).unwrap();
    let old = bound(500).unwrap();
    forget(window.at());
    bind(game.m, window.at(), 500, 2).unwrap();
    assert!(answer(old).is_err());
    game.world.set(World::PLAYER, &(PLAYER + 1).to_le_bytes());
    assert!(answer(bound(500).unwrap()).is_err());
    assert!(lookup(window.at(), 500).unwrap().submit(game.m).is_err());
    game.world.set(World::PLAYER, &PLAYER.to_le_bytes());
    let other = game.window(11);
    bind(game.m, other.at(), 501, 3).unwrap();
    answer(bound(500).unwrap()).unwrap();
    let duplicate = bound(501).unwrap();
    let mut changed = false;
    assert!(post(game.m, duplicate.binding, duplicate.pending, duplicate.option, || changed = true).is_err());
    assert!(!changed);
    assert_eq!(game.m.u8(other.at() + EventWindow::OPEN).unwrap(), 1);
    assert_eq!(SENT.take(), [(window.at(), 2)]);
}

#[test]
fn identical_events_use_their_own_windows_and_count_hidden_options() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let first = game.window(11);
    let second = game.window(12);
    bind(game.m, first.at(), 500, 2).unwrap();
    bind(game.m, second.at(), 800, 4).unwrap();
    assert!(lookup(first.at(), 800).is_none());
    for window in [&second, &second, &first] {
        let button = if window.at() == first.at() { 500 } else { 800 };
        lookup(window.at(), button).unwrap().submit(game.m).unwrap();
    }
    assert_eq!(SENT.take(), [(second.at(), 4), (first.at(), 2)]);
}

#[test]
fn a_retired_pending_event_cannot_fire_again_from_an_open_window() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let window = game.window(11);
    bind(game.m, window.at(), 500, 0).unwrap();
    let question = Question { world: World::from_addr(game.world.at()).unwrap(), pending: 11 };
    assert!(std::thread::spawn(move || claim(question)).join().unwrap());
    game.world.set(World::PENDING_EVENT_COUNT, &0i32.to_le_bytes());
    let mut changed = false;
    assert!(!lookup(window.at(), 500).unwrap().send(game.m, || changed = true).unwrap());
    assert!(changed);
    assert_eq!(game.m.u8(window.at() + EventWindow::OPEN).unwrap(), 0);
    assert!(SENT.take().is_empty());
}

#[test]
fn a_second_window_cannot_queue_another_choice_before_execution() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let first = game.window(11);
    let second = game.window(11);
    bind(game.m, first.at(), 500, 1).unwrap();
    bind(game.m, second.at(), 501, 0).unwrap();
    lookup(first.at(), 500).unwrap().submit(game.m).unwrap();
    lookup(second.at(), 501).unwrap().submit(game.m).unwrap();
    assert_eq!(SENT.take(), [(first.at(), 1)]);
    assert_eq!(game.m.u8(second.at() + EventWindow::OPEN).unwrap(), 1);
}

#[test]
fn a_second_click_leaves_the_window_open_for_retry_if_the_queued_answer_is_rejected() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let window = game.window(11);
    bind(game.m, window.at(), 500, 1).unwrap();
    let world = World::from_addr(game.world.at()).unwrap();
    let queued = EventClaim::reserve(world, Tag(PLAYER), QuestionId::new(11)).unwrap();
    let click = || lookup(window.at(), 500).unwrap();
    assert!(!click().send(game.m, || panic!("blocked click changed the window")).unwrap());
    assert_eq!(game.m.u8(window.at() + EventWindow::OPEN).unwrap(), 1);
    assert!(SENT.take().is_empty());
    drop(queued);
    let mut changed = false;
    assert!(click().send(game.m, || changed = true).unwrap());
    assert!(changed);
    assert_eq!(SENT.take(), [(window.at(), 1)]);
    assert_eq!(game.m.u8(window.at() + EventWindow::OPEN).unwrap(), 0);
}

#[test]
fn rebuilding_replaces_the_button_map_and_reset_revokes_all_windows() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let window = game.window(11);
    bind(game.m, window.at(), 500, 1).unwrap();
    let old = lookup(window.at(), 500).unwrap();
    forget(window.at());
    bind(game.m, window.at(), 501, 2).unwrap();
    assert!(old.submit(game.m).is_err());
    assert!(lookup(window.at(), 500).is_none());
    assert_eq!(lookup(window.at(), 501).unwrap().option, 2);
    reset();
    assert!(lookup(window.at(), 501).is_none());
    game.world.set(World::MULTIPLAYER, &1i32.to_le_bytes());
    bind(game.m, window.at(), 501, 2).unwrap();
    assert!(lookup(window.at(), 501).is_none());
}

#[test]
fn pending_removal_retires_claims_even_without_drawing_hooks() {
    use eu4_harmony_core_native::{
        hooks::HookFrame,
        points::{Action, Place, Point},
    };
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let world = World::from_addr(game.world.at()).unwrap();
    let reserve = || EventClaim::reserve(world, Tag(PLAYER), QuestionId::new(11));
    reserve().unwrap().posted();
    let removal = |p: &Point| matches!(p.place, Place::Rva(0x7570b0));
    assert!(!crate::drawing_points().iter().any(removal));
    let points = crate::points();
    let mut observers = points.iter().filter(|p| removal(p));
    let Action::Observe { before: Some(remove), .. } = observers.next().unwrap().action else { panic!() };
    assert!(observers.next().is_none());
    let mut frame = HookFrame::new(&[game.world.at(), 11]);
    remove(&mut Call::new(&mut frame, *game.m));
    assert!(reserve().is_some());
}

#[test]
fn queued_answers_claim_before_untracked_clicks_and_timeouts() {
    use crate::drawing::publication::{
        EventNumber, EventOptionIndex, Executor, ExplicitAccess, InputPayload, InputSerial, OrderedCommand, OrderedInput, OrderedInputReport, SessionId,
        SimulationCompletion, TicketDelivery, Viewer,
    };
    use eu4_harmony_core_world::commands::set_before_untracked_post;

    thread_local! {
        static BUS: Executor = const { Executor::new() };
    }
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let world = World::from_addr(game.world.at()).unwrap();
    set_before_untracked_post(|m| {
        BUS.with(|bus| {
            bus.flush_normal_inputs(|prefix| {
                let [input] = prefix.inputs.as_slice() else { panic!("expected one answer") };
                let InputPayload::Command { command: OrderedCommand::SelectEventOption { actor, pending_id, option, .. }, .. } = input.payload else {
                    panic!("expected a queued event answer");
                };
                assert_eq!(option, EventOptionIndex(0));
                assert!(!bus.ordered_inputs_drained());
                EventClaim::reserve(World::current(m).unwrap().unwrap(), actor, pending_id).expect("ordered answer must claim first").posted();
                SimulationCompletion {
                    input_reports: vec![OrderedInputReport::CommandPosted { ticket: input.ticket, postponements: 0, settled: None }],
                    build: prefix.build,
                    ..Default::default()
                }
            })
        })
    });
    BUS.with(|bus| {
        let ctx = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(PLAYER))).unwrap();
        for id in [11, 12] {
            let window = game.window(id);
            bind(game.m, window.at(), 500, 1).unwrap();
            let pending_id = QuestionId::new(id);
            let command = OrderedCommand::SelectEventOption { actor: Tag(PLAYER), pending_id, event_id: EventNumber(42), option: EventOptionIndex(0) };
            let payload = InputPayload::Command { binding: bus.next_binding_lifetime(), command };
            let ticket = bus.submit(OrderedInput::new(InputSerial::new(id as u64), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
            let later = || {
                if id == 11 {
                    assert!(!timeout(game.m, window.at()));
                } else {
                    assert!(!lookup(window.at(), 500).unwrap().send(game.m, || {}).unwrap());
                }
            };
            // Without a normal lease the prefix cannot run. Leave the window available.
            later();
            assert_eq!(bus.ticket_status(ticket).unwrap().delivery, TicketDelivery::Queued);
            assert!(EventClaim::reserve(world, Tag(PLAYER), pending_id).is_some());
            assert_eq!(game.m.u8(window.at() + EventWindow::OPEN).unwrap(), 1);
            let ExplicitAccess::Normal { lease: _lease, .. } = bus.acquire_normal() else { panic!("expected normal access") };
            later();
            assert_eq!(bus.ticket_status(ticket).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
            assert!(EventClaim::reserve(world, Tag(PLAYER), pending_id).is_none());
            assert!(SENT.take().is_empty());
            retire_event(world, pending_id);
            forget(window.at());
        }
    });
}

#[test]
fn a_posted_ordered_answer_blocks_clicks_and_timeouts_until_removal() {
    let _guard = crate::drawing::panels::test_publication_lock();
    let game = Game::new();
    let first = game.window(11);
    let second = game.window(11);
    bind(game.m, first.at(), 500, 1).unwrap();
    bind(game.m, second.at(), 501, 0).unwrap();
    let world = World::from_addr(game.world.at()).unwrap();
    let id = QuestionId::new(11);
    EventClaim::reserve(world, Tag(PLAYER), id).unwrap().posted();
    assert!(!timeout(game.m, first.at()));
    lookup(second.at(), 501).unwrap().submit(game.m).unwrap();
    assert!(SENT.take().is_empty());
    retire_event(world, id);
}
