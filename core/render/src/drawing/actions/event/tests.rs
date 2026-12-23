use super::*;
use crate::drawing::publication::{OrderedInputReport, SimulationCompletion, SimulationWork};
use eu4_harmony_core_native::{
    objects::campaign::globals::WORLD,
    points::register_checked,
    test_image::{Image, Object},
};
use panels::{GuiPassGuard, InputPayload, OrderedInput, PauseInput, SessionId, TicketOutcome, Viewer};

const PLAYER: Tag = Tag(u64::from_le_bytes(*b"FRA\0\x01\0\0\x01"));

extern "C" fn close(window: usize) -> usize {
    unsafe { *((window + EventWindow::OPEN) as *mut u8) = 0 };
    0
}

fn setup() -> Image {
    register_checked(&crate::drawing::tests::declared());
    world_executor().install_world(true, SessionId::FIRST, Viewer::Player(PLAYER)).unwrap();
    let image = Image::new();
    image.function(CLOSE.rva(), close as *const ());
    image
}

fn window(m: &Memory) -> Object {
    Object::new(EventWindow::OPEN + 1)
        .points_to(EventWindow::EVENT, Object::new(Event::NUMBER + 4).u32(Event::NUMBER, 42))
        .u64(EventWindow::SCOPE, m.at(SCOPE_VTABLE) as u64)
        .i32(EventWindow::SCOPE + SEED, -74)
        .i32(EventWindow::PENDING, 11)
        .u8(EventWindow::OPEN, 1)
}

fn complete(post: bool) {
    let bus = world_executor();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    assert_eq!(task.inputs.len(), 1);
    let ticket = task.inputs[0].ticket;
    assert!(matches!(
        task.inputs[0].payload,
        InputPayload::Command {
            command: panels::OrderedCommand::SelectEventOption { event_id: EventNumber(42), seed: -74, option: EventOptionIndex(3), .. },
            ..
        }
    ));
    let report = if post {
        OrderedInputReport::CommandPosted { ticket, postponements: 0, settled: None }
    } else {
        OrderedInputReport::RefusedBeforePost { ticket, outcome: TicketOutcome::Rejected }
    };
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: vec![report], ..Default::default() });
}

#[test]
fn rebuilding_buttons_after_removal_still_dismisses_the_question() {
    use eu4_harmony_core_native::hooks::HookFrame;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let world = Object::new(World::CLEARING + 1);
    let window = window(m);
    let address = HostWindowId::from_addr(window.at());
    bind(m, address, DisplayedObjectId::from_addr(500), 3).unwrap();
    removed(&mut Call::new(&mut HookFrame::new(&[world.at(), 11]), *m));
    retire(&mut Call::new(&mut HookFrame::new(&[window.at()]), *m));
    assert!(WINDOWS.lock().unwrap()[&address].buttons.is_empty());
    bind(m, address, DisplayedObjectId::from_addr(501), 3).unwrap();
    assert!(WINDOWS.lock().unwrap()[&address].retired);
    maintain_windows(m);
    assert_eq!(m.u8(window.at() + EventWindow::OPEN), Ok(0));
}

#[test]
fn unknown_event_scope_stays_native() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let window = window(image.memory());
    window.set(EventWindow::SCOPE, &[0; 8]);
    let address = HostWindowId::from_addr(window.at());
    let button = DisplayedObjectId::from_addr(500);
    bind(image.memory(), address, button, 3).unwrap();
    assert!(lookup(address, button).is_none());
}

#[test]
fn only_posted_closes_the_original_window_and_all_options_share_one_claim() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let window = window(image.memory());
    let address = HostWindowId::from_addr(window.at());
    bind(m, address, DisplayedObjectId::from_addr(500), 3).unwrap();
    bind(m, address, DisplayedObjectId::from_addr(501), 4).unwrap();
    let first = lookup(address, DisplayedObjectId::from_addr(500)).unwrap();
    let second = lookup(address, DisplayedObjectId::from_addr(501)).unwrap();
    assert_ne!(first.lifetime(), second.lifetime());
    first.enqueue().unwrap();
    assert_eq!(second.enqueue(), Err(Refusal::Duplicate));
    assert_eq!(m.u8(address.addr() + EventWindow::OPEN), Ok(1));
    complete(false);
    drop(GuiPassGuard::enter(m, None));
    assert_eq!(m.u8(address.addr() + EventWindow::OPEN), Ok(1));
    first.enqueue().unwrap();
    complete(true);
    assert_eq!(m.u8(address.addr() + EventWindow::OPEN), Ok(1));
    drop(GuiPassGuard::enter(m, None));
    assert_eq!(m.u8(address.addr() + EventWindow::OPEN), Ok(0));
    assert_eq!(second.enqueue(), Err(Refusal::Duplicate));
}

#[test]
fn an_old_receipt_cannot_dismiss_a_rebuilt_window_at_the_same_address() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let window = window(image.memory());
    let address = HostWindowId::from_addr(window.at());
    bind(m, address, DisplayedObjectId::from_addr(500), 3).unwrap();
    let old = lookup(address, DisplayedObjectId::from_addr(500)).unwrap();
    old.enqueue().unwrap();
    WINDOWS.lock().unwrap().remove(&address);
    bind(m, address, DisplayedObjectId::from_addr(500), 3).unwrap();
    assert_eq!(old.enqueue(), Err(Refusal::Expired));
    complete(true);
    drop(GuiPassGuard::enter(m, None));
    assert_eq!(m.u8(address.addr() + EventWindow::OPEN), Ok(1));
}

#[test]
fn space_pauses_after_off_main_release_of_the_second_hold_and_gui_close_of_the_first() {
    use super::super::TimeControl;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let bus = world_executor();
    bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
    let mut holds = Holds::default();
    let a = HostWindowId::from_addr(1);
    let b = HostWindowId::from_addr(2);
    holds.reserve(a);
    holds.reserve(b);
    let first = holds.windows[&a];
    let second = holds.windows[&b];
    std::thread::scope(|scope| {
        scope.spawn(|| holds.close(b));
    });
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let [item] = task.inputs.as_slice() else { panic!() };
    assert_eq!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(second)));
    let report = OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed };
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: vec![report], ..Default::default() });
    let _pass = GuiPassGuard::enter(image.memory(), None);
    assert_eq!(bus.pause_snapshot().active_window_holds(), 1);
    holds.close(a);
    let idler = Object::new(0x2000);
    assert!(TimeControl::Toggle.shortcut(image.memory(), panels::IdlerId::from_addr(idler.at())));
    bus.test_sync_scene();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let [release, space] = task.inputs.as_slice() else { panic!() };
    assert_eq!(release.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(first)));
    assert_eq!(space.payload, InputPayload::Pause(PauseInput::SetPlayerPaused(true)));
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
}

#[test]
fn releasing_a_resumed_window_cannot_unpause_a_newer_one() {
    use super::super::TimeControl;
    use eu4_harmony_core_native::objects::InGameIdler;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let bus = world_executor();
    bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
    let idler = Object::new(0x2000).u64(InGameIdler::MENU, 0);
    let space = || assert!(TimeControl::Toggle.shortcut(image.memory(), panels::IdlerId::from_addr(idler.at())));
    let mut holds = Holds::default();
    holds.reserve(HostWindowId::from_addr(1));
    let first = holds.windows[&HostWindowId::from_addr(1)];
    space();
    holds.reserve(HostWindowId::from_addr(2));
    holds.close(HostWindowId::from_addr(1));
    space();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let expected = [PauseInput::ResumeAll, PauseInput::ReleaseWindowHold(first), PauseInput::ResumeAll];
    assert_eq!(task.inputs.len(), expected.len());
    for (item, op) in task.inputs.iter().zip(expected) {
        assert_eq!(item.payload, InputPayload::Pause(op));
    }
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, ..Default::default() });
}

#[test]
fn a_full_queue_preserves_order_and_close_then_destroy_releases_only_once() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let bus = world_executor();
    let mut holds = Holds::default();
    holds.reserve(HostWindowId::from_addr(1));
    holds.reserve(HostWindowId::from_addr(2));
    holds.reserve(HostWindowId::from_addr(3));
    let first = holds.windows[&HostWindowId::from_addr(1)];
    let second = holds.windows[&HostWindowId::from_addr(2)];
    holds.abort(HostWindowId::from_addr(3));
    assert_eq!(bus.pause_snapshot().active_window_holds(), 2);
    let ctx = bus.active_context().unwrap();
    for _ in 0..panels::MAX_ORDERED_INPUTS {
        bus.submit(OrderedInput::new(
            panels::next_input_serial(),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Pause(PauseInput::SetPlayerPaused(true)),
        ))
        .unwrap();
    }
    holds.close(HostWindowId::from_addr(2));
    holds.close(HostWindowId::from_addr(2));
    holds.close(HostWindowId::from_addr(1));
    assert_eq!(holds.releases, [second, first]);
    settle_inputs(image.memory());
    holds.flush();
    assert!(holds.releases.is_empty());
    assert_eq!(bus.pause_snapshot().active_window_holds(), 2);
    bus.test_sync_scene();
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    assert_eq!(task.inputs.len(), 2);
    for (item, id) in task.inputs.iter().zip([second, first]) {
        assert_eq!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(id)));
    }
    let input_reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
    assert_eq!(bus.pause_snapshot().active_window_holds(), 0);
}

#[test]
fn a_bound_answer_cannot_reach_the_native_sender_after_revocation() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let window = window(image.memory());
    let address = HostWindowId::from_addr(window.at());
    bind(image.memory(), address, DisplayedObjectId::from_addr(500), 3).unwrap();
    // A current binding cannot supply a missing press credential either.
    assert!(super::super::answer(address, DisplayedObjectId::from_addr(500)));
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
    world_executor().reset_world(true);
    assert!(panels::ordered_root().is_none());
    assert!(super::super::answer(address, DisplayedObjectId::from_addr(500)));
    assert!(!super::super::answer(address, DisplayedObjectId::from_addr(501)));
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
}

#[test]
fn reset_releases_the_hold_but_destruction_still_skips_native_removal() {
    let _guard = panels::test_publication_lock();
    let _image = setup();
    HOLDS.lock().unwrap().reserve(HostWindowId::from_addr(1));
    let native = HostWindowId::from_addr(2);
    assert!(!HOLDS.lock().unwrap().register_native(HostWindowId::from_addr(1), true));
    assert!(HOLDS.lock().unwrap().register_native(native, false));
    super::super::reset();
    assert_eq!(world_executor().pause_snapshot().active_window_holds(), 0);
    let mut holds = HOLDS.lock().unwrap();
    holds.close(HostWindowId::from_addr(1));
    assert!(!holds.remove_native(HostWindowId::from_addr(1), true, true));
    assert!(holds.remove_native(native, true, true));
    assert!(!holds.remove_native(native, true, true));
    assert!(holds.releases.is_empty());
}

#[test]
fn native_timeout_shares_the_claim_and_a_refused_push_does_not_consume_it() {
    use eu4_harmony_core_world::commands::simulate_event_choice_push;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let world = Object::new(World::CLEARING + 1);
    image.u64(WORLD, world.at() as u64);
    let window = window(image.memory());
    let address = HostWindowId::from_addr(window.at());
    let pending = QuestionId::new(11);
    let native = World::from_addr(world.at()).unwrap();
    bind(m, address, DisplayedObjectId::from_addr(500), 3).unwrap();
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    let _access = world_executor().acquire_normal();
    assert!(world_executor().active_normal_lease_id().is_some());
    assert!(automatic(m, address, || Ok(0)).unwrap().is_err());
    let claim = EventClaim::reserve(native, pending).unwrap();
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    drop(claim);
    automatic(m, address, || {
        simulate_event_choice_push(pending);
        Ok(0)
    })
    .unwrap()
    .unwrap();
    assert!(EventClaim::reserve(native, pending).is_none());
    retire_event(native, pending);
}

#[test]
fn disabled_auto_pause_skips_native_removal_on_an_unowned_gui_pass() {
    let mut holds = Holds::default();
    let window = HostWindowId::from_addr(1);
    // The 74 0c branch skipped REGISTER.
    assert!(!holds.remove_native(window, true, false));
    assert!(!holds.remove_native(window, true, true));
    assert!(holds.register_native(window, false));
    assert!(!holds.remove_native(window, true, false));
    assert!(holds.natively_registered.is_empty());
    assert!(holds.deferred_native_removals.contains(&window));
}

#[test]
fn closing_a_country_window_releases_its_ordered_pause_once() {
    let _guard = panels::test_publication_lock();
    let _image = setup();
    let bus = world_executor();
    let owner = HostWindowId::from_addr(2);
    reserve_window_pause_hold(owner);
    reserve_window_pause_hold(owner);
    assert_eq!(bus.pause_snapshot().active_window_holds(), 1);
    let hold = HOLDS.lock().unwrap().windows[&owner];
    defer_native_pause_removal(owner);
    defer_native_pause_removal(owner);
    assert_eq!(bus.metrics().pending_ordered_inputs, 1);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let item = &task.inputs[0];
    let report = OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed };
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: vec![report], ..Default::default() });
    assert_eq!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(hold)));
    assert_eq!(bus.pause_snapshot().active_window_holds(), 0);
}

#[test]
fn direct_panel_pause_owners_are_removed_once_without_event_registration() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let entries = Object::new(32).u64(0, 1).u64(8, 2).u64(16, 2).u64(24, 3);
    let state = Object::new(16).u64(0, entries.at() as u64).u64(8, (entries.at() + 32) as u64);
    let owner = HostWindowId::from_addr(2);
    defer_native_pause_removal(owner);
    defer_native_pause_removal(owner);
    assert_eq!(m.ptr(state.at() + 8), Ok(entries.at() + 32));
    assert!(flush_deferred_native_removals(m, state.at()));
    assert_eq!(m.ptr(state.at() + 8), Ok(entries.at() + 16));
    assert_eq!(m.ptr(entries.at()), Ok(1));
    assert_eq!(m.ptr(entries.at() + 8), Ok(3));
    assert!(!flush_deferred_native_removals(m, state.at()));
}

#[test]
fn deferred_native_removal_preserves_neighbors_and_survives_ordered_address_reuse() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let entries = Object::new(24).u64(0, 1).u64(8, 2).u64(16, 3);
    let state = Object::new(16).u64(0, entries.at() as u64).u64(8, (entries.at() + 24) as u64);
    let address = HostWindowId::from_addr(2);
    assert!(HOLDS.lock().unwrap().register_native(address, false));
    assert!(!HOLDS.lock().unwrap().remove_native(address, true, false));
    reset();
    assert!(!HOLDS.lock().unwrap().register_native(address, true));
    assert!(flush_deferred_native_removals(m, state.at()));
    assert_eq!(m.ptr(state.at() + 8), Ok(entries.at() + 16));
    assert_eq!(m.ptr(entries.at()), Ok(1));
    assert_eq!(m.ptr(entries.at() + 8), Ok(3));
    assert!(!flush_deferred_native_removals(m, state.at()));
}

#[test]
fn native_registration_at_a_reused_address_cancels_deferred_removal() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let entries = Object::new(8).u64(0, 2);
    let state = Object::new(16).u64(0, entries.at() as u64).u64(8, (entries.at() + 8) as u64);
    let address = HostWindowId::from_addr(2);
    assert!(HOLDS.lock().unwrap().register_native(address, false));
    assert!(!HOLDS.lock().unwrap().remove_native(address, true, false));
    assert!(HOLDS.lock().unwrap().register_native(address, false));
    assert!(!flush_deferred_native_removals(m, state.at()));
    assert_eq!(m.ptr(state.at() + 8), Ok(entries.at() + 8));
    assert_eq!(m.ptr(entries.at()), Ok(2));
    assert!(HOLDS.lock().unwrap().remove_native(address, true, true));
}

fn settle_inputs(m: &Memory) {
    let bus = world_executor();
    while bus.metrics().pending_ordered_inputs != 0 {
        bus.test_sync_scene();
        let dispatch = bus.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
        let input_reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
        bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
        drop(GuiPassGuard::enter(m, None));
    }
}

#[test]
fn exhausted_ordered_holds_never_fall_back_to_the_native_list() {
    let _guard = panels::test_publication_lock();
    let _image = setup();
    let mut holds = Holds::default();
    for address in 1..=MAX_WINDOWS + 1 {
        assert!(!holds.register_native(HostWindowId::from_addr(address), true));
    }
    assert_eq!(holds.windows.len(), MAX_WINDOWS);
    assert_eq!(holds.windows.values().collect::<BTreeSet<_>>().len(), MAX_WINDOWS);
    assert!(holds.natively_registered.is_empty());
    for address in 1..=MAX_WINDOWS + 1 {
        assert!(!holds.remove_native(HostWindowId::from_addr(address), true, true));
    }
    assert!(holds.windows.is_empty());
    assert_eq!(world_executor().metrics().pending_ordered_inputs, panels::MAX_ORDERED_INPUTS);
}

fn saturated_holds() -> Holds {
    let mut holds = Holds::default();
    for address in 1..=panels::MAX_WINDOW_HOLDS {
        let window = HostWindowId::from_addr(address);
        holds.reserve(window);
        holds.close(window);
    }
    let bus = world_executor();
    assert_eq!(bus.metrics().pending_ordered_inputs, panels::MAX_ORDERED_INPUTS);
    assert_eq!(bus.pause_snapshot().active_window_holds() as usize, panels::MAX_WINDOW_HOLDS);
    assert_eq!(holds.releases.len(), panels::MAX_WINDOW_HOLDS - panels::MAX_ORDERED_INPUTS);
    assert!(holds.windows.is_empty());
    holds
}

#[test]
fn native_resumes_retire_unsent_releases_even_while_the_queue_stays_full() {
    let _guard = panels::test_publication_lock();
    let _image = setup();
    let bus = world_executor();
    let mut holds = saturated_holds();
    let window = HostWindowId::from_addr(1);
    for _ in 0..4 {
        bus.native_resume();
        holds.reserve(window);
        assert!(holds.releases.is_empty());
        holds.close(window);
        assert_eq!(holds.releases.len(), 1);
        holds.reserve(window);
        bus.native_resume();
        holds.close(window);
        assert!(holds.releases.is_empty());
        holds.reserve(window);
        holds.close(window);
        bus.native_resume();
        holds.flush();
        assert!(holds.releases.is_empty());
    }
    assert_eq!(bus.metrics().pending_ordered_inputs, panels::MAX_ORDERED_INPUTS);
}

#[test]
fn reopening_at_capacity_reclaims_only_an_unsent_release() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let bus = world_executor();
    let mut holds = saturated_holds();
    let reclaimed = holds.releases[0];
    let last = *holds.releases.back().unwrap();
    let window = HostWindowId::from_addr(1);
    holds.reserve(window);
    let fresh = holds.windows[&window];
    assert!(fresh > last);
    assert!(!bus.has_window_hold(reclaimed));
    while !holds.releases.is_empty() {
        settle_inputs(image.memory());
        holds.flush();
    }
    settle_inputs(image.memory());
    assert_eq!(bus.pause_snapshot().active_window_holds(), 1);
    assert!(bus.has_window_hold(fresh));
    assert!(bus.pause_snapshot().is_paused());
}

#[test]
fn a_new_window_at_capacity_survives_an_already_admitted_resume() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let bus = world_executor();
    let mut holds = saturated_holds();
    // Free queue space without executing the dispatched releases.
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let ctx = bus.active_context().unwrap();
    let through = *holds.releases.back().unwrap();
    let resume = bus
        .submit(OrderedInput::new(panels::next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::ResumeAll)))
        .unwrap();
    let window = HostWindowId::from_addr(1);
    holds.reserve(window);
    let fresh = holds.windows[&window];
    assert!(fresh > through);
    let input_reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
    settle_inputs(image.memory());
    assert_eq!(bus.ticket_status(resume).unwrap().outcome, Some(TicketOutcome::Executed));
    assert_eq!(bus.pause_snapshot().active_window_holds(), 1);
    assert!(bus.has_window_hold(fresh));
}

#[test]
fn native_registration_and_timeout_run_on_the_main_thread_without_a_context() {
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let window = HostWindowId::from_addr(1);
    let mut holds = Holds::default();
    assert!(!panels::uses_ordered_inputs());
    assert!(holds.register_native(window, ordered_events()));
    assert!(automatic(image.memory(), window, || unreachable!()).is_none());
    assert!(holds.remove_native(window, ordered_events(), true));
    let _image = setup();
    assert!(ordered_events());
}

#[test]
fn ordered_registration_skips_native_removal_even_without_a_context() {
    let _guard = panels::test_publication_lock();
    let mut holds = Holds::default();
    let window = HostWindowId::from_addr(1);
    assert!(!holds.register_native(window, true));
    assert!(holds.windows.is_empty());
    assert!(!holds.remove_native(window, true, true));
    let _image = setup();
    assert!(!holds.register_native(window, true));
    assert_eq!(holds.windows.len(), 1);
    assert!(!holds.remove_native(window, true, true));
    assert!(holds.windows.is_empty());
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 1);
}

#[test]
fn rebuilding_event_options_preserves_window_dismissal_for_posted_answer() {
    use eu4_harmony_core_native::hooks::HookFrame;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let window = window(m);
    let address = HostWindowId::from_addr(window.at());
    HOLDS.lock().unwrap().reserve(address);
    let button = DisplayedObjectId::from_addr(500);
    bind(m, address, button, 3).unwrap();
    let old = lookup(address, button).unwrap();
    old.enqueue().unwrap();
    retire(&mut Call::new(&mut HookFrame::new(&[window.at()]), *m));
    bind(m, address, button, 3).unwrap();
    assert_eq!(old.enqueue(), Err(Refusal::Expired));
    complete(true);
    drop(GuiPassGuard::enter(m, None));
    assert_eq!(m.u8(address.addr() + EventWindow::OPEN), Ok(0));
    settle_inputs(m);
    assert_eq!(world_executor().pause_snapshot().active_window_holds(), 0);
}

#[test]
fn any_native_pause_window_can_reuse_a_deferred_address() {
    use eu4_harmony_core_native::hooks::HookFrame;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let address = HostWindowId::from_addr(2);
    assert!(HOLDS.lock().unwrap().register_native(address, false));
    assert!(!HOLDS.lock().unwrap().remove_native(address, true, false));
    native_pause_registered(&mut Call::new(&mut HookFrame::new(&[1, address.addr()]), *image.memory()));
    assert!(!HOLDS.lock().unwrap().deferred_native_removals.contains(&address));
}

#[test]
fn native_registrations_and_deferred_removals_share_capacity() {
    let mut holds = Holds::default();
    for i in 1..=MAX_WINDOWS {
        assert!(holds.register_native(HostWindowId::from_addr(i), false));
    }
    let extra = HostWindowId::from_addr(MAX_WINDOWS + 1);
    assert!(!holds.register_native(extra, false));
    let first = HostWindowId::from_addr(1);
    assert!(!holds.remove_native(first, true, false));
    assert!(!holds.register_native(extra, false));
    assert!(holds.register_native(first, false));
    assert!(holds.register_native(first, false));
    assert!(holds.deferred_native_removals.is_empty());
}

#[test]
fn closed_unbound_timeout_respects_a_manual_claim_and_retirement() {
    use eu4_harmony_core_native::hooks::HookFrame;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let world = Object::new(World::CLEARING + 1);
    image.u64(WORLD, world.at() as u64);
    let window = window(m).u8(EventWindow::OPEN, 0);
    let address = HostWindowId::from_addr(window.at());
    let _access = world_executor().acquire_normal();
    let native = World::from_addr(world.at()).unwrap();
    let claim = EventClaim::reserve(native, QuestionId::new(11)).unwrap();
    assert!(!WINDOWS.lock().unwrap().contains_key(&address));
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    drop(claim);
    assert!(automatic(m, address, || Ok(0)).unwrap().is_err());
    removed(&mut Call::new(&mut HookFrame::new(&[world.at(), 11]), *m));
    automatic(m, address, || unreachable!()).unwrap().unwrap();
}

#[test]
fn timeout_without_buttons_honors_claims_and_retirement_before_and_after_binding() {
    use eu4_harmony_core_native::hooks::HookFrame;
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let world = Object::new(World::CLEARING + 1);
    image.u64(WORLD, world.at() as u64);
    let window = window(m);
    let address = HostWindowId::from_addr(window.at());
    let pending = QuestionId::new(11);
    let native = World::from_addr(world.at()).unwrap();
    let _access = world_executor().acquire_normal();
    let claim = EventClaim::reserve(native, pending).unwrap();
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    bind(m, address, DisplayedObjectId::from_addr(500), 3).unwrap();
    let lifetime = WINDOWS.lock().unwrap()[&address].window_lifetime;
    retire(&mut Call::new(&mut HookFrame::new(&[window.at()]), *m));
    assert!(WINDOWS.lock().unwrap()[&address].buttons.is_empty());
    assert_eq!(WINDOWS.lock().unwrap()[&address].window_lifetime, lifetime);
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    drop(claim);
    assert!(automatic(m, address, || Ok(0)).unwrap().is_err());
    removed(&mut Call::new(&mut HookFrame::new(&[world.at(), 11]), *m));
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    WINDOWS.lock().unwrap().remove(&address);
    automatic(m, address, || unreachable!()).unwrap().unwrap();
}

#[test]
fn switching_country_in_view_cannot_claim_the_same_pending_event_twice() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let world = Object::new(World::CLEARING + 1);
    image.u64(WORLD, world.at() as u64);
    let window = window(m).u8(EventWindow::OPEN, 0);
    let address = HostWindowId::from_addr(window.at());
    let native = World::from_addr(world.at()).unwrap();
    let observe = |tag| Viewer::Observe { session_sender: PLAYER, country_in_view: Some(tag) };
    world_executor().switch_viewer(true, observe(PLAYER)).unwrap();
    let claim = EventClaim::reserve(native, QuestionId::new(11)).unwrap();
    let other = Tag(0x0100_0002_0042_4148);
    world_executor().switch_viewer(true, observe(other)).unwrap();
    let _access = world_executor().acquire_normal();
    assert_eq!(panels::ordered_root().unwrap().viewer.seen_as(), other);
    automatic(m, address, || unreachable!()).unwrap().unwrap();
    drop(claim);
    assert!(automatic(m, address, || Ok(0)).unwrap().is_err());
}

#[test]
fn deferring_native_pause_removal_keeps_active_revision_until_simulation_flushes() {
    let _guard = panels::test_publication_lock();
    let image = setup();
    let m = image.memory();
    let bus = world_executor();
    let root = bus.publish_initial(panels::Revision::new(4), |_| Ok(())).unwrap();
    let _pass = GuiPassGuard::enter(m, None);
    let window = HostWindowId::from_addr(0x7000);
    defer_native_pause_removal(window);
    assert_eq!(bus.active_context().unwrap().root(), root);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::PureDemand(task) = dispatch.work else { panic!("expected deferred pause flush capture") };
    assert_eq!(task.build.root(), root);
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    clear_deferred_native_removals();
}

#[test]
fn directly_constructed_ordered_event_window_registers_in_open_questions_until_closed() {
    use crate::drawing::gui_queue::{self, events as queued_events};
    use eu4_harmony_core_native::{hooks::HookFrame, objects::world::scope};
    let _guard = panels::test_publication_lock();
    gui_queue::clear();
    let image = setup();
    let m = image.memory();
    let from_scope = Object::new(scope::OVERRIDE_VALID + 8).u8(scope::OVERRIDE_VALID, 0).u64(scope::COUNTRY, PLAYER.0);
    let window = window(m).u64(EventWindow::SCOPE + scope::FROM, from_scope.at() as u64);
    let event_addr = m.ptr(window.at() + EventWindow::EVENT).unwrap();
    let address = HostWindowId::from_addr(window.at());
    bind(m, address, DisplayedObjectId::from_addr(500), 2).unwrap();
    let mut frame = HookFrame::new(&[window.at(), 0, event_addr, window.at() + EventWindow::SCOPE, 11]).returned(window.at());
    constructed(&mut Call::new(&mut frame, *m));
    assert_eq!(queued_events::open_questions(), [QuestionId::new(11)]);
    assert!(queued_events::unhosted_questions().is_empty());
    closed(&mut Call::new(&mut HookFrame::new(&[window.at()]), *m));
    assert!(queued_events::open_questions().is_empty());
    gui_queue::clear();
}
