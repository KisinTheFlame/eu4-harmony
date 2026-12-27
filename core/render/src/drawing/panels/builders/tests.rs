use super::*;
use eu4_harmony_core_text::unicode::LedgerSearch;
use eu4_harmony_core_world::domain::{
    builders::{Cell, Ledger, Line, Nation},
    Development, ProvinceId,
};
#[test]
fn minimap_keeps_the_ledger_action_while_closed_and_dialogs_block_the_toggle() {
    use eu4_harmony_core_native::{
        objects::gui::window_gui,
        points::register_checked,
        test_image::{Image, Object},
    };
    extern "C" fn find(window: usize, name: *const std::ffi::c_char) -> usize {
        if unsafe { CStr::from_ptr(name) } == c"ledger_button" {
            window + 8
        } else {
            0
        }
    }
    extern "C" fn show(gui: usize) {
        unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 1 }
    }
    extern "C" fn hide(gui: usize) {
        unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 0 }
    }
    extern "C" fn raise(window: usize) {
        unsafe { *((window + 8) as *mut u8) += 1 }
    }
    let _lock = panels::test_publication_lock();
    register_checked(&crate::drawing::tests::declared());
    let context = panels::world_executor().install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
    let image = Image::new();
    let m = image.memory();
    let minimap = Object::new(0x200).points_to(0, Object::new(0x100).u64(GuiWindow::FIND_BUTTON, find as *const () as u64));
    let root = Object::new(0x200)
        .points_to(0, Object::new(0x80).u64(RAISE, raise as *const () as u64))
        .points_to(GuiWindow::GUI, Object::new(0xa0).u64(window_gui::SHOW, show as *const () as u64).u64(window_gui::HIDE, hide as *const () as u64));
    let owner = Object::new(0x100).u64(Kind::Ledger.root(), root.at() as u64);
    let idler = Object::new(0x6000)
        .points_to(InGameIdler::MINIMAP, Object::new(MINIMAP_ROOT + 8).u64(MINIMAP_ROOT, minimap.at() as u64))
        .u64(Kind::Ledger.owner_offset(), owner.at() as u64);
    let button = DisplayedObjectId::from_addr(minimap.at() + 8);
    bind_ledger(m, idler.at(), context).unwrap();
    let first = panels::actions::published(button).unwrap();
    let dialog = Object::new(0x200).u8(GuiWindow::OPEN, 1);
    let modal = Object::new(16).u64(8, dialog.at() as u64);
    for (slot, at) in [(SAVE_DIALOG, dialog.at()), (InGameIdler::MENU, dialog.at()), (MODAL, modal.at())] {
        idler.set(slot, &at.to_ne_bytes());
        assert!(!toggle_ledger_on_gui(m, idler.at()).unwrap());
        idler.set(slot, &0usize.to_ne_bytes());
    }
    assert!(toggle_ledger_on_gui(m, idler.at()).unwrap());
    assert_eq!(m.u8(root.at() + GuiWindow::OPEN), Ok(1));
    assert_eq!(m.u8(root.at() + 8), Ok(1));
    assert_eq!(m.u8(owner.at() + ledger::DIRTY), Ok(1));
    assert!(toggle_ledger_on_gui(m, idler.at()).unwrap());
    assert_eq!(m.u8(root.at() + GuiWindow::OPEN), Ok(0));
    bind_ledger(m, idler.at(), context).unwrap();
    assert_eq!(panels::actions::published(button), Some(first));
    reset();
    assert!(panels::actions::published(button).is_none());
}

fn text(s: &str) -> GameText {
    GameText::from_bytes(s.as_bytes()).unwrap()
}
#[test]
fn map_tools_include_the_core_missionary_and_culture_pages() {
    for page in [3, 4, 6] {
        assert!(construction::map_tool(construction::query(page, None).unwrap()));
    }
    assert!(construction::map_tool(Query::Culture(7)));
    assert!(construction::map_tool(Query::MissionariesWithSubjects));
    assert!(!construction::map_tool(Query::Cultures));
    assert!(!construction::map_tool(Query::Tab(Tab::Autonomy)));
}
#[test]
fn selecting_another_tab_forgets_the_pending_destination() {
    for (i, &t) in Tab::ALL.iter().enumerate() {
        assert_eq!(construction::query(i as u32, None), Some(Query::Tab(t)));
    }
    assert_eq!(construction::query(13, None), None);
    assert_eq!(construction::query(6, Some(Query::Culture(42))), Some(Query::Culture(42)));
    assert_eq!(construction::query(1, Some(Query::Recruit(3))), Some(Query::Recruit(3)));
    assert_eq!(construction::query(2, Some(Query::Recruit(3))), Some(Query::Tab(Tab::Buildings)));
    assert_eq!(construction::query(0, Some(Query::Building(7))), Some(Query::Tab(Tab::Land)));
}
#[test]
fn province_sorting_keeps_the_order_bound_to_its_province() {
    let row = |id, name, tax| Row {
        territory: false,
        map_icon: true,
        province: ProvinceId::new(id).unwrap(),
        name: text(name),
        development: Development { tax, production: 0, manpower: 0 },
        autonomy: 0,
        autonomy_floor: 0,
        unrest: 0,
        unrest_text: GameText::empty(),
        rebel_name: GameText::empty(),
        autonomy_tooltip: GameText::empty(),
        culture_tooltip: GameText::empty(),
        culture_delayed: GameText::empty(),
        culture_status_frame: None,
        free_slots: 0,
        icon: 0,
        progress: None,
        detail: GameText::empty(),
        choices: Box::new([]),
    };
    let rows = [row(1, "York", 1000), row(2, "London", 8000)];
    let mut sort = Sort::default();
    for (column, id) in [(0, 2), (0, 1), (1, 1), (1, 2)] {
        sort.select(column);
        assert_eq!(construction::sorted(&rows, sort)[0].province.get(), id);
    }
}
#[test]
fn ledger_joins_the_group_union_with_name_search_and_preserves_the_viewer() {
    let nations = ["France", "Portugal", "Poland", "Spain"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| Nation { tag: Tag(i as u64), name: text(name), groups: 1 << i, viewer: i == 0 })
        .collect();
    let lines = [7, 2, 3, 1]
        .into_iter()
        .enumerate()
        .map(|(i, number)| Line { nation: Some(i), cells: Box::new([Cell { kind: 17, number, ..Cell::default() }]), selected: false, series: Box::new([]) })
        .collect();
    let data = Ledger { filters: Box::new([]), years: None, table: Table::Countries, nations, lines };
    let mut sort = Sort::default();
    let search = || LedgerSearch::new(b"PO".to_vec(), false);
    assert_eq!(ledger::order(&data, 0, search(), sort), [0, 1, 2]);
    assert_eq!(ledger::order(&data, 2 | 8, search(), sort), [0, 1]);
    let mut known = data.clone();
    known.nations[1].groups = 256;
    known.nations[2].groups = 64;
    known.nations[3].groups = 128;
    assert_eq!(ledger::order(&known, 256 | 128, None, sort), [0, 1, 3]);
    assert_eq!(ledger::order(&known, 64, search(), sort), [0, 2]);
    sort.select(0);
    assert_eq!(ledger::order(&data, 2 | 4, None, sort), [1, 2, 0]);
    sort.select(0);
    assert_eq!(ledger::order(&data, 0, None, sort), [0, 2, 1, 3]);
}
#[cfg(feature = "dev")]
#[test]
fn game_path_does_not_open_demands() {
    use crate::drawing::{
        publication::{Revision, SessionId, Viewer},
        SPEED_UP,
    };
    use eu4_harmony_core_native::{speed_up, test_image::Image};
    const CHILD: &str = "EU4_HARMONY_BUILDER_PATH_TEST";
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"), "{output:?}");
        return;
    }
    let _lock = panels::test_publication_lock();
    let bus = panels::world_executor();
    bus.install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap();
    bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
    assert!(panels::uses_ordered_inputs());
    speed_up::init(&[&[&SPEED_UP]], &["all".into()], &[]).unwrap();
    assert!(speed_up::game_path(&SPEED_UP));
    assert!(!panels::uses_ordered_inputs());
    assert!(reproject(Image::new().memory(), 1, &bus.acquire().unwrap(), &|| true));
    assert_eq!(bus.metrics().tracked_demands, 0);
}

#[test]
fn ledger_navigation_wraps_and_rebuilds_changed_widgets() {
    assert_eq!(ledger::adjacent(0, 36, false), 35);
    assert_eq!(ledger::adjacent(35, 36, true), 0);
    for i in 0..36 {
        assert_eq!(ledger::adjacent(ledger::adjacent(i, 36, true), 36, false), i);
    }
    let mut cells = [Cell { kind: 23, flags: Box::new([Tag(1)]), ..Cell::default() }];
    let id = ledger::row_key(0, &cells);
    cells[0].flags[0] = Tag(2);
    assert_eq!(ledger::row_key(0, &cells), id);
    cells[0].kind = 4;
    let group = ledger::row_key(0, &cells);
    assert_ne!(group, id);
    cells[0].flags = Box::new([Tag(1), Tag(2)]);
    assert_ne!(ledger::row_key(0, &cells), group);
    assert_ne!(ledger::row_key(0, &cells), ledger::row_key(1, &cells));
}
#[test]
fn state_tools_remain_on_the_same_tab_when_the_demand_changes() {
    for query in [Query::Investments, Query::Invest(42), Query::Estates, Query::Edicts, Query::PickEdict(183)] {
        assert_eq!(construction::query(Tab::States as u32, Some(query)), Some(query));
        assert_eq!(construction::query(Tab::Development as u32, Some(query)), Some(Query::Tab(Tab::Development)));
    }
}

#[test]
fn country_and_score_pages_reuse_visible_slots_but_order_by_different_values() {
    let mut data = Ledger {
        table: Table::Countries,
        years: None,
        filters: Box::new([]),
        nations: Box::new([]),
        lines: [(19, "Sweden"), (1, "Ming"), (886, "Aachen")]
            .into_iter()
            .map(|(rank, name)| Line {
                nation: None,
                cells: Box::new([Cell { kind: 17, number: rank, ..Cell::default() }, Cell { kind: 5, text: text(name), ..Cell::default() }]),
                series: Box::new([]),
                selected: false,
            })
            .collect(),
    };
    for (table, expected) in [(Table::Countries, [2, 1, 0]), (Table::Government, [2, 1, 0]), (Table::Scores, [1, 0, 2]), (Table::AgeScores, [1, 0, 2])] {
        data.table = table;
        let query = Query::Ledger { table, columns: 2 };
        let mut sort = ledger::initial_sort(Some(query));
        assert_eq!(ledger::order(&data, 0, None, sort), expected);
        sort.select(sort.column.unwrap());
        assert_eq!(ledger::order(&data, 0, None, sort), [expected[2], expected[1], expected[0]]);
        assert!(ledger::reuse_slots(query, b"default_listbox_entry"));
        assert!(!ledger::reuse_slots(query, b"filter_list_item"));
    }
}

#[test]
fn exploit_and_autonomy_map_rows_match_native_truncation_and_filters() {
    assert_eq!(exploit_tax(15_040), "15.0");
    assert_eq!(exploit_tax(17_299), "17.2");
    assert_eq!(exploit_tax(14_880), "14.8");
    assert_eq!(exploit_tax(4_000), "4.0");
    assert_eq!(exploit_tax(100_000), "100");
    assert_eq!(exploit_sailors(0), "0");
    assert_eq!(exploit_sailors(76_140), "76");
    assert_eq!(exploit_sailors(207_900), "207");
    assert_eq!(exploit_sailors(300_000), "300");
    assert_eq!(exploit_manpower(99), "99");
    assert_eq!(exploit_manpower(250), "250");
    assert_eq!(exploit_manpower(825), "825");
    assert_eq!(exploit_manpower(1_250), "1,250");
    assert_eq!(exploit_manpower(125_000), "125k");

    let sample = |territory, autonomy, unrest| Row {
        territory,
        map_icon: true,
        province: ProvinceId::new(236).unwrap(),
        name: text("London"),
        development: Development { tax: 1000, production: 1000, manpower: 1000 },
        autonomy,
        autonomy_floor: 0,
        unrest,
        unrest_text: text("-9"),
        rebel_name: GameText::empty(),
        autonomy_tooltip: GameText::empty(),
        culture_tooltip: GameText::empty(),
        culture_delayed: GameText::empty(),
        culture_status_frame: None,
        free_slots: 0,
        icon: 0,
        progress: None,
        detail: GameText::empty(),
        choices: Box::new([]),
    };
    let page = |tab, groups| MapRows { root: HostWindowId::from_addr(1), actor: Tag(1), query: Query::Tab(tab), tab, groups, rows: &[] };
    assert!(!page(Tab::Autonomy, 0).includes(&sample(false, 0, -9000)));
    assert!(page(Tab::Autonomy, 0).includes(&sample(false, 6700, -9000)));
    assert!(page(Tab::Autonomy, 0).includes(&sample(false, 0, 1200)));
    assert!(page(Tab::Development, 0).includes(&sample(true, 0, 0)));
    assert!(page(Tab::Exploit, 0).includes(&sample(true, 0, 0)));
    for tab in [Tab::Cores, Tab::Missionaries, Tab::Autonomy, Tab::Culture, Tab::Development, Tab::Exploit] {
        let sort = construction::initial_sort(Some(Query::Tab(tab)));
        assert_eq!((sort.column, sort.descending), (Some(0), true));
    }
    assert_eq!(construction::initial_sort(Some(Query::Tab(Tab::States))).column, None);
}
