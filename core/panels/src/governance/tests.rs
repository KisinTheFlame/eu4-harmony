use super::*;
use crate::publication::{panel_bus, Revision, SessionId, Viewer};
use eu4_harmony_core_native::test_image::{Image, Object};
use std::collections::BTreeSet;

#[test]
fn a_confirmed_order_keeps_the_command_and_both_tooltip_strings() {
    let main = GameText::from_bytes("hire").unwrap();
    let delayed = GameText::from_bytes("salary").unwrap();
    let command = data::Command::Advisor { seat: 0, occupant: None, order: data::AdvisorOrder::Hire(3) };
    let action = data::Action::new(false, data::Tip::new(main.clone(), delayed.clone()), command.clone());
    assert!(matches!(action.click(), Click::Action{enabled:false,intent:Intent::Order(c)} if c==command));
    let confirmed = action.confirmed(main.clone(), delayed.clone());
    assert!(matches!(confirmed.click(), Click::Action { enabled: false, intent: Intent::Prompt(c, p) }
        if c == command && Some(&p) == confirmed.confirm.as_ref()));
    assert!(matches!(confirmed.tip(), TipSpec::Pair(a,b) if a==&main && b==&delayed));
    assert!(after_prompt_accept(&command).is_some());
    for keep_open in [
        data::Command::Advisor { seat: 0, occupant: Some(3), order: data::AdvisorOrder::Fire },
        data::Command::Advisor { seat: 0, occupant: None, order: data::AdvisorOrder::Dismiss(3) },
        data::Command::Written(GameText::from_bytes("grant_privilege={}").unwrap()),
        data::Command::Written(GameText::from_bytes("revoke_privilege={}").unwrap()),
        data::Command::Written(GameText::from_bytes("crown_land_interaction={}").unwrap()),
    ] {
        assert!(after_prompt_accept(&keep_open).is_none());
    }
}

#[test]
fn only_governance_tabs_create_viewer_requests() {
    let pages: Vec<_> = (0..panels::TABS.len()).filter_map(query).collect();
    assert_eq!(pages, [Query::Court, Query::Government, Query::Estates]);
    let keys = pages.into_iter().map(key).collect::<BTreeSet<_>>();
    assert_eq!(keys.len(), 3);
    assert!(!keys.contains(&key(Query::Empty)));
}

#[test]
fn replacing_a_query_on_the_same_host_invalidates_the_old_binding() {
    let _guard = panels::test_publication_lock();
    let bus = panel_bus();
    let root = bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let requests = PageDemands::new();
    let host = HostWindowId::from_addr(42);
    let court = key(Query::Court);
    let original = requests.request(host, root, court.clone()).unwrap();
    assert_eq!(requests.request(host, root, court.clone()).unwrap(), original);
    let result = ResolvedDemand::Governance(Box::new(Snapshot::Empty));
    bus.publish_initial(Revision::new(1), |b| {
        b.insert_demand(court, result.clone())?;
        Ok(())
    })
    .unwrap();
    let lease = bus.acquire().unwrap();
    assert_eq!(requests.read(&host, &lease), Some(&result));
    assert_ne!(requests.request(host, root, key(Query::Estates)).unwrap(), original);
    assert!(requests.read(&host, &lease).is_none());
    requests.remove(&host);
    assert!(requests.read(&host, &lease).is_none());
}

#[test]
fn a_page_under_construction_or_a_hidden_root_is_never_projected() {
    let image = Image::new();
    let m = image.memory();
    assert_eq!(selected(m, 0), None);
    for index in [2, 3, 13] {
        let root = Object::new(0x400).u8(GuiWindow::OPEN, 1);
        let page = Object::new(0x600).u64(0, m.at(class(query(index).unwrap())) as u64).u64(panels::ROOT, root.at() as u64);
        let len = panels::TABS.len() * 8;
        let pages = Object::new(len).u64(8 * index, page.at() as u64);
        let idler = Object::new(0x1300).u64(panels::FIRST, pages.at() as u64).i32(panels::CURRENT, index as i32);
        assert_eq!(selected(m, idler.at()), None);
        let idler = idler.u64(panels::END, (pages.at() + len) as u64);
        assert_eq!(selected(m, idler.at()), Some(Selection { query: query(index).unwrap(), page: page.at(), root: root.at() }));
        m.write(root.at() + GuiWindow::OPEN, &[0]).unwrap();
        assert_eq!(selected(m, idler.at()), None);
        m.write(root.at() + GuiWindow::OPEN, &[1]).unwrap();
        m.write(root.at() + GuiWindow::DEAD, &[1]).unwrap();
        assert_eq!(selected(m, idler.at()), None);
    }
}

#[test]
fn culture_order_is_stable_and_local_to_each_mode_and_list() {
    let row = |id, name: &str, whole, status| data::CultureRow {
        id,
        name: GameText::from_bytes(name).unwrap(),
        whole,
        status,
        demote_frame: 1,
        demote_enabled: false,
        dev: GameText::empty(),
        name_tip: data::Tip::default(),
        dev_tip: data::Tip::default(),
        status_tip: data::Tip::default(),
        modifier: None,
        primary: None,
        promote: None,
        demote: None,
    };
    let values = [row(3, "B", 2, 0), row(2, "C", 11, 0), row(1, "A", 11, 1)];
    let ids = |sort: TableSort<Column>| pages::sorted(sort, &values).into_iter().map(|v| v.id).collect::<Vec<_>>();
    let mut state = State::default();
    assert_eq!(ids(state.sort[0]), [1, 2, 3]);
    state.apply(Local::Sort(0, Column::Development));
    assert_eq!(ids(state.sort[0]), [3, 1, 2]);
    state.apply(Local::Sort(1, Column::Name));
    assert_eq!(ids(state.sort[1]), [1, 3, 2]);
    state.apply(Local::Sort(1, Column::Name));
    assert_eq!(ids(state.sort[1]), [2, 3, 1]);
    state.apply(Local::Sort(2, Column::Status));
    assert_eq!(ids(state.sort[2]), [1, 3, 2]);
    assert_eq!(ids(state.sort[3]), [1, 2, 3]);
}

#[test]
fn changing_subject_replaces_an_open_picker_and_repeating_closes_it() {
    let mut state = State::default();
    for menu in [Menu::Pool(0), Menu::Pool(2), Menu::Modifiers, Menu::Reforms, Menu::Privileges(3), Menu::Privileges(9)] {
        state.apply(Local::Toggle(menu));
        assert_eq!(state.menu.current(), Some(menu));
    }
    state.apply(Local::Toggle(Menu::Privileges(9)));
    assert!(state.menu.is_closed());
}
#[test]
fn native_culture_strip_has_three_frames_and_hides_unrelated_cultures() {
    assert_eq!([3, 2, 1, 0].map(pages::culture_frame), [Some(1), Some(2), Some(3), None]);
}

#[test]
fn reform_templates_follow_the_capacity_of_the_loaded_interface() {
    for (count, width, expected) in [(0, 4, 1), (4, 4, 1), (5, 4, 2), (8, 4, 2), (9, 4, 3), (8, 3, 3), (8, 8, 1)] {
        let name = pages::reform_template(count, width).unwrap();
        assert_eq!(name.as_bytes(), format!("gov_view_reform_level_entry_{expected}").as_bytes());
    }
}

#[test]
fn empty_hints_preserve_shortcuts_and_an_open_picker_raises_only_on_open_transition() {
    extern "C" fn raise(window: usize) -> usize {
        unsafe {
            *((window + 8) as *mut u32) += 1;
        }
        0
    }
    let _guard = panels::test_publication_lock();
    let context = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let image = Image::new();
    let m = image.memory();
    image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1);
    let mut canvas = HostReconciler::<Intent>::default();
    canvas.attach(m, HostWindowId::from_addr(1), context);
    let w = WidgetPass::new(m, &|| true);
    let vt = Object::new(0x100).u64(GuiWindow::RAISE_NODE, raise as *const () as u64);
    let window = Object::new(0x400).u8(GuiWindow::OPEN, 1).points_to(0, vt);
    {
        let mut view = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        let hint = GameText::from_bytes("Delayed").unwrap();
        view.window_tip(&GameText::empty());
        view.window_tip((&GameText::empty(), &hint));
        view.window_tip(&GameText::empty());
        assert!(view.external_popup(GuiWindow::from_addr(window.at()), true).unwrap().is_some());
        assert_eq!(m.u32(window.at() + 8).unwrap(), 1);
        assert_eq!(canvas.pending_tip(DisplayedObjectId::from_addr(1)).unwrap().delayed, hint);
    }
    {
        let mut view = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        assert!(view.external_popup(GuiWindow::from_addr(window.at()), true).unwrap().is_some());
        assert_eq!(m.u32(window.at() + 8).unwrap(), 1);
    }
}

#[test]
fn government_title_cache_keys_on_incarnation_window_government_kind_and_rank() {
    use eu4_harmony_core_native::{
        objects::gui::{classes, functions, globals},
        points::register_checked,
    };
    extern "C" fn find(root: usize, _: usize) -> usize {
        root + 16
    }
    extern "C" fn set(at: usize, _: usize, _: usize) {
        unsafe {
            *((at + 8) as *mut u32) += 1;
        }
    }
    let _guard = panels::test_publication_lock();
    let mut context = panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    register_checked(&crate::testing::declared());
    let image = Image::new();
    let m = image.memory();
    image.u64(globals::MANAGER, 1).function(functions::TEXT_SET.rva(), set as *const ());
    let window =
        || Object::new(32).points_to(0, Object::new(0x100).u64(GuiWindow::FIND_TEXT, find as *const () as u64)).u64(16, m.at(classes::TEXT_BOX) as u64);
    let first = window();
    let second = window();
    let w = WidgetPass::new(m, &|| true);
    let mut canvas = HostReconciler::<Intent>::default();
    let mut draw = |root: &Object, context, page, kind, rank| {
        canvas.attach(m, HostWindowId::from_addr(root.at()), context);
        let mut view = canvas.begin_pass(&w, IdlerId::from_addr(1)).unwrap();
        view.text_source(page, kind);
        view.field(LabelNode::new(c"government_name", Some(b"title"), TipSpec::Empty).cached(rank)).unwrap();
        m.u32(root.at() + 24).unwrap()
    };
    assert_eq!(draw(&first, context, 1, 2, 3), 1);
    assert_eq!(draw(&first, context, 1, 2, 3), 1);
    assert_eq!(draw(&first, context, 1, 2, 4), 2);
    assert_eq!(draw(&first, context, 1, 5, 4), 3);
    assert_eq!(draw(&first, context, 6, 5, 4), 4);
    context.incarnation = context.incarnation.next();
    assert_eq!(draw(&first, context, 6, 5, 4), 5);
    assert_eq!(draw(&second, context, 6, 5, 4), 1);
}
