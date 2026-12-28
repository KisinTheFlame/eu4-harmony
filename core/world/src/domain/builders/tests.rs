use super::*;
#[test]
fn demands_contain_only_scalar_identities() {
    for tab in Tab::ALL {
        assert_eq!(Query::Tab(tab).variable_bytes(), 0)
    }
    assert_eq!(Query::Ledger { table: Table::Countries, columns: 14 }.variable_bytes(), 0);
    assert_eq!(Snapshot::Empty.variable_bytes(), 0);
    let page = Snapshot::Ledger(Ledger {
        filters: Box::new([]),
        years: None,
        table: Table::Countries,
        nations: Box::new([Nation { tag: Tag(1), name: text("Spain").unwrap(), groups: 1, viewer: false }]),
        lines: Box::new([Line {
            nation: Some(0),
            cells: Box::new([Cell { text: text("Madrid").unwrap(), ..Cell::default() }]),
            series: Box::new([1, 2]),
            selected: false,
        }]),
    });
    assert_eq!(page.variable_bytes(), size_of::<Nation>() + 5 + size_of::<Line>() + size_of::<Cell>() + 6 + 8);
    let menu = Snapshot::Menu(Box::new([Selection { query: Query::Building(2), key: text("marketplace").unwrap(), name: text("Market").unwrap() }]));
    assert_eq!(menu.variable_bytes(), size_of::<Selection>() + 17);
    let provinces = Snapshot::Provinces(ProvincePage {
        title: text("Make core").unwrap(),
        overextension: text("Overextension: 0%").unwrap(),
        rows: Box::new([Row {
            territory: false,
            queued_recruitment: false,
            map_icon: true,
            province: ProvinceId::new(236).unwrap(),
            name: text("London").unwrap(),
            development: crate::domain::Development { tax: 0, production: 0, manpower: 0 },
            autonomy: 0,
            autonomy_floor: 0,
            unrest: 0,
            unrest_text: text("-5").unwrap(),
            rebel_name: text("Peasants").unwrap(),
            autonomy_tooltip: text("tip").unwrap(),
            culture_tooltip: text("ctip").unwrap(),
            culture_delayed: text("cdel").unwrap(),
            culture_status_frame: Some(1),
            free_slots: 0,
            icon: 0,
            progress: None,
            detail: text("English").unwrap(),
            choices: Box::new([]),
        }]),
    });
    assert_eq!(provinces.variable_bytes(), 9 + 17 + size_of::<Row>() + 6 + 2 + 8 + 3 + 4 + 4 + 7);
}
#[test]
fn map_confirmations_keep_the_selected_culture_and_distinguish_recall() {
    let cmd = |action| Command { actor: Tag(1), owner: Tag(1), province: ProvinceId::new(183), action };
    assert_eq!(cmd(Action::Core).confirmation(), Some(Confirmation::Core));
    for recall in [true, false] {
        assert_eq!(cmd(Action::Missionary(recall)).confirmation(), Some(Confirmation::Missionary { recall }));
    }
    let key = text("francien").unwrap();
    assert_eq!(cmd(Action::Culture(key.clone())).confirmation(), Some(Confirmation::Culture(&key)));
    assert_eq!(cmd(Action::CancelCulture).confirmation(), Some(Confirmation::CancelCulture));
    assert_eq!(cmd(Action::Build(3)).confirmation(), None);
}
#[test]
fn written_orders_retain_the_destination_and_refuse_invalid_selections() {
    let cmd = |action| Command { actor: Tag(0x415246), owner: Tag(0x415246), province: ProvinceId::new(183), action };
    for action in [
        Action::Build(3),
        Action::Core,
        Action::Develop(2),
        Action::Exploit(0),
        Action::Autonomy(true),
        Action::Missionary(false),
        Action::Culture(text("francien").unwrap()),
        Action::CancelCulture,
        Action::Recruit { kind: 0, unit: text("western_medieval_infantry").unwrap() },
    ] {
        let written = cmd(action).written().unwrap();
        assert!(written.contains("183"), "{written}");
    }
    assert_eq!(cmd(Action::CancelCulture).written().unwrap(), r#"cancel_change_culture={ country="FRA" province=183 }"#);
    let subject = Command { owner: Tag(0x474e45), ..cmd(Action::Missionary(false)) };
    assert_eq!(subject.written().unwrap(), r#"send_missionary={ country="ENG" owned_by="FRA" location=183 }"#);
    assert_eq!(cmd(Action::Develop(3)).written(), None);
    assert_eq!(cmd(Action::Exploit(3)).written(), None);
    assert_eq!(cmd(Action::Culture(text("a }").unwrap())).written(), None);
}

#[test]
fn special_cells_include_their_images_shields_and_help_in_the_page_size() {
    let cell = Cell {
        kind: 4,
        flags: Box::new([Tag(1), Tag(2)]),
        image: text("image").unwrap(),
        help: text("help").unwrap(),
        delayed: text("detail").unwrap(),
        ..Cell::default()
    };
    let page = Ledger {
        filters: Box::new([]),
        years: None,
        table: Table::Wars,
        nations: Box::new([]),
        lines: Box::new([Line { nation: None, cells: Box::new([cell]), series: Box::new([]), selected: false }]),
    };
    assert_eq!(page.variable_bytes(), size_of::<Line>() + size_of::<Cell>() + 2 * size_of::<Tag>() + 15);
}
#[test]
fn investment_orders_are_bound_to_one_company_province() {
    let command = Command { actor: Tag(0x415246), owner: Tag(0x415246), province: ProvinceId::new(183), action: Action::Invest(73) };
    let order = command.written().unwrap();
    assert!(order.contains("make_trade_company_investment") && order.contains("73") && order.contains("183"));
    assert!(Command { province: None, ..command }.written().is_none());
}
