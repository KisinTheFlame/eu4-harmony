use super::*;

// A panel test may be the first user of Memory::at in the panel test
// process. Supply the panel catalogue before any test can initialize
// the shared address set with an empty list. The startup function only
// stores the provider pointer, leaving allocation to the first lookup.
#[cfg(not(miri))]
extern "C" fn register_test_points_provider() {
    eu4_harmony_core_native::points::set_fallback_declared(crate::testing::declared);
}

#[cfg(not(miri))]
#[used]
#[unsafe(link_section = ".CRT$XCU")]
static REGISTER_TEST_POINTS: extern "C" fn() = register_test_points_provider;

fn navigation() -> Navigation {
    let mut controls = Controls { last: 2, shield: 42, ..Default::default() };
    let ready = [true; 14];
    for i in 0..14 {
        controls.roots.pages[i] = i + 100;
        controls.roots.tabs[i] = i + 200;
        controls.close[i] = i + 300;
    }
    Navigation { controls, ready, player: Tag(1), binding: BindingLifetime::new(7), generation: actions::generation() }
}

#[test]
fn a_single_publication_can_open_switch_close_and_reopen_the_last_page() {
    let nav = navigation();
    let mut selection = nav.controls.selection();
    assert!(nav.resolve(selection, 200).is_none());
    assert!(nav.resolve(selection, 302).is_none());
    for (button, expected) in [(42, Some(2)), (200, Some(0)), (207, Some(7)), (200, Some(0)), (204, Some(4)), (304, None), (42, Some(4)), (42, None)] {
        let intent = nav.resolve(selection, button).unwrap();
        assert_eq!(intent.before, selection);
        selection = intent.after;
        assert_eq!(selection.selected(), expected);
    }
    assert_eq!(nav.controls.selection().selected(), None);
}

#[test]
fn a_missing_page_or_another_pages_close_button_stays_native() {
    let mut nav = navigation();
    let court = Selection { last: 2, open: true };
    nav.ready[4] = false;
    for button in [0, 204, 304, 999] {
        assert!(nav.resolve(court, button).is_none());
    }
}

#[test]
fn a_release_after_rebinding_or_an_intervening_open_cannot_reverse_a_toggle() {
    let nav = navigation();
    let mut live = navigation().controls;
    let intent = nav.resolve(live.selection(), live.shield).unwrap();
    assert!(nav.accepts_release(&live, live.selection(), live.shield, intent));
    live.roots.selected = Some(2);
    assert!(!nav.accepts_release(&live, live.selection(), live.shield, intent));
    live.roots.selected = None;
    live.roots.tabs[2] += 1;
    assert!(!nav.accepts_release(&live, live.selection(), live.shield, intent));
}
const ACTOR: Tag = Tag(0x0100_0001_0041_5246);

fn project_publication() -> PublicationRoot {
    let bus = panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    let root = bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let _pass = GuiPassGuard::enter(&Memory { base: 0 }, None);
    let sequence = with_active_lease(|lease| lease.sequence()).unwrap();
    assert_eq!(pass::projected_sequence(), Some(sequence));
    assert_eq!(pass::projected_root(), Some(root));
    root
}

#[test]
fn a_registered_toggle_cannot_apply_a_replacement_rows_choice() {
    let _guard = test_publication_lock();
    project_publication();
    let memory = Memory { base: 0 };
    let _pass = GuiPassGuard::enter(&memory, None);
    let host = HostWindowId::from_addr(31);
    let button = DisplayedObjectId::from_addr(32);
    let calls = std::rc::Rc::new(Cell::new(0));
    let register = || {
        let calls = calls.clone();
        local_actions::register(host, button, move |_, _| {
            calls.set(calls.get() + 1);
            Ok(actions::ApplyOutcome::Rebuild)
        })
        .unwrap()
    };
    assert!(PanelPress::capture_toggle(button).is_none());
    let first = register();
    let held = PanelPress::capture_toggle(button).unwrap();
    drop(first);
    let _second = register();
    held.release(&memory, IdlerId::from_addr(1)).unwrap();
    assert_eq!(calls.get(), 0);
    PanelPress::capture_toggle(button).unwrap().release(&memory, IdlerId::from_addr(1)).unwrap();
    assert_eq!(calls.get(), 1);
}

#[test]
fn retired_economy_page_expires_a_deferred_war_taxes_click() {
    use eu4_harmony_core_native::test_image::Image;
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let bus = panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    let _pass = GuiPassGuard::enter(m, None);
    let window = eu4_harmony_core_native::test_image::Object::new(0x400);
    let host = HostWindowId::from_addr(window.at());
    let control = eu4_harmony_core_native::test_image::Object::new(0x400);
    let button = DisplayedObjectId::from_addr(control.at());
    for retired in [true, false] {
        let command = DomainCommand::Development(eu4_harmony_core_domain::development::Command::WarTaxes { expected_raised: false, target_raised: true });
        let _receiver = PublishedReceiver::publish(host, button, Some(ACTOR), command).unwrap();
        let order = actions::published(button).unwrap();
        let lifetime = order.lifetime();
        let slots = bus.saturate_events();
        order.clone().submit_receiver(m, button, bus.capture_press(lifetime), 0);
        assert!(GuiInputs::has_pending());
        if retired {
            scripted_window_destroyed(host);
        }
        bus.release_events(slots);
        GuiInputs::retry(m, 0);
        assert!(!GuiInputs::has_pending());
        assert_eq!(bus.metrics().pending_ordered_inputs, usize::from(!retired));
    }
}

#[test]
fn failed_controls_invalidate_an_already_projected_sequence() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8);
    project_publication();
    {
        let _pass = GuiPassGuard::enter(m, Some(idler.at()));
        assert!(pass::projection_ready(idler.at()));
    }
    // A broken top bar link makes the time controls fail on the same lease.
    idler.set(TOP, &1usize.to_le_bytes());
    let _pass = GuiPassGuard::enter(m, Some(idler.at()));
    assert!(!pass::projection_ready(idler.at()));
}

#[test]
fn discarding_a_frame_keeps_the_projected_sequence_and_root() {
    let _lock = test_publication_lock();
    let root = project_publication();
    let sequence = pass::projected_sequence().unwrap();
    reset();
    assert_eq!(pass::projected_sequence(), Some(sequence));
    assert_eq!(pass::projected_root(), Some(root));
}

#[test]
fn device_invalidation_forces_reprojection_of_the_same_root() {
    let _lock = test_publication_lock();
    let root = project_publication();
    let sequence = pass::projected_sequence().unwrap();
    invalidate_device();
    assert_eq!(pass::projected_sequence(), None);
    assert_eq!(pass::projected_root(), Some(root));
    drop(GuiPassGuard::enter(&Memory { base: 0 }, None));
    assert_eq!(pass::projected_sequence(), Some(sequence));
}

#[test]
fn world_reset_clears_the_projected_sequence_and_root() {
    let _lock = test_publication_lock();
    project_publication();
    on_world_reset();
    assert_eq!(pass::projected_sequence(), None);
    assert_eq!(pass::projected_root(), None);
}

#[test]
fn only_the_outer_pass_picks_up_a_new_publication_and_world_reset_retires_old_guards() {
    let _lock = test_publication_lock();
    let m = Memory { base: 0 };
    let bus = panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    let publish = |n| bus.publish_initial(Revision::new(n), |_| Ok(())).unwrap();
    let root = publish(1);
    let first = GuiPassGuard::enter(&m, None);
    publish(2);
    reset();
    {
        let _nested = GuiPassGuard::enter(&m, None);
        assert_eq!(with_active_lease(|l| l.root()), Some(root));
    }
    assert_eq!(with_active_lease(|l| l.root()), Some(root));
    drop(first);
    assert!(with_active_lease(|_| ()).is_none());
    let old = GuiPassGuard::enter(&m, None);
    assert_eq!(with_active_lease(|l| l.root().revision), Some(Revision::new(2)));
    on_world_reset();
    assert!(with_active_lease(|_| ()).is_none());
    let _new = GuiPassGuard::enter(&m, None);
    drop(old);
    assert_eq!(with_active_lease(|l| l.root().revision), Some(Revision::new(2)));
}

#[test]
fn native_navigation_commits_once_before_leaving_economy_without_a_native_world() {
    use eu4_harmony_core_native::{
        hooks::HookFrame,
        objects::GuiButton,
        test_image::{Image, Object},
    };
    const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
    extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: &mut usize) -> usize {
        let name = unsafe { CStr::from_ptr(name) };
        let offset = match name {
            n if n == c"player_shield" => 8,
            n if n == c"tab_economy" => 16,
            n if n == c"tab_missions" => 24,
            n if n == c"close_button" => 32,
            n if n == c"raise_wartaxes" => 40,
            _ => return 0,
        };
        *out = Memory { base: 0 }.ptr(root + offset).unwrap();
        1
    }
    extern "C" fn visit(_: usize, _: usize) {}
    extern "C" fn show(root: usize) {
        Memory { base: 0 }.write(root + GuiWindow::OPEN, &[1]).unwrap();
    }
    extern "C" fn hide(root: usize) {
        Memory { base: 0 }.write(root + GuiWindow::OPEN, &[0]).unwrap();
    }
    extern "C" fn show_gui(gui: usize) {
        show(gui - GuiWindow::GUI);
    }
    extern "C" fn hide_gui(gui: usize) {
        hide(gui - GuiWindow::GUI);
    }
    thread_local! {
        static RAISED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    }
    extern "C" fn raise(root: usize) {
        RAISED.with_borrow_mut(|order| order.push(root));
    }
    extern "C" fn value(_: usize) -> f32 {
        0.75
    }
    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    image.u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64).function(BUTTON.rva(), find as *const ()).function(scene::VISIT.rva(), visit as *const ());
    image.u64(classes::BUTTON + eu4_harmony_core_native::objects::gui::GuiElement::FRAME, 0);
    for slot in [GuiWindow::SHOW_ROOT, GuiWindow::SLIDE_SHOW, GuiWindow::SLIDE_SHOW_ROOT] {
        image.u64(classes::WINDOW + slot, show as *const () as usize as u64);
    }
    for slot in [GuiWindow::HIDE_ROOT, GuiWindow::SLIDE_HIDE_ROOT] {
        image.u64(classes::WINDOW + slot, hide as *const () as usize as u64);
    }
    image
        .u64(classes::WINDOW + GuiWindow::RAISE_NODE, raise as *const () as usize as u64)
        .u64(classes::WINDOW_GUI + window_gui::SHOW, show_gui as *const () as usize as u64)
        .u64(classes::WINDOW_GUI + window_gui::HIDE, hide_gui as *const () as usize as u64);
    let button = || Object::new(0x330).u64(0, m.at(classes::BUTTON) as u64).i32(GuiButton::FRAME, 1);
    let root = || {
        let node = Object::new(0x200);
        let w = Object::new(0xb00).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        node.set(OWNER, &(w.at() + GuiWindow::GUI).to_le_bytes());
        w.points_to(GuiWindow::NODE, node)
    };
    let page = || Object::new(0x700).u64(0, m.at(economy::CLASS) as u64);
    let slider = Object::new(0xd0).points_to(0xc8, Object::new(0x28).u64(0x20, value as *const () as usize as u64));
    let war = button();
    let close = button();
    let mut pages: Vec<_> = (0..14).map(|_| page().points_to(ROOT, root())).collect();
    pages[0] = page().points_to(ROOT, root().u64(40, war.at() as u64).u64(32, close.at() as u64)).points_to(sliders::COLONIAL_SLIDER, slider);
    let shield = button();
    let missions = button();
    let economy = button();
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8)
        .points_to(COMMON, root().u64(16, economy.at() as u64).u64(24, missions.at() as u64))
        .points_to(scene::FRONT, root())
        .points_to(TOP, Object::new(TOP_WINDOW + 8).points_to(TOP_WINDOW, root().u64(8, shield.at() as u64)))
        .vector(FIRST, &pages.iter().map(|p| p.at() as u64).collect::<Vec<_>>());
    let id = idler.at();
    let bus = panel_bus();
    let ctx = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    development::ensure_demand(m, id, 0, ctx.root()).unwrap();
    let econ_key = publication::DemandKey::new(
        publication::DemandScope::Viewer,
        publication::PureOperation::Development(eu4_harmony_core_domain::development::Query::Economy { preview: None }),
    );
    let econ_val = ResolvedDemand::Development(Box::new(eu4_harmony_core_domain::development::Snapshot::Empty));
    bus.publish_initial(Revision::new(1), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        b.insert_demand(econ_key.clone(), econ_val.clone())?;
        Ok(())
    })
    .unwrap();
    let panels = prepare(m, id, 1).unwrap();
    assert!(panels.0.as_ref().unwrap().navigation.ready.iter().all(|v| *v));
    {
        let _guard = enter(m, id, &panels).unwrap();
        for (b, selected) in [(&shield, Some(0)), (&war, Some(0)), (&missions, Some(7)), (&economy, Some(0)), (&close, None)] {
            let _receiver = (b.at() == war.at()).then(|| {
                let host = HostWindowId::from_addr(m.ptr(pages[0].at() + ROOT).unwrap());
                PublishedReceiver::publish(
                    host,
                    DisplayedObjectId::from_addr(war.at()),
                    Some(ACTOR),
                    DomainCommand::Development(eu4_harmony_core_domain::development::Command::WarTaxes { expected_raised: false, target_raised: true }),
                )
                .unwrap()
            });
            let action = Action::resolve(id, b.at()).unwrap();
            let credential = action.credential(m, DisplayedObjectId::from_addr(b.at())).unwrap();
            assert!(action.still_bound(m, b.at(), &credential).unwrap());
            let sequence = with_active_lease(|l| l.sequence()).unwrap();
            action.apply(m, id, credential.press_stamp).unwrap();
            assert_eq!(displayed_selection(m, id).unwrap().selected(), selected);
            assert_eq!(selection(m, id).unwrap().selected(), selected);
            assert!(!has_projection() && !projected());
            let roots = &panels.0.as_ref().unwrap().navigation.controls.roots;
            assert_eq!(m.u8(roots.common + GuiWindow::OPEN).unwrap() != 0, selected.is_some());
            for (i, &page) in roots.pages.iter().enumerate() {
                assert_eq!(m.u8(page + GuiWindow::OPEN).unwrap() != 0, selected == Some(i));
            }
            let raised = RAISED.take();
            if let Some(index) = selected.filter(|_| b.at() != war.at()) {
                assert_eq!(raised, [roots.pages[index], roots.topbar, roots.common, m.ptr(id + scene::FRONT).unwrap()]);
                assert_eq!(m.i32(roots.tabs[index] + GuiButton::FRAME).unwrap(), 2);
            } else {
                assert!(raised.is_empty());
            }
            let next = capture(m, id, ACTOR).unwrap().0.unwrap();
            assert_eq!(next.scene.selection(next.navigation.controls.selection()).selected(), selected);
            if b.at() != war.at() {
                assert_eq!(pass::projected_sequence(), None);
                assert_eq!(with_active_lease(|l| l.sequence()), Some(sequence));
            }
        }
        assert_eq!(selection(m, id).unwrap().selected(), None);
        assert_eq!(bus.metrics().pending_ordered_inputs, 7);
    }
    reset();
    assert!(!has_projection());
    let recaptured = prepare(m, id, 2).unwrap();
    let guard = enter(m, id, &recaptured).unwrap();
    assert_eq!(displayed_selection(m, id).unwrap().selected(), None);
    assert_eq!(bus.metrics().pending_ordered_inputs, 7);
    let mut frame = HookFrame::new(&[id]);
    let mut call = Call::new(&mut frame, *m);
    after_visibility(&mut call);
    let page_root = m.ptr(pages[0].at() + ROOT).unwrap();
    m.write(page_root + GuiWindow::OPEN, &[1]).unwrap();
    after_visibility(&mut call);
    after_visibility(&mut call);
    assert!(!has_projection());
    assert_eq!(displayed_selection(m, id).unwrap().selected(), Some(0));
    m.write(page_root + GuiWindow::OPEN, &[0]).unwrap();
    drop(guard);
    assert_eq!(bus.metrics().pending_ordered_inputs, 8);
    let task = bus.take_inputs();

    let inputs: Vec<_> = task.inputs.into_iter().map(|i| i.payload).collect();
    for i in [2, 5] {
        assert!(matches!(inputs[i], InputPayload::Command { command: OrderedCommand::ColonialMaintenance { actor: ACTOR, .. }, .. }));
    }
    for (i, selected) in [(0, Some(0)), (3, Some(7)), (4, Some(0)), (6, None), (7, Some(0))] {
        let InputPayload::EconomyPreview(p) = &inputs[i] else { panic!("missing visibility input") };
        assert_eq!(p.selected_page.map(CountryPageIndex::as_usize), selected);
        assert_eq!(p.any_country_page_open, selected.is_some());
        assert_eq!(
            p.action,
            if i == 0 || i == 4 { EconomyPricingAction::SeedFromCountrySettings { actor: ACTOR } } else { EconomyPricingAction::VisibilityOnly }
        );
    }
    assert!(matches!(
        inputs[1],
        InputPayload::Command {
            command: OrderedCommand::Domain {
                actor: Some(ACTOR),
                command: DomainCommand::Development(eu4_harmony_core_domain::development::Command::WarTaxes { expected_raised: false, target_raised: true })
            },
            ..
        }
    ));
    assert!(bus.metrics().unread_events > 0);
    drop(GuiPassGuard::enter(m, None));
    assert_eq!(bus.metrics().occupied_event_slots, 0);

    // A message can navigate between passes. Recapture must retain that choice.
    open_country_page(m, id, CountryPageIndex::try_from_usize(7).unwrap()).unwrap();
    assert_eq!(displayed_selection(m, id).unwrap().selected(), Some(7));
    reset();
    let next = prepare(m, id, 3).unwrap();
    let _guard = enter(m, id, &next).unwrap();
    assert_eq!(displayed_selection(m, id).unwrap().selected(), Some(7));
    assert!(close_country_pages(m, id).unwrap());
    assert_eq!(displayed_selection(m, id).unwrap().selected(), None);

    // Leaving country view into observe mode closes open pages and disables country tabs and the player shield.
    extern "C" fn enable_button(button: usize, enabled: usize) {
        let state: i32 = if enabled != 0 { 0 } else { 3 };
        Memory { base: 0 }.write(button + 0x124, &state.to_le_bytes()).unwrap();
    }
    image.u64(classes::BUTTON + GuiElement::ENABLE, enable_button as *const () as usize as u64);
    drop(_guard);
    open_country_page(m, id, CountryPageIndex::try_from_usize(2).unwrap()).unwrap();
    assert_eq!(displayed_selection(m, id).unwrap().selected(), Some(2));
    extern "C" fn control(window: usize, name: *const std::ffi::c_char) -> usize {
        let offset = match unsafe { CStr::from_ptr(name) }.to_bytes() {
            b"observer_bg" => 8,
            b"observer_select_country" => 16,
            b"observer_unselect" => 24,
            _ => return 0,
        };
        Memory { base: 0 }.ptr(window + offset).unwrap()
    }
    extern "C" fn clear_hidden(control: usize) {
        Memory { base: 0 }.write(control + 0x120, &[1]).unwrap();
    }
    let controls = [button(), button(), button()];
    let interface = root().u64(8, controls[0].at() as u64).u64(16, controls[1].at() as u64).u64(24, controls[2].at() as u64);
    let menu = root();
    image
        .u64(classes::WINDOW + GuiWindow::FIND_ICON, control as *const () as usize as u64)
        .u64(classes::WINDOW + GuiWindow::FIND_BUTTON, control as *const () as usize as u64)
        .u64(classes::BUTTON + scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, clear_hidden as *const () as usize as u64)
        .u64(classes::BUTTON + scripted::CTRL_SCRIPT_HIDE_SLOT, hide as *const () as usize as u64)
        .u64(classes::BUTTON + GuiElement::SHOW, show as *const () as usize as u64);
    idler.set(0x1178, &interface.at().to_ne_bytes());
    idler.set(InGameIdler::MENU, &menu.at().to_ne_bytes());
    show(menu.at());
    let observer = Tag(0x0107_0384_0030_304f);
    bus.switch_viewer(true, Viewer::Observe { session_sender: observer, country_in_view: None }).unwrap();
    bus.publish_initial(Revision::new(2), |b| {
        b.set_player(PublishedPlayerState { session_sender: observer, ..Default::default() })?;
        Ok(())
    })
    .unwrap();
    assert!(sync_country_view_lock(m, id, true, &|| true).unwrap());
    let observed = prepare(m, id, 4).unwrap();
    assert!(observed.0.is_none());
    assert_eq!(m.u8(menu.at() + GuiWindow::OPEN), Ok(0));
    for control in &controls {
        assert_eq!(m.u8(control.at() + 0x120), Ok(1));
        assert_eq!(m.u8(control.at() + GuiWindow::OPEN), Ok(1));
    }
    let _obs_guard = enter(m, id, &observed).unwrap();
    let common = m.ptr(id + COMMON).unwrap();
    assert_eq!(m.u8(common + GuiWindow::OPEN).unwrap(), 0);
    assert_eq!(displayed_selection(m, id).unwrap().selected(), None);
    assert_eq!(m.u8(id + COUNTRY_VIEW_LOCKED).unwrap(), 1);
    for b in [&shield, &economy, &missions] {
        assert_eq!(m.i32(b.at() + 0x124).unwrap(), 3);
    }
    assert!(resolve(id, shield.at()).is_none());
    drop(_obs_guard);
    show(menu.at());
    let root = bus.active_context().unwrap().root();
    adopt_viewer(m, id, PublicationRoot { viewer: Viewer::Observe { session_sender: observer, country_in_view: Some(ACTOR) }, ..root }).unwrap();
    assert_eq!(m.u8(menu.at() + GuiWindow::OPEN), Ok(1));
    bus.switch_viewer(true, Viewer::Player(ACTOR)).unwrap();
    bus.publish_initial(Revision::new(3), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        Ok(())
    })
    .unwrap();
    prepare(m, id, 5).unwrap();
    assert_eq!(m.u8(menu.at() + GuiWindow::OPEN), Ok(0));
    for control in &controls {
        assert_eq!(m.u8(control.at() + GuiWindow::OPEN), Ok(0));
    }
    assert!(sync_country_view_lock(m, id, false, &|| true).unwrap());
    assert_eq!(m.u8(id + COUNTRY_VIEW_LOCKED).unwrap(), 0);
    for b in [&shield, &economy, &missions] {
        assert_eq!(m.i32(b.at() + 0x124).unwrap(), 0);
    }
}

#[test]
fn country_pages_defer_reveal_until_demand_ready_retain_within_session_and_retire_on_close() {
    use eu4_harmony_core_native::{
        objects::GuiButton,
        test_image::{Image, Object},
    };
    const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
    extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: &mut usize) -> usize {
        let name = unsafe { CStr::from_ptr(name) };
        let offset = match name {
            n if n == c"player_shield" => 8,
            n if n == c"tab_economy" => 16,
            n if n == c"tab_court" => 24,
            n if n == c"close_button" => 32,
            n if n == c"raise_wartaxes" => 40,
            _ => return 0,
        };
        *out = Memory { base: 0 }.ptr(root + offset).unwrap();
        1
    }
    extern "C" fn visit(_: usize, _: usize) {}
    extern "C" fn show(root: usize) {
        Memory { base: 0 }.write(root + GuiWindow::OPEN, &[1]).unwrap();
    }
    extern "C" fn hide(root: usize) {
        Memory { base: 0 }.write(root + GuiWindow::OPEN, &[0]).unwrap();
    }
    extern "C" fn show_gui(gui: usize) {
        show(gui - GuiWindow::GUI);
    }
    extern "C" fn hide_gui(gui: usize) {
        hide(gui - GuiWindow::GUI);
    }
    extern "C" fn noop(_: usize) {}

    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    image.u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64).function(BUTTON.rva(), find as *const ()).function(scene::VISIT.rva(), visit as *const ());
    image.u64(classes::BUTTON + eu4_harmony_core_native::objects::gui::GuiElement::FRAME, 0);
    for slot in [GuiWindow::SHOW_ROOT, GuiWindow::SLIDE_SHOW, GuiWindow::SLIDE_SHOW_ROOT] {
        image.u64(classes::WINDOW + slot, show as *const () as usize as u64);
    }
    for slot in [GuiWindow::HIDE_ROOT, GuiWindow::SLIDE_HIDE_ROOT] {
        image.u64(classes::WINDOW + slot, hide as *const () as usize as u64);
    }
    image
        .u64(classes::WINDOW + GuiWindow::RAISE_NODE, noop as *const () as usize as u64)
        .u64(classes::WINDOW_GUI + window_gui::SHOW, show_gui as *const () as usize as u64)
        .u64(classes::WINDOW_GUI + window_gui::HIDE, hide_gui as *const () as usize as u64);
    let button = || Object::new(0x330).u64(0, m.at(classes::BUTTON) as u64).i32(GuiButton::FRAME, 1);
    let root = || {
        let node = Object::new(0x200);
        let w = Object::new(0xb00).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        node.set(OWNER, &(w.at() + GuiWindow::GUI).to_le_bytes());
        w.points_to(GuiWindow::NODE, node)
    };
    let close_0 = button();
    let close_2 = button();
    let war = button();
    let mut pages: Vec<_> = (0..14).map(|_| Object::new(0x700).points_to(ROOT, root())).collect();
    pages[0] = Object::new(0x700).u64(0, m.at(economy::CLASS) as u64).points_to(ROOT, root().u64(32, close_0.at() as u64).u64(40, war.at() as u64));
    pages[2] = Object::new(0x700).u64(0, m.at(0x1d3a168usize) as u64).points_to(ROOT, root().u64(32, close_2.at() as u64));
    let shield = button();
    let tab_econ = button();
    let tab_court = button();
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8)
        .points_to(COMMON, root().u64(16, tab_econ.at() as u64).u64(24, tab_court.at() as u64))
        .points_to(scene::FRONT, root())
        .points_to(TOP, Object::new(TOP_WINDOW + 8).points_to(TOP_WINDOW, root().u64(8, shield.at() as u64)))
        .vector(FIRST, &pages.iter().map(|p| p.at() as u64).collect::<Vec<_>>());
    let id = idler.at();

    let bus = panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    bus.publish_initial(Revision::new(1), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        Ok(())
    })
    .unwrap();

    let panels_t0 = prepare(m, id, 1).unwrap();
    let common = m.ptr(id + COMMON).unwrap();
    let econ_root = m.ptr(pages[0].at() + ROOT).unwrap();
    let court_root = m.ptr(pages[2].at() + ROOT).unwrap();
    assert_eq!(bus.metrics().tracked_demands, 0);

    // 1. Opening `F1` (`shield`) at T0 when Economy demand is not yet published:
    //    `common` and `econ_root` remain visually closed (`OPEN == 0`) while `Query::Economy` is registered.
    {
        let _guard = enter(m, id, &panels_t0).unwrap();
        let action = Action::resolve(id, shield.at()).unwrap();
        let cred = action.credential(m, DisplayedObjectId::from_addr(shield.at())).unwrap();
        action.apply(m, id, cred.press_stamp).unwrap();
        assert_eq!(m.u8(common + GuiWindow::OPEN), Ok(0));
        assert_eq!(m.u8(econ_root + GuiWindow::OPEN), Ok(0));
        assert!(has_pending_country_transition());
        assert_eq!(bus.metrics().tracked_demands, 1);
    }

    // 2. Simulation publishes Economy at T1 -> `prepare` atomically opens `common` + `econ_root`.
    let econ_key = publication::DemandKey::new(
        publication::DemandScope::Viewer,
        publication::PureOperation::Development(eu4_harmony_core_domain::development::Query::Economy { preview: None }),
    );
    let econ_val = ResolvedDemand::Development(Box::new(eu4_harmony_core_domain::development::Snapshot::Empty));
    bus.publish_initial(Revision::new(2), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        b.insert_demand(econ_key.clone(), econ_val.clone())?;
        Ok(())
    })
    .unwrap();
    let panels_t1 = prepare(m, id, 2).unwrap();
    assert!(!has_pending_country_transition());
    assert_eq!(m.u8(common + GuiWindow::OPEN), Ok(1));
    assert_eq!(m.u8(econ_root + GuiWindow::OPEN), Ok(1));

    // 3. Switching `Economy (0) -> Court (2)` when Court demand is not yet published:
    //    `econ_root` stays visually open (`OPEN == 1`), `court_root` stays closed (`OPEN == 0`),
    //    and both `Economy` and `Court` demands remain tracked (`tracked_demands == 2`).
    {
        let _guard = enter(m, id, &panels_t1).unwrap();
        let action = Action::resolve(id, tab_court.at()).unwrap();
        let cred = action.credential(m, DisplayedObjectId::from_addr(tab_court.at())).unwrap();
        action.apply(m, id, cred.press_stamp).unwrap();
        assert_eq!(m.u8(econ_root + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.u8(court_root + GuiWindow::OPEN), Ok(0));
        assert!(has_pending_country_transition());
        assert_eq!(bus.metrics().tracked_demands, 2);
    }

    // 4. Simulation publishes Court (retaining Economy) at T2 -> switches atomically to Court.
    let court_key = publication::DemandKey::new(
        publication::DemandScope::Viewer,
        publication::PureOperation::Governance(eu4_harmony_core_domain::governance::Query::Court),
    );
    let court_val = ResolvedDemand::Governance(Box::new(eu4_harmony_core_domain::governance::Snapshot::Empty));
    bus.publish_initial(Revision::new(3), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        b.insert_demand(econ_key.clone(), econ_val.clone())?;
        b.insert_demand(court_key.clone(), court_val.clone())?;
        Ok(())
    })
    .unwrap();
    let panels_t2 = prepare(m, id, 3).unwrap();
    assert!(!has_pending_country_transition());
    assert_eq!(m.u8(econ_root + GuiWindow::OPEN), Ok(0));
    assert_eq!(m.u8(court_root + GuiWindow::OPEN), Ok(1));
    assert_eq!(bus.metrics().tracked_demands, 2);

    // 5. Revisiting `Economy (0)` from `Court (2)` switches immediately in 0 wait frames.
    {
        let _guard = enter(m, id, &panels_t2).unwrap();
        let action = Action::resolve(id, tab_econ.at()).unwrap();
        let cred = action.credential(m, DisplayedObjectId::from_addr(tab_econ.at())).unwrap();
        action.apply(m, id, cred.press_stamp).unwrap();
        assert!(!has_pending_country_transition());
        assert_eq!(m.u8(econ_root + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.u8(court_root + GuiWindow::OPEN), Ok(0));
    }

    // 6. Closing `F1` (`close_0`) closes immediately and retires ALL country tab demands (`tracked_demands == 0`).
    let panels_t3 = prepare(m, id, 4).unwrap();
    {
        let _guard = enter(m, id, &panels_t3).unwrap();
        let action = Action::resolve(id, close_0.at()).unwrap();
        let cred = action.credential(m, DisplayedObjectId::from_addr(close_0.at())).unwrap();
        action.apply(m, id, cred.press_stamp).unwrap();
        assert_eq!(m.u8(common + GuiWindow::OPEN), Ok(0));
        assert_eq!(m.u8(econ_root + GuiWindow::OPEN), Ok(0));
        assert_eq!(bus.metrics().tracked_demands, 0);
    }
}

#[test]
fn unpaused_scene_invalidation_preserves_country_tab_press_while_real_changes_reject_it() {
    use eu4_harmony_core_native::{
        objects::GuiButton,
        test_image::{Image, Object},
    };
    const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
    extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: &mut usize) -> usize {
        let name = unsafe { CStr::from_ptr(name) };
        let offset = match name {
            n if n == c"player_shield" => 8,
            n if n == c"tab_economy" => 16,
            n if n == c"tab_court" => 24,
            n if n == c"close_button" => 32,
            _ => return 0,
        };
        *out = Memory { base: 0 }.ptr(root + offset).unwrap();
        1
    }
    extern "C" fn visit(_: usize, _: usize) {}
    extern "C" fn show(root: usize) {
        Memory { base: 0 }.write(root + GuiWindow::OPEN, &[1]).unwrap();
    }
    extern "C" fn hide(root: usize) {
        Memory { base: 0 }.write(root + GuiWindow::OPEN, &[0]).unwrap();
    }
    extern "C" fn show_gui(gui: usize) {
        show(gui - GuiWindow::GUI);
    }
    extern "C" fn hide_gui(gui: usize) {
        hide(gui - GuiWindow::GUI);
    }
    extern "C" fn noop(_: usize) {}

    let _lock = test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    image.u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64).function(BUTTON.rva(), find as *const ()).function(scene::VISIT.rva(), visit as *const ());
    image.u64(classes::BUTTON + eu4_harmony_core_native::objects::gui::GuiElement::FRAME, 0);
    for slot in [GuiWindow::SHOW_ROOT, GuiWindow::SLIDE_SHOW, GuiWindow::SLIDE_SHOW_ROOT] {
        image.u64(classes::WINDOW + slot, show as *const () as usize as u64);
    }
    for slot in [GuiWindow::HIDE_ROOT, GuiWindow::SLIDE_HIDE_ROOT] {
        image.u64(classes::WINDOW + slot, hide as *const () as usize as u64);
    }
    image
        .u64(classes::WINDOW + GuiWindow::RAISE_NODE, noop as *const () as usize as u64)
        .u64(classes::WINDOW_GUI + window_gui::SHOW, show_gui as *const () as usize as u64)
        .u64(classes::WINDOW_GUI + window_gui::HIDE, hide_gui as *const () as usize as u64);
    let button = || Object::new(0x330).u64(0, m.at(classes::BUTTON) as u64).i32(GuiButton::FRAME, 1);
    let root = || {
        let node = Object::new(0x200);
        let w = Object::new(0xb00).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        node.set(OWNER, &(w.at() + GuiWindow::GUI).to_le_bytes());
        w.points_to(GuiWindow::NODE, node)
    };
    let close_0 = button();
    let close_2 = button();
    let mut pages: Vec<_> = (0..14).map(|_| Object::new(0x700).points_to(ROOT, root())).collect();
    pages[0] = Object::new(0x700).u64(0, m.at(economy::CLASS) as u64).points_to(ROOT, root().u64(32, close_0.at() as u64));
    pages[2] = Object::new(0x700).points_to(ROOT, root().u64(32, close_2.at() as u64));
    let shield = button();
    let tab_econ = button();
    let tab_court = button();
    let idler = Object::new(eu4_harmony_core_native::objects::InGameIdler::SELECTION + 8)
        .points_to(COMMON, root().u64(16, tab_econ.at() as u64).u64(24, tab_court.at() as u64))
        .points_to(scene::FRONT, root())
        .points_to(TOP, Object::new(TOP_WINDOW + 8).points_to(TOP_WINDOW, root().u64(8, shield.at() as u64)))
        .vector(FIRST, &pages.iter().map(|p| p.at() as u64).collect::<Vec<_>>());
    let id = idler.at();

    let bus = panel_bus();
    let ctx = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap();
    development::ensure_demand(m, id, 0, ctx.root()).unwrap();
    let econ_key = publication::DemandKey::new(
        publication::DemandScope::Viewer,
        publication::PureOperation::Development(eu4_harmony_core_domain::development::Query::Economy { preview: None }),
    );
    let econ_val = ResolvedDemand::Development(Box::new(eu4_harmony_core_domain::development::Snapshot::Empty));
    bus.publish_initial(Revision::new(1), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        b.insert_demand(econ_key.clone(), econ_val.clone())?;
        Ok(())
    })
    .unwrap();

    // Open page 0 (`tab_econ`), then capture a press on `tab_court` (page 2).
    let panels_1 = prepare(m, id, 1).unwrap();
    let (held_action, held_cred) = {
        let _guard = enter(m, id, &panels_1).unwrap();
        let open = Action::resolve(id, shield.at()).unwrap();
        let open_cred = open.credential(m, DisplayedObjectId::from_addr(shield.at())).unwrap();
        open.apply(m, id, open_cred.press_stamp).unwrap();
        assert_eq!(displayed_selection(m, id).unwrap().selected(), Some(0));

        let switch = Action::resolve(id, tab_court.at()).unwrap();
        let switch_cred = switch.credential(m, DisplayedObjectId::from_addr(tab_court.at())).unwrap();
        (switch, switch_cred)
    };

    // Simulate an unpaused daily publication superseding the staged frame (`reset()`)
    // and an intervening GUI frame (`prepare`) before mouse release.
    bus.publish_initial(Revision::new(2), |b| {
        b.set_player(PublishedPlayerState { session_sender: ACTOR, actor_country: Some(ACTOR), ..Default::default() })?;
        b.insert_demand(econ_key, econ_val)?;
        Ok(())
    })
    .unwrap();
    reset();
    let panels_2 = prepare(m, id, 2).unwrap();
    {
        let _guard = enter(m, id, &panels_2).unwrap();
        assert_eq!(held_action.still_bound(m, tab_court.at(), &held_cred), Ok(true));
        held_action.apply(m, id, held_cred.press_stamp).unwrap();
        assert_eq!(displayed_selection(m, id).unwrap().selected(), Some(2));
    }

    // Conversely, if another navigation changes the active page before release,
    // or if viewer reset invalidates the binding, the held press is rejected.
    let panels_3 = prepare(m, id, 3).unwrap();
    let (stale_action, stale_cred) = {
        let _guard = enter(m, id, &panels_3).unwrap();
        let back = Action::resolve(id, tab_econ.at()).unwrap();
        let back_cred = back.credential(m, DisplayedObjectId::from_addr(tab_econ.at())).unwrap();
        (back, back_cred)
    };
    close_country_pages(m, id).unwrap();
    let panels_4 = prepare(m, id, 4).unwrap();
    {
        let _guard = enter(m, id, &panels_4).unwrap();
        assert_eq!(stale_action.still_bound(m, tab_econ.at(), &stale_cred), Ok(false));
        assert!(stale_action.apply(m, id, stale_cred.press_stamp).is_err());
    }
}

// The selected game paths and native trampolines are process-wide.
