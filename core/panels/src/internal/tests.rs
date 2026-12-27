use super::*;
#[test]
fn each_binding_cycles_its_own_targets_and_retries_failed_focus() {
    let ids = [12, 34].map(|v| ProvinceId::new(v).unwrap());
    let cycle = ProvinceCycle::default();
    assert!(!cycle.advance(&[], |_| unreachable!()).unwrap());
    assert!(cycle.advance(&ids, |_| Err("no camera".into())).is_err());
    let mut focused = Vec::new();
    for _ in 0..3 {
        assert!(cycle
            .advance(&ids, |id| {
                focused.push(id.get());
                Ok(())
            })
            .unwrap());
    }
    assert!(ProvinceCycle::default()
        .advance(&ids, |id| {
            focused.push(id.get());
            Ok(())
        })
        .unwrap());
    assert_eq!(focused, [12, 34, 12, 12]);
}

#[test]
fn a_held_missionary_row_cannot_follow_a_reordered_list() {
    use panels::{panel_bus, test_publication_lock, PanelPress, PanelTarget, SessionId, Viewer};
    let _guard = test_publication_lock();
    let bus = panel_bus();
    let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();

    use eu4_harmony_core_native::{
        objects::gui::globals,
        test_image::{Image, Object},
    };
    extern "C" fn label(root: usize, _: usize) -> usize {
        root + 8
    }
    extern "C" fn refresh(_: usize, _: usize, _: usize, _: usize) -> usize {
        0
    }
    let image = Image::new();
    let m = image.memory();
    image.u64(globals::MANAGER, 1).function(scripted::UPDATE_SCRIPTED_WINDOW.rva(), refresh as *const ());
    eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
    let window =
        Object::new(0x400).points_to(0, Object::new(0x200).u64(GuiWindow::FIND_TEXT, label as *const () as u64)).u64(8, m.at(classes::TEXT_BOX) as u64);
    let host = HostWindowId::from_addr(window.at());
    let row = DisplayedObjectId::from_addr(window.at() + GuiWindow::GUI);
    let name = DisplayedObjectId::from_addr(window.at() + 8);
    let send = DisplayedObjectId::from_addr(4);
    let mut state = State::new(*m, context, host);
    state.visible = true;
    let bind = |state: &mut State, id| {
        let w = WidgetPass::new(m, &|| true);
        let mut view = state.canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        view.row_action(Action::Center(ProvinceId::new(id).unwrap()), &[c"name"], &[]).unwrap();
        state.canvas.commit_pass(&w, Tag(1), None, |button, _| button.local(|_, _| Ok(ApplyOutcome::Handled))).unwrap();
    };
    bind(&mut state, 1);
    VISITED.with_borrow_mut(|pages| pages.insert(6, state));
    assert_eq!(missionary_hit(send), None);
    let held = PanelPress::capture(missionary_hit(name).unwrap(), false).unwrap();
    let PanelTarget::Missionary(stamp) = held.target else { panic!() };
    for province in [1, 183] {
        VISITED.with_borrow_mut(|pages| bind(pages.get_mut(&6).unwrap(), province));
        assert_eq!(bus.validate_press(stamp, panels::actions::published(row).unwrap().lifetime()), province == 1);
    }
    VISITED.with_borrow_mut(|pages| pages.remove(&6));
    assert_eq!(missionary_hit(name), None);
}
#[test]
fn core_all_refuses_the_whole_batch_with_one_slot_left() {
    use crate::publication::*;
    let _guard = panels::test_publication_lock();
    let actor = Tag(0x0100_0001_0041_5246);
    let bus = panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap().root();
    let slots = bus.saturate_events();
    bus.release_events(1);
    let orders = [b"1", b"2"].map(|key| Command::Written(GameText::from_bytes(key).unwrap()));
    assert!(submit_cores(root, actor, &orders).is_err());
    assert_eq!(bus.metrics().pending_ordered_inputs, 0);
    bus.release_events(slots - 1);
    submit_cores(root, actor, &orders).unwrap();
    let task = bus.take_inputs();
    assert_eq!(task.inputs.len(), orders.len());
    for (input, order) in task.inputs.iter().zip(orders) {
        assert!(
            matches!(&input.payload, InputPayload::Command { command: OrderedCommand::Domain {actor: Some(tag),command: DomainCommand::Internal(actual)}, .. } if *tag == actor && actual == &order)
        );
    }
}

#[test]
fn empty_pairs_leave_definition_tooltips_reachable_and_delayed_text_survives() {
    use crate::publication::{panel_bus, SessionId, Viewer};
    use eu4_harmony_core_native::test_image::Image;
    let image = Image::new();
    let m = image.memory();
    let _guard = panels::test_publication_lock();
    let viewer = Tag(0x0100_0001_0041_5246);
    let bus = panel_bus();
    let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(viewer)).unwrap().root();

    image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1);
    let w = WidgetPass::new(m, &|| true);
    let mut state = State::new(*m, context, HostWindowId::from_addr(1));
    let mut pass = state.canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    pass.window_tip(&Choice::default());
    pass.window_tip(&Tip::default());
    assert!(state.canvas.pending_tips().is_empty());
    let mut pass = state.canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
    let delayed = GameText::from_bytes(b"\xa7G1\xa7!").unwrap();
    pass.window_tip(&Tip::new(GameText::empty(), delayed.clone()));
    pass.window_tip(&Tip::default());
    assert_eq!(state.canvas.pending_tip(DisplayedObjectId::from_addr(1)).unwrap().delayed, delayed);
}
#[test]
fn reopening_missions_reads_the_same_publication_until_the_host_dies() {
    mission_projection(false);
}

#[test]
fn replacing_subject_missions_resets_the_target_before_scripted_controls() {
    mission_projection(true);
}

fn mission_projection(replace: bool) {
    use crate::publication::{panel_bus, Revision, SessionId, Viewer};
    use eu4_harmony_core_domain::internal::Tree;
    use eu4_harmony_core_native::test_image::{Image, Object};
    const ACTOR: Tag = Tag(0x0100_0001_0041_5246);
    extern "C" fn refresh(host: usize, viewer: usize, target: usize, _: usize) -> usize {
        unsafe {
            *((host + 8) as *mut usize) = viewer;
            *((host + 16) as *mut usize) = target;
        }
        0
    }
    extern "C" fn empty(_: usize, _: usize) -> usize {
        0
    }
    let image = Image::new();
    let m = image.memory();
    let _guard = panels::test_publication_lock();
    eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
    image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1).function(scripted::UPDATE_SCRIPTED_WINDOW.rva(), refresh as *const ());
    let root = Object::new(0x400)
        .points_to(
            0,
            Object::new(0x200)
                .u64(GuiWindow::FIND_TEXT, empty as *const () as usize as u64)
                .u64(GuiWindow::FIND_OVERLAPPING_BOX, empty as *const () as usize as u64),
        )
        .u8(GuiWindow::OPEN, 1);
    let page = Object::new(0x300).u64(0, m.at(PAGES[1].class) as u64).u64(panels::ROOT, root.at() as u64);
    let mut slots = [0; 14];
    slots[7] = page.at() as u64;
    let idler = Object::new(0x1300).vector(panels::FIRST, &slots);
    let bus = panel_bus();
    let context = bus.install_world(true, SessionId::FIRST, Viewer::Player(ACTOR)).unwrap().root();
    let host = HostWindowId::from_addr(root.at());
    let query = demand(Query::Missions(MissionTarget::new(ACTOR)));
    let binding = DEMANDS.request(host, context, query.clone()).unwrap();
    bus.publish_initial(Revision::new(1), |b| {
        b.insert_demand(
            query.clone(),
            ResolvedDemand::Internal(Box::new(Snapshot::Missions(Tree {
                title: GameText::empty(),
                signature: Default::default(),
                target: ACTOR,
                countries: Box::default(),
                nodes: Box::default(),
                empty_cells: Box::default(),
            }))),
        )
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    // Revoke the pass inside the scripted refresh. The same page and
    // demand must remain available to the next pass.
    assert!(!reproject(m, idler.at(), &lease, &|| m.u64(root.at() + 16) == Ok(0)));
    VISITED.with_borrow(|pages| {
        let state = &pages[&7];
        assert_eq!(state.canvas.owner().unwrap().0, host);
        assert!(state.canvas.pending_actions().is_empty() && state.canvas.pending_tips().is_empty());
    });
    for open in [true, false, true] {
        root.set(GuiWindow::OPEN, &[open as u8]);
        root.set(8, &[0; 16]);
        assert!(reproject(m, idler.at(), &lease, &|| true));
        assert_eq!(DEMANDS.request(host, context, query.clone()), Ok(binding));
        assert!(DEMANDS.read(&host, &lease).is_some());
        assert_eq!(VISITED.with_borrow(|pages| pages[&7].visible), open);
        for offset in [8, 16] {
            assert_eq!(m.u64(root.at() + offset).unwrap(), if open { ACTOR.0 } else { 0 });
        }
    }
    if replace {
        drop(lease);
        let subject = Tag(0x0100_0002_0047_4e45);
        let selected = demand(Query::Missions(MissionTarget::new(subject)));
        VISITED.with_borrow_mut(|pages| pages.get_mut(&7).unwrap().selection.apply(Local::Country(subject)));
        DEMANDS.request(host, context, selected.clone()).unwrap();
        for (revision, signature, expected) in [(2, 7, subject), (3, 7, subject), (4, 8, ACTOR)] {
            bus.publish_initial(Revision::new(revision), |b| {
                b.insert_demand(
                    selected.clone(),
                    ResolvedDemand::Internal(Box::new(Snapshot::Missions(Tree {
                        title: GameText::empty(),
                        target: subject,
                        signature: MissionSignature(signature),
                        countries: Box::default(),
                        nodes: Box::default(),
                        empty_cells: Box::default(),
                    }))),
                )
            })
            .unwrap();
            let current = bus.acquire().unwrap();
            assert!(reproject(m, idler.at(), &current, &|| true));
            assert_eq!(m.u64(page.at() + scripted::MISSIONS_TARGET_COUNTRY).unwrap(), expected.0);
            assert_eq!(m.u64(root.at() + 8).unwrap(), ACTOR.0);
            assert_eq!(m.u64(root.at() + 16).unwrap(), expected.0);
        }
        reset();
        return;
    }
    root.set(GuiWindow::DEAD, &[1]);
    assert!(reproject(m, idler.at(), &lease, &|| true));
    assert!(DEMANDS.read(&host, &lease).is_none());
    assert!(VISITED.with_borrow(BTreeMap::is_empty));
}
#[test]
fn pages_and_distinct_mission_targets_never_alias() {
    let keys = [
        Query::Empty,
        Query::Religion,
        Query::ReligionWithSubjects,
        Query::Decisions,
        Query::Military,
        Query::Stability,
        Query::StabilityWithSubjects,
        Query::Missions(MissionTarget::new(Tag(1))),
        Query::Missions(MissionTarget::new(Tag(2))),
    ];
    assert_eq!(keys.into_iter().map(demand).collect::<std::collections::BTreeSet<_>>().len(), keys.len());
}
#[test]
fn filters_do_not_change_the_selected_country_or_close_the_picker() {
    let mut state = Selection::default();
    state.apply(Local::Country(Tag(4)));
    state.apply(Local::Units(2));
    state.apply(Local::Outdated);
    state.apply(Local::Subjects);
    assert!(state.subjects && state.outdated);
    assert_eq!(state.popup.current(), Some(Local::Units(2)));
    state.apply(Local::Subjects);
    state.apply(Local::Outdated);
    assert!(!state.subjects && !state.outdated);
    assert_eq!(state.target, Some(Tag(4)));
}
#[test]
fn leader_sort_always_starts_with_fire_and_repeats_without_reversing() {
    let mut state = Selection::default();
    assert_eq!(state.leader_sort.by, 0);
    state.apply(Local::Units(1));
    state.apply(Local::SortLeader(3));
    state.apply(Local::SortLeader(3));
    assert_eq!(state.leader_sort, TableSort::new(3, true));
    assert_eq!(state.popup.current(), Some(Local::Units(1)));
    assert!(!state.missionary_sort.descending);
}

#[test]
fn navigation_toggles_one_popup_without_changing_sort() {
    let mut state = Selection::default();
    assert_eq!(state.missionary_sort.by, MissionaryColumn::Time);
    assert!(state.subject_revolts);
    state.apply(Local::SortMissionaries(MissionaryColumn::Name));
    assert!(!state.missionary_sort.descending);
    state.apply(Local::SortMissionaries(MissionaryColumn::Name));
    assert!(state.missionary_sort.descending);
    state.apply(Local::Rite(Rite::Convert));
    state.apply(Local::Rite(Rite::Secondary));
    assert_eq!(state.popup.current(), Some(Local::Rite(Rite::Secondary)));
    state.apply(Local::Back);
    assert_eq!(state.popup.current(), None);
    assert!(state.missionary_sort.descending);
    state.apply(Local::SortMissionaries(MissionaryColumn::Religion));
    assert!(!state.missionary_sort.descending);
    state.apply(Local::Rebel(12));
    state.apply(Local::Rebel(13));
    assert_eq!(state.popup.current(), Some(Local::Rebel(13)));
    state.apply(Local::Rebel(13));
    assert_eq!(state.popup.current(), None);
    state.apply(Local::Country(Tag(7)));
    assert_eq!(state.target, Some(Tag(7)));
}
