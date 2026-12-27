use crate::drawing::panels::{economy, next_input_serial, pass, sliders::*, GuiPassGuard};
use crate::drawing::publication::{
    world_executor, EconomySliderWriteback, EconomySliders, InputPayload, OrderedCommand, OrderedInput, Permille, SubmitRefusal,
};
use crate::drawing::{
    panels::{set_test_hold_events_file, test_publication_lock, FIRST, ROOT},
    publication::{
        EconomyPreviewInput, EconomyPricingAction, OrderedInputReport, PublishedPlayerState, Revision, SessionId, SimulationCompletion, SimulationWork,
        SimulationWriteback, TicketOutcome, Viewer, WritebackKind, MAX_ORDERED_INPUTS,
    },
    tooltip,
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::{
    objects::{campaign::Tag, GuiWindow},
    test_image::{Image, Object},
};

const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
const SENDER: Tag = Tag(0x0107_0384_0030_304f);

thread_local! {
    static WRITES: std::cell::RefCell<Vec<Permille>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn publish() {
    let bus = world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: SENDER, country_in_view: Some(ACTOR) }).unwrap();
    bus.publish_initial(Revision::new(1), |b| {
        b.set_player(PublishedPlayerState { session_sender: SENDER, actor_country: Some(ACTOR), ..Default::default() })?;
        Ok(())
    })
    .unwrap();
}

fn sliders(m: &Memory) -> Object {
    WRITES.take();
    extern "C" fn get(object: usize) -> f32 {
        f32::from_bits(Memory { base: 0 }.u32(object + 8).unwrap())
    }
    extern "C" fn set(object: usize, value: f32, third: u8, notify: u8) {
        WRITES.with_borrow_mut(|writes| writes.push(Permille::from_slider_float(value)));
        let m = Memory { base: 0 };
        if third == 0 && notify == 1 && applying_writeback() && commit(&m, 0) == Ok(Vec::new()) {
            m.write(object + 8, &value.to_le_bytes()).unwrap();
        }
    }
    let slider = |v: f32| {
        let table = Object::new(SLIDER_SET_VALUE_SLOT + 8)
            .u64(SLIDER_GET_VALUE_SLOT, get as *const () as usize as u64)
            .u64(SLIDER_SET_VALUE_SLOT, set as *const () as usize as u64);
        Object::new(SLIDER_VALUE_SUBOBJECT + 16).points_to(SLIDER_VALUE_SUBOBJECT, table).u32(SLIDER_VALUE_SUBOBJECT + 8, v.to_bits())
    };
    Object::new(CORRUPTION_VALUE + 8)
        .u64(0, m.at(economy::CLASS) as u64)
        .points_to(ROOT, Object::new(0x100))
        .points_to(COLONIAL_SLIDER, slider(0.3506))
        .points_to(MISSIONARY_SLIDER, slider(0.75))
        .points_to(NAVAL_SLIDER, slider(0.875))
        .points_to(LAND_SLIDER, slider(1.0))
        .points_to(CORRUPTION_SLIDER, slider(0.125))
}

#[test]
fn commits_preserve_native_order_repeat_unchanged_values_and_require_both_military_sliders() {
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);
    assert_eq!(commit(m, page.at()), Err(SubmitRefusal::Expired));
    publish();
    let bus = world_executor();
    let mut tickets = commit(m, page.at()).unwrap();
    tickets.extend(commit(m, page.at()).unwrap());
    page.set(NAVAL_SLIDER, &0usize.to_le_bytes());
    tickets.extend(commit(m, page.at()).unwrap());
    assert_eq!(tickets.len(), 11);
    assert_eq!(bus.metrics().pending_ordered_inputs, 11);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected economy commands") };
    let reports = task.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: reports, ..Default::default() });
    let expected = [
        OrderedCommand::ColonialMaintenance { actor: ACTOR, permille: Permille::new(351) },
        OrderedCommand::RootOutCorruption { actor: ACTOR, permille: Permille::new(125) },
        OrderedCommand::MissionaryMaintenance { actor: ACTOR, permille: Permille::new(750) },
        OrderedCommand::LandNavalMaintenance { actor: ACTOR, land_permille: Permille::FULL, naval_permille: Permille::new(875) },
    ];
    assert_eq!(task.inputs.len(), tickets.len());
    for (index, item) in task.inputs.iter().enumerate() {
        assert_eq!(item.ticket, tickets[index]);
        assert!(!task.inputs[..index].iter().any(|prior| prior.serial == item.serial));
        let InputPayload::Command { command, binding } = &item.payload else { panic!("expected a command") };
        assert!(!binding.is_none());
        assert_eq!(*command, expected[index % 4]);
    }
}

#[test]
fn full_queue_retains_the_whole_batch() {
    let _lock = test_publication_lock();
    publish();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);
    let bus = world_executor();
    let ctx = bus.active_context().unwrap();
    let preview =
        InputPayload::EconomyPreview(EconomyPreviewInput { any_country_page_open: false, selected_page: None, action: EconomyPricingAction::VisibilityOnly });
    for _ in 0..MAX_ORDERED_INPUTS - 3 {
        bus.submit(OrderedInput::new(next_input_serial(), ctx.session, ctx.incarnation, ctx.viewer_serial, preview.clone())).unwrap();
    }
    assert_eq!(commit(m, page.at()), Ok(Vec::new()));
    assert!(crate::drawing::panels::GuiInputs::pending_serial().is_some());
    assert_eq!(bus.metrics().pending_ordered_inputs, MAX_ORDERED_INPUTS - 3);
}

const SETTINGS: [Permille; 3] = [Permille::new(250), Permille::new(750), Permille::new(500)];

fn queue_writebacks(m: &Memory, page: usize) -> usize {
    publish();
    let bus = world_executor();
    assert_eq!(commit(m, page).unwrap().len(), 4);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected economy commands") };
    let input_reports = task.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect();
    let writebacks = SETTINGS
        .into_iter()
        .map(|permille| SimulationWriteback {
            root: Some(task.root),
            kind: WritebackKind::EconomySliders(EconomySliderWriteback::Colonial { actor: ACTOR, permille }),
        })
        .collect();
    bus.complete_simulation(
        dispatch.token,
        SimulationCompletion { build: task.build, advanced_revision: Some(Revision::new(2)), input_reports, writebacks, ..Default::default() },
    );
    let unread = bus.metrics().unread_events;
    assert!(unread > SETTINGS.len());
    unread
}

#[test]
fn the_first_presentation_owner_drains_and_projects_even_when_nested() {
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8).vector(FIRST, &[page.at() as u64]);
    let unread = queue_writebacks(m, page.at());
    let previous = pass::projected_sequence().unwrap();
    let bus = world_executor();
    pass::TEST_WITHOUT_PRESENTATION.set(true);
    let _outer = GuiPassGuard::enter(m, Some(idler.at()));
    assert_eq!(bus.metrics().unread_events, unread);
    assert!(WRITES.take().is_empty());
    assert!(pass::with_active_lease(|_| ()).is_none());
    assert_eq!(pass::projected_sequence(), Some(previous));
    assert_eq!(tooltip::displayed_revision(), Some(Revision::new(1)));

    pass::TEST_WITHOUT_PRESENTATION.set(false);
    let _inner = GuiPassGuard::enter(m, None);
    let current = pass::with_active_lease(|lease| lease.sequence()).unwrap();
    assert_ne!(current, previous);
    assert_eq!(pass::projected_sequence(), Some(current));
    assert_eq!(tooltip::displayed_revision(), Some(Revision::new(2)));
    assert_eq!(WRITES.take(), SETTINGS);
    assert_eq!(bus.metrics().occupied_event_slots, 0);
}

#[test]
fn holding_events_preserves_fifo_writebacks_until_the_next_pass_after_removal() {
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8).vector(FIRST, &[page.at() as u64]);
    let unread = queue_writebacks(m, page.at());
    let bus = world_executor();
    let path = std::env::temp_dir().join(format!("harmony-hold-events-{}-{}", std::process::id(), next_input_serial().get()));
    std::fs::File::create_new(&path).unwrap();
    set_test_hold_events_file(path.clone());
    let held = GuiPassGuard::enter(m, Some(idler.at()));
    std::fs::remove_file(&path).unwrap();
    drop(GuiPassGuard::enter(m, None));
    assert_eq!(bus.metrics().unread_events, unread);
    assert!(WRITES.take().is_empty());
    assert_eq!(tooltip::displayed_revision(), Some(Revision::new(2)));
    drop(held);

    drop(GuiPassGuard::enter(m, None));
    assert_eq!(WRITES.take(), SETTINGS);
    assert_eq!(bus.metrics().unread_events, 0);
    assert_eq!(bus.metrics().occupied_event_slots, 0);
}

#[test]
fn writeback_passes_original_values_even_on_closed_pages_without_posting_again() {
    let _lock = test_publication_lock();
    publish();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8).vector(FIRST, &[page.at() as u64]);
    let root = m.ptr(page.at() + ROOT).unwrap();
    assert_eq!(m.u8(root + GuiWindow::OPEN).unwrap(), 0);
    let bus = world_executor();
    assert_eq!(commit(m, page.at()).unwrap().len(), 4);
    let dispatch = bus.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!("expected economy commands") };
    let reports = task.inputs.iter().map(|item| OrderedInputReport::Settled { ticket: item.ticket, outcome: TicketOutcome::Executed }).collect();
    let writebacks = [
        EconomySliderWriteback::Colonial { actor: ACTOR, permille: Permille::new(1234) },
        EconomySliderWriteback::RootOutCorruption { actor: ACTOR, permille: Permille::new(-33) },
        EconomySliderWriteback::Missionary { actor: ACTOR, permille: Permille::new(567) },
        EconomySliderWriteback::LandNaval { actor: ACTOR, land: Permille::new(100), naval: Permille::new(200) },
        EconomySliderWriteback::Colonial { actor: SENDER, permille: Permille::ZERO },
    ]
    .into_iter()
    .map(|wb| SimulationWriteback { root: Some(task.root), kind: WritebackKind::EconomySliders(wb) })
    .chain([None, Some(crate::drawing::publication::PublicationRoot { viewer_serial: task.root.viewer_serial.next(), ..task.root })].map(|root| {
        SimulationWriteback { root, kind: WritebackKind::EconomySliders(EconomySliderWriteback::Colonial { actor: ACTOR, permille: Permille::ZERO }) }
    }))
    .collect();
    bus.complete_simulation(dispatch.token, SimulationCompletion { build: task.build, input_reports: reports, writebacks, ..Default::default() });
    drop(GuiPassGuard::enter(m, Some(idler.at())));
    assert_eq!(bus.metrics().unread_events, 0);
    assert_eq!(
        read_slider_values(m, page.at()).unwrap(),
        EconomySliders {
            colonies: Permille::new(1234),
            corruption: Permille::new(-33),
            missionaries: Permille::new(567),
            armies: Permille::new(100),
            fleets: Permille::new(200),
        }
    );
    m.write(root + GuiWindow::DEAD, &[1]).unwrap();
    writeback(m, idler.at(), EconomySliderWriteback::Colonial { actor: ACTOR, permille: Permille::ZERO }).unwrap();
    assert_eq!(read_slider_values(m, page.at()).unwrap().colonies, Permille::new(1234));
    assert!(!applying_writeback());
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);
}

#[test]
fn buttons_shortcuts_and_slider_commits_share_one_fifo_at_every_capacity_cut() {
    use crate::drawing::{
        actions,
        panels::{DisplayedObjectId, GuiInputs, HostWindowId, IdlerId, PauseInput, TimeControl},
        APP_SESSION,
    };
    use eu4_harmony_core_native::objects::InGameIdler;
    let _guard = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);
    let storage = Object::new(0x2000).points_to(InGameIdler::APPLICATION, Object::new(APP_SESSION + 8).points_to(APP_SESSION, Object::new(0x60)));
    let idler = IdlerId::from_addr(storage.at());
    let bus = world_executor();
    for output in [false, true] {
        for free in 0..=8 {
            publish();
            let root = bus.active_context().unwrap().root();
            let pass = GuiPassGuard::enter(m, None);
            let host = Object::new(0x400);
            let controls = [Object::new(0x400), Object::new(0x400)];
            let owners = controls.each_ref().map(|button| DisplayedObjectId::from_addr(button.at()));
            let _buttons = owners.map(|owner| actions::test_decision_binding(HostWindowId::from_addr(host.at()), owner));
            let press = |owner| {
                let order = actions::published(owner).unwrap();
                let binding = order.lifetime();
                order.submit_receiver(m, owner, bus.capture_press(binding), 0);
                binding
            };
            let filler = if output { 0 } else { MAX_ORDERED_INPUTS - free };
            for _ in 0..filler {
                bus.submit(OrderedInput::new(
                    next_input_serial(),
                    root.session,
                    root.incarnation,
                    root.viewer_serial,
                    InputPayload::Pause(PauseInput::SetPlayerPaused(false)),
                ))
                .unwrap();
            }
            let slots = if output {
                let slots = bus.saturate_events();
                bus.release_events(free);
                slots
            } else {
                0
            };
            let first = next_input_serial().get() + 1;
            let a = press(owners[0]);
            assert_eq!(TimeControl::Toggle.try_shortcut(m, idler), Ok(true));
            let b = press(owners[1]);
            assert_eq!(TimeControl::Faster.try_shortcut(m, idler), Ok(true));
            let tickets = commit(m, page.at()).unwrap();
            assert_eq!(tickets.len(), if free == 8 { 4 } else { 0 });
            drop(pass);
            let admitted = |capacity: usize| if capacity == 8 { 8 } else { capacity.min(4) };
            for capacity in free..=if output { 8 } else { free } {
                if capacity > free {
                    bus.release_events(1);
                }
                for _ in 0..2 {
                    GuiInputs::retry(m, storage.at());
                }
                assert_eq!(bus.pending_input_count(), filler + admitted(capacity));
            }
            if output {
                bus.release_events(slots - 8);
            }
            let mut inputs = Vec::new();
            while bus.pending_input_count() != 0 {
                bus.test_sync_scene();
                let dispatch = bus.receive_simulation().unwrap();
                let SimulationWork::OrderedInputs(task) = dispatch.work else { panic!() };
                let reports = task.inputs.iter().map(|i| OrderedInputReport::Settled { ticket: i.ticket, outcome: TicketOutcome::Executed }).collect();
                inputs.extend(task.inputs.into_iter().filter(|i| i.serial.get() >= first));
                bus.complete_simulation(dispatch.token, SimulationCompletion { input_reports: reports, ..Default::default() });
                GuiInputs::retry(m, storage.at());
            }
            GuiInputs::retry(m, storage.at());
            assert_eq!(GuiInputs::pending_serial(), None);
            assert_eq!(bus.pending_input_count(), 0);
            assert_eq!(inputs.iter().map(|i| i.serial.get()).collect::<Vec<_>>(), (first..first + 8).collect::<Vec<_>>());
            assert_eq!(next_input_serial().get(), first + 8);
            for (index, expected) in [(0, a), (2, b)] {
                assert!(matches!(inputs[index].payload,InputPayload::Command{binding,command:OrderedCommand::ExecuteDecision{..}} if binding==expected));
            }
            assert_eq!(inputs[1].payload, InputPayload::Pause(PauseInput::SetPlayerPaused(true)));
            assert!(matches!(inputs[3].payload, InputPayload::Command { command: OrderedCommand::ChangeSpeed(_), .. }));
            assert!(matches!(inputs[4].payload, InputPayload::Command { command: OrderedCommand::ColonialMaintenance { .. }, .. }));
            assert!(matches!(inputs[7].payload, InputPayload::Command { command: OrderedCommand::LandNavalMaintenance { .. }, .. }));
        }
    }

    publish();
    let slots = bus.saturate_events();
    assert_eq!(TimeControl::Toggle.try_shortcut(m, idler), Ok(true));
    assert!(commit(m, page.at()).unwrap().is_empty());
    bus.release_events(slots);
    bus.switch_viewer(true, Viewer::Player(ACTOR)).unwrap();
    bus.switch_viewer(true, Viewer::Observe { session_sender: SENDER, country_in_view: Some(ACTOR) }).unwrap();
    GuiInputs::retry(m, storage.at());
    assert_eq!(GuiInputs::pending_serial(), None);
    assert_eq!(bus.pending_input_count(), 0);
}

#[test]
fn commit_hook_never_falls_back_to_native_during_ordered_session_teardown() {
    use eu4_harmony_core_native::mid_hook::Replace;
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let page = sliders(m);

    // Ordered single-player teardown (`WORLD_EXECUTOR` already reset before `CInGameIdler::Leave` closes `CEconomyView`)
    // must suppress `0xeb3e60` instead of falling through to native `CSession` posts.
    assert_eq!(resolve_commit_hook(m, page.at(), true, false), Replace::Return);
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 0);

    // Game-path / non-ordered fallback leaves the native callback untouched.
    assert_eq!(resolve_commit_hook(m, page.at(), false, false), Replace::Original);

    // Live ordered session posts all four maintenance inputs and suppresses the native callback.
    publish();
    assert_eq!(resolve_commit_hook(m, page.at(), true, true), Replace::Return);
    assert_eq!(world_executor().metrics().pending_ordered_inputs, 4);
}
