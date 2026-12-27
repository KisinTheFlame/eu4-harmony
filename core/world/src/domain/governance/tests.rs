#[cfg(test)]
use super::court::RoyalActionExt;
use super::*;

const FRA: Tag = Tag(0x0100_0007_0041_5246);

#[test]
fn fixed_requests_and_empty_results_have_no_dynamic_storage() {
    for request in [Query::Empty, Query::Court, Query::Government, Query::Estates] {
        assert_eq!(request.variable_bytes(), 0);
    }
    assert_eq!(Snapshot::Empty.variable_bytes(), 0);
}

#[test]
fn nested_list_storage_includes_text_and_the_written_command_once() {
    let order = estates::written("grant_privilege", FRA, 4, 71);
    let entry = Privilege {
        name: GameText::empty(),
        granted_tip: Tip::new(text("entry").unwrap(), GameText::empty()),
        picker: None,
        id: 71,
        sprite: GameText::empty(),

        granted: false,
        action: action(true, text("reason").unwrap(), order.clone()).unwrap(),
    };
    let estate = Estate {
        id: 4,
        icon: 2,
        slice: Slice::default(),
        name_tip: Tip::default(),
        share_tip: Tip::default(),
        loyalty_tip: Tip::default(),
        influence_tip: Tip::default(),
        count_tip: Tip::default(),
        modifier_tip: Tip::default(),
        picker_subtitle: GameText::empty(),
        name: text("noble").unwrap(),
        land: text("50%").unwrap(),
        loyalty: text("41").unwrap(),
        influence: text("39").unwrap(),
        effects: Box::new([]),
        count: GameText::empty(),
        privileges: Box::new([entry]),
    };
    let snapshot = Snapshot::Estates(Box::new(Estates {
        effects: Box::new([]),
        crown: text("50%").unwrap(),
        agenda: None,
        agenda_title: GameText::empty(),
        picker_title: GameText::empty(),
        manage: GameText::empty(),
        share_tip: Tip::default(),
        modifier_tip: Tip::default(),
        slice: Slice::default(),
        has_crown_range: false,
        interactions: Box::new([]),
        estates: Box::new([estate]),
    }));
    assert_eq!(snapshot.variable_bytes(), size_of::<Estates>() + size_of::<Estate>() + size_of::<Privilege>() + 3 + 5 + 3 + 2 + 2 + 5 + 6 + order.len());
}

#[test]
fn court_storage_counts_optional_people_and_native_text_bytes() {
    let action =
        Action { enabled: true, tooltip: text([0xa3]).unwrap(), delayed: text("why").unwrap(), command: Command::Focus { before: 3, after: 1 }, confirm: None };
    let person = Person {
        name: text("Ana").unwrap(),
        age: text("30").unwrap(),
        age_years: 30,
        skills: std::array::from_fn(|_| text("4").unwrap()),
        claim: GameText::empty(),
        traits: Box::new([court::Personality { tip: text("just").unwrap().into(), texture: text("image").unwrap(), progress: None }]),
        female: true,
        skill_tips: Default::default(),
    };
    let snapshot = Snapshot::Court(Box::new(Court {
        family: [Some(person), None, None],
        succession: std::array::from_fn(|_| Some(action.clone())),
        support: None,
        support_dlc: false,
        heir_crown: false,
        consort_crown: false,
        heir_banner: false,
        consort_banner: false,
        show_claim: false,
        extend: Some(action.clone().confirmed(text("Title").unwrap(), text("Body").unwrap())),
        no_advisor: GameText::empty(),
        absent: Default::default(),
        election: GameText::empty(),
        current_focus: 3,
        purchase: GameText::empty(),
        family_tips: Default::default(),
        seats: std::array::from_fn(|_| Seat::empty()),
        focus: std::array::from_fn(|_| action.clone()),
        advisors: Box::new([]),
    }));
    assert_eq!(snapshot.variable_bytes(), size_of::<Court>() + size_of::<court::Personality>() + 3 + 2 + 3 + 4 + 5 + 7 * 4 + 5 + 4);
}

#[test]
fn country_index_and_tag_have_different_native_writers() {
    assert_eq!(RoyalAction::Abdicate.written(FRA), "abdicate_command={ country=7 }");
    assert_eq!(RoyalAction::Extend.written(FRA), "extend_regency={ country=7 }");
    assert_eq!(RoyalAction::Disinherit.written(FRA), "disinherit_command={ country=7 }");
    assert_eq!(RoyalAction::Introduce.written(FRA), r#"assign_heir={ members={ dummy="FRA" } }"#);
    assert_eq!(focus::written(FRA.letters(), focus::NONE), r#"set_national_focus_command={ country="FRA" power=3 }"#);
    assert_eq!(court::dismiss(FRA, 79), r#"dismiss_advisor={ country="FRA" advisor={ id=79 type=51 } }"#);
}

#[test]
fn command_indices_are_definition_ids_in_native_tuple_order() {
    assert_eq!(estates::written("revoke_privilege", FRA, 9, 83), r#"revoke_privilege={ members={ dummy="FRA" dummy=9 dummy=83 } }"#);
    assert_eq!(estates::written_interaction(FRA, 4), r#"crown_land_interaction={ members={ dummy="FRA" dummy=4 } }"#);
}
#[test]
fn power_bar_uses_whole_points_and_clamps_after_subtracting_the_minimum() {
    assert_eq!(government::percent(16_900, 10_500, 30_100), 30);
    assert_eq!(government::percent(-30_000, -10_000, 10_000), 0);
    assert_eq!(government::percent(600_000, 0, 100_000), 100);
    assert_eq!(government::percent(10_000, 20_000, 20_000), 0);
}
