use super::*;
const FRA: Tag = Tag(0x0100_0001_0041_5246);

#[test]
fn commands_use_native_tokens_and_keep_distinct_loan_id_parts() {
    for (command, expected) in [
        (Command::Debase(1), r#"debase_currency={ country="FRA" }"#),
        (Command::Debase(3), r#"debase_currency={ country="FRA" multiples=3 }"#),
        (Command::TakeLoan, r#"take_bank_loan={ country="FRA" }"#),
        (Command::Repay(LoanId { id: 12, kind: 4713 }), r#"pay_loan={ country="FRA" loan={ id=12 type=4713 } }"#),
        (Command::RepayAll, r#"pay_all_loans={ country="FRA" }"#),
        (Command::Bankruptcy, r#"go_bankrupt={ country="FRA" }"#),
        (Command::ReduceInflation, r#"spend_power_command={ country="FRA" power={ category=15 skill=0 } }"#),
        (Command::Buy { index: 89, kind: PowerKind::Mil, special: false }, r#"spend_power_command={ country="FRA" power={ data=89 category=0 skill=2 } }"#),
        (Command::Buy { index: 89, kind: PowerKind::Mil, special: true }, r#"spend_power_command={ country="FRA" power={ data=89 category=31 skill=2 } }"#),
        (Command::Research { index: 8, kind: PowerKind::Dip, level: 5 }, r#"spend_power_command={ country="FRA" power={ data=8 category=1 skill=1 } }"#),
        (Command::Embrace(3), "embrace_institution_command={ country=1 institutions=3 message=yes }"),
    ] {
        assert_eq!(write_command(&command, FRA, None).as_deref(), Some(expected));
    }
}
#[test]
fn war_taxes_require_a_normal_country_and_an_explicit_change() {
    for raised in [false, true] {
        let toggle = Command::WarTaxes { expected_raised: raised, target_raised: !raised };
        assert_eq!(write_command(&toggle, FRA, None), Some(crate::economy::written_war_taxes(FRA, !raised)));
        assert_eq!(write_command(&toggle, Tag::NONE, None), None);
        assert_eq!(write_command(&Command::WarTaxes { expected_raised: raised, target_raised: raised }, FRA, None), None);
    }
}

#[test]
fn group_commands_need_a_resolved_key() {
    for abandon in [true, false] {
        let command = Command::Choose { index: 57, abandon };
        assert!(write_command(&command, FRA, None).is_none());
        let name = if abandon { "abandon_idea_group" } else { "add_idea_group" };
        assert_eq!(write_command(&command, FRA, Some("trade_ideas")).unwrap(), format!(r#"{name}={{ country="FRA" idea_group="trade_ideas" }}"#));
    }
    assert!(write_command(&Command::Buy { index: u32::MAX, kind: PowerKind::Mil, special: false }, FRA, None).is_none());
}

#[test]
fn inline_queries_have_no_heap_cost() {
    for q in [Query::Empty, Query::Economy { preview: Some(EconomySliders::default().into()) }, Query::Technology, Query::Ideas { picker: true }] {
        assert_eq!(q.variable_bytes(), 0);
    }
    assert_eq!(Snapshot::Empty.variable_bytes(), 0);
}

#[test]
fn technology_charges_spare_capacity_and_nested_requirements() {
    let mut t = Research {
        spread_tip: GameText::empty(),
        embrace_cost_tip: GameText::empty(),
        innovation_tip: Tip::new(text("x").unwrap(), text("yy").unwrap()),
        show_institutions: GameText::empty(),
        progress_label: text("Label:").unwrap(),
        group: GameText::empty(),
        spread: GameText::empty(),
        embrace_cost: GameText::empty(),
        penalty: GameText::empty(),
        totals: Vec::new(),
        units: vec![unlocks::CurrentUnit { name: text("unit").unwrap(), tooltip: Tip::default() }],
        innovation: Some(text("123").unwrap()),
        institutions: Vec::with_capacity(4),
        tables: Vec::with_capacity(3),
    };
    let required = Requirement { index: 1, frame: 5, sprite: text("abc").unwrap(), tooltip: text("d").unwrap() };
    t.tables.push(Table {
        history: Default::default(),
        current_tip: GameText::empty(),
        progress_tip: GameText::empty(),
        time_icon_tip: Tip::default(),
        time_value_tip: Tip::default(),
        index: 3,
        key: String::with_capacity(16),
        name: GameText::empty(),
        level: text("3").unwrap(),
        next: GameText::empty(),
        cost: text("400").unwrap(),
        progress: 30,
        time: text("0%").unwrap(),
        requirements: vec![required],
        benefits: Vec::new(),
        units: vec![text("name").unwrap()],
        buildings: vec![BuildingUnlock { index: 2, tooltip: text("mill").unwrap(), sprite: text("gfx").unwrap() }],
        research: None,
    });
    assert_eq!(
        Snapshot::Technology(Box::new(t)).variable_bytes(),
        size_of::<Research>()
            + 12
            + 4 * size_of::<Institution>()
            + 3 * size_of::<Table>()
            + 16
            + 6
            + size_of::<Requirement>()
            + 4
            + size_of::<unlocks::CurrentUnit>()
            + size_of::<GameText>()
            + size_of::<BuildingUnlock>()
            + 15
    );
}

#[test]
fn ideas_charge_each_group_and_command_text() {
    let offer = Offer {
        confirm: Some(ConfirmPrompt { title: text("ab").unwrap(), body: text("cd").unwrap() }),
        enabled: true,
        delayed: text("d").unwrap(),
        tooltip: text("123").unwrap(),
        command: Command::Written(text("ab").unwrap()),
    };
    let idea = Idea {
        delayed: text("abc").unwrap(),
        texture: GameText::empty(),
        index: 0,
        name: text("a").unwrap(),
        tooltip: text("b").unwrap(),
        buy: Some(offer.clone()),
    };
    let group = Group {
        progress: 0,
        progress_tip: GameText::empty(),
        category_tip: Tip::default(),
        bonus_tip: Tip::default(),
        count: GameText::empty(),
        power_icon: GameText::empty(),
        sprite: GameText::empty(),
        bonus_icon: GameText::empty(),
        tradition_icons: [GameText::empty(), GameText::empty()],
        index: 0,
        kind: PowerKind::Adm,
        name: text("c").unwrap(),
        cost: text("d").unwrap(),
        bonus: text("e").unwrap(),
        traditions: text("f").unwrap(),
        ideas: vec![idea],
        unlocked: 0,
        action: Some(offer),
    };
    let snapshot = Snapshot::Ideas(Box::new(Ideas {
        progress_tip: GameText::empty(),
        national_tip: Tip::default(),
        national: Some(group.clone()),
        groups: vec![group.clone()],
        choices: vec![group],
        slots: vec![],
        progress: 0,
    }));
    assert_eq!(snapshot.variable_bytes(), size_of::<Ideas>() + 2 * size_of::<Group>() + 3 * (size_of::<Idea>() + 29));
}

#[test]
fn budget_charges_heap_rows_loan_offers_and_labels() {
    let one = || text("a").unwrap();
    let offer = || Offer { confirm: None, enabled: true, delayed: one(), tooltip: one(), command: Command::RepayAll };
    let row =
        || Amount { secondary: one(), name: one(), value: one(), tooltip: Tip::new(one(), one()), slider_tip: one().into(), secondary_tooltip: one().into() };
    let loan = Loan { id: LoanId { id: 42, kind: 7 }, lender: one(), amount: one(), expiry: one(), pay: offer() };
    let budget = Budget {
        war_taxes: WarTaxes { raised: true, eligible: true, tip: Tip::new(one(), one()) },
        income: vec![row()],
        expenses: vec![row(), row()],
        income_total: one(),
        expense_total: one(),
        balance: one(),
        treasury: one(),
        loan_size: one(),
        inflation: one(),
        hovers: Hovers { inflation_info: Tip::new(one(), one()), ..Default::default() },
        inflation_history: vec![1, 2],
        inflation_trend: 1,
        development: one(),
        autonomy: one(),
        war_exhaustion: one(),
        mercantilism: one(),
        take: offer(),
        debase: offer(),
        debase_all: offer(),
        reduce: offer(),
        bankrupt: offer(),
        repay: one(),
        repay_all: offer(),
        loans: vec![loan],
    };
    assert_eq!(
        Snapshot::Economy(Box::new(budget)).variable_bytes(),
        size_of::<Budget>() + 3 * size_of::<Amount>() + size_of::<Loan>() + 21 + 11 + 12 + 5 + 10 + 2
    );
}
