use super::*;
use crate::drawing::publication::{
    ContentKey, CountryPageIndex, CountrySummary, CustomControlKind, CustomWindowGate, DemandKey, DemandScope, DemandUnavailable, DirtyDomainFlags,
    EconomyControlSlots, EconomyPreviewInput, EconomyPricingAction, EconomySliderWriteback, EconomySliders, GameText, HeldModifiers, HoverContent, HoverFlags,
    HoverHitTarget, HoverRoute, InputSerial, InvalidationKind, NamedButtonEval, NamedIconEval, NamedTextBoxEval, OrderedCommand, OrderedHoverInput, Permille,
    ProvinceId, ProvinceStateFlags, ProvinceSummary, ProvinceVisibility, PublicationEvent, PublishedPlayerState, PublishedTime, PureOperation, QuestionId,
    ReceiptTransition, ResolvedDemand, ResolvedHoverEvent, RuleAnswer, ScriptedButtonAppearance, ScriptedButtonEval, ScriptedChildWindowEval,
    ScriptedChildWindowSpec, ScriptedControlName, ScriptedControlRef, ScriptedHostScope, ScriptedIconEval, ScriptedNameError, ScriptedProvince,
    ScriptedTextBoxEval, ScriptedWindowTreeEval, ScriptedWindowTreeSpec, SelectionTarget, SessionDate, ShieldVisual, SpriteFrame, TargetRelationsSnapshot,
    TicketDelivery, WritebackKind, MAX_CONTENT_KEY_BYTES, MAX_DEMAND_ENTRIES, MAX_GAME_TEXT_BYTES, MAX_INPUT_BATCH_PREFIX, MAX_ORDERED_INPUTS,
    MAX_OUTPUT_EVENTS, MAX_PUBLICATION_SLOTS, MAX_PUBLICATION_VARIABLE_BYTES, MAX_SCRIPTED_GUI_CONTROLS, MAX_SCRIPTED_GUI_DEPTH, MAX_TASK_WRITEBACKS,
    MAX_TRACKED_TICKETS,
};
use eu4_harmony_core_native::objects::campaign::Tag;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Barrier};
use std::thread;
use std::{sync::atomic::AtomicBool, time::Duration};

const SESSION: Session = Session { world: 1, session: 2 };
const FRA: Tag = Tag(0x0100_0001_0041_5246);
const HAB: Tag = Tag(0x0100_0002_0042_4148);
const OBSERVE_SENDER: Tag = Tag(0x0107_0384_0030_304f);
const TUR: Tag = Tag(0x0100_0003_0052_5554);

fn staged_world() -> Arc<Executor> {
    let world = Arc::new(Executor::new());
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.set_active_session(Some(SESSION));
    world.enable_safe_points();
    world
}

#[test]
fn ordered_days_inputs_and_saves_coalesce_while_a_gui_lease_is_pinned() {
    let world = staged_world();
    let ctx = world.active_context().unwrap();
    let first = world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let held = world.acquire().unwrap();
    let safe_point = || {
        let dispatch = Executor::try_dispatch_idle(&mut world.lock()).unwrap();
        assert!(matches!(dispatch.work, SimulationWork::SimSafePoint));
        world.complete_simulation(dispatch.token, Default::default());
    };
    safe_point();
    for _ in 0..6 {
        world.defer_time_step(SESSION, 1.);
        assert!(world.lock().can_dispatch_now());
        let day = Executor::try_dispatch_idle(&mut world.lock()).unwrap();
        let SimulationWork::TimeStep(step) = day.work else { panic!() };
        assert!(step.build.is_some());
        world.complete_simulation(day.token, SimulationCompletion { build: step.build, ran_session: true, ..Default::default() });
        safe_point();
        assert!(world.lock().awaiting_scene());
        let input = OrderedInput::new(
            world.next_input_serial(),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Pause(PauseInput::SetPlayerPaused(false)),
        );
        let ticket = world.submit(input).unwrap();
        let task = Executor::try_dispatch_idle(&mut world.lock()).unwrap();
        let SimulationWork::OrderedInputs(batch) = task.work else { panic!() };
        assert_eq!(batch.inputs[0].ticket, ticket);
        assert!(batch.build.is_some());
        let report = OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed };
        world.complete_simulation(task.token, SimulationCompletion { build: batch.build, input_reports: vec![report], ..Default::default() });
        safe_point();
        assert_eq!(held.root(), first);
        assert_eq!(world.lock().pending_completion, Some(SESSION));
        assert!(world.lock().ring.occupied_slots() <= MAX_PUBLICATION_SLOTS);
    }
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
    assert!(Executor::dispatch_with_pressure(&mut world.lock(), || true).is_none());
    let task = Executor::try_dispatch_idle(&mut world.lock()).unwrap();
    let SimulationWork::Save(save) = task.work else { panic!() };
    save();
    world.complete_simulation(task.token, Default::default());
    assert!(!world.acknowledge_published_scene(first));
    drop(held);
    let latest = world.acquire().unwrap();
    assert_eq!(latest.root(), world.active_context().unwrap().root());
    assert!(latest.root().revision > first.revision);
    assert!(world.acknowledge_published_scene(latest.root()));
    let m = world.lock();
    assert!(!m.awaiting_scene() && !m.unseen_by_main_poll);
}

#[test]
fn ordered_dispatch_requires_mesh_space_and_an_unpinned_pickup() {
    let world = staged_world();
    let ctx = world.active_context().unwrap();
    let first = world.receive_simulation().unwrap();
    world.complete_simulation(first.token, Default::default());
    let binding = world.next_binding_lifetime();
    let target = HoverTargetId::new(42);
    let ticket = world.submit(hover_input(ctx, target, binding)).unwrap();
    assert!(Executor::dispatch_with_pressure(&mut world.lock(), || true).is_none());
    let task = Executor::try_dispatch_idle(&mut world.lock()).unwrap();
    let SimulationWork::OrderedInputs(batch) = task.work else { panic!() };
    let report = OrderedInputReport::HoverEvaluated {
        ticket,
        target,
        intent: IntentSerial::new(1),
        binding,
        outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"hover")),
    };
    world.complete_simulation(task.token, SimulationCompletion { build: batch.build, input_reports: vec![report], ..Default::default() });
    let safe = world.receive_simulation().unwrap();
    world.complete_simulation(safe.token, Default::default());
    world.defer_time_step(SESSION, 1.);
    assert!(world.metrics().pickup_pinned);
    assert!(!world.lock().can_dispatch_now());
    assert!(Executor::try_dispatch_idle(&mut world.lock()).is_none());
    drop(world.acquire().unwrap());
    assert!(!world.lock().can_dispatch_now());
    assert!(world.take_events().acknowledge());
    assert!(world.lock().can_dispatch_now());
    assert!(Executor::dispatch_with_pressure(&mut world.lock(), || true).is_none());
    let day = Executor::try_dispatch_idle(&mut world.lock()).unwrap();
    assert!(matches!(day.work, SimulationWork::TimeStep(_)));
    world.complete_simulation(day.token, Default::default());
}

#[test]
fn immediate_safe_points_preempt_scene_pickup_and_idle_polls_are_paced() {
    let world = staged_world();
    world.request_scene_sync();
    let first = world.receive_simulation().unwrap();
    assert!(matches!(first.work, SimulationWork::SimSafePoint));
    let start = Instant::now();
    world.pace_safe_points(true);
    world.complete_simulation(first.token, SimulationCompletion::default());
    {
        let m = world.lock();
        let due = m.next_safe_point_due.unwrap();
        assert!(due >= start + Duration::from_millis(16));
        assert!(!m.safe_due(due.checked_sub(Duration::from_nanos(1)).unwrap()));
        assert!(m.safe_due(due));
    }
    for _ in 0..2 {
        world.trigger_safe_point();
        assert!(world.lock().safe_due(start));
        let task = world.receive_simulation().unwrap();
        assert!(matches!(task.work, SimulationWork::SimSafePoint));
        world.pace_safe_points(true);
        world.complete_simulation(task.token, SimulationCompletion::default());
    }
}

#[test]
fn nested_console_during_save_data_returns_to_simulation_even_after_reset() {
    let world = staged_world();
    let main = thread::current().id();
    let client = world.clone();
    let task = thread::spawn(move || {
        let token = client.receive_simulation().unwrap().token;
        let sim = thread::current().id();
        let first = client.clone();
        let value = client
            .run_on_main_from_sim(move || {
                assert_eq!(thread::current().id(), main);
                assert!(first.main_holds_exclusive_world() && !first.busy());
                let second = first.clone();
                let saved = first.run_on_sim_during_main_handoff(move || {
                    assert_eq!(thread::current().id(), sim);
                    assert!(!second.main_holds_exclusive_world());
                    second
                        .run_on_main_from_sim(move || {
                            assert_eq!(thread::current().id(), main);
                            42
                        })
                        .unwrap()
                });
                assert!(first.main_holds_exclusive_world());
                first.reset_world(true);
                assert!(first.main_holds_exclusive_world());
                saved
            })
            .unwrap();
        assert!(!client.main_holds_exclusive_world());
        client.complete_simulation(token, SimulationCompletion::default());
        value
    });
    let until = Instant::now() + Duration::from_secs(5);
    while !world.poll_main_handoff() {
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    assert_eq!(task.join().unwrap(), 42);
    assert!(world.main_holds_exclusive_world());
    assert!(world.active_context().is_none());
}

#[test]
fn same_world_session_begins_before_the_next_publication() {
    let world = staged_world();
    let old = world.active_context().unwrap();
    let task = world.receive_simulation().unwrap();
    let session = SessionId::new(2).unwrap();
    world.transition_session_on_sim(session, Viewer::Player(HAB));
    let current = world.active_context().unwrap();
    assert_eq!(current.incarnation, old.incarnation);
    assert_eq!(current.session, session);
    assert_ne!(current.viewer_serial, old.viewer_serial);
    assert_eq!(current.viewer, Viewer::Player(HAB));
    {
        let m = world.lock();
        let Owner::Running(t) = &m.owner else { panic!() };
        assert_eq!(t.kind, RunningKind::SimSafePoint);
        assert!(t.checked_out_build.is_none() && t.dispatched_items.is_empty());
        assert_eq!(t.dispatched_epoch, m.ring.epoch());
        assert!(m.awaiting_dirty_capture());
    }
    world.complete_simulation(task.token, SimulationCompletion::default());
    assert!(matches!(world.acquire_normal_if(true), ExplicitAccess::Display));
    let next = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(read) = next.work else { panic!() };
    assert_eq!(read.build.root().session, session);
    world.complete_simulation(next.token, SimulationCompletion { build: Some(read.build), ..Default::default() });
}

#[test]
fn draining_cancels_an_unstarted_console_call() {
    let world = staged_world();
    let client = world.clone();
    let task = thread::spawn(move || {
        let token = client.receive_simulation().unwrap().token;
        let result = client.run_on_main_from_sim(|| panic!("cancelled call ran"));
        client.complete_simulation(token, SimulationCompletion::default());
        result
    });
    let until = Instant::now() + Duration::from_secs(5);
    while !world.lock().main_requested() {
        assert!(Instant::now() < until);
        thread::yield_now();
    }
    world.reset_world(true);
    assert_eq!(task.join().unwrap(), Err("session transition in progress".to_string()));
    assert!(world.lock().handoffs.is_empty());
    assert!(world.main_holds_exclusive_world());
}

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

fn sample_hover_content(label: &[u8]) -> HoverContent {
    HoverContent { main: GameText::from_bytes(label).unwrap(), delayed: GameText::from_bytes(b"delayed").unwrap(), flags: HoverFlags::from_bytes([1, 0, 0, 1]) }
}

fn sample_hover_hit(button_name: &str) -> HoverHitTarget {
    HoverHitTarget::ScriptedControl(ScriptedControlRef { kind: CustomControlKind::Button, name: ContentKey::new(button_name).unwrap() })
}

fn sample_dev_demand() -> ResolvedDemand {
    ResolvedDemand::Development(Box::new(eu4_harmony_core_world::domain::development::Snapshot::Empty))
}

fn sample_war_taxes_command(actor: Tag, expected_raised: bool, target_raised: bool) -> OrderedCommand {
    OrderedCommand::Domain {
        actor: Some(actor),
        command: crate::drawing::publication::DomainCommand::Development(eu4_harmony_core_world::domain::development::Command::WarTaxes {
            expected_raised,
            target_raised,
        }),
    }
}

#[test]
fn draining_world_services_synchronous_device_messages_but_preserves_posted_input() {
    use std::ptr::null_mut;
    use windows_sys::core::w;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    let hwnd = unsafe { CreateWindowExW(0, w!("STATIC"), w!("test"), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null_mut()) };
    assert!(!hwnd.is_null());
    assert_ne!(unsafe { PostMessageW(hwnd, WM_KEYDOWN, 65, 0) }, 0);
    let world = Executor::new();
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    lease.handoff_commands(SESSION).unwrap();
    let window = hwnd as usize;
    let sent = thread::scope(|scope| {
        let (release, slot) = std::sync::mpsc::channel();
        let simulation = &world;
        scope.spawn(move || {
            let request = simulation.receive_simulation().unwrap().token;
            slot.recv().unwrap();
            simulation.complete_simulation(request, SimulationCompletion { ran_session: true, ..Default::default() });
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
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
}

#[test]
fn device_reset_drains_running_commands_and_retains_the_receipt() {
    let world = Executor::new();
    let ready = Barrier::new(2);
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    lease.handoff_commands(SESSION).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| {
            let req = world.receive_simulation().unwrap().token;
            ready.wait();
            world.complete_simulation(req, SimulationCompletion { ran_session: true, ..Default::default() });
        });
        ready.wait();
        world.drain(true, false, false);
    });
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
}

// =============================================================================
// Three-thread publication bus & explicit-ownership executor invariant tests
// =============================================================================

// An ordered batch that left the requested read out of its publication
// must give the simulation thread a turn before the next normal frame.
fn finish_omitted_war_taxes(world: &Executor) {
    assert!(world.sim_active());
    assert!(!world.busy());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected a pure read") };
    assert_eq!(task.queries.len(), 1);
    for key in task.queries {
        assert_eq!(key.operation, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
        task.build.builder().insert_demand(key, sample_dev_demand()).unwrap();
    }
    world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    assert!(!world.sim_active());
}

#[test]
fn only_an_idle_matching_scene_consumes_the_completion() {
    let world = Executor::new();
    let root = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap().root();
    world.set_active_session(Some(SESSION));
    world.request_scene_sync();
    world.lock().pending_completion = Some(SESSION);
    assert!(!world.idle_session_needs_normal_sync(1));
    assert!(!world.acknowledge_published_scene(PublicationRoot { revision: root.revision.next(), ..root }));
    world.lock().worker_wake = true;
    assert!(world.idle_session_needs_normal_sync(1));
    assert!(!world.acknowledge_published_scene(root));
    world.lock().worker_wake = false;
    assert!(world.lock().awaiting_scene());
    assert!(world.acknowledge_published_scene(root));
    assert!(!world.lock().awaiting_scene());
    let _lease = world.acquire_normal();
    assert!(!world.acknowledge_published_scene(root));
}

#[test]
fn idle_session_checks_can_read_the_mailbox_under_temporary_ownership() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.set_active_session(Some(SESSION));
    let mut checked = false;
    assert!(!world.idle_session_needs_sync(|session, active| {
        checked = true;
        assert_eq!(session, SESSION);
        assert_eq!(active, ctx);
        assert_eq!(world.active_context(), Some(ctx));
        assert!(!world.pause_snapshot().is_paused());
        assert!(world.active_normal_lease_id().is_some());
        false
    }));
    assert!(checked && !world.main_owns());
}

#[test]
fn manual_save_preserves_pending_input_and_device_generation() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let generation = world.device_generation();
    let hold = world.suspend_dispatch();
    world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::ClearCountryInView)).unwrap();
    assert_eq!(world.lock().drains, 1);
    assert_eq!(world.pending_input_count(), 1);
    drop(hold);
    assert_eq!(world.lock().drains, 0);
    assert_eq!(world.device_generation(), generation);
    let dispatch = world.receive_simulation().unwrap();
    assert!(matches!(dispatch.work, SimulationWork::OrderedInputs(_)));
    world.complete_simulation(dispatch.token, SimulationCompletion::default());
}

#[test]
fn map_mode_changes_keep_their_order_and_publish_without_a_normal_lease() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let changes = [InputPayload::SetMapMode { mode: 12, arg: 1, force: 0 }, InputPayload::SetMapMode { mode: 1, arg: 0, force: 1 }];
    for payload in &changes {
        assert_eq!(payload.required_event_slots(), 1);
        world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload.clone())).unwrap();
    }
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered inputs") };
    assert_eq!(task.inputs.iter().map(|i| &i.payload).collect::<Vec<_>>(), changes.iter().collect::<Vec<_>>());
    assert_eq!(task.build.as_ref().unwrap().root(), ctx.root());
    let reports = task.inputs.into_iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect();
    world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
    assert_eq!(world.acquire().unwrap().root(), ctx.root());
    assert_eq!(world.take_events().events().len(), 2);
}

#[test]
fn game_console_output_and_receipt_survive_a_change_of_viewer() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let payload = InputPayload::ConsoleCommand { line: GameText::from_bytes(b"tag HAB").unwrap() };
    assert_eq!(payload.required_event_slots(), 2);
    assert_eq!(InputPayload::ClearCountryInView.required_event_slots(), 1);
    let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let kind = WritebackKind::ConsoleOutput { succeeded: true, text: GameText::from_bytes(b"answer").unwrap(), piped: None };
    let writeback = SimulationWriteback { root: Some(ctx.root()), kind };
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            switched_viewer: Some(Viewer::Player(HAB)),
            input_reports: vec![OrderedInputReport::ResultWriteback { ticket, writeback }],
            ..Default::default()
        },
    );
    assert_eq!(world.metrics().event_variable_bytes, 6);
    let events = world.take_events();
    assert!(matches!(events.events(), [PublicationEvent::Writeback(_), PublicationEvent::Receipt(r)] if r.ticket == ticket));
    events.acknowledge();
    assert_eq!(world.metrics().occupied_event_slots, 0);
}

#[test]
fn settings_and_heir_results_precede_their_receipts_in_input_order() {
    use crate::drawing::{panels::HostWindowId, publication::MessageSettingSlot};
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let window = HostWindowId::from_addr(42);
    let name = GameText::from_bytes(b"Louis").unwrap();
    let reports = [
        (
            InputPayload::UpdateMessageSettings { slot: MessageSettingSlot(1), onmap: true, log: false, popup: true, pause: false, icon: true },
            WritebackKind::MessageSettingsSaved,
        ),
        (
            InputPayload::SampleHeirName { window, current: GameText::from_bytes(b"Jean").unwrap() },
            WritebackKind::HeirNameSample { window, name: name.clone() },
        ),
    ]
    .map(|(payload, kind)| {
        assert_eq!(payload.required_event_slots(), 2);
        let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
        let writeback = SimulationWriteback { root: Some(ctx.root()), kind };
        OrderedInputReport::ResultWriteback { ticket, writeback }
    });
    let dispatch = world.receive_simulation().unwrap();
    assert_eq!(world.metrics().occupied_event_slots, MAX_TASK_WRITEBACKS + 4);
    world.complete_simulation(dispatch.token, SimulationCompletion { input_reports: reports.into(), ..Default::default() });
    let events = world.take_events();
    assert!(matches!(events.events(), [
        PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::MessageSettingsSaved, .. }),
        PublicationEvent::Receipt(_),
        PublicationEvent::Writeback(SimulationWriteback { kind: WritebackKind::HeirNameSample { window: w, name: n }, .. }),
        PublicationEvent::Receipt(_),
    ] if *w == window && *n == name));
    events.acknowledge();
    assert_eq!(world.metrics().occupied_event_slots, 0);
}

#[test]
fn device_reset_holds_queued_input_until_resource_release() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
    let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
    let generation = world.device_generation().next();
    let hold = world.begin_device_reset(true);
    assert_eq!(hold.generation(), generation);
    assert_eq!(world.pending_input_count(), 1);
    assert!(!world.sim_active());
    thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::channel();
        let executor = &world;
        scope.spawn(move || {
            let m = executor.lock();
            tx.send(()).unwrap();
            let dispatch = executor.receive_simulation_locked(m).unwrap();
            let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
            assert_eq!(batch.inputs[0].ticket, ticket);
            executor.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
        });
        rx.recv().unwrap();
        // Reacquiring the lock means the simulation reached its wait.
        assert_eq!(world.pending_input_count(), 1);
        drop(hold);
    });
    assert_eq!(world.device_generation(), generation);
    assert_eq!(world.pending_input_count(), 0);
}

#[test]
fn world_transitions_retire_unread_receipts_before_revocations() {
    let world = Executor::new();
    let mut expected = Vec::new();
    for session in [SessionId::FIRST, SessionId::FIRST.next()] {
        let ctx = world.install_world(true, session, Viewer::Player(FRA)).unwrap();
        let submit = || {
            let payload = InputPayload::Command { binding: world.next_binding_lifetime(), command: sample_war_taxes_command(FRA, false, true) };
            world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap()
        };
        let posted = submit();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        let report = OrderedInputReport::CommandPosted { ticket: posted, postponements: 2, settled: None };
        world.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], build: batch.build, ..Default::default() });
        let queued = submit();
        if session == SessionId::FIRST {
            world.reset_world(true);
        } else {
            world.load_world(true, session.next(), Viewer::Player(HAB)).unwrap();
        }
        assert!(world.can_pace_idle());
        assert_eq!(world.metrics().occupied_event_slots, 0);
        expected.push((posted, ReceiptTransition::Posted));
        for (ticket, postponed_count) in [(posted, 2), (queued, 0)] {
            expected
                .push((ticket, ReceiptTransition::Settled { outcome: TicketOutcome::Revoked, postponed_count, applied_revision: None, settled_speed: None }));
        }
    }
    assert_eq!(world.take_retired_receipts().into_iter().map(|r| (r.ticket, r.transition)).collect::<Vec<_>>(), expected);
    assert!(world.take_retired_receipts().is_empty());
}

#[test]
fn retired_receipts_keep_the_latest_bounded_history_and_clear_on_shutdown() {
    let world = Executor::new();
    let mut last = None;
    for _ in 0..=MAX_OUTPUT_EVENTS / MAX_ORDERED_INPUTS {
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        for _ in 0..MAX_ORDERED_INPUTS {
            let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
            last = Some(world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap());
        }
        world.reset_world(true);
    }
    {
        let m = world.lock();
        assert_eq!(m.retired_receipts.len(), MAX_OUTPUT_EVENTS);
        assert_eq!(m.retired_receipts.back().map(|r| r.ticket), last);
    }
    world.shutdown(true);
    assert!(world.take_retired_receipts().is_empty());
    let generation = world.device_generation();
    assert_eq!(world.device_reset(true), generation);
    assert_eq!(world.lock().drains, 0);
}

#[test]
fn viewer_change_discards_unread_slider_updates_even_for_the_same_country() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
    let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    let update = EconomySliderWriteback::Colonial { actor: FRA, permille: Permille::new(200) };
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }],
            build: batch.build,
            writebacks: vec![SimulationWriteback { root: Some(ctx.root()), kind: WritebackKind::EconomySliders(update) }],
            ..Default::default()
        },
    );
    assert_eq!(world.metrics().occupied_event_slots, 2);
    world.switch_viewer(true, ctx.viewer).unwrap();
    assert!(matches!(world.take_events().events(), [PublicationEvent::Receipt(r)] if r.ticket == ticket));
}

#[test]
fn normal_lease_raii_drop_wakes_worker_and_reentrant_device_reset_keeps_normal_held() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    // Once a three-thread world context is installed, idle state never authorizes live reads.
    assert!(!world.main_owns());

    // 1. Early-return scope exit automatically releases `Owner::Normal` via `NormalLease::drop`
    //    and wakes a simulation thread blocked in `receive_simulation()`.
    let entered = Barrier::new(2);
    let claimed = AtomicBool::new(false);
    thread::scope(|scope| {
        let ExplicitAccess::Normal { lease, completion } = world.acquire_normal() else {
            panic!("expected explicit normal access");
        };
        assert_eq!(completion, None);
        assert!(world.main_owns());
        assert!(matches!(world.acquire_normal(), ExplicitAccess::Unavailable));

        let binding = world.next_binding_lifetime();
        assert_eq!(
            world
                .request(DemandRequest::replace_scope(
                    DemandScope::Viewer,
                    IntentSerial::new(1),
                    binding,
                    [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)]
                ))
                .unwrap(),
            DemandOutcome::Pending
        );
        let _ticket = world
            .submit(OrderedInput::new(
                InputSerial::new(1),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::EconomyPreview(EconomyPreviewInput {
                    any_country_page_open: true,
                    selected_page: Some(CountryPageIndex::ECONOMY),
                    action: EconomyPricingAction::SeedFromCountrySettings { actor: FRA },
                }),
            ))
            .unwrap();

        let sim = scope.spawn(|| {
            entered.wait();
            let dispatch = world.receive_simulation().unwrap();
            claimed.store(true, Ordering::Release);
            match dispatch.work {
                SimulationWork::OrderedInputs(task) => {
                    let reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
                    world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
                }
                _ => panic!("expected ordered input prefix first"),
            }
        });

        entered.wait();
        thread::sleep(Duration::from_millis(12));
        assert!(!claimed.load(Ordering::Acquire), "receive_simulation must block while NormalLease is alive");

        // Simulate early return without explicit `release()`: `drop(lease)` releases under lock and notifies worker.
        drop(lease);
        sim.join().unwrap();
    });
    assert!(claimed.load(Ordering::Acquire));
    assert!(!world.main_owns());
    let _ = world.take_events().acknowledge();
    let _ = world.acquire();

    finish_omitted_war_taxes(&world);

    // 2. Re-entrant `device_reset(true)` inside an active main-thread `Normal` frame MUST NOT
    //    surrender `Owner::Normal` mid-frame (preventing simulation from racing inline fallback work).
    let reentrant_entered = Barrier::new(2);
    let sim_started_during_frame = AtomicBool::new(false);
    let non_main_finished = AtomicBool::new(false);
    let non_main_ready = Barrier::new(2);
    thread::scope(|scope| {
        let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else {
            panic!("expected normal access before re-entrant reset");
        };
        let _queued_for_same_world = world
            .submit(OrderedInput::new(
                InputSerial::new(2),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::EconomyPreview(EconomyPreviewInput {
                    any_country_page_open: true,
                    selected_page: Some(CountryPageIndex::try_from_u8(1).unwrap()),
                    action: EconomyPricingAction::VisibilityOnly,
                }),
            ))
            .unwrap();

        let sim = scope.spawn(|| {
            reentrant_entered.wait();
            let dispatch = world.receive_simulation().unwrap();
            sim_started_during_frame.store(true, Ordering::Release);
            let SimulationWork::OrderedInputs(task) = dispatch.work else {
                panic!("expected surviving same-world ordered input after normal frame exit");
            };
            let reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
            world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
        });

        reentrant_entered.wait();
        // Re-entrant D3D9 device `Reset` occurs mid-frame while `lease` is still on the stack.
        let gen = world.device_reset(true);
        assert_eq!(gen, DeviceGeneration::new(1));
        assert!(world.main_owns(), "Owner::Normal must remain held across re-entrant device_reset(true)");
        thread::sleep(Duration::from_millis(15));
        assert!(
            !sim_started_during_frame.load(Ordering::Acquire),
            "simulation thread must never race inline main-thread work after re-entrant device_reset(true)"
        );

        // Non-main `drain(false, ...)` also waits until the main thread's `NormalLease` drops.
        let non_main = scope.spawn(|| {
            non_main_ready.wait();
            let _ = world.device_reset(false);
            non_main_finished.store(true, Ordering::Release);
        });
        non_main_ready.wait();
        thread::sleep(Duration::from_millis(10));
        assert!(!non_main_finished.load(Ordering::Acquire), "non-main drain must wait for active NormalLease");

        // Frame unwinds: `lease` drops, releasing `Owner::Normal` and waking both non-main drain and simulation.
        lease.release();
        non_main.join().unwrap();
        sim.join().unwrap();
    });
    assert!(sim_started_during_frame.load(Ordering::Acquire));
}

#[test]
fn pending_session_completion_is_decoupled_from_pure_demand_and_paused_ordered_work() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world
        .publish_initial(Revision::new(1), |b| {
            b.set_time(PublishedTime {
                pause_settled_through: None,
                speed_settled_through: None,
                date: SessionDate::new(527_000),
                date_text: GameText::empty(),
                permissions: Default::default(),
                speed: GameSpeedStep::new(3),
                pause: PauseSnapshot::default(),
            })
            .unwrap();
            Ok(())
        })
        .unwrap();
    drop(world.acquire().unwrap());

    // Hand off and complete a session command batch, leaving `pending_completion == Some(SESSION)`.
    let ExplicitAccess::Normal { lease, completion: None } = world.acquire_normal() else {
        panic!("expected normal");
    };
    assert!(lease.handoff_commands(SESSION).is_ok());
    let cmd_dispatch = world.receive_simulation().unwrap();
    let SimulationWork::Commands(cmd_task) = cmd_dispatch.work else {
        panic!("expected commands");
    };
    assert_eq!(cmd_task.session, SESSION);
    assert_eq!(cmd_task.max_writebacks, MAX_TASK_WRITEBACKS);
    world.complete_simulation(
        cmd_dispatch.token,
        SimulationCompletion { ran_session: true, build: cmd_task.build, advanced_revision: Some(Revision::new(2)), ..Default::default() },
    );
    drop(world.acquire().unwrap());
    assert_ready(&world, true);

    // Before the main thread consumes `Some(SESSION)`, request a pure read and admit an ordered input.
    let binding = world.next_binding_lifetime();
    let demand_key = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
    assert_eq!(world.request(DemandRequest::replace_all(IntentSerial::new(7), binding, [demand_key.clone()])).unwrap(), DemandOutcome::Pending);
    let held_ticket = world
        .submit(OrderedInput::new(
            InputSerial::new(50),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Command { binding, command: sample_war_taxes_command(FRA, false, true) },
        ))
        .unwrap();

    // Pure demand runs immediately at Revision 2 without overwriting `Some(SESSION)`,
    // while `held_ticket` stays held for the next batch.
    let pure_dispatch = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut pure_task) = pure_dispatch.work else {
        panic!("expected pure demand while completion is pending");
    };
    assert_eq!(pure_task.build.root().revision, Revision::new(2));
    pure_task.build.builder().insert_demand(demand_key.clone(), sample_dev_demand()).unwrap();
    world.complete_simulation(pure_dispatch.token, SimulationCompletion { build: Some(pure_task.build), ..Default::default() });
    assert_eq!(world.ticket_status(held_ticket).unwrap().delivery, TicketDelivery::Queued);

    // Main thread still receives `Some(SESSION)` exactly once; while completion was pending,
    // a new handoff attempt before consuming it would have been refused.
    let ExplicitAccess::Normal { lease: next_lease, completion } = world.acquire_normal() else {
        panic!("expected normal with preserved completion");
    };
    assert_eq!(completion, Some(SESSION));
    next_lease.release();

    // Now that the completion has been consumed, `held_ticket` dispatches, and completing
    // an ordered input batch does NOT manufacture a session completion.
    let ordered_dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(ordered_task) = ordered_dispatch.work else {
        panic!("expected held ordered input after completion consumed");
    };
    assert_eq!(ordered_task.inputs.len(), 1);
    assert_eq!(ordered_task.inputs[0].ticket, held_ticket);
    world.complete_simulation(
        ordered_dispatch.token,
        SimulationCompletion {
            build: ordered_task.build,
            advanced_revision: Some(Revision::new(3)),
            input_reports: vec![OrderedInputReport::CommandPosted { ticket: held_ticket, postponements: 1, settled: Some(TicketOutcome::Executed) }],
            ..Default::default()
        },
    );

    world.test_sync_scene();
    finish_omitted_war_taxes(&world);
    let ExplicitAccess::Normal { lease: third_lease, completion: after_ordered } = world.acquire_normal() else {
        panic!("expected normal");
    };
    assert_eq!(after_ordered, None, "ordered input must never manufacture a session completion");
    third_lease.release();
}

#[test]
fn paused_pure_demand_and_ordered_inputs_wake_simulation_with_zero_extra_time_steps() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: OBSERVE_SENDER, country_in_view: Some(HAB) }).unwrap();
    assert_eq!(ctx.viewer.acting_country(), Some(HAB));
    assert!(ctx.viewer.is_observing());

    world
        .publish_initial(Revision::new(9), |b| {
            b.set_player(PublishedPlayerState {
                has_player: true,
                ironman: false,
                observer_runs_time: false,
                ai_preferences: None,
                topbar: None,
                map_units: Default::default(),
                session_sender: OBSERVE_SENDER,
                actor_country: Some(HAB),
                country_tabs: None,
                economy_sliders: EconomySliders::default(),
            })?;
            Ok(())
        })
        .unwrap();
    let initial_seq = {
        let lease = world.acquire().unwrap();
        assert_eq!(lease.root().revision, Revision::new(9));
        lease.sequence()
    };
    assert_ready(&world, false);

    // Reserve a window pause hold and submit an ordered player-pause input, then mark a day due.
    let hold = world.reserve_window_hold().unwrap();
    assert!(world.pause_snapshot().is_paused());
    let pause_ticket = world
        .submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(true))))
        .unwrap();
    {
        let d_pause = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(t_pause) = d_pause.work else { panic!("expected pause input") };
        world.complete_simulation(
            d_pause.token,
            SimulationCompletion {
                build: t_pause.build,
                input_reports: vec![OrderedInputReport::Settled { ticket: pause_ticket, outcome: TicketOutcome::Executed }],
                ..Default::default()
            },
        );
        let _ = world.take_events().acknowledge();
        drop(world.acquire().unwrap());
    }
    assert!(world.pause_snapshot().player_paused);
    assert_eq!(world.pause_snapshot().active_window_holds(), 1);

    world.test_sync_scene();
    assert!(world.mark_time_step_due(SESSION));
    assert!(world.can_pace_idle(), "a due time step while paused must not wake or spin");

    let time_steps_ran = AtomicUsize::new(0);
    let rule_key = ContentKey::new("can_raise_war_taxes").unwrap();
    let binding = world.next_binding_lifetime();
    let demand_key = DemandKey::new(DemandScope::Country { root: HAB, from: HAB }, PureOperation::Rule { key: rule_key });

    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            // 1st wake: pure demand while paused.
            let first = world.receive_simulation().unwrap();
            match first.work {
                SimulationWork::PureDemand(mut task) => {
                    assert_eq!(task.build.root().revision, Revision::new(10));
                    task.build.builder().insert_demand(demand_key.clone(), ResolvedDemand::Rule(RuleAnswer::Flag(true))).unwrap();
                    world.complete_simulation(first.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
                }
                SimulationWork::TimeStep(_) => {
                    time_steps_ran.fetch_add(1, Ordering::Relaxed);
                    panic!("paused game ran a time step");
                }
                _ => panic!("expected pure demand"),
            }

            // 2nd phase: paused ordered inputs (4-command atomic economy slider batch + 1 custom button + 1 unpause).
            let mut handled_commands = 0usize;
            while handled_commands < 5 {
                let next_dispatch = world.receive_simulation().unwrap();
                match next_dispatch.work {
                    SimulationWork::OrderedInputs(mut task) => {
                        handled_commands += task.inputs.len();
                        for q in &task.demands {
                            task.build.as_mut().unwrap().builder().insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Flag(false))).unwrap();
                        }
                        let reports = task
                            .inputs
                            .iter()
                            .map(|item| OrderedInputReport::CommandPosted { ticket: item.ticket, postponements: 0, settled: Some(TicketOutcome::Executed) })
                            .collect();
                        let writebacks = if handled_commands == 5 {
                            vec![SimulationWriteback { root: None, kind: WritebackKind::Sound { sound_name: ContentKey::new("click_default").unwrap() } }]
                        } else {
                            Vec::new()
                        };
                        world.complete_simulation(
                            next_dispatch.token,
                            SimulationCompletion {
                                build: task.build,
                                advanced_revision: Some(Revision::new(11)),
                                input_reports: reports,
                                writebacks,
                                ..Default::default()
                            },
                        );
                    }
                    SimulationWork::TimeStep(_) => {
                        time_steps_ran.fetch_add(1, Ordering::Relaxed);
                        panic!("paused game ran a time step");
                    }
                    _ => panic!("expected ordered inputs"),
                }
            }

            // Unpause player pause via ordered PauseInput (window hold still keeps play paused!).
            let unpause_dispatch = world.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(mut unpause_task) = unpause_dispatch.work else {
                panic!("expected ordered player unpause");
            };
            for q in &unpause_task.demands {
                unpause_task.build.as_mut().unwrap().builder().insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Flag(false))).unwrap();
            }
            let unpause_reports =
                unpause_task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
            world.complete_simulation(
                unpause_dispatch.token,
                SimulationCompletion { build: unpause_task.build, input_reports: unpause_reports, ..Default::default() },
            );

            // 3rd phase: only after releasing the window hold by identity does the due time step run.
            let release = world.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(mut task) = release.work else { panic!("expected window release") };
            for q in &task.demands {
                task.build.as_mut().unwrap().builder().insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Flag(false))).unwrap();
            }
            let ticket = task.inputs[0].ticket;
            assert!(world.apply_dispatched_pause(ticket, |_| true));
            world.complete_simulation(
                release.token,
                SimulationCompletion {
                    build: task.build,
                    input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }],
                    ..Default::default()
                },
            );
            let third = world.receive_simulation().unwrap();
            match third.work {
                SimulationWork::TimeStep(mut task) => {
                    time_steps_ran.fetch_add(1, Ordering::Relaxed);
                    for q in &task.demands {
                        task.build.as_mut().unwrap().builder().insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Flag(true))).unwrap();
                    }
                    world.complete_simulation(
                        third.token,
                        SimulationCompletion { ran_session: true, build: task.build, advanced_revision: Some(Revision::new(14)), ..Default::default() },
                    );
                }
                _ => panic!("expected due time step after unpausing"),
            }
        });

        // 1. Trigger pure demand while paused: completes at the SAME Revision(10) with higher sequence.
        assert_eq!(world.request(DemandRequest::replace_all(IntentSerial::new(1), binding, [demand_key.clone()])).unwrap(), DemandOutcome::Pending);
        assert_ready(&world, true);
        {
            let lease = world.acquire().unwrap();
            assert_eq!(lease.root().revision, Revision::new(10));
            assert!(lease.sequence() > initial_seq);
            assert!(lease.get_demand(&demand_key).is_some());
        }
        assert_ready(&world, false);
        assert_eq!(
            world.request(DemandRequest::replace_all(IntentSerial::new(1), binding, [demand_key.clone()])).unwrap(),
            DemandOutcome::Ready { root: PublicationRoot { revision: Revision::new(10), ..ctx.root() } }
        );

        // 2. Atomically submit all 4 native economy slider commands (1:1 tickets) + 1 scripted button while paused.
        let econ_tickets = world
            .submit_batch(vec![
                OrderedInput::new(
                    InputSerial::new(100),
                    ctx.session,
                    ctx.incarnation,
                    ctx.viewer_serial,
                    InputPayload::Command { binding, command: OrderedCommand::ColonialMaintenance { actor: HAB, permille: Permille::new(750) } },
                ),
                OrderedInput::new(
                    InputSerial::new(101),
                    ctx.session,
                    ctx.incarnation,
                    ctx.viewer_serial,
                    InputPayload::Command { binding, command: OrderedCommand::RootOutCorruption { actor: HAB, permille: Permille::new(250) } },
                ),
                OrderedInput::new(
                    InputSerial::new(102),
                    ctx.session,
                    ctx.incarnation,
                    ctx.viewer_serial,
                    InputPayload::Command { binding, command: OrderedCommand::MissionaryMaintenance { actor: HAB, permille: Permille::new(1000) } },
                ),
                OrderedInput::new(
                    InputSerial::new(103),
                    ctx.session,
                    ctx.incarnation,
                    ctx.viewer_serial,
                    InputPayload::Command {
                        binding,
                        command: OrderedCommand::LandNavalMaintenance { actor: HAB, land_permille: Permille::new(500), naval_permille: Permille::new(500) },
                    },
                ),
            ])
            .unwrap();
        assert_eq!(econ_tickets.len(), 4);

        let btn_ticket = world
            .submit(OrderedInput::new(
                InputSerial::new(104),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::Command {
                    binding,
                    command: OrderedCommand::CustomButton(ScriptedHostScope::province(HAB, ScriptedProvince::some(134)).click_payload("mission_preview_btn")),
                },
            ))
            .unwrap();

        // Wait until all 5 tickets emit Posted + Settled (10 receipts) + 1 Sound writeback = 11 events.
        let mut collected = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(2);
        while collected.len() < 11 {
            assert!(Instant::now() < deadline, "timed out waiting for paused ordered input events");
            assert_ready(&world, true);
            let batch = world.take_events();
            collected.extend_from_slice(batch.events());
            let _ = batch.acknowledge();
            world.test_sync_scene();
        }
        {
            let lease = world.acquire().unwrap();
            assert_eq!(lease.root().revision, Revision::new(11));
        }
        assert!(matches!(
            &collected[0],
            PublicationEvent::Receipt(r) if r.ticket == econ_tickets[0] && r.transition == ReceiptTransition::Posted
        ));
        assert!(matches!(
            &collected[1],
            PublicationEvent::Receipt(r)
                if r.ticket == econ_tickets[0]
                    && r.transition == ReceiptTransition::Settled { outcome: TicketOutcome::Executed, postponed_count: 0, applied_revision: Some(Revision::new(11)), settled_speed: None }
        ));
        for &t in &econ_tickets {
            assert_eq!(world.ticket_status(t).unwrap().outcome, Some(TicketOutcome::Executed));
        }
        assert_eq!(world.ticket_status(btn_ticket).unwrap().outcome, Some(TicketOutcome::Executed));
        assert_eq!(time_steps_ran.load(Ordering::Acquire), 0);

        // Clearing player pause via ordered PauseInput leaves the window hold active, so no day runs yet.
        let unpause_ticket = world
            .submit(OrderedInput::new(
                InputSerial::new(105),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::Pause(PauseInput::SetPlayerPaused(false)),
            ))
            .unwrap();
        while world.ticket_status(unpause_ticket).unwrap().outcome.is_none() {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        let _ = world.take_events().acknowledge();
        drop(world.acquire().unwrap());
        assert!(!world.pause_snapshot().player_paused);
        assert!(world.pause_snapshot().is_paused(), "window hold must still keep play paused");
        thread::sleep(Duration::from_millis(10));
        assert_eq!(time_steps_ran.load(Ordering::Acquire), 0);

        world.test_sync_scene();
        // Releasing the window hold by identity unpauses play and dispatches the due time step.
        world
            .submit(OrderedInput::new(
                InputSerial::new(106),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::Pause(PauseInput::ReleaseWindowHold(hold)),
            ))
            .unwrap();
        while !world.lock().pending_scene_sync {
            assert!(Instant::now() < deadline);
            thread::yield_now();
        }
        world.test_sync_scene();
        sim.join().unwrap();
    });

    assert_eq!(time_steps_ran.load(Ordering::Acquire), 1);
}

#[test]
fn three_slot_publication_ring_saturates_coalesces_uncaptured_demands_and_wakes_on_release() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();

    // Verify variable-data, demand count, and scripted GUI tree bounds upfront.
    assert!(ContentKey::new("x".repeat(MAX_CONTENT_KEY_BYTES + 1)).is_err());
    assert!(GameText::from_bytes(vec![b'a'; MAX_GAME_TEXT_BYTES + 1]).is_err());
    let binding = world.next_binding_lifetime();
    let too_many_demands: Vec<_> = (0..=MAX_DEMAND_ENTRIES)
        .map(|i| DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new(format!("rule_{i}")).unwrap() }))
        .collect();
    assert!(matches!(world.request(DemandRequest::replace_all(IntentSerial::new(1), binding, too_many_demands)), Err(DemandError::CapacityExceeded(_))));
    let entry_bytes = MAX_GAME_TEXT_BYTES + "k0000".len();
    let count = MAX_PUBLICATION_VARIABLE_BYTES / entry_bytes + 1;
    assert_eq!(
        world.publish_initial(Revision::new(0), |b| {
            let chunk = GameText::from_bytes(vec![b'z'; MAX_GAME_TEXT_BYTES]).unwrap();
            for i in 0..count {
                b.insert_demand(
                    DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new(format!("k{i:04}")).unwrap() }),
                    ResolvedDemand::Rule(RuleAnswer::Text(chunk.clone())),
                )?;
            }
            Ok(())
        }),
        Err(PublishError::Capacity(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, requested: count * entry_bytes }))
    );

    // Hold `lease_rev1` (`in_use`, Slot 0) and pin a hover root (`pickup`, Slot 1) at Rev 2.
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let lease_rev1 = world.acquire().unwrap();
    assert_eq!(lease_rev1.root().revision, Revision::new(1));

    let hover_ticket = world
        .submit(OrderedInput::new(
            InputSerial::new(1),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::HoverScript(OrderedHoverInput {
                target: HoverTargetId::new(10),
                intent: IntentSerial::new(1),
                binding,
                route: HoverRoute::CountryView,
                hit: sample_hover_hit("btn"),
                scope: DemandScope::Viewer,
                modifiers: HeldModifiers::default(),
            }),
        ))
        .unwrap();
    let d_hover = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(h_task) = d_hover.work else { panic!("expected hover input") };
    world.complete_simulation(
        d_hover.token,
        SimulationCompletion {
            build: h_task.build,
            advanced_revision: Some(Revision::new(2)),
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket: hover_ticket,
                target: HoverTargetId::new(10),
                intent: IntentSerial::new(1),
                binding,
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"rev2 hover")),
            }],
            ..Default::default()
        },
    );
    assert!(world.metrics().pickup_pinned);

    // Nested `acquire()` during the active `lease_rev1` GUI pass MUST keep Rev 1.
    {
        let same_pass = world.acquire().unwrap();
        assert_eq!(same_pass.root().revision, Revision::new(1));
    }

    // With `pickup` pinned at Rev 2 while `lease_rev1` holds `in_use`, build space is blocked:
    // `publish_initial` refuses without overwriting readers, remembering the latest dirty revision
    // and merging uncaptured pure demands across `replace_all` requests.
    let key_a = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
    let key_b = DemandKey::new(DemandScope::Country { root: TUR, from: FRA }, PureOperation::Relations { target: HAB });

    assert_eq!(world.request(DemandRequest::replace_all(IntentSerial::new(2), binding, [key_a.clone()])).unwrap(), DemandOutcome::Pending);
    assert_eq!(world.request(DemandRequest::replace_all(IntentSerial::new(3), binding, [key_b.clone()])).unwrap(), DemandOutcome::Pending);
    assert_eq!(world.publish_initial(Revision::new(4), |_| Ok(())), Err(PublishError::NoSlotAvailable));
    world.note_world_dirty(Revision::new(5));
    world.test_sync_scene();
    world.defer_time_step(SESSION, 0.25);
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
    {
        let mut m = world.lock();
        assert!(!m.ring.can_reserve_build());
        assert!(m.awaiting_dirty_capture());
        assert!(!m.has_ready_sim_only_work());
        assert!(Executor::try_dispatch_idle(&mut m).is_none());
    }
    assert_eq!(world.metrics().tracked_demands, 2, "uncaptured pure demands must merge when build space is blocked");
    assert_eq!(lease_rev1.root().revision, Revision::new(1), "active reader was never overwritten");

    // Spawn simulation thread: it waits until the pinned root is consumed/invalidated, then wakes
    // immediately and builds ONE coalesced publication at Revision 5 containing BOTH `key_a` and `key_b`.
    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            let dispatch = world.receive_simulation().unwrap();
            let SimulationWork::PureDemand(mut task) = dispatch.work else {
                panic!("expected coalesced pure demand + dirty revision rebuild");
            };
            assert_eq!(task.build.root().revision, Revision::new(5));
            assert_eq!(task.queries.len(), 2);
            {
                let mut builder = task.build.builder();
                for q in &task.queries {
                    let val = match &q.operation {
                        PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology) => sample_dev_demand(),
                        PureOperation::Relations { target } => ResolvedDemand::Relations(TargetRelationsSnapshot { target: *target, entries: Vec::new() }),
                        _ => unreachable!(),
                    };
                    builder.insert_demand(q.clone(), val).unwrap();
                }
            }
            world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        });

        // Release `lease_rev1` and consume both halves of the Rev 2 hover pin to wake the worker.
        drop(lease_rev1);
        let rev2_lease = world.acquire().unwrap();
        assert_eq!(rev2_lease.root().revision, Revision::new(2));
        let _ = world.take_events().acknowledge();
        sim.join().unwrap();
        drop(rev2_lease);
    });

    let coalesced = world.acquire().unwrap();
    assert_eq!(coalesced.root().revision, Revision::new(5));
    assert!(coalesced.get_demand(&key_a).is_some());
    assert!(coalesced.get_demand(&key_b).is_some());
    assert!(world.metrics().occupied_publication_slots <= MAX_PUBLICATION_SLOTS);
}

#[test]
fn hover_root_pinning_blocks_eviction_by_later_days_until_both_consumed_or_invalidated() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    drop(world.acquire().unwrap());

    let submit_hover = |serial: u64, target_id: u64, binding: BindingLifetime| {
        world
            .submit(OrderedInput::new(
                InputSerial::new(serial),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::HoverScript(OrderedHoverInput {
                    target: HoverTargetId::new(target_id),
                    intent: IntentSerial::new(serial),
                    binding,
                    route: if serial == 2 { HoverRoute::ClaimedHostWindow } else { HoverRoute::MissionsCountryView },
                    hit: HoverHitTarget::MissionEntry {
                        mission: ContentKey::new("french_missions_1").unwrap(),
                        scripted_fallback: Some(ScriptedControlRef { kind: CustomControlKind::Button, name: ContentKey::new("mission_slot_1").unwrap() }),
                    },
                    scope: DemandScope::Country { root: FRA, from: FRA },
                    modifiers: HeldModifiers::default(),
                }),
            ))
            .unwrap()
    };

    // --- Order A: `acquire()` FIRST, then `take_events().acknowledge()` SECOND ---
    let b_a = world.next_binding_lifetime();
    let t_a = submit_hover(1, 100, b_a);
    let d_a = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task_a) = d_a.work else { panic!("expected hover") };
    world.complete_simulation(
        d_a.token,
        SimulationCompletion {
            build: task_a.build,
            advanced_revision: Some(Revision::new(2)),
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket: t_a,
                target: HoverTargetId::new(100),
                intent: IntentSerial::new(1),
                binding: b_a,
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"hover A")),
            }],
            ..Default::default()
        },
    );
    assert!(world.metrics().pickup_pinned);

    assert!(world.mark_time_step_due(SESSION));
    let run_pinned_step = |revision| {
        world.test_sync_scene();
        assert!(world.lock().can_dispatch_now());
        let step = world.receive_simulation().unwrap();
        let SimulationWork::TimeStep(ts) = step.work else { panic!() };
        assert!(ts.build.is_none());
        world.complete_simulation(
            step.token,
            SimulationCompletion { ran_session: true, advanced_revision: Some(Revision::new(revision)), ..Default::default() },
        );
        assert!(world.metrics().pickup_pinned);
    };
    let publish_dirty = || {
        let d = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(task) = d.work else { panic!() };
        world.complete_simulation(d.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    };
    run_pinned_step(3);
    assert_eq!(world.acquire().unwrap().root().revision, Revision::new(2));
    assert!(world.metrics().pickup_pinned);
    let batch_a = world.take_events();
    assert!(batch_a.events().iter().any(|ev| matches!(ev, PublicationEvent::HoverResolved(h) if h.root.revision == Revision::new(2))));
    assert!(batch_a.acknowledge());
    publish_dirty();
    assert_eq!(world.acquire().unwrap().root().revision, Revision::new(3));
    let ExplicitAccess::Normal { lease: l3, completion: Some(_) } = world.acquire_normal() else { panic!("expected completion") };
    l3.release();

    // --- Order B: `take_events().acknowledge()` FIRST, then `acquire()` SECOND ---
    let b_b = world.next_binding_lifetime();
    let t_b = submit_hover(2, 200, b_b);
    let d_b = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task_b) = d_b.work else { panic!("expected hover B") };
    world.complete_simulation(
        d_b.token,
        SimulationCompletion {
            build: task_b.build,
            advanced_revision: Some(Revision::new(4)),
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket: t_b,
                target: HoverTargetId::new(200),
                intent: IntentSerial::new(2),
                binding: b_b,
                outcome: HoverRouteOutcome::TerminatedClaimedEmpty,
            }],
            ..Default::default()
        },
    );
    let batch_b = world.take_events();
    assert!(batch_b.events().iter().any(|ev| matches!(ev,PublicationEvent::HoverResolved(h) if h.outcome==HoverRouteOutcome::TerminatedClaimedEmpty)));
    let pinned_root_b = batch_b
        .events()
        .iter()
        .find_map(|ev| match ev {
            PublicationEvent::HoverResolved(h) => Some(h.root),
            _ => None,
        })
        .unwrap();
    assert!(batch_b.acknowledge());
    assert!(world.metrics().pickup_pinned, "pin must remain in pickup until GUI also acquires the root");

    assert!(world.mark_time_step_due(SESSION));
    run_pinned_step(5);
    {
        let lease_b = world.acquire().unwrap();
        assert_eq!(lease_b.root(), pinned_root_b);
        assert!(!world.metrics().pickup_pinned);
        let active_ctx = world.active_context().unwrap();
        assert_eq!(active_ctx.revision, Revision::new(5));
        assert!(pinned_root_b.accepts_pinned_hover(&active_ctx, Some(Revision::new(3)), IntentSerial::new(2), IntentSerial::new(2), b_b, b_b));
        assert!(!pinned_root_b.accepts_pinned_hover(&active_ctx, Some(Revision::new(5)), IntentSerial::new(2), IntentSerial::new(2), b_b, b_b));
        drop(lease_b);
    }
    publish_dirty();
    let ExplicitAccess::Normal { lease: l5, completion: Some(_) } = world.acquire_normal() else { panic!("expected completion") };
    l5.release();

    // --- Order C: Invalidation preserves admitted script effects and discards only obsolete display/pins ---
    let b_stale = world.next_binding_lifetime();
    let b_live = world.next_binding_lifetime();
    let t_stale = submit_hover(3, 300, b_stale);
    let t_live = submit_hover(4, 400, b_live);
    world.invalidate_hover(HoverTargetId::new(300));
    let d_c = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task_c) = d_c.work else { panic!("expected hover batch C") };
    assert_eq!(task_c.inputs.len(), 2, "admitted stale hover effect must never be dropped from input stream");
    assert!(task_c.inputs[0].display_obsolete);
    assert!(!task_c.inputs[1].display_obsolete);
    world.complete_simulation(
        d_c.token,
        SimulationCompletion {
            build: task_c.build,
            advanced_revision: Some(Revision::new(6)),
            input_reports: vec![
                OrderedInputReport::HoverEvaluated {
                    ticket: t_stale,
                    target: HoverTargetId::new(300),
                    intent: IntentSerial::new(3),
                    binding: b_stale,
                    outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"obsolete text")),
                },
                OrderedInputReport::HoverEvaluated {
                    ticket: t_live,
                    target: HoverTargetId::new(400),
                    intent: IntentSerial::new(4),
                    binding: b_live,
                    outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"live text")),
                },
            ],
            ..Default::default()
        },
    );
    assert_eq!(world.ticket_status(t_stale).unwrap().outcome, Some(TicketOutcome::Executed));
    assert!(world.metrics().pickup_pinned, "live target 400 still pins pickup");

    // Rebinding / invalidating `b_live` removes unread hover text and releases the root pin immediately.
    world.invalidate_binding(b_live);
    assert!(!world.metrics().pickup_pinned);
    let remaining_events = world.take_events();
    assert!(
        !remaining_events.events().iter().any(|ev| matches!(ev, PublicationEvent::HoverResolved(_))),
        "no rootless or obsolete hover text may remain in event queue"
    );
    let _ = remaining_events.acknowledge();
}

#[test]
fn initial_read_failure_schedules_a_retry_without_a_day_or_demand() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let revision = Revision::new(1);
    assert_eq!(world.publish_initial(revision, |_| Err(DemandWriteError::WorldRead)), Err(PublishError::InvalidDemand(DemandWriteError::WorldRead)));
    assert_eq!(world.lock().ring.dirty_revision(), Some(revision));
    let retry = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(task) = retry.work else { panic!("expected publication retry") };
    assert_eq!(task.build.root().revision, revision);
    world.complete_simulation(retry.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    assert_eq!(world.acquire().unwrap().root().revision, revision);
    assert_eq!(world.lock().ring.dirty_revision(), None);
}

#[test]
fn omitted_checked_out_build_and_failed_initial_publish_rollback_building_slot_and_preserve_dirty_revision() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    drop(world.acquire().unwrap());

    // 1. Record a dirty revision (Revision 4), then fail `publish_initial` with `CapacityError`:
    //    `dirty_revision` MUST remain preserved across `cancel_build`!
    world.note_world_dirty(Revision::new(4));
    let too_deep_spec = {
        let mut spec = ScriptedWindowTreeSpec { buttons: vec!["leaf_btn".into()], text_boxes: Vec::new(), icons: Vec::new(), children: Vec::new() };
        for d in 0..=MAX_SCRIPTED_GUI_DEPTH {
            if d == MAX_SCRIPTED_GUI_DEPTH {
                assert_eq!(spec.validate_bounds().unwrap(), 17);
            }
            spec = ScriptedWindowTreeSpec {
                buttons: Vec::new(),
                text_boxes: Vec::new(),
                icons: Vec::new(),
                children: vec![ScriptedChildWindowSpec { name: format!("w_{d}").into(), is_scripted: true, subtree: spec }],
            };
        }
        spec
    };
    assert!(too_deep_spec.validate_bounds().is_err());
    assert!(matches!(
        world.publish_initial(Revision::new(4), |_| Err(CapacityError { limit: MAX_SCRIPTED_GUI_CONTROLS, requested: MAX_SCRIPTED_GUI_CONTROLS + 1 }.into())),
        Err(PublishError::Capacity(_))
    ));

    // 2. Dispatch the dirty-revision rebuild, then intentionally DROP `task.build` and complete with `build: None`!
    //    The executor must roll back `PhysicalSlot::Building` cleanly and re-preserve `dirty_revision == Revision(4)`.
    let d_aborted = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(aborted_task) = d_aborted.work else {
        panic!("expected dirty-revision rebuild");
    };
    assert_eq!(aborted_task.build.root().revision, Revision::new(4));
    drop(aborted_task.build);
    world.complete_simulation(d_aborted.token, SimulationCompletion { build: None, ..Default::default() });
    assert!(world.metrics().occupied_publication_slots < MAX_PUBLICATION_SLOTS, "Building slot must be rolled back");

    // 3. The same failed capture stays dormant until a new demand arrives.
    assert!(!world.lock().can_dispatch_now());
    assert_eq!(world.lock().ring.dirty_revision(), Some(Revision::new(4)));
    let recovery_binding = world.next_binding_lifetime();
    world
        .request(DemandRequest::replace_scope(
            DemandScope::Viewer,
            IntentSerial::new(1),
            recovery_binding,
            [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)],
        ))
        .unwrap();
    let d_recovered = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut recovered_task) = d_recovered.work else {
        panic!("expected recovered dirty-revision rebuild after aborted build");
    };
    assert_eq!(recovered_task.build.root().revision, Revision::new(4));
    {
        let mut builder = recovered_task.build.builder();
        builder
            .insert_demand(
                DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)),
                sample_dev_demand(),
            )
            .unwrap();
        builder
            .fill_countries(
                [CountrySummary {
                    interesting_to_viewer: false,
                    known_to_viewer: true,
                    great_power: false,
                    capital_position: None,
                    tag: FRA,
                    overlord: None,
                    capital: ProvinceId::new(183),
                    owned_provinces: 25,
                    prestige_milli: 15_000,
                    treasury_milli: 200_000,
                    adm_power: 100,
                    dip_power: 100,
                    mil_power: 100,
                    war_taxes_raised: false,
                }],
                [FRA],
            )
            .unwrap();
        builder
            .fill_provinces([ProvinceSummary {
                displayable_siege: None,
                id: ProvinceId::new(183).unwrap(),
                owner: Some(FRA),
                controller: Some(FRA),
                base_tax_milli: 8000,
                base_production_milli: 8000,
                base_manpower_milli: 7000,
                culture: ContentKey::new("cosmopolitan_french").unwrap(),
                state_flags: ProvinceStateFlags::from_bits(0b0000_0101),
                visibility: ProvinceVisibility::Visible,
            }])
            .unwrap();
    }
    world.complete_simulation(d_recovered.token, SimulationCompletion { build: Some(recovered_task.build), ..Default::default() });
    world.test_sync_scene();
    let lease = world.acquire().unwrap();
    assert_eq!(lease.root().revision, Revision::new(4));
    assert_eq!(lease.countries().find_by_tag(FRA).unwrap().owned_provinces, 25);
    assert_eq!(lease.provinces().get(ProvinceId::new(183).unwrap()).unwrap().state_flags.bits(), 0b0000_0101);
    drop(lease);

    // 4. `TimeStep` aborting with `(build: None, advanced_revision: None)` must still advance
    //    `WorldContext::revision` to `Revision(5)` so the subsequent `PureDemand` rebuild at
    //    `Revision(5)` hits `DemandOutcome::Ready { root: Revision(5) }` without revision drift
    //    or regression; also test `sample_dev_demand()` in observe mode without a
    //    country in view settling cleanly without re-dispatching.
    let obs_ctx = world.switch_viewer(true, Viewer::Observe { session_sender: OBSERVE_SENDER, country_in_view: None }).unwrap();
    assert_eq!(obs_ctx.revision, Revision::new(4));
    let wt_binding = world.next_binding_lifetime();
    assert_eq!(
        world
            .request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(9),
                wt_binding,
                [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)]
            ))
            .unwrap(),
        DemandOutcome::Pending
    );
    {
        let d_init = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut t_init) = d_init.work else { panic!("expected pure demand") };
        t_init
            .build
            .builder()
            .insert_demand(
                DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)),
                sample_dev_demand(),
            )
            .unwrap();
        world.complete_simulation(d_init.token, SimulationCompletion { build: Some(t_init.build), ..Default::default() });
    }
    assert!(world.mark_time_step_due(SESSION));
    let d_ts = world.receive_simulation().unwrap();
    let SimulationWork::TimeStep(ts_task) = d_ts.work else { panic!("expected time step at Revision 5") };
    assert_eq!(ts_task.build.as_ref().unwrap().root().revision, Revision::new(5));
    drop(ts_task.build);
    world.complete_simulation(d_ts.token, SimulationCompletion { ran_session: true, build: None, advanced_revision: None, ..Default::default() });
    assert_eq!(world.active_context().unwrap().revision, Revision::new(5), "aborted TimeStep must synchronize ctx.revision");
    {
        let ExplicitAccess::Normal { lease, completion: Some(_) } = world.acquire_normal() else {
            panic!("expected session completion from time step");
        };
        lease.release();
    }
    let d_rev5 = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut t_rev5) = d_rev5.work else { panic!("expected PureDemand rebuild for Revision 5") };
    assert_eq!(t_rev5.build.root().revision, Revision::new(5));
    t_rev5
        .build
        .builder()
        .insert_demand(
            DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)),
            sample_dev_demand(),
        )
        .unwrap();
    world.complete_simulation(d_rev5.token, SimulationCompletion { build: Some(t_rev5.build), ..Default::default() });
    world.test_sync_scene();
    assert_eq!(
        world
            .request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(9),
                wt_binding,
                [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)]
            ))
            .unwrap(),
        DemandOutcome::Ready { root: world.active_context().unwrap().root() },
        "rebuilt Revision 5 with WarTaxes(None) must hit Ready without infinite PureDemand re-dispatch"
    );

    // 5. Slotless `CommandsTask { build: None }` completed with explicit `advanced_revision: Some(Revision(7))`
    //    must advance `ctx.revision` to `Revision(7)` once (never double-incrementing!).
    let lease_rev5 = world.acquire().unwrap();
    let pin_ticket = world
        .submit(OrderedInput::new(
            InputSerial::new(50),
            obs_ctx.session,
            obs_ctx.incarnation,
            obs_ctx.viewer_serial,
            InputPayload::HoverScript(OrderedHoverInput {
                target: HoverTargetId::new(50),
                intent: IntentSerial::new(50),
                binding: wt_binding,
                route: HoverRoute::PlayerFallbackOnly,
                hit: sample_hover_hit("obs_btn"),
                scope: DemandScope::Viewer,
                modifiers: HeldModifiers::default(),
            }),
        ))
        .unwrap();
    {
        let d_pin = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(mut t_pin) = d_pin.work else { panic!("expected hover pin") };
        t_pin
            .build
            .as_mut()
            .unwrap()
            .builder()
            .insert_demand(
                DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)),
                sample_dev_demand(),
            )
            .unwrap();
        world.complete_simulation(
            d_pin.token,
            SimulationCompletion {
                build: t_pin.build,
                advanced_revision: Some(Revision::new(6)),
                input_reports: vec![OrderedInputReport::HoverEvaluated {
                    ticket: pin_ticket,
                    target: HoverTargetId::new(50),
                    intent: IntentSerial::new(50),
                    binding: wt_binding,
                    outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"pinned")),
                }],
                ..Default::default()
            },
        );
    }
    assert!(world.metrics().pickup_pinned);
    {
        let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!("expected normal") };
        assert!(lease.handoff_commands(SESSION).is_ok());
    }
    let d_slotless_cmd = world.receive_simulation().unwrap();
    let SimulationWork::Commands(slotless_cmd) = d_slotless_cmd.work else { panic!("expected slotless commands") };
    assert!(slotless_cmd.build.is_none(), "pickup is pinned so CommandsTask must dispatch with build: None");
    world.complete_simulation(
        d_slotless_cmd.token,
        SimulationCompletion { ran_session: true, build: None, advanced_revision: Some(Revision::new(7)), ..Default::default() },
    );
    assert_eq!(world.active_context().unwrap().revision, Revision::new(7), "slotless CommandsTask must never double-increment revision");
    drop(lease_rev5);
    world.invalidate_hover(HoverTargetId::new(50));
    let _ = world.take_events().acknowledge();
    {
        let ExplicitAccess::Normal { lease, completion: Some(_) } = world.acquire_normal() else { panic!("expected completion") };
        lease.release();
    }

    // 6. `OrderedInputs` aborting with empty `input_reports` (`SimulationCompletion::default()`)
    //    must automatically settle all dispatched tickets as `Discarded` and release their terminal
    //    receipt reservations without leaking orphan tickets, followed by a clean `load_world`.
    let orphan_tickets = world
        .submit_batch(vec![
            OrderedInput::new(
                InputSerial::new(61),
                obs_ctx.session,
                obs_ctx.incarnation,
                obs_ctx.viewer_serial,
                InputPayload::Pause(PauseInput::SetPlayerPaused(false)),
            ),
            OrderedInput::new(
                InputSerial::new(62),
                obs_ctx.session,
                obs_ctx.incarnation,
                obs_ctx.viewer_serial,
                InputPayload::EconomyPreview(EconomyPreviewInput {
                    any_country_page_open: false,
                    selected_page: None,
                    action: EconomyPricingAction::VisibilityOnly,
                }),
            ),
        ])
        .unwrap();
    let d_ord = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(ord_task) = d_ord.work else { panic!("expected ordered input batch") };
    assert_eq!(ord_task.inputs.len(), 2);
    drop(ord_task.build);
    world.complete_simulation(d_ord.token, SimulationCompletion::default());
    for &ot in &orphan_tickets {
        let st = world.ticket_status(ot).unwrap();
        assert_eq!(st.delivery, TicketDelivery::RefusedBeforePost);
        assert_eq!(st.outcome, Some(TicketOutcome::Discarded));
    }
    let orphan_events = world.take_events();
    assert_eq!(orphan_events.len(), 2);
    assert!(orphan_events.acknowledge());
    assert_eq!(world.metrics().occupied_event_slots, 0, "all terminal receipt reservations must be released");

    let _loaded = world.load_world(true, ctx.session.next(), Viewer::Player(HAB)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    assert_eq!(world.acquire().unwrap().root().viewer, Viewer::Player(HAB));
}

#[test]
fn delayed_hover_event_drop_without_active_lease_and_pickup_promotion_wake_simulation() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();

    // Slot 0: publish Rev 1 and acquire+drop so Slot 0 sits in `in_use = true, leases = 0` (no active `PublicationLease`!).
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    drop(world.acquire().unwrap());

    // Slot 1: evaluate an ordered hover at Rev 2, pinning `pickup`.
    let binding = world.next_binding_lifetime();
    let h_ticket = world
        .submit(OrderedInput::new(
            InputSerial::new(1),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::HoverScript(OrderedHoverInput {
                target: HoverTargetId::new(77),
                intent: IntentSerial::new(1),
                binding,
                route: HoverRoute::StateWindow,
                hit: sample_hover_hit("edict_btn"),
                scope: DemandScope::Province { province: ProvinceId::new(183).unwrap(), from: FRA },
                modifiers: HeldModifiers::default(),
            }),
        ))
        .unwrap();
    let d_h = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(h_task) = d_h.work else { panic!("expected hover") };
    world.complete_simulation(
        d_h.token,
        SimulationCompletion {
            build: h_task.build,
            advanced_revision: Some(Revision::new(2)),
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket: h_ticket,
                target: HoverTargetId::new(77),
                intent: IntentSerial::new(1),
                binding,
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"edict hover")),
            }],
            ..Default::default()
        },
    );

    // GUI acquires and drops Rev 2 first (so `root_acquired = true`, no `PublicationLease` is held anywhere),
    // and holds `EventBatch` + a cloned pure-value `ResolvedHoverEvent` outside the lock!
    drop(world.acquire().unwrap());
    let held_batch = world.take_events();
    let cloned_hover: ResolvedHoverEvent = held_batch
        .events()
        .iter()
        .find_map(|ev| match ev {
            PublicationEvent::HoverResolved(h) => Some((**h).clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(cloned_hover.root.revision, Revision::new(2));
    assert!(world.metrics().pickup_pinned, "unacknowledged EventBatch still holds event half of hover pin");

    // The step can run immediately. Only the follow-up capture waits for the pin.
    world.test_sync_scene();
    assert!(world.mark_time_step_due(SESSION));
    let entered = Barrier::new(2);
    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            entered.wait();
            let d_day = world.receive_simulation().unwrap();
            let SimulationWork::TimeStep(ts) = d_day.work else { panic!("expected day 3") };
            let skipped = ts.build.is_none();
            world.complete_simulation(
                d_day.token,
                SimulationCompletion { ran_session: true, build: ts.build, advanced_revision: Some(Revision::new(3)), ..Default::default() },
            );
            if skipped {
                let d = world.receive_simulation().unwrap();
                let SimulationWork::PureDemand(task) = d.work else { panic!() };
                world.complete_simulation(d.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
            }
        });

        entered.wait();
        thread::sleep(Duration::from_millis(12));
        // Dropping `held_batch` outside the lock (even WITHOUT calling `.acknowledge()`, and with NO active
        // `PublicationLease` to drop later!) must automatically acknowledge under lock, unpin, and wake `sim`!
        drop(held_batch);
        sim.join().unwrap();
    });
    // `cloned_hover` holds zero physical ring references and can outlive everything safely.
    assert_eq!(cloned_hover.root.revision, Revision::new(2));
    drop(cloned_hover);

    // Consume Day 3 completion, then verify `acquire()` promoting `pickup -> in_use` wakes a slot-starved worker!
    let ExplicitAccess::Normal { lease: l3, completion: Some(_) } = world.acquire_normal() else { panic!("expected completion") };
    l3.release();

    // Occupy all 3 physical slots:
    // - Slot A: `lease_rev3` (`in_use = true, leases = 1`)
    // - Slot B: `lease_rev4` (acquired then replaced so `leases = 1, in_use = false`? Let's keep `lease_rev3` alive,
    //   Wait: nested `acquire()` shares `in_use`, so drop `lease_rev3` after acquiring, leaving Slot A `in_use = true, leases = 0`?
    //   Wait: if Slot A is `in_use = true, leases = 0` and Slot B is `pickup = true` (pinned until `acquire()`),
    //   already-acknowledged hover pin waits ONLY on `acquire()`!)
    let b2 = world.next_binding_lifetime();
    let h2 = world
        .submit(OrderedInput::new(
            InputSerial::new(2),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::HoverScript(OrderedHoverInput {
                target: HoverTargetId::new(88),
                intent: IntentSerial::new(2),
                binding: b2,
                route: HoverRoute::PlayerFallbackOnly,
                hit: sample_hover_hit("topbar_btn"),
                scope: DemandScope::Viewer,
                modifiers: HeldModifiers::default(),
            }),
        ))
        .unwrap();
    let d_h2 = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(h2_task) = d_h2.work else { panic!("expected hover 2") };
    world.complete_simulation(
        d_h2.token,
        SimulationCompletion {
            build: h2_task.build,
            advanced_revision: Some(Revision::new(4)),
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket: h2,
                target: HoverTargetId::new(88),
                intent: IntentSerial::new(2),
                binding: b2,
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"topbar hover")),
            }],
            ..Default::default()
        },
    );
    assert!(world.take_events().acknowledge());
    assert!(world.mark_time_step_due(SESSION));
    world.test_sync_scene();
    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            let d_day = world.receive_simulation().unwrap();
            let SimulationWork::TimeStep(ts) = d_day.work else { panic!("expected day 5") };
            let skipped = ts.build.is_none();
            world.complete_simulation(
                d_day.token,
                SimulationCompletion { ran_session: true, build: ts.build, advanced_revision: Some(Revision::new(5)), ..Default::default() },
            );
            if skipped {
                let d = world.receive_simulation().unwrap();
                let SimulationWork::PureDemand(task) = d.work else { panic!() };
                world.complete_simulation(d.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
            }
        });
        thread::sleep(Duration::from_millis(10));
        // Promoting `pickup` via `acquire()` (without dropping the new lease yet!) wakes `sim` immediately.
        let promoted = world.acquire().unwrap();
        assert_eq!(promoted.root().revision, Revision::new(4));
        sim.join().unwrap();
        drop(promoted);
    });
}

#[test]
fn window_hold_discards_elapsed_seconds_but_preserves_the_session_check() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.defer_time_step(SESSION, 1.0);
    world.request_unpaused_session_after_ordered(SESSION);
    let hold = world.reserve_window_hold().unwrap();
    assert!(world.release_window_hold(hold));
    assert!(world.has_pending_ordered_or_deferred_session());
    let m = world.lock();
    assert!(m.due_time_step.is_none());
    assert_eq!(m.due_paused_commands.as_ref().map(|due| due.session), Some(SESSION));
}

#[test]
fn normal_publication_allows_idle_pacing_and_ready_simulation_work_gets_the_next_turn() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    lease.release();
    assert_ready(&world, true);
    assert!(world.can_pace_idle());
    assert_eq!(world.pending_progress_event(), 0);

    let hold = world.reserve_window_hold().unwrap();
    world.publish_initial(ctx.revision, |_| Ok(())).unwrap();
    drop(world.acquire().unwrap());
    assert!(!world.sim_active());
    let input =
        OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(false)));
    world.submit(input).unwrap();
    assert!(world.mark_time_step_due(SESSION));
    assert!(world.sim_active());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
    assert!(world.release_window_hold(hold));
    assert!(world.sim_active());
    assert!(!world.busy());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
    let ordered = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = ordered.work else { panic!("expected ordered inputs") };
    let input_reports = vec![OrderedInputReport::Settled { ticket: task.inputs[0].ticket, outcome: TicketOutcome::Executed }];
    world.complete_simulation(ordered.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
    world.test_sync_scene();
    assert!(world.sim_active());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
    let day = world.receive_simulation().unwrap();
    assert!(matches!(day.work, SimulationWork::TimeStep(_)));
    world.complete_simulation(day.token, SimulationCompletion { ran_session: true, ..Default::default() });
    assert!(!world.sim_active());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
}

#[test]
fn progress_event_and_idle_pacing_never_busy_spin_during_running_save_capacity_block_or_device_loss() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    // Leave `publication_ready == true` intentionally!
    assert_ready(&world, true);

    // A completed save needs a native frame even after publication pickup.
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
    assert!(!world.busy());
    assert!(world.sim_active());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
    assert_eq!(world.pending_progress_event(), 0);
    let save_dispatch = world.receive_simulation().unwrap();
    // While `Save` is `Running`, `progress_event` MUST be unsignaled even though `publication_ready == true`!
    assert!(world.busy());
    assert_ready(&world, false);
    let SimulationWork::Save(save_fn) = save_dispatch.work else { panic!("expected save") };
    save_fn();
    world.complete_simulation(save_dispatch.token, SimulationCompletion::default());
    assert_ready(&world, true);
    drop(world.acquire().unwrap());
    world.test_sync_scene();
    assert_ready(&world, false);

    // 2. Post an asynchronous command ticket, then start a `TimeStep` (`Owner::Running`) while also leaving
    //    another `Save` wake and settling the posted ticket mid-day: `progress_event` MUST remain unsignaled
    //    throughout the entire `Running` task so `wait_for_frame_deadline` never spins at 0 ns!
    let binding = world.next_binding_lifetime();
    let cmd_ticket = world
        .submit(OrderedInput::new(
            InputSerial::new(1),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Command { binding, command: sample_war_taxes_command(FRA, false, true) },
        ))
        .unwrap();
    let d_cmd = world.receive_simulation().unwrap();
    assert_ready(&world, false);
    let SimulationWork::OrderedInputs(cmd_task) = d_cmd.work else { panic!("expected command") };
    world.complete_simulation(
        d_cmd.token,
        SimulationCompletion {
            build: cmd_task.build,
            advanced_revision: Some(Revision::new(2)),
            input_reports: vec![OrderedInputReport::CommandPosted { ticket: cmd_ticket, postponements: 0, settled: None }],
            ..Default::default()
        },
    );
    // Intentionally do NOT call `acquire()` or `take_events()` before the next day starts!
    assert_ready(&world, true);

    world.test_sync_scene();
    assert!(world.mark_time_step_due(SESSION));
    let d_day = world.receive_simulation().unwrap();
    assert!(world.busy());
    assert_ready(&world, false);
    assert!(world.note_posted_ticket_postponed(cmd_ticket));
    assert_ready(&world, false);
    assert!(world.settle_posted_ticket(cmd_ticket, TicketOutcome::Executed, None));
    // Even after pushing an unread terminal receipt mid-day, `progress_event` stays unsignaled while `Running`!
    assert_ready(&world, false);

    let SimulationWork::TimeStep(day_task) = d_day.work else { panic!("expected day") };
    world.complete_simulation(
        d_day.token,
        SimulationCompletion { ran_session: true, build: day_task.build, advanced_revision: Some(Revision::new(3)), ..Default::default() },
    );
    // Only once the day finishes (`Owner::Idle`) does `progress_event` signal to wake the main thread!
    assert_ready(&world, true);

    // 3. Simulated D3D9 device loss skipping `Present`: after the main thread polls once and consumes
    //    the session completion (even without calling `acquire()` or `take_events()`), `pending_progress_event()`
    //    returns `0` and `can_pace_idle()` returns `true` so `wait_unavailable()` sleeps 8 ms instead of spinning.
    {
        let ExplicitAccess::Normal { lease, completion: Some(_) } = world.acquire_normal() else {
            panic!("expected session completion");
        };
        lease.release();
    }
    assert_eq!(world.pending_progress_event(), 0, "device-loss wait_unavailable must not receive a signaled handle after poll");
    assert!(world.can_pace_idle(), "idle pacing must remain enabled after main thread has polled");

    // Even if new immediately dispatchable work arrives while `publication_ready` is STILL true and
    // `!unseen_by_main_poll` (the Win32 manual-reset event is currently SIGNALED!), `pending_progress_event()`
    // MUST still return `0` before the worker claims the lock so `wait_unavailable()` never 0 ns spins!
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
    assert_eq!(
        world.pending_progress_event(),
        0,
        "pending_progress_event must never return an already-SIGNALED handle when !unseen_by_main_poll && can_dispatch_now()"
    );
    {
        let d_save2 = world.receive_simulation().unwrap();
        assert_ready(&world, false);
        assert_ne!(world.pending_progress_event(), 0);
        let SimulationWork::Save(s2) = d_save2.work else { panic!("expected save") };
        s2();
        world.complete_simulation(d_save2.token, SimulationCompletion::default());
    }
    let _ = world.take_events().acknowledge();
    drop(world.acquire().unwrap());
    world.test_sync_scene();
    assert_ready(&world, false);

    // 4. Capacity-blocked work in `Owner::Idle` (e.g. hover input waiting on an existing pinned `pickup`)
    //    must allow `can_pace_idle() == true` and `pending_progress_event() == 0` so the main loop paces normally.
    let h1 = world
        .submit(OrderedInput::new(
            InputSerial::new(10),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::HoverScript(OrderedHoverInput {
                target: HoverTargetId::new(1),
                intent: IntentSerial::new(10),
                binding,
                route: HoverRoute::WindowWithPlayerFallback,
                hit: sample_hover_hit("h1"),
                scope: DemandScope::Viewer,
                modifiers: HeldModifiers::default(),
            }),
        ))
        .unwrap();
    let d_h1 = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(t_h1) = d_h1.work else { panic!("expected h1") };
    world.complete_simulation(
        d_h1.token,
        SimulationCompletion {
            build: t_h1.build,
            advanced_revision: Some(Revision::new(4)),
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket: h1,
                target: HoverTargetId::new(1),
                intent: IntentSerial::new(10),
                binding,
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"h1")),
            }],
            ..Default::default()
        },
    );
    // Hold `held_events` unacknowledged (keeping `pickup` pinned!) and poll once on main.
    let held_events = world.take_events();
    if let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() {
        lease.release();
    }
    // Enqueue a second hover input that is blocked on the pinned `pickup` slot.
    let _h2 = world
        .submit(OrderedInput::new(
            InputSerial::new(11),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::HoverScript(OrderedHoverInput {
                target: HoverTargetId::new(2),
                intent: IntentSerial::new(11),
                binding,
                route: HoverRoute::WindowWithPlayerFallback,
                hit: sample_hover_hit("h2"),
                scope: DemandScope::Viewer,
                modifiers: HeldModifiers::default(),
            }),
        ))
        .unwrap();
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
    assert!(world.mark_time_step_due(SESSION));
    assert!(!world.sim_active());
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Normal { .. }));
    assert!(world.can_pace_idle(), "capacity-blocked work awaiting GUI consumption must not disable idle pacing");
    assert_eq!(world.pending_progress_event(), 0);
    drop(held_events);
    drop(world.acquire().unwrap());
}

#[test]
fn dirty_revision_prevents_stale_demand_false_hit_and_building_replacements_never_pile_up() {
    let world = Executor::new();
    let _ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();

    let binding_1 = world.next_binding_lifetime();
    let war_taxes_key = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));

    // Publish Revision 1 containing `war_taxes_key`, acquire it into `in_use`, then clear the demand table.
    world.publish_initial(Revision::new(1), |b| b.insert_demand(war_taxes_key.clone(), sample_dev_demand())).unwrap();
    drop(world.acquire().unwrap());
    assert_eq!(
        world.request(DemandRequest::replace_all(IntentSerial::new(2), binding_1, [])).unwrap(),
        DemandOutcome::Ready { root: world.active_context().unwrap().root() }
    );

    // Advance the world to Revision 2 via `note_world_dirty`: requesting `war_taxes_key` MUST return
    // `DemandOutcome::Pending` (never a stale Revision 1 `Ready` false hit!).
    world.note_world_dirty(Revision::new(2));
    assert_eq!(
        world
            .request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(3),
                binding_1,
                [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)]
            ))
            .unwrap(),
        DemandOutcome::Pending
    );

    // Dispatch Revision 2 build and hold it in `Building` while performing 400 scope/binding replacements
    // (> `MAX_DEMAND_ENTRIES = 256`) and > 300 rebinds (> 256, proving no bounded blacklist wraparound).
    let d_build = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut build_task) = d_build.work else {
        panic!("expected Revision 2 demand build");
    };
    assert_eq!(build_task.build.root().revision, Revision::new(2));

    let old_binding = world.next_binding_lifetime();
    let old_press = world.capture_press(old_binding).unwrap();
    let mut latest_binding = old_binding;
    for i in 0..400u64 {
        latest_binding = world.next_binding_lifetime();
        let outcome = world
            .request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(10 + i),
                latest_binding,
                [PureOperation::Rule { key: ContentKey::new(format!("dynamic_rule_{i}")).unwrap() }],
            ))
            .unwrap();
        assert_eq!(outcome, DemandOutcome::Pending);
        assert_eq!(world.metrics().tracked_demands, 1, "same-scope replacement while building must not accumulate obsolete entries");
    }
    // Even after 400 rebinds, `old_press` against `latest_binding` stays strictly invalid!
    assert!(!world.validate_press(old_press, latest_binding));
    assert!(world.validate_press(world.capture_press(latest_binding).unwrap(), latest_binding));

    // Complete the Revision 2 build with `war_taxes_key` only; because `dynamic_rule_399` replaced it
    // mid-build, a follow-up PureDemand at Revision 2 is scheduled immediately.
    build_task.build.builder().insert_demand(war_taxes_key, sample_dev_demand()).unwrap();
    world.complete_simulation(d_build.token, SimulationCompletion { build: Some(build_task.build), ..Default::default() });

    let d_followup = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut followup_task) = d_followup.work else {
        panic!("expected follow-up pure demand for latest replaced query");
    };
    assert_eq!(followup_task.queries.len(), 1);
    let final_key = followup_task.queries[0].clone();
    assert_eq!(final_key, DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new("dynamic_rule_399").unwrap() }));
    followup_task.build.builder().insert_demand(final_key.clone(), ResolvedDemand::Rule(RuleAnswer::Integer(-42))).unwrap();
    world.complete_simulation(d_followup.token, SimulationCompletion { build: Some(followup_task.build), ..Default::default() });

    let lease = world.acquire().unwrap();
    assert_eq!(lease.root().revision, Revision::new(2));
    assert!(lease.get_demand(&final_key).is_some());
}

#[test]
fn held_inputs_wait_for_either_poll_and_survive_only_same_world_resets() {
    use std::fs;

    struct HoldDir(std::path::PathBuf);
    impl Drop for HoldDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("harmony-queue-hold-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dir = HoldDir(dir);
    let path = dir.0.join("hold_inputs");
    let input = |ctx: WorldContext, serial| {
        OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(false)))
    };

    for poll_pacing in [true, false] {
        let world = Executor::new();
        fs::write(&path, []).unwrap();
        world.set_test_hold_inputs_file(Some(path.clone()));
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let limit = MAX_ORDERED_INPUTS as u64;
        let tickets = world.submit_batch((1..=limit).map(|n| input(ctx, n)).collect()).unwrap();
        assert_eq!(tickets.len(), 256);
        assert_eq!(world.submit(input(ctx, limit + 1)), Err(SubmitRefusal::Full));
        let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
        assert!(!world.ordered_inputs_drained());
        lease.release();
        assert!(world.can_pace_idle());
        assert_eq!(world.pending_progress_event(), 0);
        assert_ready(&world, false);

        world.device_reset(true);
        assert_eq!(world.pending_input_count(), MAX_ORDERED_INPUTS);
        for &ticket in &tickets {
            assert_eq!(world.ticket_status(ticket).unwrap().delivery, TicketDelivery::Queued);
        }

        let waiting = Barrier::new(2);
        let (tx, rx) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                let m = world.lock();
                waiting.wait();
                let mut next = world.receive_simulation_locked(m);
                let mut drained = Vec::new();
                while let Some(dispatch) = next {
                    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered inputs") };
                    drained.extend(task.inputs.iter().map(|item| item.ticket));
                    let input_reports =
                        task.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect();
                    world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
                    if drained.len() >= MAX_ORDERED_INPUTS {
                        tx.send(drained).unwrap();
                        break;
                    }
                    world.test_sync_scene();
                    next = world.receive_simulation();
                }
            });
            waiting.wait();
            // The receiver releases the mailbox only when it waits or dispatches.
            let parked_count = world.pending_input_count();
            fs::remove_file(&path).unwrap();
            let ready = if poll_pacing { !world.can_pace_idle() } else { world.pending_progress_event() != 0 };
            let Ok(drained) = rx.recv_timeout(Duration::from_secs(2)) else {
                world.shutdown(false);
                panic!("poll did not wake simulation");
            };
            assert_eq!(parked_count, MAX_ORDERED_INPUTS);
            assert!(ready);
            assert_eq!(drained, tickets);
        });
        world.test_sync_scene();
        assert_eq!(world.pending_input_count(), 0);
        assert!(world.take_events().acknowledge());

        fs::write(&path, []).unwrap();
        let held = world.submit_batch(vec![input(ctx, limit + 1), input(ctx, limit + 2)]).unwrap();
        assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
        assert!(world.mark_time_step_due(SESSION));
        assert!(!world.sim_active());
        assert!(Executor::try_dispatch_idle(&mut world.lock()).is_none());
        world.reset_world(true);
        assert_eq!(world.pending_input_count(), 0);
        for ticket in held {
            assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Revoked));
        }

        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let old = world.submit(input(ctx, 1)).unwrap();
        assert!(world.can_pace_idle());
        let ctx = world.load_world(true, ctx.session.next(), Viewer::Player(FRA)).unwrap();
        assert_eq!(world.pending_input_count(), 0);
        assert_eq!(world.ticket_status(old).unwrap().outcome, Some(TicketOutcome::Revoked));
        let ticket = world.submit(input(ctx, 1)).unwrap();
        assert!(world.can_pace_idle());
        fs::remove_file(&path).unwrap();
        assert!(matches!(world.acquire_normal(), ExplicitAccess::Display));
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(prefix) = dispatch.work else { panic!() };
        assert_eq!(prefix.inputs[0].ticket, ticket);
        world.complete_simulation(
            dispatch.token,
            SimulationCompletion {
                build: prefix.build,
                input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }],
                ..Default::default()
            },
        );
        assert_eq!(world.pending_input_count(), 0);
    }
}

#[test]
fn saturated_queues_preserve_cross_batch_terminal_receipts_atomic_batches_and_never_deadlock_reset() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();

    let make_preview = |serial: u64, action: EconomyPricingAction| {
        OrderedInput::new(
            InputSerial::new(serial),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::EconomyPreview(EconomyPreviewInput { any_country_page_open: true, selected_page: Some(CountryPageIndex::ECONOMY), action }),
        )
    };

    // 1. Deduplicate retried serials while preserving distinct native repeats across pricing actions.
    let first = world.submit(make_preview(1, EconomyPricingAction::SeedFromCountrySettings { actor: FRA })).unwrap();
    assert_eq!(world.submit(make_preview(1, EconomyPricingAction::SeedFromCountrySettings { actor: FRA })), Err(SubmitRefusal::Duplicate));
    let second = world
        .submit(make_preview(2, EconomyPricingAction::RowRefresh { actor: FRA, sliders: EconomySliders { armies: Permille::new(600), ..Default::default() } }))
        .unwrap();
    assert_ne!(first, second);

    // 2. Fill input queue to `MAX_ORDERED_INPUTS - 2`, then verify atomic 4-command `submit_batch`
    //    refuses with `Full` without partial admission!
    for s in 3..=(MAX_ORDERED_INPUTS as u64 - 2) {
        world
            .submit(make_preview(
                s,
                EconomyPricingAction::BalanceUpdate {
                    actor: FRA,
                    controls: EconomyControlSlots { naval_slider: s % 2 == 0, ..EconomyControlSlots::ALL_PRESENT },
                    sliders: EconomySliders::default(),
                },
            ))
            .unwrap();
    }
    let refused = world.metrics().refused_full_inputs;
    assert_eq!(world.metrics().pending_ordered_inputs, MAX_ORDERED_INPUTS - 2);
    assert_eq!(
        world.submit_batch(vec![
            make_preview(9001, EconomyPricingAction::VisibilityOnly),
            make_preview(9002, EconomyPricingAction::VisibilityOnly),
            make_preview(9003, EconomyPricingAction::VisibilityOnly),
            make_preview(9004, EconomyPricingAction::VisibilityOnly),
        ]),
        Err(SubmitRefusal::Full)
    );
    assert_eq!(world.metrics().refused_full_inputs, refused + 1);
    assert_eq!(world.metrics().pending_ordered_inputs, MAX_ORDERED_INPUTS - 2, "failed submit_batch must admit zero items");
    // Serial 9001 was NOT recorded as duplicate because the batch was refused with `Full`.
    world.submit(make_preview(9001, EconomyPricingAction::VisibilityOnly)).unwrap();
    world.submit(make_preview(9002, EconomyPricingAction::VisibilityOnly)).unwrap();
    assert_eq!(world.metrics().pending_ordered_inputs, MAX_ORDERED_INPUTS);
    assert_eq!(world.submit(make_preview(9003, EconomyPricingAction::VisibilityOnly)), Err(SubmitRefusal::Full));

    // Drain those `MAX_ORDERED_INPUTS` preview items and acknowledge them.
    while world.metrics().pending_ordered_inputs > 0 {
        let d = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = d.work else { panic!("expected ordered inputs") };
        let reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
        world.complete_simulation(d.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
    }
    assert!(world.take_events().acknowledge());

    // 3. `TicketLedger` saturation with `MAX_TRACKED_TICKETS` (512) unsettled `Posted` commands:
    //    must refuse the 513th submission with `SubmitRefusal::Full` rather than evicting an unsettled ticket,
    //    AND when the remaining output event slots are completely saturated to `MAX_OUTPUT_EVENTS`,
    //    asynchronous `settle_posted_ticket` MUST STILL SUCCEED without dropping a single terminal receipt!
    let mut posted_tickets = Vec::with_capacity(MAX_TRACKED_TICKETS);
    let mut next_serial = 20_000u64;
    for _ in 0..MAX_TRACKED_TICKETS {
        next_serial += 1;
        let t = world
            .submit(OrderedInput::new(
                InputSerial::new(next_serial),
                ctx.session,
                ctx.incarnation,
                ctx.viewer_serial,
                InputPayload::Command { binding, command: sample_war_taxes_command(FRA, false, true) },
            ))
            .unwrap();
        posted_tickets.push(t);
        if world.metrics().pending_ordered_inputs == 32 || posted_tickets.len() == MAX_TRACKED_TICKETS {
            while world.metrics().pending_ordered_inputs > 0 {
                let d = world.receive_simulation().unwrap();
                let SimulationWork::OrderedInputs(task) = d.work else { panic!("expected command batch") };
                let reports = task.inputs.iter().map(|i| OrderedInputReport::CommandPosted { ticket: i.ticket, postponements: 0, settled: None }).collect();
                world.complete_simulation(d.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
            }
            // Acknowledge the `Posted` receipts so `unacknowledged_slots == 0` while 512 terminal slots remain reserved!
            assert!(world.take_events().acknowledge());
        }
    }
    assert_eq!(world.metrics().occupied_event_slots, MAX_TRACKED_TICKETS, "each unsettled Posted ticket holds 1 terminal receipt slot");
    // 513th submission while all 512 tracked tickets are unsettled MUST return `SubmitRefusal::Full`!
    assert_eq!(
        world.submit(make_preview(99_999, EconomyPricingAction::VisibilityOnly)),
        Err(SubmitRefusal::Full),
        "TicketLedger must never evict unsettled tickets"
    );

    // Fill the remaining `MAX_OUTPUT_EVENTS - MAX_TRACKED_TICKETS` slots via writebacks held in an unacknowledged EventBatch!
    let mut held_writeback_batches = Vec::new();
    while world.metrics().occupied_event_slots < MAX_OUTPUT_EVENTS {
        let remaining = MAX_OUTPUT_EVENTS - world.metrics().occupied_event_slots;
        let emit_count = remaining.min(MAX_TASK_WRITEBACKS);
        let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!("expected normal") };
        if remaining >= MAX_TASK_WRITEBACKS {
            assert!(lease.handoff_commands(SESSION).is_ok());
            let d = world.receive_simulation().unwrap();
            let SimulationWork::Commands(cmd_task) = d.work else { panic!("expected commands") };
            let writebacks = (0..emit_count)
                .map(|i| SimulationWriteback { root: None, kind: WritebackKind::DirtyFlags { flags: DirtyDomainFlags::from_bits(1 << (i % 8)) } })
                .collect();
            world.complete_simulation(d.token, SimulationCompletion { ran_session: true, build: cmd_task.build, writebacks, ..Default::default() });
            // Consume session completion and move writebacks into unacknowledged batch.
            let ExplicitAccess::Normal { lease: l_done, completion: Some(_) } = world.acquire_normal() else {
                panic!("expected completion");
            };
            l_done.release();
            held_writeback_batches.push(world.take_events());
        } else {
            // Fewer than `MAX_TASK_WRITEBACKS` slots remain: `handoff_commands` refuses pre-dispatch!
            let returned_lease = lease.handoff_commands(SESSION).unwrap_err();
            returned_lease.release();
            break;
        }
    }
    assert_eq!(world.metrics().occupied_event_slots, MAX_OUTPUT_EVENTS, "0 free slots remain in OutputEventQueue");

    // Settle `posted_tickets[0]` after 3 postponements while `available_slots() == 0`!
    let target_ticket = posted_tickets[0];
    assert!(world.note_posted_ticket_postponed(target_ticket));
    assert!(world.note_posted_ticket_postponed(target_ticket));
    assert!(world.note_posted_ticket_postponed(target_ticket));
    assert!(world.settle_posted_ticket(target_ticket, TicketOutcome::Executed, None));

    let terminal_batch = world.take_events();
    assert_eq!(terminal_batch.len(), 1, "pre-reserved terminal receipt must never be dropped even when queue is 100% full");
    assert_eq!(
        terminal_batch.events()[0],
        PublicationEvent::Receipt(crate::drawing::publication::CommandReceipt {
            ticket: target_ticket,
            serial: InputSerial::new(20_001),
            transition: ReceiptTransition::Settled {
                outcome: TicketOutcome::Executed,
                postponed_count: 3,
                applied_revision: Some(world.active_context().unwrap().revision),
                settled_speed: None
            },
        })
    );

    // Settle one more ticket so ledger has room for 1 queued item while output capacity is still 0,
    // and verify `device_reset(true)` never deadlocks when pending work is parked outside `Queued`/`Running`!
    assert!(world.settle_posted_ticket(posted_tickets[1], TicketOutcome::Discarded, None));
    let second_terminal = world.take_events();
    assert_eq!(second_terminal.len(), 1);
    // Acknowledge ONLY `terminal_batch` (freeing 1 slot) so `surviving_ticket` can reserve its terminal slot,
    // while `MAX_TASK_WRITEBACKS` is still unavailable so `surviving_ticket` cannot dispatch yet!
    assert!(terminal_batch.acknowledge());
    let surviving_ticket = world.submit(make_preview(100_000, EconomyPricingAction::VisibilityOnly)).unwrap();
    assert_eq!(world.metrics().occupied_event_slots, MAX_OUTPUT_EVENTS);

    let before_dev_gen = world.device_generation();
    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            let d = world.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(task) = d.work else { panic!("expected surviving input") };
            assert_eq!(task.inputs[0].ticket, surviving_ticket);
            world.complete_simulation(
                d.token,
                SimulationCompletion {
                    build: task.build,
                    input_reports: vec![OrderedInputReport::Settled { ticket: surviving_ticket, outcome: TicketOutcome::Executed }],
                    ..Default::default()
                },
            );
        });

        thread::sleep(Duration::from_millis(12));
        let after_dev_gen = world.device_reset(true);
        assert_eq!(after_dev_gen, before_dev_gen.next());
        assert_eq!(world.metrics().pending_ordered_inputs, 1);

        // Release held batches to free writeback capacity and let `sim` finish cleanly.
        drop(second_terminal);
        drop(held_writeback_batches);
        sim.join().unwrap();
    });
    assert_eq!(world.ticket_status(surviving_ticket).unwrap().outcome, Some(TicketOutcome::Executed));
}

#[test]
fn device_reset_preserves_same_world_work_while_viewer_switch_load_and_shutdown_enforce_revocation() {
    let world = Executor::new();
    let ctx1 = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    assert!(world.acquire().is_none(), "fresh installation requires fresh publication before exposing data");

    let custom_window_name = ContentKey::new("countrymissionsview").unwrap();
    let window_spec = Arc::new(ScriptedWindowTreeSpec {
        buttons: vec!["preview_shield".into()],
        text_boxes: Vec::new(),
        icons: Vec::new(),
        children: vec![
            ScriptedChildWindowSpec {
                name: "plain_container".into(),
                is_scripted: false,
                subtree: ScriptedWindowTreeSpec { buttons: vec!["nested_btn".into()], text_boxes: Vec::new(), icons: Vec::new(), children: Vec::new() },
            },
            ScriptedChildWindowSpec {
                name: "missing_subwindow".into(),
                is_scripted: true,
                subtree: ScriptedWindowTreeSpec { buttons: vec!["untouched_btn".into()], text_boxes: Vec::new(), icons: Vec::new(), children: Vec::new() },
            },
            ScriptedChildWindowSpec {
                name: "hidden_subwindow".into(),
                is_scripted: true,
                subtree: ScriptedWindowTreeSpec { buttons: vec!["skipped_child_btn".into()], text_boxes: Vec::new(), icons: Vec::new(), children: Vec::new() },
            },
        ],
    });
    assert_eq!(window_spec.validate_bounds().unwrap(), 7);

    world
        .publish_initial(Revision::new(1), |b| {
            b.insert_demand(
                DemandKey::new(
                    DemandScope::HostWindow { host_window: custom_window_name.clone(), scope: ScriptedHostScope::target_country(FRA, FRA) },
                    PureOperation::CustomGuiWindow { spec: window_spec.clone() },
                ),
                ResolvedDemand::CustomGuiWindow(ScriptedWindowTreeEval {
                    buttons: vec![NamedButtonEval {
                        name: "preview_shield".into(),
                        eval: ScriptedButtonEval::Visible {
                            enabled: true,
                            appearance: ScriptedButtonAppearance::Shield { visual: ShieldVisual::from_nonnegative_tag(HAB).unwrap(), open_country: false },
                        },
                    }],
                    children: vec![
                        ScriptedChildWindowEval {
                            name: "plain_container".into(),
                            gate: CustomWindowGate::Unscripted,
                            subtree: Some(ScriptedWindowTreeEval {
                                buttons: vec![NamedButtonEval {
                                    name: "nested_btn".into(),
                                    eval: ScriptedButtonEval::Visible { enabled: false, appearance: ScriptedButtonAppearance::Frame(SpriteFrame::new(1)) },
                                }],
                                ..Default::default()
                            }),
                        },
                        ScriptedChildWindowEval { name: "missing_subwindow".into(), gate: CustomWindowGate::MissingDefinition, subtree: None },
                        ScriptedChildWindowEval { name: "hidden_subwindow".into(), gate: CustomWindowGate::HiddenByPotential, subtree: None },
                    ],
                    ..Default::default()
                }),
            )?;
            Ok(())
        })
        .unwrap();

    // Post one command (`t_posted`) so its `Posted` receipt sits unread in `OutputEventQueue`,
    // and enqueue one unposted command (`t_unposted`) + one press stamp.
    let press_binding = world.next_binding_lifetime();
    let press = world.capture_press(press_binding).unwrap();
    assert!(world.validate_press(press, press_binding));

    let t_posted = world
        .submit(OrderedInput::new(
            InputSerial::new(1),
            ctx1.session,
            ctx1.incarnation,
            ctx1.viewer_serial,
            InputPayload::Command { binding: press_binding, command: sample_war_taxes_command(FRA, false, true) },
        ))
        .unwrap();
    {
        let d = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = d.work else { panic!("expected t_posted") };
        world.complete_simulation(
            d.token,
            SimulationCompletion {
                build: task.build,
                advanced_revision: Some(Revision::new(2)),
                input_reports: vec![OrderedInputReport::CommandPosted { ticket: t_posted, postponements: 0, settled: None }],
                ..Default::default()
            },
        );
    }

    // Mismatched `press.binding != payload.binding` must be rejected as `SubmitRefusal::Expired` at admission.
    let wrong_payload_binding = world.next_binding_lifetime();
    assert_eq!(
        world.submit(
            OrderedInput::new(
                InputSerial::new(999),
                ctx1.session,
                ctx1.incarnation,
                ctx1.viewer_serial,
                InputPayload::Command { binding: wrong_payload_binding, command: sample_war_taxes_command(FRA, false, true) },
            )
            .with_press(press),
        ),
        Err(SubmitRefusal::Expired)
    );

    let t_unposted = world
        .submit(
            OrderedInput::new(
                InputSerial::new(2),
                ctx1.session,
                ctx1.incarnation,
                ctx1.viewer_serial,
                InputPayload::Command { binding: press_binding, command: sample_war_taxes_command(FRA, true, false) },
            )
            .with_press(press),
        )
        .unwrap();

    // 1. Device Reset advances `DeviceGeneration` and preserves incarnation, press, publication, and pending work.
    let inc_before = world.world_incarnation();
    let dev_gen_1 = world.device_reset(true);
    assert_eq!(dev_gen_1, DeviceGeneration::new(1));
    assert_eq!(world.world_incarnation(), inc_before);
    assert!(world.validate_press(press, press_binding));
    assert_eq!(world.metrics().pending_ordered_inputs, 1);
    assert_eq!(world.ticket_status(t_unposted).unwrap().outcome, None);

    // Control rebind at the same address issues a new monotonic `BindingLifetime`, invalidating `press` in O(1).
    let rebound_binding = world.next_binding_lifetime();
    world.invalidate_binding(press_binding);
    assert!(!world.validate_press(press, rebound_binding));

    // 2. Viewer switch A -> B -> A increments `ViewerSerial` twice, revokes `t_unposted` (emitting its
    //    `Settled(Revoked)` receipt), and PRESERVES `t_posted`'s unread `Posted` receipt and future settlement!
    let press_viewer_a = world.capture_press(rebound_binding).unwrap();
    let ctx_b = world.switch_viewer(true, Viewer::Observe { session_sender: OBSERVE_SENDER, country_in_view: Some(HAB) }).unwrap();
    assert_eq!(ctx_b.viewer_serial, ctx1.viewer_serial.next());
    assert_eq!(world.ticket_status(t_unposted).unwrap().outcome, Some(TicketOutcome::Revoked));
    assert_eq!(world.ticket_status(t_posted).unwrap().outcome, None, "already-Posted same-world ticket survives viewer switch");
    assert!(world.acquire().is_none(), "viewer switch requires fresh publication");

    // Settle `t_posted` after the viewer switch and verify BOTH `t_posted` receipts and `t_unposted`'s Revoked receipt arrive!
    assert!(world.settle_posted_ticket(t_posted, TicketOutcome::Executed, None));
    let switch_events = world.take_events();
    assert!(switch_events
        .events()
        .iter()
        .any(|ev| matches!(ev, PublicationEvent::Receipt(r) if r.ticket == t_posted && r.transition == ReceiptTransition::Posted)));
    assert!(switch_events.events().iter().any(|ev| matches!(
        ev,
        PublicationEvent::Receipt(r)
            if r.ticket == t_unposted
                && r.transition == ReceiptTransition::Settled { outcome: TicketOutcome::Revoked, postponed_count: 0, applied_revision: None, settled_speed: None }
    )));
    assert!(switch_events.events().iter().any(|ev| matches!(
        ev,
        PublicationEvent::Receipt(r)
            if r.ticket == t_posted
                && r.transition == ReceiptTransition::Settled { outcome: TicketOutcome::Executed, postponed_count: 0, applied_revision: Some(ctx_b.revision), settled_speed: None }
    )));
    assert!(switch_events.acknowledge());

    let ctx_back_to_a = world.switch_viewer(true, Viewer::Player(FRA)).unwrap();
    assert_eq!(ctx_back_to_a.viewer_serial, ctx_b.viewer_serial.next());
    assert!(!world.validate_press(press_viewer_a, rebound_binding), "switching back to FRA must not revive old press");
    assert_eq!(
        world.submit(OrderedInput::new(InputSerial::new(12), ctx1.session, ctx1.incarnation, ctx1.viewer_serial, InputPayload::Pause(PauseInput::ResumeAll),)),
        Err(SubmitRefusal::Expired)
    );

    // 3. Hold a reader lease and a `Posted` ticket across an in-game load: `WorldIncarnation` advances
    //    and revokes everything (including `Posted` tickets and session holds).
    world.test_sync_scene();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let active_lease = world.acquire().unwrap();
    assert!(!active_lease.is_revoked());
    let _hold = world.reserve_window_hold().unwrap();
    let ticket_before_load = world
        .submit(OrderedInput::new(
            InputSerial::new(20),
            ctx_back_to_a.session,
            ctx_back_to_a.incarnation,
            ctx_back_to_a.viewer_serial,
            InputPayload::Command { binding: rebound_binding, command: sample_war_taxes_command(FRA, false, true) },
        ))
        .unwrap();
    {
        let d = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(task) = d.work else { panic!("expected command before load") };
        world.complete_simulation(
            d.token,
            SimulationCompletion {
                build: task.build,
                input_reports: vec![OrderedInputReport::CommandPosted { ticket: ticket_before_load, postponements: 2, settled: None }],
                ..Default::default()
            },
        );
    }

    let ctx_loaded = world.load_world(true, SessionId::FIRST.next(), Viewer::Player(FRA)).unwrap();
    assert!(ctx_loaded.incarnation > inc_before);
    assert!(!world.pause_snapshot().is_paused(), "load_world must clear stale session window holds and pause flags");
    assert!(active_lease.is_revoked(), "existing reader lease must observe revocation immediately");
    assert!(world.acquire().is_none());
    assert_eq!(world.ticket_status(ticket_before_load).unwrap().outcome, Some(TicketOutcome::Revoked));
    assert!(!world.settle_posted_ticket(ticket_before_load, TicketOutcome::Executed, None));

    drop(active_lease);
    assert_eq!(world.metrics().occupied_publication_slots, 0);

    // 4. `shutdown` permanently stops the executor; subsequent `install_world` / `load_world` return `None`.
    let _ = world.replace_idler(true);
    world.shutdown(true);
    assert!(world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).is_none());
    assert!(world.load_world(true, SessionId::FIRST, Viewer::Player(FRA)).is_none());
    assert!(world.active_context().is_none());
}

#[test]
fn concurrent_simulation_and_gui_stress_preserves_bounds_order_and_clean_shutdown() {
    let world = Executor::new();
    let initial_ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();

    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            let mut rev = 1u64;
            while let Some(dispatch) = world.receive_simulation() {
                assert!(world.metrics().occupied_publication_slots <= MAX_PUBLICATION_SLOTS);
                match dispatch.work {
                    SimulationWork::Bootstrap { .. } => panic!("the stress test installs the session before dispatch"),
                    SimulationWork::SimSafePoint => world.complete_simulation(dispatch.token, SimulationCompletion::default()),
                    SimulationWork::PureDemand(mut task) => {
                        {
                            let mut builder = task.build.builder();
                            for q in &task.queries {
                                let _ = builder.insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Integer(rev as i64)));
                            }
                        }
                        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
                    }
                    SimulationWork::OrderedInputs(mut task) => {
                        rev += 1;
                        if let Some(build) = &mut task.build {
                            let mut builder = build.builder();
                            for q in &task.demands {
                                let _ = builder.insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Integer(rev as i64)));
                            }
                        }
                        let mut reports = Vec::with_capacity(task.inputs.len());
                        for item in &task.inputs {
                            match &item.payload {
                                InputPayload::HoverScript(h) => {
                                    reports.push(OrderedInputReport::HoverEvaluated {
                                        ticket: item.ticket,
                                        target: h.target,
                                        intent: h.intent,
                                        binding: h.binding,
                                        outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"stress hover")),
                                    });
                                }
                                InputPayload::Pause(_) => {
                                    reports.push(OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed });
                                }
                                _ => {
                                    reports.push(OrderedInputReport::CommandPosted {
                                        ticket: item.ticket,
                                        postponements: 0,
                                        settled: Some(TicketOutcome::Executed),
                                    });
                                }
                            }
                        }
                        world.complete_simulation(
                            dispatch.token,
                            SimulationCompletion {
                                build: task.build,
                                advanced_revision: Some(Revision::new(rev)),
                                input_reports: reports,
                                writebacks: vec![
                                    SimulationWriteback { root: None, kind: WritebackKind::SelectionChanged { target: SelectionTarget::Country(FRA) } },
                                    SimulationWriteback { root: None, kind: WritebackKind::QuestionOpened { question: QuestionId::new(7) } },
                                ],
                                ..Default::default()
                            },
                        );
                    }
                    SimulationWork::TimeStep(mut task) => {
                        rev += 1;
                        if let Some(build) = &mut task.build {
                            let mut builder = build.builder();
                            for q in &task.demands {
                                let _ = builder.insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Integer(rev as i64)));
                            }
                        }
                        world.complete_simulation(
                            dispatch.token,
                            SimulationCompletion {
                                ran_session: true,
                                build: task.build,
                                advanced_revision: Some(Revision::new(rev)),
                                writebacks: vec![SimulationWriteback {
                                    root: None,
                                    kind: WritebackKind::GraphicalInvalidation { kind: InvalidationKind::Borders },
                                }],
                                ..Default::default()
                            },
                        );
                    }
                    SimulationWork::Save(save) => {
                        save();
                        world.complete_simulation(dispatch.token, SimulationCompletion::default());
                    }
                    SimulationWork::Commands(cmd_task) => {
                        rev += 1;
                        world.complete_simulation(
                            dispatch.token,
                            SimulationCompletion {
                                ran_session: true,
                                build: cmd_task.build,
                                advanced_revision: Some(Revision::new(rev)),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        });

        let mut ctx = initial_ctx;
        for step in 1u64..=120 {
            assert!(world.metrics().occupied_publication_slots <= MAX_PUBLICATION_SLOTS);

            let _ = world.take_events().acknowledge();

            if let Some(lease) = world.acquire() {
                assert!(lease.root().incarnation <= world.world_incarnation());
                let _ = lease.countries().active_order();
                let _ = lease.provinces().entries();
            }

            let binding = world.next_binding_lifetime();
            let _ = world.request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(step),
                binding,
                [PureOperation::Rule { key: ContentKey::new(format!("r_{}", step % 8)).unwrap() }],
            ));

            let payload = if step % 5 == 0 {
                InputPayload::HoverScript(OrderedHoverInput {
                    target: HoverTargetId::new(step),
                    intent: IntentSerial::new(step),
                    binding,
                    route: HoverRoute::WindowWithPlayerFallback,
                    hit: sample_hover_hit("custom_btn"),
                    scope: DemandScope::Viewer,
                    modifiers: HeldModifiers { shift: step % 2 == 0, ctrl: false, alt: false },
                })
            } else {
                InputPayload::Command {
                    binding,
                    command: OrderedCommand::Written { actor: Some(FRA), written: GameText::from_bytes(b"raise_war_taxes").unwrap() },
                }
            };
            let _ = world.submit(OrderedInput::new(InputSerial::new(step), ctx.session, ctx.incarnation, ctx.viewer_serial, payload));

            if step % 10 == 0 {
                world.invalidate_hover(HoverTargetId::new(step));
                let _ = world.mark_time_step_due(SESSION);
            }
            if step % 25 == 0 {
                let _ = world.enqueue_autosave(Box::new(|| {}));
            }
            if step % 30 == 0 {
                let _ = world.device_reset(true);
            }
            if step % 45 == 0 {
                let next_viewer = if ctx.viewer.is_observing() {
                    Viewer::Player(FRA)
                } else {
                    Viewer::Observe { session_sender: OBSERVE_SENDER, country_in_view: Some(HAB) }
                };
                ctx = world.switch_viewer(true, next_viewer).unwrap();
                let _ = world.publish_initial(Revision::new(1), |_| Ok(()));
            }
            if step == 90 {
                ctx = world.load_world(true, ctx.session.next(), Viewer::Player(FRA)).unwrap();
                let _ = world.publish_initial(Revision::new(1), |_| Ok(()));
            }

            // RAII `NormalLease` drops automatically at the end of the `if let` block.
            if let ExplicitAccess::Normal { lease: _lease, .. } = world.acquire_normal() {}
        }

        world.shutdown(true);
        sim.join().unwrap();
    });

    assert_eq!(world.metrics().occupied_publication_slots, 0);
    assert_ready(&world, false);
}

#[test]
fn pure_demand_arriving_mid_build_schedules_immediate_followup_snapshot_at_same_revision() {
    let world = Executor::new();
    let _ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(7), |_| Ok(())).unwrap();
    drop(world.acquire().unwrap());

    let binding = world.next_binding_lifetime();
    let key_first = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
    let key_second = DemandKey::new(DemandScope::Viewer, PureOperation::Relations { target: HAB });

    assert_eq!(
        world
            .request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(1),
                binding,
                [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)]
            ))
            .unwrap(),
        DemandOutcome::Pending
    );

    let mid_build = Barrier::new(2);
    let mid_demand_sent = Barrier::new(2);

    thread::scope(|scope| {
        let sim = scope.spawn(|| {
            let d1 = world.receive_simulation().unwrap();
            let SimulationWork::PureDemand(mut t1) = d1.work else { panic!("expected first pure demand") };
            assert_eq!(t1.queries.len(), 1);
            mid_build.wait();
            mid_demand_sent.wait();
            t1.build.builder().insert_demand(key_first.clone(), sample_dev_demand()).unwrap();
            world.complete_simulation(d1.token, SimulationCompletion { build: Some(t1.build), ..Default::default() });

            let d2 = world.receive_simulation().unwrap();
            let SimulationWork::PureDemand(mut t2) = d2.work else { panic!("expected follow-up pure demand") };
            assert_eq!(t2.build.root().revision, Revision::new(7));
            for q in &t2.queries {
                let val = match &q.operation {
                    PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology) => sample_dev_demand(),
                    PureOperation::Relations { target } => ResolvedDemand::Relations(TargetRelationsSnapshot { target: *target, entries: Vec::new() }),
                    _ => unreachable!(),
                };
                t2.build.builder().insert_demand(q.clone(), val).unwrap();
            }
            world.complete_simulation(d2.token, SimulationCompletion { build: Some(t2.build), ..Default::default() });
        });

        mid_build.wait();
        assert_eq!(
            world
                .request(DemandRequest::replace_scope(
                    DemandScope::Viewer,
                    IntentSerial::new(2),
                    binding,
                    [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology), PureOperation::Relations { target: HAB }],
                ))
                .unwrap(),
            DemandOutcome::Pending
        );
        mid_demand_sent.wait();
        sim.join().unwrap();
    });

    let lease = world.acquire().unwrap();
    assert_eq!(lease.root().revision, Revision::new(7));
    assert!(lease.get_demand(&key_first).is_some());
    assert!(lease.get_demand(&key_second).is_some());
}

#[test]
fn main_thread_changes_are_published_and_synced_before_saving_or_advancing() {
    for save in [false, true] {
        for autonomous in [false, true] {
            let world = Executor::new();
            let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
            let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
            let revision = ctx.revision.next();
            world.note_world_dirty(revision);
            if save {
                lease.enqueue_autosave(Box::new(|| {}));
            }
            if autonomous {
                world.set_active_session(Some(SESSION));
                world.set_next_unpaused_day_due(Some(Instant::now()));
            } else {
                world.defer_time_step(SESSION, 0.25);
            }
            lease.release();
            assert!(world.lock().has_ready_sim_only_work());
            let dispatch = world.receive_simulation().unwrap();
            let SimulationWork::PureDemand(task) = dispatch.work else { panic!("missed dirty capture") };
            assert_eq!(task.build.root().revision, revision);
            world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
            {
                let mut m = world.lock();
                assert_eq!(m.ring.dirty_revision(), None);
                assert!(m.pending_scene_sync);
                assert!(!m.has_ready_sim_only_work());
                assert!(Executor::try_dispatch_idle(&mut m).is_none());
            }
            world.test_sync_scene();
            assert!(world.lock().has_ready_sim_only_work());
            let next = world.receive_simulation().unwrap();
            match next.work {
                SimulationWork::Save(run) if save => run(),
                SimulationWork::TimeStep(step) if !save => assert_eq!(step.session, SESSION),
                _ => panic!("wrong work after scene sync"),
            }
            world.complete_simulation(next.token, Default::default());
        }
    }
}

#[test]
fn a_failed_dirty_capture_yields_to_the_due_day_at_the_same_root() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.note_world_dirty(ctx.revision.next());
    world.defer_time_step(SESSION, 0.25);
    let dispatch = world.receive_simulation().unwrap();
    assert!(matches!(dispatch.work, SimulationWork::PureDemand(_)));
    world.complete_simulation(dispatch.token, Default::default());
    assert!(world.lock().ring.dirty_revision().is_some());
    assert!(!world.lock().awaiting_dirty_capture());
    assert!(world.lock().has_ready_sim_only_work());
    let next = world.receive_simulation().unwrap();
    assert!(matches!(next.work, SimulationWork::TimeStep(_)));
    world.complete_simulation(next.token, Default::default());
}

#[test]
fn occluded_display_acknowledges_only_wakes_without_a_required_normal_frame() {
    for (scene, completion) in [(false, None), (true, None), (false, Some(SESSION))] {
        let world = Executor::new();
        world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let binding = world.next_binding_lifetime();
        world
            .request(DemandRequest::replace_scope(
                DemandScope::Viewer,
                IntentSerial::new(1),
                binding,
                [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)],
            ))
            .unwrap();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(task) = dispatch.work else { panic!() };
        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        assert_ready(&world, true);
        assert_ne!(world.pending_progress_event(), 0);
        {
            let mut m = world.lock();
            assert!(m.unseen_by_main_poll && !m.awaiting_scene());
            m.pending_scene_sync = scene;
            m.pending_completion = completion;
        }
        world.acknowledge_display_poll();
        let required = scene || completion.is_some();
        assert_eq!(world.lock().unseen_by_main_poll, required);
        assert_eq!(world.pending_progress_event() != 0, required);
        assert!(world.acquire().is_some());
        assert_ready(&world, required);
    }
}

#[test]
fn save_wake_requires_scene_sync_even_before_the_first_publication() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    assert_ready(&world, false);
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::Save(save) = dispatch.work else { panic!("expected save") };
    save();
    world.complete_simulation(dispatch.token, SimulationCompletion::default());
    assert_ready(&world, true);
    assert!(world.acquire().is_none());
    assert_ready(&world, true);
    world.test_sync_scene();
    assert_ready(&world, false);
    assert_eq!(world.pending_progress_event(), 0);
    assert!(world.mark_time_step_due(SESSION));
    assert_eq!(world.pending_progress_event(), world.progress_event());
    assert_ready(&world, false);
}

fn hover_input(ctx: WorldContext, target: HoverTargetId, binding: BindingLifetime) -> OrderedInput {
    OrderedInput::new(
        InputSerial::new(1),
        ctx.session,
        ctx.incarnation,
        ctx.viewer_serial,
        InputPayload::HoverScript(OrderedHoverInput {
            target,
            binding,
            intent: IntentSerial::new(1),
            route: HoverRoute::PlayerFallbackOnly,
            hit: sample_hover_hit("test_hover"),
            scope: DemandScope::Viewer,
            modifiers: HeldModifiers::default(),
        }),
    )
}

#[test]
fn invalidating_a_pending_hover_wakes_a_prefix_with_only_writeback_space() {
    for by_binding in [false, true] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let target = HoverTargetId::new(1);
        let binding = world.next_binding_lifetime();
        let reserved = MAX_OUTPUT_EVENTS - MAX_TASK_WRITEBACKS - 1;
        assert!(world.lock().events.reserve_in_flight(reserved));
        let ticket = world.submit(hover_input(ctx, target, binding)).unwrap();
        assert_eq!(world.lock().events.available_slots(), MAX_TASK_WRITEBACKS);
        assert!(!world.lock().can_dispatch_now());
        let waiting = Barrier::new(2);
        let (tx, rx) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            scope.spawn(|| {
                let m = world.lock();
                // Invalidation cannot take the lock until the receiver enters its wait.
                waiting.wait();
                let Some(dispatch) = world.receive_simulation_locked(m) else { return };
                let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected hover") };
                assert_eq!(task.inputs.len(), 1);
                assert!(task.inputs[0].display_obsolete);
                assert!(matches!(task.inputs[0].payload, InputPayload::HoverScript(_)));
                world.complete_simulation(
                    dispatch.token,
                    SimulationCompletion {
                        build: task.build,
                        input_reports: vec![OrderedInputReport::HoverEvaluated {
                            ticket,
                            target,
                            binding,
                            intent: IntentSerial::new(1),
                            outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"obsolete")),
                        }],
                        ..Default::default()
                    },
                );
                tx.send(()).unwrap();
            });
            waiting.wait();
            if by_binding {
                world.invalidate_binding(binding);
            } else {
                world.invalidate_hover(target);
            }
            if rx.recv_timeout(Duration::from_secs(2)).is_err() {
                world.shutdown(false);
                panic!("invalidation did not wake the simulation thread");
            }
        });
        world.lock().events.release_unused_in_flight(reserved);
        assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
        assert!(!world.metrics().pickup_pinned);
        assert_eq!(world.take_events().len(), 1);
        assert_eq!(world.metrics().occupied_event_slots, 0);
    }
}

#[test]
fn hover_report_with_a_different_intent_cannot_publish_or_pin_text() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let target = HoverTargetId::new(1);
    let binding = world.next_binding_lifetime();
    let ticket = world.submit(hover_input(ctx, target, binding)).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected hover") };
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            build: task.build,
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket,
                target,
                binding,
                intent: IntentSerial::new(2),
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"wrong intent")),
            }],
            ..Default::default()
        },
    );
    assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Discarded));
    assert!(!world.metrics().pickup_pinned);
    assert_eq!(world.take_events().len(), 1);
}

#[test]
fn live_hover_without_a_publication_executes_but_drops_display() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let target = HoverTargetId::new(1);
    let binding = world.next_binding_lifetime();
    let ticket = world.submit(hover_input(ctx, target, binding)).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    drop(dispatch.work);
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket,
                target,
                binding,
                intent: IntentSerial::new(1),
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"no root")),
            }],
            ..Default::default()
        },
    );
    assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::ExecutedDisplayDropped));
    assert_eq!(world.take_events().len(), 1);
    assert_eq!(world.metrics().occupied_event_slots, 0);
}

#[test]
fn partial_reports_preserve_only_posted_tickets_and_allow_more_batches_in_the_same_world() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();
    let command = |serial| {
        OrderedInput::new(
            InputSerial::new(serial),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Command { binding, command: sample_war_taxes_command(FRA, false, true) },
        )
    };
    let tickets = world.submit_batch(vec![command(1), command(2), command(3)]).unwrap();
    let posted = tickets[0];
    assert!(!world.settle_posted_ticket(posted, TicketOutcome::Executed, None));
    assert!(!world.note_posted_ticket_postponed(posted));
    let first = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = first.work else { panic!("expected commands") };
    assert_eq!(batch.inputs.len(), 3);
    assert!(!world.note_posted_ticket_postponed(posted));
    assert!(!world.settle_posted_ticket(posted, TicketOutcome::Executed, None));
    let queued = world.submit(command(4)).unwrap();
    world.complete_simulation(
        first.token,
        SimulationCompletion {
            build: batch.build,
            input_reports: vec![
                OrderedInputReport::CommandPosted { ticket: posted, postponements: 1, settled: None },
                OrderedInputReport::CommandPosted { ticket: posted, postponements: 5, settled: Some(TicketOutcome::Executed) },
                OrderedInputReport::CommandPosted { ticket: queued, postponements: 1, settled: None },
            ],
            posted_updates: vec![PostedTicketUpdate::Settled { ticket: queued, outcome: TicketOutcome::Executed, settled_speed: None }],
            ..Default::default()
        },
    );
    assert_eq!(world.ticket_status(queued).unwrap().delivery, TicketDelivery::Queued);
    assert_eq!(world.ticket_status(queued).unwrap().outcome, None);
    assert_eq!(world.ticket_status(posted).unwrap().delivery, TicketDelivery::Posted { postponed_count: 1 });
    assert_eq!(world.ticket_status(posted).unwrap().outcome, None);
    for &ticket in &tickets[1..] {
        assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Discarded));
    }
    assert_eq!(world.take_events().len(), 3);
    assert_eq!(world.metrics().occupied_event_slots, 2);
    let next = world.submit(command(5)).unwrap();
    let second = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = second.work else { panic!("expected second batch") };
    assert_eq!(batch.inputs.iter().map(|i| i.ticket).collect::<Vec<_>>(), [queued, next]);
    world.complete_simulation(
        second.token,
        SimulationCompletion {
            build: batch.build,
            input_reports: [queued, next, posted].into_iter().map(|ticket| OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }).collect(),
            ..Default::default()
        },
    );
    assert!(world.note_posted_ticket_postponed(posted));
    assert!(world.settle_posted_ticket(posted, TicketOutcome::Executed, None));
    assert!(!world.settle_posted_ticket(posted, TicketOutcome::Executed, None));
    assert_eq!(world.ticket_status(posted).unwrap().delivery, TicketDelivery::Posted { postponed_count: 2 });
    assert_eq!(world.take_events().len(), 3);
    assert_eq!(world.metrics().occupied_event_slots, 0);
}

#[test]
fn shared_reads_survive_independent_rebinding_and_revocation() {
    let world = Executor::new();
    let root = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap().root();
    let key = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
    let request = |binding, intent| world.register_demand(root, key.clone(), binding, IntentSerial::new(intent)).unwrap();
    let a = request(world.next_binding_lifetime(), 1);
    let b = request(world.next_binding_lifetime(), 2);
    let answer = sample_dev_demand();
    let capture = |during: &dyn Fn()| {
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected a pure read") };
        assert_eq!(task.queries.as_slice(), std::slice::from_ref(&key));
        during();
        for query in task.queries {
            task.build.builder().insert_demand(query, answer.clone()).unwrap();
        }
        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    };
    capture(&|| {
        request(a.binding(), 1);
    });
    let lease = world.acquire().unwrap();
    assert_eq!(lease.read(&a), Some(&answer));
    assert_eq!(lease.read(&b), Some(&answer));
    world.invalidate_binding(a.binding());
    assert_eq!(lease.read(&a), None);
    assert_eq!(lease.read(&b), Some(&answer));
    assert_eq!(world.metrics().tracked_demands, 1);
    let replacement = request(b.binding(), 3);
    assert_eq!(lease.read(&b), None);
    assert_eq!(lease.read(&replacement), None);
    drop(lease);
    let late = world.next_binding_lifetime();
    capture(&|| {
        request(late, 4);
    });
    let c = request(late, 4);
    let lease = world.acquire().unwrap();
    assert_eq!(lease.read(&replacement), Some(&answer));
    assert_eq!(lease.read(&c), None);
    drop(lease);
    capture(&|| {});
    let lease = world.acquire().unwrap();
    assert_eq!(lease.read(&c), Some(&answer));
    world.invalidate_binding(late);
    world.invalidate_binding(b.binding());
    assert_eq!(world.metrics().tracked_demands, 0);
    assert_eq!(lease.read(&replacement), None);
}

#[test]
fn demand_capacity_refusals_preserve_registered_consumers() {
    use crate::drawing::publication::{MAX_DEMAND_BYTES, MAX_DEMAND_CONSUMERS};
    let world = Executor::new();
    let root = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap().root();
    let key = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
    let register = || world.register_demand(root, key.clone(), world.next_binding_lifetime(), IntentSerial::new(1));
    let first = register().unwrap();
    for _ in 1..MAX_DEMAND_CONSUMERS {
        register().unwrap();
    }
    assert!(matches!(register(), Err(DemandError::ConsumerCapacityExceeded(_))));
    world.invalidate_binding(first.binding());
    register().unwrap();
    let spec = Arc::new(ScriptedWindowTreeSpec {
        buttons: vec![ScriptedControlName::from("x".repeat(MAX_CONTENT_KEY_BYTES)); MAX_SCRIPTED_GUI_CONTROLS],
        ..Default::default()
    });
    let keys = (0..MAX_DEMAND_ENTRIES).map(|i| {
        DemandKey::new(
            DemandScope::HostWindow { host_window: ContentKey::new(format!("host_{i}")).unwrap(), scope: ScriptedHostScope::player(FRA) },
            PureOperation::CustomGuiWindow { spec: spec.clone() },
        )
    });
    let request = DemandRequest::replace_all(IntentSerial::new(2), world.next_binding_lifetime(), keys);
    assert!(matches!(world.request(request), Err(DemandError::ByteCapacityExceeded(CapacityError { limit: MAX_DEMAND_BYTES, .. }))));
    assert!(matches!(register(), Err(DemandError::ConsumerCapacityExceeded(_))));
    assert_eq!(world.metrics().tracked_demands, 1);
}

#[test]
fn paused_write_retries_over_an_older_publication_only_on_the_next_frame() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.lock().player_paused = true;
    let publish = |revision| {
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(task) = dispatch.work else { panic!("expected a capture") };
        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        assert_eq!(world.acquire().unwrap().root().revision, Revision::new(revision));
        assert!(world.is_active_context_publication_current_or_pending());
    };
    world.note_world_dirty(Revision::new(1));
    publish(1);
    world.note_world_dirty(Revision::new(2));
    let failed = world.receive_simulation().unwrap();
    assert!(matches!(failed.work, SimulationWork::PureDemand(_)));
    drop(failed.work);
    world.complete_simulation(failed.token, SimulationCompletion::default());
    assert_eq!(world.acquire().unwrap().root().revision, Revision::new(1));
    // receive_simulation blocks when its idle dispatch finds no work.
    assert!(Executor::try_dispatch_idle(&mut world.lock()).is_none());
    assert!(!world.is_active_context_publication_current_or_pending());
    world.retry_stalled_capture();
    assert!(world.lock().can_dispatch_now());
    publish(2);
}

#[test]
fn paused_initial_and_viewer_captures_retry_only_on_the_next_frame() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.lock().player_paused = true;
    let retry = || {
        assert!(world.pause_snapshot().is_paused());
        assert!(!world.is_active_context_publication_current_or_pending());
        let revision = Revision::new(1);
        world.note_world_dirty(revision);
        assert!(world.is_active_context_publication_current_or_pending());
        let first = world.receive_simulation().unwrap();
        assert!(matches!(first.work, SimulationWork::PureDemand(_)));
        assert!(world.is_active_context_publication_current_or_pending());
        drop(first.work);
        world.complete_simulation(first.token, SimulationCompletion::default());
        assert!(world.lock().pending_pure_root().is_none());
        assert!(Executor::try_dispatch_idle(&mut world.lock()).is_none());
        assert!(!world.is_active_context_publication_current_or_pending());

        world.retry_stalled_capture();
        assert!(world.lock().can_dispatch_now());
        let second = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(task) = second.work else { panic!("expected a capture retry") };
        world.complete_simulation(second.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        assert!(!world.lock().can_dispatch_now());
        assert!(world.is_active_context_publication_current_or_pending());
        assert_eq!(world.acquire().unwrap().root(), world.active_context().unwrap().root());
    };
    retry();
    world.switch_viewer(true, Viewer::Player(HAB)).unwrap();
    retry();
}

#[test]
fn paused_ordered_abort_rebuilds_the_applied_revision_immediately() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let hold = world.reserve_window_hold().unwrap();
    let binding = world.next_binding_lifetime();
    let intent = IntentSerial::new(1);
    let key = DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology));
    let request = DemandRequest::replace_all(intent, binding, [key.clone()]);
    assert_eq!(world.request(request.clone()).unwrap(), DemandOutcome::Pending);
    let capture = || {
        assert!(world.lock().can_dispatch_now());
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::PureDemand(mut task) = dispatch.work else { panic!("expected pure demand") };
        let meta = CheckedOutBuildMeta::from(&task.build);
        task.build.builder().insert_demand(key.clone(), sample_dev_demand()).unwrap();
        world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
        assert_eq!(world.request(request.clone()).unwrap(), DemandOutcome::Ready { root: meta.root });
        assert!(world.lock().last_pure_attempt.is_none());
        PureAttempt { epoch: meta.epoch, root: meta.root, generation: meta.demand_generation }
    };
    let first = capture();
    world.test_sync_scene();
    let ticket = world
        .submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(true))))
        .unwrap();
    let dispatch = world.receive_simulation().unwrap();
    assert!(matches!(dispatch.work, SimulationWork::OrderedInputs(_)));
    drop(dispatch.work);
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion { input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }], ..Default::default() },
    );
    assert!(world.pause_snapshot().is_paused());
    let root = PublicationRoot { revision: ctx.revision.next(), ..ctx.root() };
    assert_eq!(world.lock().ring.dirty_revision(), Some(root.revision));
    assert_eq!(capture(), PureAttempt { root, ..first });
    assert!(world.release_window_hold(hold));
}

#[test]
fn oversize_pure_capture_yields_to_time_then_retries_at_a_new_root() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();
    let capacity = MAX_PUBLICATION_VARIABLE_BYTES / (MAX_GAME_TEXT_BYTES + "rule_0000".len());
    let keys = (0..=capacity).map(|i| DemandKey::new(DemandScope::Viewer, PureOperation::Rule { key: ContentKey::new(format!("rule_{i:04}")).unwrap() }));
    let request = DemandRequest::replace_all(IntentSerial::new(1), binding, keys);
    let chunk = GameText::from_bytes(vec![b'x'; MAX_GAME_TEXT_BYTES]).unwrap();
    let fill = |task: &mut PureDemandTask| {
        let mut builder = task.build.builder();
        for (idx, q) in task.queries.iter().enumerate() {
            let result = builder.insert_demand(q.clone(), ResolvedDemand::Rule(RuleAnswer::Text(chunk.clone())));
            if idx < capacity {
                result.unwrap();
            } else {
                assert!(matches!(result, Err(DemandWriteError::Capacity(CapacityError { limit: MAX_PUBLICATION_VARIABLE_BYTES, .. }))));
            }
        }
    };
    assert_eq!(world.request(request.clone()).unwrap(), DemandOutcome::Pending);
    let first = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = first.work else { panic!("expected pure demand") };
    fill(&mut task);
    drop(task);
    world.complete_simulation(first.token, SimulationCompletion::default());
    assert_eq!(world.request(request.clone()).unwrap(), DemandOutcome::Pending);
    assert!(!world.lock().can_dispatch_now());
    assert!(world.mark_time_step_due(SESSION));
    let day = world.receive_simulation().unwrap();
    let SimulationWork::TimeStep(day_task) = day.work else { panic!("aborted capture starved the time step") };
    world.complete_simulation(day.token, SimulationCompletion { ran_session: true, build: day_task.build, ..Default::default() });
    assert!(world.lock().can_dispatch_now());
    let second = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = second.work else { panic!("expected retry at new revision") };
    fill(&mut task);
    world.complete_simulation(second.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    assert_eq!(world.request(request.clone()).unwrap(), DemandOutcome::Pending);
    assert!(!world.lock().can_dispatch_now(), "partial publication must converge too");

    world.note_world_dirty(Revision::new(2));
    assert!(world.lock().can_dispatch_now());
    let third = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(mut task) = third.work else { panic!("expected retry") };
    fill(&mut task);
    let q = task.queries.last().unwrap();
    let unavailable = ResolvedDemand::Unavailable(DemandUnavailable::BudgetExceeded);
    task.build.builder().insert_demand(q.clone(), unavailable.clone()).unwrap();
    let root = task.build.root();
    world.complete_simulation(third.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    assert_eq!(world.request(request).unwrap(), DemandOutcome::Ready { root });
    assert_eq!(world.acquire().unwrap().get_demand(q).unwrap().value, unavailable);
    assert!(!world.lock().demands.is_dirty());
    assert!(!world.lock().can_dispatch_now());
}

#[test]
fn stale_builds_cannot_cancel_or_publish_over_a_reused_slot() {
    let world = Executor::new();
    let root = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap().root();
    let mut ring = PublicationRing::new();
    let stale_cancel = ring.checkout_build(root, 0).unwrap();
    ring.revoke_all_and_release_storage(false);
    let stale_commit = ring.checkout_build(root, 0).unwrap();
    ring.revoke_all_and_release_storage(false);
    let aborted = ring.checkout_build(root, 0).unwrap();
    ring.abort_missing_build(aborted.slot, aborted.epoch, aborted.sequence());
    let live = ring.checkout_build(root, 0).unwrap();
    assert_eq!(stale_cancel.slot, live.slot);
    assert_eq!(stale_commit.slot, live.slot);
    assert_eq!(aborted.slot, live.slot);
    let seq = live.sequence();
    ring.cancel_build(stale_cancel);
    assert!(ring.commit_build(stale_commit, Vec::new()).is_none());
    ring.abort_missing_build(aborted.slot, aborted.epoch, aborted.sequence());
    assert!(ring.commit_build(aborted, Vec::new()).is_none());
    assert_eq!(ring.commit_build(live, Vec::new()).unwrap().sequence(), seq);
    assert_eq!(ring.current_revision_publication(&world.active_context().unwrap()).unwrap().sequence(), seq);
}

#[test]
fn initial_population_resets_an_unseen_wake_until_the_new_snapshot_is_ready() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let handle = world.progress_event();
    assert!(world.lock().unseen_by_main_poll);
    assert_ready(&world, true);
    let entered = &Barrier::new(2);
    thread::scope(|scope| {
        let (release, wait) = std::sync::mpsc::channel();
        let publisher = scope.spawn(|| {
            world.publish_initial(Revision::new(2), move |_| {
                entered.wait();
                let _ = wait.recv();
                Ok(())
            })
        });
        entered.wait();
        assert_ready(&world, false);
        assert!(matches!(world.acquire_normal(), ExplicitAccess::Unavailable));
        assert_eq!(world.pending_progress_event(), handle);
        assert_ready(&world, false);
        release.send(()).unwrap();
        publisher.join().unwrap().unwrap();
    });
    assert_ready(&world, true);
    assert_eq!(world.pending_progress_event(), handle);
}

#[test]
fn session_transitions_drop_pending_saves_after_unlocking_the_mailbox() {
    struct OnDrop(Arc<Executor>, Arc<AtomicBool>);
    impl Drop for OnDrop {
        fn drop(&mut self) {
            // Fail promptly instead of deadlocking if the transition still owns the lock.
            assert!(self.0.mailbox.try_lock().is_ok());
            assert_eq!(self.0.metrics().occupied_publication_slots, 0);
            self.1.store(true, Ordering::Release);
        }
    }
    let world = Arc::new(Executor::new());
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    for reset in [false, true] {
        world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let dropped = Arc::new(AtomicBool::new(false));
        let guard = OnDrop(world.clone(), dropped.clone());
        assert!(world.enqueue_autosave(Box::new(move || drop(guard))).is_ok());
        if reset {
            world.reset_world(true);
        } else {
            world.install_world(true, SessionId::FIRST, Viewer::Player(HAB)).unwrap();
        }
        assert!(dropped.load(Ordering::Acquire));
    }
}

#[test]
fn initial_population_blocks_reset_and_releases_its_slot_on_unwind() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = world.publish_initial(Revision::new(1), |_| panic!("population interrupted"));
    }));
    assert!(result.is_err());
    assert_eq!(world.metrics().occupied_publication_slots, 0);
    let entered = Barrier::new(2);
    let release = Barrier::new(2);
    thread::scope(|scope| {
        let publisher = scope.spawn(|| {
            world.publish_initial(Revision::new(1), |_| {
                entered.wait();
                release.wait();
                Ok(())
            })
        });
        entered.wait();
        let reset = scope.spawn(|| world.reset_world(false));
        let deadline = Instant::now() + Duration::from_secs(2);
        while world.lock().drains == 0 && !reset.is_finished() && Instant::now() < deadline {
            thread::yield_now();
        }
        let draining = world.lock().drains;
        let refused = world.publish_initial(Revision::new(2), |_| Ok(()));
        release.wait();
        assert_eq!(draining, 1);
        assert_eq!(refused, Err(PublishError::Revoked));
        assert!(publisher.join().unwrap().is_ok());
        reset.join().unwrap();
    });
    assert_eq!(world.lock().initial_publishes_in_flight, 0);
    assert!(world.active_context().is_none());
    assert_eq!(world.metrics().occupied_publication_slots, 0);
}

#[test]
fn province_ids_are_bounded_at_construction() {
    assert_eq!(ProvinceId::new(0), None);
    assert_eq!(ProvinceId::new(50_000).map(ProvinceId::get), Some(50_000));
    assert_eq!(ProvinceId::new(50_001), None);
    assert_eq!(ProvinceId::new(u32::MAX), None);
}

#[test]
fn admitted_window_demands_release_nested_spare_capacity() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let mut buttons = Vec::with_capacity(MAX_SCRIPTED_GUI_CONTROLS * 10);
    buttons.push("one".into());
    let child = ScriptedChildWindowSpec { name: "child".into(), is_scripted: false, subtree: ScriptedWindowTreeSpec { buttons, ..Default::default() } };
    let original = Arc::new(ScriptedWindowTreeSpec { children: vec![child], ..Default::default() });
    let scope = DemandScope::HostWindow { host_window: ContentKey::new("host").unwrap(), scope: ScriptedHostScope::player(FRA) };
    let key = DemandKey::new(scope, PureOperation::CustomGuiWindow { spec: original.clone() });
    world.request(DemandRequest::replace_all(IntentSerial::new(1), world.next_binding_lifetime(), [key])).unwrap();
    let snapshot = world.lock().demands.snapshot_queries();
    let PureOperation::CustomGuiWindow { spec } = &snapshot.queries[0].operation else { panic!("missing window") };
    assert_eq!(spec, &original);
    assert_eq!(spec.children[0].subtree.buttons.capacity(), 1);
}

#[test]
fn demand_writes_check_operation_tree_limits_and_skipped_subtrees() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();
    let name = ScriptedControlName::from("container");
    let scope = DemandScope::HostWindow { host_window: ContentKey::new("host").unwrap(), scope: ScriptedHostScope::player(FRA) };
    let child = ScriptedChildWindowSpec { name: name.clone(), is_scripted: false, subtree: Default::default() };
    let mut spec = ScriptedWindowTreeSpec { children: vec![child.clone(); MAX_SCRIPTED_GUI_CONTROLS], ..Default::default() };
    assert_eq!(spec.validate_bounds().unwrap(), 512);
    spec.children[0].subtree.buttons.push("extra".into());
    let oversized = DemandKey::new(scope.clone(), PureOperation::CustomGuiWindow { spec: Arc::new(spec) });
    let intent = IntentSerial::new(1);
    let capacity = CapacityError { limit: 512, requested: 513 };
    assert_eq!(world.request(DemandRequest::replace_all(intent, binding, [oversized.clone()])), Err(DemandError::CapacityExceeded(capacity)));
    let spec = ScriptedWindowTreeSpec { children: vec![ScriptedChildWindowSpec { is_scripted: true, ..child }], ..Default::default() };
    let wrong_scope = DemandKey::new(DemandScope::Viewer, PureOperation::CustomGuiWindow { spec: Arc::new(spec.clone()) });
    assert_eq!(world.request(DemandRequest::replace_all(intent, binding, [wrong_scope.clone()])), Err(DemandError::InvalidCustomGuiTree));
    let key = DemandKey::new(scope, PureOperation::CustomGuiWindow { spec: Arc::new(spec) });
    world
        .publish_initial(Revision::new(1), |builder| {
            assert_eq!(builder.insert_demand(key.clone(), ResolvedDemand::Rule(RuleAnswer::Flag(true))), Err(DemandWriteError::KindMismatch));
            let relations = DemandKey::new(DemandScope::Viewer, PureOperation::Relations { target: HAB });
            let wrong_country = ResolvedDemand::Relations(TargetRelationsSnapshot { target: TUR, entries: vec![] });
            assert_eq!(builder.insert_demand(relations, wrong_country), Err(DemandWriteError::KindMismatch));
            let empty = ScriptedWindowTreeEval::default();
            for (bad, err) in [(oversized, DemandWriteError::Capacity(capacity)), (wrong_scope, DemandWriteError::InvalidCustomGuiTree)] {
                assert_eq!(builder.insert_demand(bad, ResolvedDemand::CustomGuiWindow(empty.clone())), Err(err));
            }
            let tree =
                |gate, subtree| ScriptedWindowTreeEval { children: vec![ScriptedChildWindowEval { name: name.clone(), gate, subtree }], ..Default::default() };
            let mut insert = |eval| builder.insert_demand(key.clone(), ResolvedDemand::CustomGuiWindow(eval));
            let invalid = Err(DemandWriteError::InvalidCustomGuiTree);
            let valid = tree(CustomWindowGate::Passing, Some(empty.clone()));
            let mut renamed = valid.clone();
            renamed.children[0].name = "other".into();
            assert_eq!(insert(renamed), invalid);
            assert_eq!(insert(empty.clone()), invalid);
            assert_eq!(insert(tree(CustomWindowGate::Unscripted, Some(empty.clone()))), invalid);
            assert_eq!(insert(tree(CustomWindowGate::Passing, None)), invalid);
            for gate in [CustomWindowGate::HiddenByPotential, CustomWindowGate::MissingDefinition] {
                assert_eq!(insert(tree(gate, Some(empty.clone()))), invalid);
                insert(tree(gate, None))?;
            }
            let mut extra = ScriptedWindowTreeEval::default();
            extra.buttons.push(NamedButtonEval { name: "extra".into(), eval: ScriptedButtonEval::Hidden });
            assert_eq!(insert(tree(CustomWindowGate::Passing, Some(extra))), invalid);
            insert(valid)?;
            builder.insert_demand(key.clone(), ResolvedDemand::Unavailable(DemandUnavailable::MissingDefinition))
        })
        .unwrap();
    assert_eq!(world.acquire().unwrap().demands().len(), 1);
}

#[test]
fn viewer_actions_require_a_normal_country() {
    for tag in [Tag(0x0100_0000_0000_0000), Tag(0x0107_0001_0042_4552)] {
        assert!(tag.valid());
        assert_eq!(Viewer::Player(tag).acting_country(), None);
        assert_eq!(Viewer::Observe { session_sender: OBSERVE_SENDER, country_in_view: Some(tag) }.acting_country(), None);
    }
    assert_eq!(Viewer::Player(FRA).acting_country(), Some(FRA));
}

#[test]
fn stale_completions_cannot_advance_the_world_or_settle_current_tickets() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let pause = |serial| {
        OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(true)))
    };
    let ticket = world.submit(pause(1)).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected pause") };
    // Force a revocation that normal lifecycle transitions wait to perform.
    {
        let mut m = world.lock();
        m.ring.revoke_all_and_release_storage(false);
        let epoch = m.ring.epoch();
        m.events.revoke_and_release(epoch);
        m.tickets.revoke_all_for_world_reset();
        m.inputs.clear_and_release();
    }
    let queued = world.submit(pause(2)).unwrap();
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            advanced_revision: Some(Revision::new(10)),
            build: task.build,
            input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }],
            posted_updates: vec![PostedTicketUpdate::Settled { ticket: queued, outcome: TicketOutcome::Executed, settled_speed: None }],
            ..Default::default()
        },
    );
    assert_eq!(world.active_context(), Some(ctx));
    assert!(!world.pause_snapshot().is_paused());
    assert_eq!(world.ticket_status(queued).unwrap().outcome, None);
    assert_eq!(world.metrics().occupied_event_slots, 1);
    assert!(world.take_events().is_empty());

    let slotless = Executor::new();
    slotless.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    assert!(slotless.enqueue_autosave(Box::new(|| {})).is_ok());
    let dispatch = slotless.receive_simulation().unwrap();
    let SimulationWork::Save(save) = dispatch.work else { panic!("expected save") };
    save();
    slotless.lock().ring.revoke_all_and_release_storage(false);
    slotless.complete_simulation(dispatch.token, SimulationCompletion { advanced_revision: Some(Revision::new(10)), ..Default::default() });
    assert_eq!(slotless.active_context(), Some(ctx));
    assert_ready(&slotless, false);
}

#[test]
fn removing_the_last_demand_wakes_an_aborted_dirty_revision() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();
    world
        .request(DemandRequest::replace_scope(
            DemandScope::Viewer,
            IntentSerial::new(1),
            binding,
            [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)],
        ))
        .unwrap();
    let dispatch = world.receive_simulation().unwrap();
    drop(dispatch.work);
    world.complete_simulation(dispatch.token, SimulationCompletion::default());
    let mut m = world.lock();
    assert!(!m.can_dispatch_now());
    let Mailbox { ring, demands, .. } = &mut *m;
    let clear = DemandRequest::replace_all(IntentSerial::new(2), binding, []);
    let evaluation = handle_demand_request(ring, demands, Some(&ctx), clear).unwrap();
    assert!(!demands.is_dirty());
    assert!(evaluation.wake_worker);
    assert!(m.can_dispatch_now());
}

#[test]
fn in_flight_invalidation_tracks_only_dispatched_hovers_and_expires_with_the_batch() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();
    let target = HoverTargetId::new(1);
    let ticket = world.submit(hover_input(ctx, target, binding)).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected hover") };
    for id in 2..1024 {
        let other = HoverTargetId::new(id);
        let other_binding = world.next_binding_lifetime();
        world.invalidate_hover(other);
        world.invalidate_binding(other_binding);
        assert!(!world.lock().inputs.is_in_flight_hover_obsolete(other, other_binding));
    }
    assert!(!world.lock().inputs.is_in_flight_hover_obsolete(target, binding));
    world.invalidate_binding(binding);
    assert!(world.lock().inputs.is_in_flight_hover_obsolete(target, binding));
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            build: task.build,
            input_reports: vec![OrderedInputReport::HoverEvaluated {
                ticket,
                target,
                binding,
                intent: IntentSerial::new(1),
                outcome: HoverRouteOutcome::Resolved(sample_hover_content(b"obsolete")),
            }],
            ..Default::default()
        },
    );
    assert!(!world.lock().inputs.is_in_flight_hover_obsolete(target, binding));
    assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
    assert!(!world.metrics().pickup_pinned);
    assert_eq!(world.take_events().len(), 1);
}

#[test]
fn content_keys_preserve_game_text_and_validate_before_publication() {
    let raw = b"caf\xe9";
    let key = ContentKey::from_bytes(raw).unwrap();
    assert_eq!(key, ContentKey::new("caf\u{e9}").unwrap());
    assert_eq!(key.to_string(), "caf\u{e9}");
    assert_eq!(key.as_bytes(), raw);
    assert_eq!(ContentKey::try_from(key.to_scripted_name()).unwrap(), key);
    assert_eq!(ScriptedControlName::from(key).into_boxed_bytes().as_ref(), raw);
    assert_eq!(ContentKey::new("\u{e9}".repeat(256)).unwrap().byte_len(), 256);
    assert_eq!(ContentKey::from_bytes(b"x\0y"), Err(ScriptedNameError::InteriorNul));
    assert_eq!(ContentKey::try_from(ScriptedControlName::from(b"x\0y")), Err(ScriptedNameError::InteriorNul));
    assert_eq!(ContentKey::from_bytes([1; 257]), Err(ScriptedNameError::TooLong(CapacityError { limit: 256, requested: 257 })));
}

#[test]
fn published_tree_charges_names_and_visible_text_but_no_bytes_for_shield_values() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let spec = ScriptedWindowTreeSpec {
        buttons: vec!["flag".into()],
        icons: vec!["icon".into()],
        children: vec![ScriptedChildWindowSpec {
            name: "sub".into(),
            is_scripted: false,
            subtree: ScriptedWindowTreeSpec { text_boxes: vec!["label".into()], ..Default::default() },
        }],
        ..Default::default()
    };
    let mut eval = ScriptedWindowTreeEval {
        buttons: vec![NamedButtonEval {
            name: "flag".into(),
            eval: ScriptedButtonEval::Visible {
                enabled: true,
                appearance: ScriptedButtonAppearance::Shield { visual: ShieldVisual::from_nonnegative_tag(FRA).unwrap(), open_country: true },
            },
        }],
        icons: vec![NamedIconEval { name: "icon".into(), eval: ScriptedIconEval::Hidden }],
        children: vec![ScriptedChildWindowEval {
            name: "sub".into(),
            gate: CustomWindowGate::Unscripted,
            subtree: Some(ScriptedWindowTreeEval {
                text_boxes: vec![NamedTextBoxEval {
                    name: "label".into(),
                    eval: ScriptedTextBoxEval::Visible { text: GameText::from_bytes(b"caf\xe9").unwrap() },
                }],
                ..Default::default()
            }),
        }],
        ..Default::default()
    };
    assert_eq!(eval.variable_bytes(), 4 + 4 + 3 + 5 + 4);
    eval.icons[0].name = "wrong".into();
    assert!(eval.validate_against(&spec).is_err());
    eval.icons[0].name = "icon".into();
    let host = ScriptedHostScope::province(FRA, ScriptedProvince::some(0));
    assert!(host.has_province());
    let key = DemandKey::new(
        DemandScope::HostWindow { host_window: ContentKey::new("host").unwrap(), scope: host },
        PureOperation::CustomGuiWindow { spec: Arc::new(spec) },
    );
    world.publish_initial(Revision::new(1), |b| b.insert_demand(key, ResolvedDemand::CustomGuiWindow(eval))).unwrap();
    let key_bytes = "host".len() + "flagiconsublabel".len() + 3 * size_of::<ScriptedControlName>() + size_of::<ScriptedChildWindowSpec>();
    assert_eq!(world.acquire().unwrap().variable_bytes(), key_bytes + 20);
}

#[test]
fn observe_mode_keeps_the_sender_when_the_country_in_view_changes() {
    let viewer = Viewer::from_tags(OBSERVE_SENDER, Tag::default());
    assert_eq!(viewer, Viewer::Observe { session_sender: OBSERVE_SENDER, country_in_view: None });
    assert_eq!(viewer.seen_as(), OBSERVE_SENDER);
    assert_eq!(viewer.acting_country(), None);
    let viewing = Viewer::from_player(eu4_harmony_core_world::player::Player::Observes { own: OBSERVE_SENDER, in_view: Some(HAB) });
    assert_eq!(viewing.seen_as(), HAB);
    assert_eq!(viewing.sender_tag(), OBSERVE_SENDER);
    assert_eq!(viewing.acting_country(), Some(HAB));
}

#[test]
fn ordered_inputs_keep_the_expected_war_taxes_state_and_selective_slider_writeback() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let command = sample_war_taxes_command(FRA, true, false);
    let payloads = [
        InputPayload::Command { binding: world.next_binding_lifetime(), command },
        InputPayload::EconomyPreview(EconomyPreviewInput { any_country_page_open: false, selected_page: None, action: EconomyPricingAction::PageRecreated }),
    ];
    for (i, payload) in payloads.iter().enumerate() {
        world.submit(OrderedInput::new(InputSerial::new(i as u64 + 1), ctx.session, ctx.incarnation, ctx.viewer_serial, payload.clone())).unwrap();
    }
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected ordered inputs") };
    assert!(task.inputs.iter().map(|item| &item.payload).eq(&payloads));
    let update = EconomySliderWriteback::LandNaval { actor: FRA, land: Permille::new(250), naval: Permille::FULL };
    assert_eq!(update.actor(), FRA);
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            build: task.build,
            writebacks: vec![SimulationWriteback { root: None, kind: WritebackKind::EconomySliders(update) }],
            input_reports: task.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect(),
            ..Default::default()
        },
    );
    let batch = world.take_events();
    assert!(batch.events().iter().any(|ev| matches!(ev,PublicationEvent::Writeback(w) if w.kind==WritebackKind::EconomySliders(update))));
    batch.acknowledge();
}

#[test]
fn claimed_host_hover_keys_include_held_modifiers_and_distinguish_empty_outcomes() {
    use std::collections::{BTreeSet, HashSet};
    let op = |modifiers| PureOperation::PureHover { route: HoverRoute::ClaimedHostWindow, hit: sample_hover_hit("btn"), modifiers };
    let keys = [
        op(HeldModifiers::default()),
        op(HeldModifiers { shift: true, ..Default::default() }),
        op(HeldModifiers { ctrl: true, ..Default::default() }),
        op(HeldModifiers { alt: true, ..Default::default() }),
    ];
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), 4);
    assert_eq!(keys.iter().collect::<HashSet<_>>().len(), 4);
    let empty = ResolvedDemand::PureHover(HoverRouteOutcome::TerminatedClaimedEmpty);
    assert_ne!(empty, ResolvedDemand::PureHover(HoverRouteOutcome::Unhandled));
    assert_ne!(empty, ResolvedDemand::PureHover(HoverRouteOutcome::Resolved(HoverContent::empty())));
    assert_eq!(empty.variable_bytes(), 0);
    assert!(BindingLifetime::default().is_none());
}

#[test]
fn simulation_dispatch_posts_confirmed_movement_in_fifo_order_before_returning() {
    use crate::drawing::publication::{ArmyMissionKind, MapUnitId, MapUnitKind, MissionCancelKind, MissionCancelOrder, MissionCancelPrompt, UnitMove};
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let ExplicitAccess::Normal { lease: _lease, .. } = world.acquire_normal() else { panic!() };
    let binding = world.next_binding_lifetime();
    let unit = MapUnitId { kind: MapUnitKind::Navy, id: 5 };
    let destination = ProvinceId::new(3).unwrap();
    let armies = [7, 4].map(|id| MapUnitId { kind: MapUnitKind::Army, id });
    let prompt = MissionCancelPrompt {
        text: Default::default(),
        actor: FRA,
        destination,
        order: MissionCancelOrder::Direct { unit, shift: true, force_transport: false },
        kind: MissionCancelKind::DrillingLoad,
        cancel_armies: Box::new(armies),
    };
    let inputs = OrderedCommand::confirmed_mission_move(&prompt)
        .enumerate()
        .map(|(i, command)| {
            OrderedInput::new(InputSerial::new(i as u64 + 1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command })
        })
        .collect();
    let tickets = world.submit_batch(inputs).unwrap();
    assert_eq!(tickets.len(), 3);
    assert!(!world.ordered_inputs_drained());
    _lease.release();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(prefix) = dispatch.work else { panic!() };
    let mut expected = armies.map(|army| OrderedCommand::CancelUnitMission { actor: FRA, army, kind: ArmyMissionKind::Drilling }).to_vec();
    expected.push(OrderedCommand::MoveUnits { actor: FRA, destination, order: UnitMove::Direct { unit, shift: true, force_transport: false } });
    assert_eq!(prefix.inputs.len(), tickets.len());
    for ((item, ticket), command) in prefix.inputs.iter().zip(&tickets).zip(expected) {
        assert_eq!(item.ticket, *ticket);
        assert_eq!(item.payload, InputPayload::Command { binding, command });
    }
    let input_reports = prefix.inputs.iter().map(|item| OrderedInputReport::CommandPosted { ticket: item.ticket, postponements: 0, settled: None }).collect();
    world.complete_simulation(dispatch.token, SimulationCompletion { input_reports, build: prefix.build, ..Default::default() });
    assert!(world.ordered_inputs_drained());
    for ticket in tickets {
        assert_eq!(world.ticket_status(ticket).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
    }
}

#[test]
fn output_variable_bytes_follow_hover_discard_acknowledgment_and_reset() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let target = HoverTargetId::new(1);
    let binding = world.next_binding_lifetime();
    let outcome = HoverRouteOutcome::Resolved(sample_hover_content(b"unit"));
    let bytes = outcome.variable_bytes();
    assert!(bytes > 0);
    let push = || {
        let mut m = world.lock();
        assert!(m.events.reserve_in_flight(1));
        m.events.push_hover_reserved(Ticket::new(1), InputSerial::new(1), target, IntentSerial::new(1), binding, ctx.root(), outcome.clone());
    };
    push();
    assert_eq!(world.metrics().event_variable_bytes, bytes);
    let held = world.take_events();
    push();
    assert_eq!(world.metrics().event_variable_bytes, bytes * 2);
    assert_eq!(world.lock().events.discard_hover_target(target), 1);
    assert_eq!(world.metrics().event_variable_bytes, bytes);
    assert!(held.acknowledge());
    assert_eq!(world.metrics().event_variable_bytes, 0);
    push();
    let stale = world.take_events();
    push();
    world.lock().events.revoke_and_release(BindingEpoch::new(2));
    assert_eq!(world.metrics().event_variable_bytes, 0);
    assert!(!stale.acknowledge());
}

#[test]
fn simulation_dispatch_leaves_inputs_appended_during_the_first_batch_queued() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let ExplicitAccess::Normal { lease: _lease, .. } = world.acquire_normal() else { panic!() };
    let submit = |serial| {
        let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
        world.submit(OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap()
    };
    let count = MAX_INPUT_BATCH_PREFIX as u64;
    let initial: Vec<_> = (1..=count).map(submit).collect();
    _lease.release();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(prefix) = dispatch.work else { panic!() };
    let later = submit(count + 1);
    let executed: Vec<_> = prefix.inputs.iter().map(|item| item.ticket).collect();
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            build: prefix.build,
            input_reports: prefix.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect(),
            ..Default::default()
        },
    );
    assert_eq!(executed, initial);
    assert_eq!(world.pending_input_count(), 1);
    assert_eq!(world.ticket_status(later).unwrap().delivery, TicketDelivery::Queued);
}

#[test]
fn simulation_dispatch_waits_for_live_hovers_but_drains_obsolete_ones_before_movement() {
    use crate::drawing::publication::{MapUnitId, MapUnitKind, UnitMove};
    for obsolete in [false, true] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
        let target = HoverTargetId::new(1);
        let binding = world.next_binding_lifetime();
        let unit = MapUnitId { kind: MapUnitKind::Army, id: 5 };
        let order = UnitMove::Direct { unit, shift: false, force_transport: false };
        let command = OrderedCommand::MoveUnits { actor: FRA, destination: ProvinceId::new(3).unwrap(), order };
        let movement = OrderedInput::new(InputSerial::new(2), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command });
        let tickets = world.submit_batch(vec![hover_input(ctx, target, binding), movement]).unwrap();
        let completion = |inputs: &[DispatchedInput], build| {
            assert_eq!(inputs.iter().map(|i| i.ticket).collect::<Vec<_>>(), tickets);
            assert_eq!(inputs[0].display_obsolete, obsolete);
            SimulationCompletion {
                build,
                input_reports: vec![
                    OrderedInputReport::HoverEvaluated {
                        ticket: tickets[0],
                        target,
                        intent: IntentSerial::new(1),
                        binding,
                        outcome: HoverRouteOutcome::TerminatedClaimedEmpty,
                    },
                    OrderedInputReport::CommandPosted { ticket: tickets[1], postponements: 0, settled: None },
                ],
                ..Default::default()
            }
        };
        if obsolete {
            world.invalidate_hover(target);
        } else {
            let reserved = MAX_OUTPUT_EVENTS - MAX_TASK_WRITEBACKS - tickets.len();
            assert!(world.lock().events.reserve_in_flight(reserved));
            assert!(!world.lock().ordered_head_ready());
            world.lock().events.release_unused_in_flight(reserved);
            assert!(!world.ordered_inputs_drained());
            for ticket in &tickets {
                assert_eq!(world.ticket_status(*ticket).unwrap().delivery, TicketDelivery::Queued);
            }
        }
        lease.release();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        world.complete_simulation(dispatch.token, completion(&batch.inputs, batch.build));
        assert!(world.ordered_inputs_drained());
        assert_eq!(world.metrics().pickup_pinned, !obsolete);
        assert_eq!(world.ticket_status(tickets[0]).unwrap().outcome, Some(TicketOutcome::Executed));
        assert_eq!(world.ticket_status(tickets[1]).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
    }
}

#[test]
fn movement_submission_waits_for_a_later_hover_and_crosses_the_prefix_limit_intact() {
    use crate::drawing::publication::{MapUnitId, MapUnitKind, UnitMove};
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    let binding = world.next_binding_lifetime();
    let unit = MapUnitId { kind: MapUnitKind::Army, id: 5 };
    let order = UnitMove::Direct { unit, shift: false, force_transport: false };
    let command = OrderedCommand::MoveUnits { actor: FRA, destination: ProvinceId::new(3).unwrap(), order };
    let mut inputs = vec![OrderedInput::new(InputSerial::new(2), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command })];
    for i in 3..=MAX_INPUT_BATCH_PREFIX + 1 {
        inputs.push(OrderedInput::new(
            InputSerial::new(i as u64),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Pause(PauseInput::SetPlayerPaused(true)),
        ));
    }
    inputs.push(hover_input(ctx, HoverTargetId::new(1), binding));
    let tickets = world.submit_batch(inputs).unwrap();
    assert!(!world.ordered_inputs_drained());
    lease.release();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert_eq!(batch.inputs.iter().map(|item| item.ticket).collect::<Vec<_>>(), tickets);
    assert!(batch.inputs.iter().all(|item| item.submission_group == batch.inputs[0].submission_group));
    world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

#[test]
fn mixed_prefix_stops_before_a_mission_cancellation_that_would_lose_its_move() {
    use crate::drawing::publication::{ArmyMissionKind, MapUnitId, MapUnitKind, UnitMove};
    for (ordinary, short_on_slots) in [(31, false), (1, true)] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let binding = world.next_binding_lifetime();
        let army = MapUnitId { kind: MapUnitKind::Army, id: 7 };
        let order = UnitMove::Direct { unit: army, shift: false, force_transport: false };
        let commands = [
            OrderedCommand::CancelUnitMission { actor: FRA, army, kind: ArmyMissionKind::Drilling },
            OrderedCommand::MoveUnits { actor: FRA, destination: ProvinceId::new(3).unwrap(), order },
        ];
        let mut inputs: Vec<_> = std::iter::repeat_n(InputPayload::Pause(PauseInput::SetPlayerPaused(true)), ordinary)
            .chain(commands.into_iter().map(|command| InputPayload::Command { binding, command }))
            .enumerate()
            .map(|(i, payload)| OrderedInput::new(InputSerial::new(i as u64 + 1), ctx.session, ctx.incarnation, ctx.viewer_serial, payload))
            .collect();
        let movement = inputs.split_off(ordinary);
        let mut tickets = world.submit_batch(inputs).unwrap();
        tickets.extend(world.submit_batch(movement).unwrap());
        let reserved = if short_on_slots { MAX_OUTPUT_EVENTS - tickets.len() - MAX_TASK_WRITEBACKS - 1 } else { 0 };
        assert!(world.lock().events.reserve_in_flight(reserved));
        for expected in [&tickets[..ordinary], &tickets[ordinary..]] {
            let dispatch = world.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
            assert_eq!(batch.inputs.iter().map(|item| item.ticket).collect::<Vec<_>>(), expected);
            world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
            if short_on_slots && expected.len() == ordinary {
                assert!(!world.lock().ordered_head_ready());
                world.lock().events.release_unused_in_flight(reserved);
            }
        }
    }
}

#[test]
fn a_completed_batch_switches_viewer_before_the_next_capture_and_keeps_the_session_receipt() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let reader = world.acquire().unwrap();
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    lease.handoff_commands(SESSION).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::Commands(batch) = dispatch.work else { panic!() };
    let ticket = world.submit(hover_input(ctx, HoverTargetId::new(1), world.next_binding_lifetime())).unwrap();
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion { ran_session: true, build: batch.build, switched_viewer: Some(Viewer::Player(HAB)), ..Default::default() },
    );
    let active = world.active_context().unwrap();
    assert_eq!(active.viewer, Viewer::Player(HAB));
    assert_ne!(ctx.viewer_serial, active.viewer_serial);
    assert_eq!(active.revision, Revision::new(2));
    assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Revoked));
    assert!(reader.is_revoked());
    assert!(world.acquire().is_none());
    let fresh = world.receive_simulation().unwrap();
    let SimulationWork::PureDemand(task) = fresh.work else { panic!() };
    assert_eq!(task.build.root(), active.root());
    world.complete_simulation(fresh.token, SimulationCompletion { build: Some(task.build), ..Default::default() });
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
}

#[test]
fn idle_and_owned_deadlines_expire_with_the_world() {
    let world = Executor::new();
    let due = Instant::now();
    world.set_next_unpaused_day_due(Some(due));
    assert_eq!(world.next_unpaused_day_due(), Some(due));
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    world.set_next_unpaused_day_due(Some(due));
    world.device_reset(true);
    assert_eq!(world.next_unpaused_day_due(), Some(due));
    lease.handoff_commands(SESSION).unwrap();
    let dispatch = world.receive_simulation().unwrap();
    let later = due + Duration::from_millis(10);
    world.set_next_unpaused_day_due(Some(later));
    world.complete_simulation(dispatch.token, SimulationCompletion::default());
    assert_eq!(world.next_unpaused_day_due(), Some(later));
    world.reset_world(true);
    assert_eq!(world.next_unpaused_day_due(), None);
}

#[test]
fn a_blocked_ordered_head_hides_the_day_deadline_like_a_pause() {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let path = std::env::temp_dir().join(format!("harmony-day-due-hold-{}-{nonce}", std::process::id()));
    std::fs::write(&path, []).unwrap();
    let world = Executor::new();
    world.set_test_hold_inputs_file(Some(path.clone()));
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let due = Instant::now();
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    world.set_next_unpaused_day_due(Some(due));
    lease.release();
    assert_eq!(world.next_unpaused_day_due(), Some(due));

    let input =
        OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(false)));
    world.submit(input).unwrap();
    let held = world.next_unpaused_day_due();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(held, None);
    assert_eq!(world.next_unpaused_day_due(), None);
    let dispatch = world.receive_simulation().unwrap();
    world.complete_simulation(dispatch.token, SimulationCompletion::default());
    assert_eq!(world.next_unpaused_day_due(), Some(due));
}

#[test]
fn a_viewer_change_between_frames_does_not_consume_the_session_completion() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let ExplicitAccess::Normal { lease, .. } = world.acquire_normal() else { panic!() };
    lease.handoff_commands(SESSION).unwrap();
    world.with_viewer_access(|| panic!("session handoff owns the world"));
    let dispatch = world.receive_simulation().unwrap();
    world.complete_simulation(dispatch.token, SimulationCompletion { ran_session: true, ..Default::default() });
    world.with_viewer_access(|| {
        assert!(world.active_normal_lease_id().is_some());
        world.switch_viewer(true, Viewer::Player(HAB)).unwrap();
    });
    assert_eq!(world.active_normal_lease_id(), None);
    assert!(matches!(world.acquire_normal(), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
}

#[test]
fn full_country_index_and_province_domain_survive_relation_capacity_errors() {
    use crate::drawing::publication::{CountryRelationEntry, RelationFlags, MAX_PUBLISHED_COUNTRIES};
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world
        .publish_initial(Revision::new(1), |builder| {
            let culture = ContentKey::from_bytes([b'x'; MAX_CONTENT_KEY_BYTES]).unwrap();
            builder.fill_provinces((1..=50_000).rev().map(|id| ProvinceSummary {
                displayable_siege: None,
                id: ProvinceId::new(id).unwrap(),
                owner: Some(FRA),
                controller: Some(HAB),
                base_tax_milli: 1000,
                base_manpower_milli: 0,
                base_production_milli: 0,
                culture: culture.clone(),
                state_flags: ProvinceStateFlags::from_bits(ProvinceStateFlags::OCCUPIED),
                visibility: ProvinceVisibility::Fogged,
            }))?;
            let tags = (0..MAX_PUBLISHED_COUNTRIES).map(|i| Tag(0x0100_0000_0041_5246 + ((i as u64) << 32)));
            builder.fill_countries(
                tags.clone().rev().map(|tag| CountrySummary {
                    interesting_to_viewer: false,
                    known_to_viewer: true,
                    great_power: false,
                    capital_position: None,
                    tag,
                    overlord: None,
                    capital: None,
                    owned_provinces: 0,
                    prestige_milli: 0,
                    treasury_milli: 0,
                    adm_power: 0,
                    dip_power: 0,
                    mil_power: 0,
                    war_taxes_raised: false,
                }),
                tags.rev(),
            )?;
            let mut exceeded = false;
            for i in 0..MAX_DEMAND_ENTRIES {
                let target = Tag(FRA.0 + ((i as u64) << 32));
                let entries =
                    vec![
                        CountryRelationEntry { other: TUR, opinion_of_other: -150, other_opinion_of_target: 99, relation_flags: RelationFlags::default() };
                        MAX_PUBLISHED_COUNTRIES
                    ];
                let result = builder.insert_demand(
                    DemandKey::new(DemandScope::Viewer, PureOperation::Relations { target }),
                    ResolvedDemand::Relations(TargetRelationsSnapshot { target, entries }),
                );
                if matches!(result, Err(DemandWriteError::Capacity(_))) {
                    exceeded = true;
                    break;
                }
                result?;
            }
            assert!(exceeded);
            Ok(())
        })
        .unwrap();
    let lease = world.acquire().unwrap();
    assert_eq!(lease.countries().summaries().len(), MAX_PUBLISHED_COUNTRIES);
    let last = Tag(0x0100_7ffe_0041_5246);
    assert_eq!(lease.countries().active_order()[0], last);
    assert!(lease.countries().contains_tag(last));
    assert!(!lease.countries().contains_tag(Tag(last.0 + 1)));
    assert_eq!(lease.provinces().entries().len(), 50_000);
    assert_eq!(lease.provinces().get(ProvinceId::new(50_000).unwrap()).unwrap().controller, Some(HAB));
}

#[test]
fn invalid_scripted_names_refuse_single_inputs_and_whole_batches_before_reserving_tickets() {
    use crate::drawing::publication::{DecisionSeed, MAX_SCRIPTED_NAME_LEN};
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let input = |serial, command| {
        OrderedInput::new(
            InputSerial::new(serial),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Command { binding: BindingLifetime::NONE, command },
        )
    };
    let decision = |decision_name| OrderedCommand::ExecuteDecision { actor: FRA, decision_name, seed: DecisionSeed(0) };
    let button = |name: ScriptedControlName| OrderedCommand::CustomButton(ScriptedHostScope::player(FRA).click_payload(name));
    for bytes in [Vec::new(), b"x\0y".to_vec(), vec![b'x'; MAX_SCRIPTED_NAME_LEN + 1]] {
        for invalid in [button(bytes.clone().into()), decision(bytes.into())] {
            assert_eq!(world.submit(input(2, invalid.clone())), Err(SubmitRefusal::InvalidName));
            assert_eq!(world.submit_batch(vec![input(1, decision("x".into())), input(2, invalid)]), Err(SubmitRefusal::InvalidName));
            assert_eq!(world.metrics().occupied_event_slots, 0);
        }
    }
    let longest = ScriptedControlName::from(vec![b'x'; MAX_SCRIPTED_NAME_LEN]);
    assert!(world.submit_batch(vec![input(1, decision(longest.clone())), input(2, button(longest))]).is_ok());
}

#[test]
fn invalid_window_and_control_names_refuse_the_entire_demand() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let request = |host_window, name| {
        let scope = DemandScope::HostWindow { host_window, scope: ScriptedHostScope::player(FRA) };
        let child = ScriptedChildWindowSpec { name, is_scripted: true, subtree: Default::default() };
        let spec = ScriptedWindowTreeSpec { children: vec![child], ..Default::default() };
        let keys = [
            DemandKey::new(DemandScope::Viewer, PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)),
            DemandKey::new(scope, PureOperation::CustomGuiWindow { spec: Arc::new(spec) }),
        ];
        world.request(DemandRequest::replace_all(IntentSerial::new(1), BindingLifetime::NONE, keys))
    };
    let host = ContentKey::new("host").unwrap();
    assert_eq!(request(ContentKey::default(), "child".into()), Err(DemandError::InvalidCustomGuiTree));
    assert_eq!(request(host.clone(), "".into()), Err(DemandError::InvalidCustomGuiTree));
    assert_eq!(request(host.clone(), "x\0y".into()), Err(DemandError::InvalidCustomGuiTree));
    assert_eq!(world.metrics().tracked_demands, 0);
    assert_eq!(request(host, "child".into()), Ok(DemandOutcome::Pending));
    assert_eq!(world.metrics().tracked_demands, 2);
}

#[test]
fn holds_are_bounded_and_do_not_alias_after_reset() {
    let world = Executor::new();
    assert!(world.reserve_window_hold().is_none());
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let ids: Vec<_> = (0..MAX_WINDOW_HOLDS).map(|_| world.reserve_window_hold().unwrap()).collect();
    assert!(ids.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(world.reserve_window_hold().is_none());
    assert!(world.release_window_hold(ids[1]));
    assert!(!world.release_window_hold(ids[1]));
    assert!(world.reserve_window_hold().unwrap() > ids[MAX_WINDOW_HOLDS - 1]);
    world.reset_world(true);
    assert_eq!(world.pause_snapshot(), PauseSnapshot::default());
    world.install_world(true, SessionId::FIRST.next(), Viewer::Player(HAB)).unwrap();
    assert!(world.reserve_window_hold().unwrap() > ids[MAX_WINDOW_HOLDS - 1]);
    assert!(!world.release_window_hold(ids[0]));
}

#[test]
fn ordered_release_preserves_other_windows_and_resume_clears_through_admission() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let first = world.reserve_window_hold().unwrap();
    let second = world.reserve_window_hold().unwrap();
    let submit = |serial, op| {
        world.submit(OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(op))).unwrap()
    };
    let finish = |expected: PauseSnapshot| {
        world.test_sync_scene();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!("expected ordered pauses") };
        let input_reports = task
            .inputs
            .iter()
            .map(|i| {
                assert!(world.apply_dispatched_pause(i.ticket, |_| true));
                OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }
            })
            .collect();
        assert_eq!(world.pause_snapshot(), expected);
        task.build
            .as_mut()
            .unwrap()
            .builder()
            .set_time(PublishedTime {
                pause: PauseSnapshot { player_paused: expected.player_paused, native_window_holds: 2, ordered_window_holds: 0 },
                ..Default::default()
            })
            .unwrap();
        world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
        let published = world.acquire().unwrap().time().pause;
        assert_eq!(published.active_window_holds(), expected.active_window_holds() + 2);
        assert_eq!(published.player_paused, expected.player_paused);
        drop(world.take_events());
    };
    submit(1, PauseInput::SetPlayerPaused(true));
    submit(2, PauseInput::ReleaseWindowHold(first));
    finish(PauseSnapshot { player_paused: true, native_window_holds: 0, ordered_window_holds: 1 });
    assert!(!world.has_window_hold(first));
    assert!(world.has_window_hold(second));
    submit(3, PauseInput::ReleaseWindowHold(second));
    finish(PauseSnapshot { player_paused: true, native_window_holds: 0, ordered_window_holds: 0 });
    let before = world.reserve_window_hold().unwrap();
    submit(4, PauseInput::ResumeAll);
    let before_dispatch = world.reserve_window_hold().unwrap();
    finish(PauseSnapshot { player_paused: false, native_window_holds: 0, ordered_window_holds: 1 });
    assert!(!world.has_window_hold(before));
    assert!(world.has_window_hold(before_dispatch));
}

#[test]
fn switching_viewers_revokes_a_queued_release_without_stranding_the_window_pause() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let hold = world.reserve_window_hold().unwrap();
    let release = world
        .submit(OrderedInput::new(
            InputSerial::new(1),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            InputPayload::Pause(PauseInput::ReleaseWindowHold(hold)),
        ))
        .unwrap();
    world.switch_viewer(true, Viewer::Player(HAB)).unwrap();
    assert_eq!(world.ticket_status(release).unwrap().outcome, Some(TicketOutcome::Revoked));
    assert_eq!(world.pause_snapshot().active_window_holds(), 0);
    assert!(!world.release_window_hold(hold));
}

#[test]
fn reversed_pause_reports_settle_in_dispatch_order_and_publish_the_last_pause() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let tickets = [false, true].map(|paused| {
        let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(paused));
        world.submit(OrderedInput::new(InputSerial::new(1 + u64::from(paused)), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap()
    });
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
    let input_reports = tickets.into_iter().rev().map(|ticket| OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }).collect();
    world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });

    let batch = world.take_events();
    assert_eq!(batch.len(), tickets.len());
    for (event, ticket) in batch.events().iter().zip(tickets) {
        let PublicationEvent::Receipt(receipt) = event else { panic!() };
        assert_eq!(receipt.ticket, ticket);
        assert_eq!(
            receipt.transition,
            ReceiptTransition::Settled {
                outcome: TicketOutcome::Executed,
                postponed_count: 0,
                applied_revision: Some(ctx.revision.next()),
                settled_speed: None
            }
        );
    }
    assert!(world.pause_snapshot().player_paused);
    assert_eq!(world.acquire().unwrap().time().pause, world.pause_snapshot());
}

#[test]
fn reported_pauses_and_their_receipts_share_the_same_publication() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let first = world.reserve_window_hold().unwrap();
    let second = world.reserve_window_hold().unwrap();
    for (serial, op, expected) in [
        (1, PauseInput::SetPlayerPaused(true), PauseSnapshot { player_paused: true, native_window_holds: 0, ordered_window_holds: 2 }),
        (2, PauseInput::ReleaseWindowHold(first), PauseSnapshot { player_paused: true, native_window_holds: 0, ordered_window_holds: 1 }),
        (3, PauseInput::ResumeAll, PauseSnapshot::default()),
    ] {
        let ticket =
            world.submit(OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(op))).unwrap();
        world.test_sync_scene();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!() };
        task.build
            .as_mut()
            .unwrap()
            .builder()
            .set_time(PublishedTime {
                pause: PauseSnapshot { player_paused: serial > 1, native_window_holds: 0, ordered_window_holds: 0 },
                ..Default::default()
            })
            .unwrap();
        let input_reports = vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }];
        world.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports, ..Default::default() });
        assert_eq!(world.take_events().len(), 1);
        assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
        assert_eq!(world.pause_snapshot(), expected);
        assert_eq!(world.acquire().unwrap().time().pause, expected);
    }
    assert!(!world.has_window_hold(second));
}

#[test]
fn native_pause_leaves_the_mailbox_available_and_preserves_concurrent_holds() {
    for op in [PauseInput::SetPlayerPaused(true), PauseInput::ResumeAll] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let old = world.reserve_window_hold().unwrap();
        let ticket = world.submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(op))).unwrap();
        let dispatch = world.receive_simulation().unwrap();
        let after_dispatch = world.reserve_window_hold().unwrap();
        let mut reserved = None;
        assert!(world.apply_dispatched_pause(ticket, |native| {
            assert_eq!(native, op);
            assert!(world.mailbox.try_lock().is_ok());
            reserved = thread::scope(|scope| scope.spawn(|| world.reserve_window_hold()).join().unwrap());
            true
        }));
        let hold = reserved.unwrap();
        assert_eq!(world.has_window_hold(old), op != PauseInput::ResumeAll);
        assert!(world.has_window_hold(after_dispatch));
        assert!(world.has_window_hold(hold));
        assert_eq!(world.pause_snapshot().player_paused, matches!(op, PauseInput::SetPlayerPaused(true)));
        world.complete_simulation(
            dispatch.token,
            SimulationCompletion { input_reports: vec![OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed }], ..Default::default() },
        );
    }
}

#[test]
fn unloading_preserves_cargo_order_with_independent_receipts_and_releases_the_slot() {
    use crate::drawing::publication::{
        MapUnitId, MapUnitKind, Publication, PublicationBuilder, PublicationSeq, PublishedMapUnit, PublishedMapUnits, UnitMove, UnitSortKey,
    };
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let mut slot = Publication::new_placeholder(ctx.root(), PublicationSeq::new(1));
    let fleet = MapUnitId { kind: MapUnitKind::Navy, id: 9 };
    let cargo = [3, 1].map(|id| MapUnitId { kind: MapUnitKind::Army, id });
    let dest = ProvinceId::new(2).unwrap();
    let unit = PublishedMapUnit {
        id: fleet,
        owner: FRA,
        province: ProvinceId::new(1).unwrap(),
        next_path_province: None,
        in_combat: false,
        displayable_battle: None,
        displayable_siege: None,
        stack_slot: 0,
        world_pos: [0; 3],
        sort_key: UnitSortKey { regiment_count: 3, strength_milli: 3000 },
        selectable: false,
        embarked: false,
        locked: false,
        retreating: false,
        transport_capacity: 1,
        aboard: Box::new(cargo),
        aboard_complete: true,
    };
    PublicationBuilder::wrap(&mut slot)
        .set_player(PublishedPlayerState { map_units: PublishedMapUnits { entries: Box::new([unit]), complete: false }, ..Default::default() })
        .unwrap();
    assert!(!slot.map_units_complete());
    assert_eq!(slot.variable_bytes(), size_of::<PublishedMapUnit>() + size_of_val(&cargo));
    let binding = world.next_binding_lifetime();
    let commands = slot.map_units()[0]
        .unload_orders(dest, true)
        .enumerate()
        .map(|(i, command)| {
            assert_eq!(command, OrderedCommand::MoveUnits { actor: FRA, destination: dest, order: UnitMove::Unload { fleet, army: cargo[i], shift: true } });
            OrderedInput::new(InputSerial::new(1 + i as u64), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command })
        })
        .collect();
    slot.recycle();
    assert!(slot.map_units().is_empty());
    assert!(slot.map_units_complete());
    assert_eq!(slot.variable_bytes(), 0);
    let tickets = world.submit_batch(commands).unwrap();
    assert_eq!(tickets.len(), 2);
    assert_ne!(tickets[0], tickets[1]);
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!("missing unload orders") };
    assert_eq!(batch.inputs.iter().map(|v| v.ticket).collect::<Vec<_>>(), tickets);
    world.complete_simulation(
        dispatch.token,
        SimulationCompletion {
            build: batch.build,
            input_reports: vec![
                OrderedInputReport::CommandPosted { ticket: tickets[0], postponements: 0, settled: None },
                OrderedInputReport::RefusedBeforePost { ticket: tickets[1], outcome: TicketOutcome::Rejected },
            ],
            ..Default::default()
        },
    );
    assert_eq!(world.ticket_status(tickets[0]).unwrap().delivery, TicketDelivery::Posted { postponed_count: 0 });
    assert!(world.settle_posted_ticket(tickets[0], TicketOutcome::Executed, None));
    assert!(!world.settle_posted_ticket(tickets[0], TicketOutcome::Executed, None));
    let batch = world.take_events();
    assert_eq!(batch.len(), 3);
    let receipts = batch
        .events()
        .iter()
        .map(|event| {
            let PublicationEvent::Receipt(receipt) = event else { panic!() };
            (receipt.ticket, receipt.transition)
        })
        .collect::<Vec<_>>();
    assert_eq!(
        receipts,
        [
            (tickets[0], ReceiptTransition::Posted),
            (tickets[1], ReceiptTransition::Settled { outcome: TicketOutcome::Rejected, postponed_count: 0, applied_revision: None, settled_speed: None }),
            (
                tickets[0],
                ReceiptTransition::Settled { outcome: TicketOutcome::Executed, postponed_count: 0, applied_revision: Some(ctx.revision), settled_speed: None }
            ),
        ]
    );
    assert_eq!(world.ticket_status(tickets[1]).unwrap().outcome, Some(TicketOutcome::Rejected));
}

#[test]
fn pending_gui_allows_earlier_inputs_and_pure_reads_but_blocks_saves_and_sessions() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let input = || {
        OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Pause(PauseInput::SetPlayerPaused(false)))
    };
    let earlier = world.submit(input()).unwrap();
    let first = world.reserve_admission_orders(2).unwrap();
    let later = world.submit(input()).unwrap();
    world.defer_time_step(SESSION, 0.25);
    world.request_paused_commands_after_ordered(SESSION);
    assert!(world.enqueue_autosave(Box::new(|| {})).is_ok());

    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert_eq!(batch.inputs.len(), 1);
    assert_eq!(batch.inputs[0].ticket, earlier);
    world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
    assert!(!world.sim_active());
    assert!(Executor::try_dispatch_idle(&mut world.lock()).is_none());
    let binding = world.next_binding_lifetime();
    world
        .request(DemandRequest::replace_scope(
            DemandScope::Viewer,
            IntentSerial::new(1),
            binding,
            [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)],
        ))
        .unwrap();
    finish_omitted_war_taxes(&world);

    let mut expected = world.submit_batch_with_first_order(vec![input(), input()], Some(first)).unwrap();
    expected.push(later);
    assert!(!world.sim_active());
    world.set_pending_gui_head_order(None);
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    assert!(batch.inputs.iter().map(|item| item.ticket).eq(expected));
    assert!(batch.inputs.iter().map(|item| item.admission_order).eq(first..first + 3));
    world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
}

#[test]
fn later_display_inputs_cannot_overtake_or_starve_a_due_session() {
    for paused in [false, true] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let submit = || {
            world
                .submit(OrderedInput::new(
                    world.next_input_serial(),
                    ctx.session,
                    ctx.incarnation,
                    ctx.viewer_serial,
                    InputPayload::Pause(PauseInput::SetPlayerPaused(false)),
                ))
                .unwrap()
        };
        let arm = || if paused { world.request_paused_commands_after_ordered(SESSION) } else { world.defer_time_step(SESSION, 0.25) };
        let before = submit();
        arm();
        let after = submit();
        arm();
        let first = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = first.work else { panic!() };
        assert_eq!(batch.inputs.len(), 1);
        assert_eq!(batch.inputs[0].ticket, before);
        submit();
        world.complete_simulation(first.token, SimulationCompletion { build: batch.build, ..Default::default() });
        assert!(!world.lock().ordered_head_ready());
        let due = world.receive_simulation().unwrap();
        let build = match due.work {
            SimulationWork::TimeStep(step) if !paused => step.build,
            SimulationWork::Commands(commands) if paused => commands.build,
            _ => panic!("later input overtook the due session"),
        };
        world.complete_simulation(due.token, SimulationCompletion { build, ..Default::default() });
        world.test_sync_scene();
        let next = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = next.work else { panic!() };
        assert_eq!(batch.inputs.len(), 2);
        assert_eq!(batch.inputs[0].ticket, after);
        world.complete_simulation(next.token, SimulationCompletion { build: batch.build, ..Default::default() });
    }
}

#[test]
fn full_mixed_movement_group_drains_with_half_the_ledger_already_posted() {
    use crate::drawing::publication::{MapUnitId, MapUnitKind, MissionMoveConfirmation, UnitMove};
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let binding = world.next_binding_lifetime();
    let unit = MapUnitId { kind: MapUnitKind::Army, id: 1 };
    let destination = ProvinceId::new(1).unwrap();
    let input =
        |command| OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command });
    let direct = || input(OrderedCommand::MoveUnits { actor: FRA, destination, order: UnitMove::Direct { unit, shift: false, force_transport: false } });
    let mut posted = Vec::new();
    for mixed in [false, true] {
        let mut inputs = Vec::new();
        for _ in 1..MAX_ORDERED_INPUTS {
            inputs.push(if mixed {
                input(OrderedCommand::ConfirmMissionCancelMove(MissionMoveConfirmation {
                    actor: FRA,
                    moving_unit: unit,
                    armies: Box::new([]),
                    destination,
                    shift: false,
                }))
            } else {
                direct()
            });
        }
        inputs.push(direct());
        posted.extend(world.submit_batch(inputs).unwrap());
        let dispatch = Executor::try_dispatch_idle(&mut world.lock()).expect("full movement group must fit");
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        assert_eq!(batch.inputs.len(), 256);
        let input_reports = batch.inputs.iter().map(|i| OrderedInputReport::CommandPosted { ticket: i.ticket, postponements: 0, settled: None }).collect();
        world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, input_reports, ..Default::default() });
        assert!(world.take_events().acknowledge());
        assert_eq!(world.metrics().occupied_event_slots, posted.len());
    }
    for ticket in posted {
        assert!(world.settle_posted_ticket(ticket, TicketOutcome::Executed, None));
    }
    assert!(world.take_events().acknowledge());
    assert_eq!(world.metrics().occupied_event_slots, 0);
}

#[test]
fn due_sessions_hold_back_native_posts_even_with_an_empty_ordered_queue() {
    use super::super::sim_loop::ready_for_ordered_session_post;
    let _guard = crate::drawing::panels::test_publication_lock();
    let world = &super::super::WORLD_EXECUTOR;
    for paused in [false, true] {
        world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let slots = world.saturate_events();
        if paused {
            world.request_paused_commands_after_ordered(SESSION);
        } else {
            world.defer_time_step(SESSION, 0.25);
        }
        assert!(world.ordered_inputs_drained());
        assert!(!ready_for_ordered_session_post());
        world.release_events(slots);
        let dispatch = world.receive_simulation().unwrap();
        assert!(matches!(dispatch.work, SimulationWork::TimeStep(_) | SimulationWork::Commands(_)));
        world.complete_simulation(dispatch.token, SimulationCompletion::default());
    }
}

#[test]
fn ready_sessions_capture_changing_demands_before_a_pure_read() {
    for paused in [false, true] {
        let world = Executor::new();
        world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        let binding = world.next_binding_lifetime();
        if paused {
            world.request_paused_commands_after_ordered(SESSION);
        } else {
            world.defer_time_step(SESSION, 0.25);
        }
        for n in 1..=8 {
            world
                .request(DemandRequest::replace_scope(
                    DemandScope::Viewer,
                    IntentSerial::new(n),
                    binding,
                    [PureOperation::Development(eu4_harmony_core_world::domain::development::Query::Technology)],
                ))
                .unwrap();
        }
        assert!(world.lock().pending_pure_root().is_some());
        let dispatch = world.receive_simulation().unwrap();
        let demands = match dispatch.work {
            SimulationWork::Commands(t) if paused => t.demands,
            SimulationWork::TimeStep(t) if !paused => t.demands,
            _ => panic!("pure demand overtook a ready session"),
        };
        assert_eq!(demands.len(), 1);
        world.complete_simulation(dispatch.token, SimulationCompletion::default());
    }
}

#[test]
fn autonomous_step_uses_the_active_session_and_reserves_the_next_revision() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.set_active_session(Some(SESSION));
    world.sync_native_player_paused(true);
    world.set_next_unpaused_day_due(Some(Instant::now()));
    assert!(!world.lock().can_dispatch_now());
    assert!(matches!(world.acquire_normal_if(false), ExplicitAccess::Display));
    let slots = world.saturate_events();
    world.sync_native_player_paused(false);
    assert!(!world.lock().can_dispatch_now());
    assert!(Executor::try_dispatch_idle(&mut world.lock()).is_none());
    world.release_events(slots);
    assert!(world.lock().can_dispatch_now());
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::TimeStep(step) = dispatch.work else { panic!() };
    assert_eq!(step.session, SESSION);
    assert_eq!(step.seconds, 0.0);
    assert!(step.check_session);
    assert_eq!(step.max_writebacks, MAX_TASK_WRITEBACKS);
    assert_eq!(step.build.as_ref().unwrap().root().revision, ctx.revision.next());
    world.complete_simulation(dispatch.token, SimulationCompletion { ran_session: true, build: step.build, ..Default::default() });
    assert!(!world.lock().can_dispatch_now());
    assert!(matches!(world.acquire_normal_if(false), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
}

#[test]
fn only_unsettled_posts_in_a_paused_session_schedule_commands_without_a_main_frame() {
    for (paused, settled) in [(true, None), (true, Some(TicketOutcome::Executed)), (false, None)] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        world.set_active_session(Some(SESSION));
        world.sync_native_player_paused(paused);
        let payload = InputPayload::Command { binding: world.next_binding_lifetime(), command: sample_war_taxes_command(FRA, false, true) };
        let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
        let first = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = first.work else { panic!() };
        assert!(world.lock().due_paused_commands.is_none());
        let report = OrderedInputReport::CommandPosted { ticket, postponements: 0, settled };
        world.complete_simulation(first.token, SimulationCompletion { input_reports: vec![report], build: batch.build, ..Default::default() });
        if !paused || settled.is_some() {
            assert!(world.lock().due_paused_commands.is_none());
            continue;
        }
        {
            let mut m = world.lock();
            let due = m.due_paused_commands.as_ref().unwrap();
            assert_eq!(due.session, SESSION);
            assert_eq!(due.through_admission, m.next_admission_order);
            assert!(m.can_dispatch_now());
        }
        let next = world.receive_simulation().unwrap();
        let SimulationWork::Commands(commands) = next.work else { panic!() };
        assert!(commands.deferred_from_ordered);
        assert_eq!(commands.session, SESSION);
        world.complete_simulation(next.token, SimulationCompletion { ran_session: true, build: commands.build, ..Default::default() });
        assert!(world.lock().due_paused_commands.is_none());
    }
}

#[test]
fn paused_post_chains_into_commands_before_scene_sync() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.sync_native_player_paused(true);
    let payload = InputPayload::Command { binding: world.next_binding_lifetime(), command: sample_war_taxes_command(FRA, false, true) };
    let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
    let first = world.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(batch) = first.work else { panic!() };
    world.request_paused_commands_after_ordered(SESSION);
    let report = OrderedInputReport::CommandPosted { ticket, postponements: 0, settled: None };
    world.complete_simulation(first.token, SimulationCompletion { input_reports: vec![report], build: batch.build, ..Default::default() });
    assert!(!world.lock().awaiting_scene());
    assert!(matches!(world.acquire_normal_if(false), ExplicitAccess::Display));
    let next = world.receive_simulation().unwrap();
    let SimulationWork::Commands(commands) = next.work else { panic!() };
    assert!(commands.deferred_from_ordered);
    assert_eq!(commands.session, SESSION);
    world.complete_simulation(next.token, SimulationCompletion { ran_session: true, build: commands.build, ..Default::default() });
    assert!(world.lock().pending_scene_sync);
    assert!(matches!(world.acquire_normal_if(false), ExplicitAccess::Normal { completion: Some(SESSION), .. }));
    assert!(matches!(world.acquire_normal_if(false), ExplicitAccess::Display));
}

#[test]
fn autonomous_deadline_wakes_without_a_main_frame() {
    let world = Executor::new();
    world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    world.set_active_session(Some(SESSION));
    let due = Instant::now() + Duration::from_millis(25);
    world.set_next_unpaused_day_due(Some(due));
    let (tx, rx) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            if let Some(dispatch) = world.receive_simulation() {
                let started = Instant::now();
                world.set_next_unpaused_day_due(None);
                world.complete_simulation(dispatch.token, SimulationCompletion::default());
                tx.send((started, matches!(dispatch.work, SimulationWork::TimeStep(_)))).unwrap();
            }
        });
        let result = rx.recv_timeout(Duration::from_secs(2));
        world.shutdown(false);
        let (started, stepped) = result.unwrap();
        assert!(stepped && started >= due);
    });
}

#[test]
fn native_pause_cannot_overtake_a_queued_or_running_pause() {
    let world = Executor::new();
    let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
    let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
    let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
    world.sync_native_player_paused(true);
    assert!(!world.pause_snapshot().player_paused);
    let dispatch = world.receive_simulation().unwrap();
    world.sync_native_player_paused(true);
    assert!(!world.pause_snapshot().player_paused);
    let report = OrderedInputReport::Settled { ticket, outcome: TicketOutcome::Executed };
    world.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], ..Default::default() });
    assert!(world.pause_snapshot().player_paused);
    world.sync_native_player_paused(false);
    assert!(!world.pause_snapshot().player_paused);
}

#[test]
fn bootstrap_installs_and_publishes_under_simulation_ownership() {
    let world = Executor::new();
    let id = SessionId::FIRST;
    world.request_bootstrap(7, id);
    assert!(matches!(world.acquire_normal_with(false, false), ExplicitAccess::Display));
    let dispatch = world.receive_simulation().unwrap();
    let SimulationWork::Bootstrap { idler, session_id } = dispatch.work else { panic!() };
    assert_eq!(idler, 7);
    assert_eq!(session_id, id);
    world.request_bootstrap(7, id);
    assert!(!world.bootstrap_needed(7, id));
    let first = world.install_on_sim(idler, id, Viewer::Player(FRA), SESSION).unwrap();
    let root = first.build.root();
    assert_eq!(root.revision, Revision::new(1));
    assert!(world.active_normal_lease_id().is_none());
    world.complete_simulation(dispatch.token, SimulationCompletion { build: Some(first.build), ..Default::default() });
    assert!(world.lock().should_signal_wake());
    assert!(world.lock().pending_bootstrap.is_none());
    assert!(matches!(world.acquire_normal_with(false, false), ExplicitAccess::Display));
    assert_eq!(world.acquire().unwrap().root(), root);
    assert!(world.acknowledge_published_scene(root));
}

#[test]
fn ordered_post_recycling_unused_build_advances_straight_to_due_session_capture() {
    for paused in [false, true] {
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(FRA)).unwrap();
        world.set_active_session(Some(SESSION));
        world.sync_native_player_paused(paused);
        let payload = InputPayload::Command { binding: world.next_binding_lifetime(), command: sample_war_taxes_command(FRA, false, true) };
        let ticket = world.submit(OrderedInput::new(world.next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();

        let first = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = first.work else { panic!("expected ordered inputs") };
        assert!(batch.build.is_some());
        if paused {
            world.request_paused_commands_after_ordered(SESSION);
        } else {
            world.request_unpaused_session_after_ordered(SESSION);
        }
        let report = OrderedInputReport::CommandPosted { ticket, postponements: 0, settled: None };
        world.complete_simulation(first.token, SimulationCompletion { input_reports: vec![report], unused_build: batch.build, ..Default::default() });
        assert!(!world.lock().awaiting_dirty_capture(), "recycling unused pre-command build must not force a PureDemand detour");

        let next = world.receive_simulation().unwrap();
        let build = match next.work {
            SimulationWork::Commands(commands) if paused => commands.build,
            SimulationWork::TimeStep(step) if !paused => step.build,
            other => panic!("expected immediate session settlement, got {:?}", std::mem::discriminant(&other)),
        };
        assert!(build.is_some());
        world.complete_simulation(next.token, SimulationCompletion { ran_session: true, build, ..Default::default() });
        assert_eq!(world.acquire().unwrap().root().revision, ctx.revision.next());
    }
}
