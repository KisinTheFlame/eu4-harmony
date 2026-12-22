use super::*;
use eu4_harmony_core_text::unicode::LedgerSearch;
use eu4_harmony_core_world::domain::{
    builders::{Cell, Ledger, Line, Nation},
    Development, ProvinceId,
};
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
        province: ProvinceId::new(id).unwrap(),
        name: text(name),
        development: Development { tax, production: 0, manpower: 0 },
        autonomy: 0,
        unrest: 0,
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
    let data = Ledger { years: None, table: Table::Countries, nations, lines };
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
