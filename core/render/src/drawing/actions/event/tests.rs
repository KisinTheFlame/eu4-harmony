use super::*;
use eu4_harmony_core_native::{
    objects::campaign::globals::WORLD,
    test_image::{Image, Object},
};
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
    SENT.with_borrow_mut(|calls| calls.push((window, index)));
    close(window)
}

extern "C" fn close(window: usize) -> usize {
    unsafe { *((window + EventWindow::OPEN) as *mut u8) = 0 };
    0
}

struct Game {
    _image: Image,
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
        Self { _image: image, m, world, event, pending }
    }

    fn window(&self, id: i32) -> Object {
        Object::new(EventWindow::OPEN + 1).u64(EventWindow::EVENT, self.event.at() as u64).i32(EventWindow::PENDING, id).u8(EventWindow::OPEN, 1)
    }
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
    assert!(automatic(window.at()));
    assert!(!automatic(window.at()));
    assert!(automatic(0));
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
    assert!(!automatic(window.at()));
    assert!(!automatic(duplicate.at()));
    assert!(automatic(other.at()));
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
    assert!(changed, "even a refused duplicate can close its window");
    assert_eq!(game.m.u8(other.at() + EventWindow::OPEN).unwrap(), 0);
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
    lookup(window.at(), 500).unwrap().submit(game.m).unwrap();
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
    assert_eq!(game.m.u8(second.at() + EventWindow::OPEN).unwrap(), 0);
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
