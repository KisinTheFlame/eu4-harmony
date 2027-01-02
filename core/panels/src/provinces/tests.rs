use super::*;
use eu4_harmony_core_domain::economy::GameText;
#[test]
fn shield_presses_follow_the_displaying_view_and_expire_on_row_reuse() {
    use crate::publication::{SessionId, Viewer};
    use panels::Tag;
    let _guard = panels::test_publication_lock();
    let context = panels::panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let image = eu4_harmony_core_native::test_image::Image::new();
    image.u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, 1);
    let m = image.memory();
    let w = WidgetPass::new(m, &|| true);
    let button = DisplayedObjectId::from_addr(72);
    for view in [View::Province, View::Colony, View::Siege, View::Trade] {
        let live = Live { owner: 70, root: HostWindowId::from_addr(71), query: Query::selected(view, 73).unwrap() };
        let bind = |country| {
            HOSTS.with_borrow_mut(|hosts| {
                let host = hosts.entry(view).or_insert_with(|| Host::new(m, live, context));
                let target = RightClick::Diplomacy(country);
                host.right_clicks.insert(button, target.clone());
                host.canvas.begin_pass(&w, crate::IdlerId::from_addr(1)).unwrap().fallback_binding(button, Intent::RightOnly(target));
                host.canvas.commit_bindings(actions::register(live, context, Tag(1))).unwrap();
            });
            right_press(button, true).unwrap()
        };
        let held = bind(Tag(2));
        assert_eq!(held.live, live);
        assert!(right_press(button, false).is_none());
        assert_eq!(held.lifetime, bind(Tag(2)).lifetime);
        assert_ne!(held.target, bind(Tag(3)).target);
        assert_ne!(held.lifetime, bind(Tag(2)).lifetime);
        HOSTS.with_borrow_mut(|hosts| hosts.remove(&view).unwrap().discard());
        assert!(right_press(button, true).is_none());
    }
}
#[test]
fn building_chooser_is_local_to_the_current_province() {
    let mut ui = Settings::default();
    assert!(!ui.building_list);
    ui.apply(Local::BuildingList(true));
    ui.apply(Local::BuildingList(true));
    assert!(ui.building_list);
    assert!(!ui.preserved_across_selection().building_list);
    ui.apply(Local::BuildingList(false));
    assert!(!ui.building_list);
    ui.apply(Local::BuildingList(true));
    ui.apply(Local::Buildings);
    assert!(!ui.building_list);
}
#[test]
fn objectives_and_recruitment_belong_to_one_selection() {
    let mut ui = Settings::default();
    assert!(!ui.objectives);
    ui.apply(Local::Objectives);
    assert!(ui.objectives);
    ui.apply(Local::Cultures);
    ui.apply(Local::Recruit(Recruitment::Navy));
    assert!(!ui.cultures);
    assert_eq!(ui.recruit.current(), Some(Recruitment::Navy));
    let next = ui.preserved_across_selection();
    assert!(!next.objectives && next.recruit.is_closed());
    ui.apply(Local::Cultures);
    assert!(ui.cultures && ui.recruit.is_closed());
}
#[test]
fn tabs_and_subwindows_persist_across_close_while_transient_pickers_reset() {
    let mut ui = Settings::default();
    assert_eq!(ui.detail(), Detail::Buildings);
    ui.apply(Local::Buildings);
    assert_eq!(ui.detail(), Detail::Main);
    ui.apply(Local::Buildings);
    assert_eq!(ui.detail(), Detail::Buildings);
    ui.apply(Local::ToggleState);
    assert_eq!(ui.detail(), Detail::State);
    ui.apply(Local::Edicts);
    assert_eq!(ui.detail(), Detail::Edicts);
    ui.apply(Local::Close);
    assert_eq!(ui.detail(), Detail::State);
    assert!(!ui.edicts);
    ui.apply(Local::ToggleState);
    assert_eq!(ui.detail(), Detail::Buildings);
    ui.apply(Local::Institutions);
    assert_eq!(ui.detail(), Detail::BuildingsAndInstitutions);
    assert!(ui.buildings);
    ui.apply(Local::Buildings);
    assert_eq!(ui.detail(), Detail::Main);
    ui.apply(Local::Institutions);
    assert_eq!(ui.detail(), Detail::Institutions);
    assert!(!ui.buildings);
    ui.apply(Local::History(true));
    ui.apply(Local::Goods);
    ui.apply(Local::Close);
    assert_eq!(ui.detail(), Detail::Institutions);
    assert!(!ui.buildings && !ui.history && !ui.goods);
}
#[test]
fn buildings_button_stays_visible_until_state_tab_or_buildings_toggle_and_persists_per_owner() {
    use crate::publication::{SessionId, Viewer};
    use panels::Tag;
    let _guard = panels::test_publication_lock();
    let m = &Memory { base: 0 };
    BUILDINGS_BUTTON_SYNCED_OWNER.set(None);
    PRESERVED_PROVINCE_LOCAL.set(None);
    let context = panels::panel_bus().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
    let live = Live { owner: 500, root: HostWindowId::from_addr(501), query: Query::selected(View::Province, 502).unwrap() };
    let initial = Host::new(m, live, context);
    assert!(initial.display.local.buildings && !initial.display.local.buildings_button_synced);
    let mut ui = initial.display.local;
    ui.apply(Local::Institutions);
    ui.apply(Local::Goods);
    assert!(!ui.buildings_button_synced);
    ui.apply(Local::ToggleState);
    assert!(ui.buildings_button_synced);
    assert!(ui.preserved_across_selection().buildings_button_synced);
    BUILDINGS_BUTTON_SYNCED_OWNER.set(Some(live.owner));
    let reopened = Host::new(m, live, context);
    assert!(reopened.display.local.buildings && reopened.display.local.buildings_button_synced);
    let other_owner = Host::new(m, Live { owner: 600, ..live }, context);
    assert!(!other_owner.display.local.buildings_button_synced);
    reset(0);
    assert!(!Host::new(m, live, context).display.local.buildings_button_synced);
}
#[test]
fn culture_and_occupation_choosers_are_exclusive() {
    let mut ui = Settings::default();
    ui.apply(Local::Cultures);
    ui.apply(Local::Transfer);
    assert!(ui.transfer && !ui.cultures);
    ui.apply(Local::Cultures);
    assert!(!ui.transfer && ui.cultures);
}
#[test]
fn state_columns_remember_their_own_direction() {
    let mut ui = Settings::default();
    for (column, descending) in [(1, true), (3, false), (3, true), (1, true), (1, false), (3, true)] {
        ui.apply(Local::SortState(column));
        assert_eq!(ui.state_sort.order(), TableSort::new(column, descending));
    }
}
#[test]
fn trade_projection_sorts_only_the_borrowed_rows() {
    let row = |id, name: &[u8], power| CountryRow {
        color: None,
        tag: panels::Tag(id),
        name: GameText::from_bytes(name).unwrap(),
        power,
        income: 0,
        ships: 0,
        province: 0,
        indicator: 1,
        income_modifier: 0,
        power_modifier: 0,
        merchant: false,
    };
    let rows = [row(3, b"America", 4), row(1, b"Castile", 4), row(2, b"Byzantium", 1)];
    let mut ui = Settings::default();
    let ids = |ui: Settings| ui.sorted(&rows).into_iter().map(|r| r.tag.0).collect::<Vec<_>>();
    assert_eq!(ids(ui), [1, 3, 2]);
    ui.apply(Local::Sort(Column::Power));
    assert_eq!(ids(ui), [2, 1, 3]);
    ui.apply(Local::Sort(Column::Name));
    assert_eq!(ids(ui), [3, 2, 1]);
    assert_eq!(rows[0].tag.0, 3);
}
