use super::*;
use crate::{
    panels::{panel_bus, test_publication_lock},
    publication::{Revision, SessionId, Viewer},
};
use std::collections::{BTreeSet, HashSet};
#[test]
fn window_routes_and_transitions_are_local() {
    for open in [false, true] {
        assert_ne!(Mode::Toggle.next(open), open);
        assert!(Mode::Show.next(open));
        assert!(!Mode::Hide.next(open));
    }
    assert_eq!(view(StripKind::Panel(Window::Ages)), None);
    assert_eq!(view(StripKind::Panel(Window::GreatPowers)), Some(POWERS));
    assert_eq!(view(StripKind::Blessings), Some(BLESSINGS));
    assert_eq!(view(StripKind::ReligiousReforms), Some(RELIGION));
    assert_eq!(view(StripKind::Revolution { target: Tag(1), center: None }), None);
    let mut slots = BTreeSet::new();
    for v in VIEWS {
        assert!(slots.insert(v.slot));
        assert_eq!(view(StripKind::Panel(v.window)), Some(v));
    }
}
#[test]
fn closing_a_mechanic_retires_only_its_demand() {
    let _guard = test_publication_lock();
    let bus = panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let demands = PageDemands::new();
    let mut queries = vec![Query::Empty, Query::Strip, Query::Window(Window::Ages), Query::Hints(Box::default())];
    queries.extend(VIEWS.iter().map(|v| Query::Window(v.window)));
    let keys: Vec<_> = queries.iter().cloned().map(key).collect();
    assert_eq!(keys.len(), 15);
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), 15);
    assert_eq!(keys.iter().collect::<HashSet<_>>().len(), 15);
    for q in &queries {
        demands.request(q.clone(), root, key(q.clone())).unwrap();
    }
    bus.publish_initial(Revision::new(1), |b| {
        for k in keys {
            b.insert_demand(k, ResolvedDemand::Mechanic(Box::new(Snapshot::Empty)))?
        }
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    let ages = Query::Window(Window::Ages);
    assert!(demands.read(&ages, &lease).is_some());
    demands.remove(&ages);
    assert!(demands.read(&ages, &lease).is_none());
    assert!(demands.read(&Query::Strip, &lease).is_some());
    demands.reset();
    assert!(demands.read(&Query::Strip, &lease).is_none());
    drop(lease);
}

extern "C" fn record_hide(gui: usize) -> usize {
    unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0 };
    0
}

#[test]
fn ages_dismissal_precedes_the_published_dlc_check() {
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };
    extern "C" fn toggle(top: usize) {
        unsafe { *(top as *mut u8) += 1 }
    }
    let _lock = test_publication_lock();
    register_checked(&crate::testing::declared());
    let bus = panel_bus();
    let tag = Tag(1);
    bus.install_world(true, SessionId::FIRST, Viewer::Player(tag)).unwrap();
    let image = Image::new();
    image.function(AGES.rva(), toggle as *const ());
    let m = image.memory();
    let top = Object::new(8);
    let idler = Object::new(0x6000).u64(panels::TOP, top.at() as u64);
    let popup = Object::new(0x60).u64(0, m.at(AGE_CLASS) as u64);
    let open = Object::new(0x6000).u64(panels::TOP, top.at() as u64).list(InGameIdler::POPUPS, vec![(popup, false)]);
    for (revision, enabled) in [(1, false), (2, true)] {
        bus.publish_initial(Revision::new(revision), |b| {
            let bar = eu4_harmony_core_domain::PublishedTopbar { ages_enabled: enabled, ..Default::default() };
            b.set_player(panels::PublishedPlayerState { session_sender: tag, actor_country: Some(tag), topbar: Some(bar), ..Default::default() })?;
            Ok(())
        })
        .unwrap();
        let _pass = panels::GuiPassGuard::enter(m, None);
        open_ages_on_gui(m, idler.at()).unwrap();
        assert_eq!(m.u8(top.at()), Ok(u8::from(enabled)));
        open_ages_on_gui(m, open.at()).unwrap();
        assert_eq!(m.u8(top.at()), Ok(1 + u8::from(enabled)));
        top.set(0, &[0]);
    }
}

#[test]
fn empire_right_only_press_expires_after_rebinding_or_reopening() {
    let _guard = test_publication_lock();
    let context = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    use eu4_harmony_core_native::{objects::gui::globals, points::register_checked, test_image::Image};
    register_checked(&crate::testing::declared());
    let image = Image::new();
    image.u64(globals::MANAGER, 1);
    let m = image.memory();
    let w = WidgetPass::new(m, &|| true);
    let button = DisplayedObjectId::from_addr(27);
    let query = Query::Window(Window::Empire);
    let bind = |country| {
        HOSTS.with_borrow_mut(|hosts| {
            let host = hosts.entry(query.clone()).or_default();
            host.canvas.attach(m, HostWindowId::from_addr(26), context);
            let target = EmpireClick::Diplomacy { country, picker: 28 };
            let mut scope = host.canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
            scope.fallback_binding(button, Intent::RightOnly(target));
            host.canvas.commit_bindings(|button, intent| register(context, button, intent)).unwrap();
        });
        right_press(button, true).unwrap()
    };
    let held = bind(Tag(1));
    assert!(right_press(button, false).is_none());
    assert!(held.matches(&bind(Tag(1))));
    assert!(!held.matches(&bind(Tag(2))));
    let rebound = bind(Tag(1));
    assert!(!held.matches(&rebound));
    HOSTS.with_borrow_mut(|hosts| hosts.get_mut(&query).unwrap().hide(m));
    assert!(right_press(button, true).is_none());
    assert!(!rebound.matches(&bind(Tag(1))));
    HOSTS.with_borrow_mut(|hosts| hosts.remove(&query).unwrap().canvas.retire(m, false));
}

#[test]
fn closing_empire_view_also_hides_its_vote_box() {
    use eu4_harmony_core_native::{objects::gui::window_gui, test_image::Object};
    let _guard = test_publication_lock();
    let bus = panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    let m = Memory { base: 0 };
    let vtable = Object::new(window_gui::HIDE + 8).u64(window_gui::HIDE, record_hide as *const () as usize as u64);
    let root = Object::new(0x120).u64(GuiWindow::GUI, vtable.at() as u64).u8(GuiWindow::OPEN, 1);
    let picker = Object::new(0x120).u64(GuiWindow::GUI, vtable.at() as u64).u8(GuiWindow::OPEN, 1);
    let controller = Object::new(HRE_VOTE_BOX_ROOT + 8).u64(HRE_VOTE_BOX_ROOT, picker.at() as u64);
    let owner = Object::new(HRE_VOTE_BOX + 8).u64(HRE.root, root.at() as u64).u64(HRE_VOTE_BOX, controller.at() as u64).u8(0x30, 1);
    set_view(&m, owner.at(), HRE, false).unwrap();
    assert_eq!(m.u8(root.at() + GuiWindow::OPEN).unwrap(), 0);
    assert_eq!(m.u8(picker.at() + GuiWindow::OPEN).unwrap(), 0);
    assert_eq!(m.u8(owner.at() + 0x30).unwrap(), 0);
}

#[test]
fn opening_strip_views_raises_top_level_roots_without_reparenting_child_subwindows() {
    use eu4_harmony_core_native::{
        objects::gui::window_gui,
        points::register_checked,
        test_image::{Image, Object},
    };
    extern "C" fn record_show(gui: usize) -> usize {
        unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 1 };
        0
    }
    extern "C" fn record_raise(window: usize) -> usize {
        unsafe { *((window + 8) as *mut u8) += 1 };
        0
    }
    extern "C" fn find_subwindow(parent: usize, _: usize, _: usize) -> usize {
        unsafe { *((parent + 16) as *const usize) }
    }
    let _guard = test_publication_lock();
    register_checked(&crate::testing::declared());
    let bus = panel_bus();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    let image = Image::new();
    let m = image.memory();
    let _pass = panels::GuiPassGuard::enter(m, None);
    let gui_vt = Object::new(window_gui::HIDE + 8)
        .u64(window_gui::SHOW, record_show as *const () as usize as u64)
        .u64(window_gui::HIDE, record_hide as *const () as usize as u64);
    let win_vt = Object::new(GuiWindow::FIND_WINDOW + 8)
        .u64(GuiWindow::RAISE_NODE, record_raise as *const () as usize as u64)
        .u64(GuiWindow::FIND_WINDOW, find_subwindow as *const () as usize as u64);
    let child = Object::new(0x120).u64(0, win_vt.at() as u64).u64(GuiWindow::GUI, gui_vt.at() as u64);
    let blessings_root = Object::new(0x120).u64(0, win_vt.at() as u64).u64(16, child.at() as u64).u64(GuiWindow::GUI, gui_vt.at() as u64);
    let blessings_owner = Object::new(0x40).u64(BLESSINGS.root, blessings_root.at() as u64);
    set_view(m, blessings_owner.at(), BLESSINGS, true).unwrap();
    assert_eq!(m.u8(blessings_root.at() + GuiWindow::OPEN).unwrap(), 1);
    assert_eq!(m.u8(blessings_root.at() + 8).unwrap(), 1);

    let history_root = Object::new(0x120).u64(0, win_vt.at() as u64).u64(GuiWindow::GUI, gui_vt.at() as u64);
    let history_owner = Object::new(0x20).u64(COUNTRY_HISTORY.root, history_root.at() as u64);
    set_view(m, history_owner.at(), COUNTRY_HISTORY, true).unwrap();
    assert_eq!(m.u8(history_root.at() + GuiWindow::OPEN).unwrap(), 1);
    assert_eq!(m.u8(history_root.at() + 8).unwrap(), 0);

    let open_child = Local::Child {
        parent: HostWindowId::from_addr(blessings_root.at()),
        name: b"blessing_selection",
        next: Subpanel::Open(HostWindowId::from_addr(child.at())),
    };
    open_child.apply(m, 1).unwrap();
    assert_eq!(m.u8(child.at() + GuiWindow::OPEN).unwrap(), 1);
    assert_eq!(m.u8(child.at() + 8).unwrap(), 0);
}
