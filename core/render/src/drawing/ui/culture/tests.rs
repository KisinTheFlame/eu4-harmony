use super::rows::*;

#[test]
fn a_shared_state_total_includes_other_cultures_and_preserves_fractional_development() {
    let mut totals = StateTotals::default();
    assert_eq!(totals.row(None), Development::default());
    totals.add(Id(0), 500, 300, 199);
    totals.add(Id(1), 700, 1000, 300);
    totals.add(Id(0), 250, 500, 1);
    assert_eq!(totals.row(Some(Id(0))), Development { whole: 1, share: 466 });
    assert_eq!(totals.row(Some(Id(1))), Development { whole: 2, share: 533 });
    assert_eq!(totals.row(None), Development::default());
}

#[test]
fn a_zero_denominator_leaves_the_matching_sum_in_the_native_share_slot() {
    let mut totals = StateTotals::default();
    totals.add(Id(0), 1500, 0, 0);
    totals.add(Id(1), -1500, 0, 0);
    assert_eq!(totals.row(Some(Id(0))), Development { whole: 0, share: 1500 });
    assert_eq!(totals.row(Some(Id(1))), Development { whole: 0, share: -1500 });
}

#[test]
fn state_development_wraps_before_the_signed_wide_division() {
    let mut totals = StateTotals::default();
    totals.add(Id(0), i32::MAX, 1, 0);
    assert_eq!(totals.row(Some(Id(0))), Development { whole: -2_147_483, share: 1000 });
    totals.add(Id(0), -1, 0, 0);
    totals.add(Id(1), 1, 0, 0);
    assert_eq!(totals.row(Some(Id(0))), Development { whole: 2_147_483, share: -999 });
    assert_eq!(totals.row(Some(Id(1))), Development::default());
}

#[test]
fn first_collection_is_ready_in_the_constructor_and_revoked_on_reset() {
    let page = super::super::Page::new();
    let input = |culture| Input::Assimilation(vec![Owned { culture: Id(culture), group: Id(1), colonial: false }]);
    let collect = |culture, current| page.resolve(input(culture), || current, compute);
    assert_eq!(collect(1, true).unwrap().cultures, [Id(1)]);
    assert_eq!(collect(1, false), None);
    assert_eq!(collect(2, true).unwrap().cultures, [Id(2)]);
}

fn core(id: u32, owned: bool, in_group: bool) -> Core {
    Core { culture: Id(id), owned, in_group }
}

#[test]
fn a_group_supplies_its_own_order_and_promotions_extend_it_only_once() {
    let input = Input::Ordinary {
        primary: Id(1),
        members: Some(vec![Id(3), Id(1), Id(3)]),
        promoted: vec![Id(1), Id(4), Id(4), Id(5)],
        cores: vec![
            core(8, false, false),
            core(1, true, false),
            core(6, true, true),
            core(4, true, false),
            core(7, true, false),
            core(8, true, false),
            core(7, true, false),
        ],
    };
    assert_eq!(compute(&input), Output { related: vec![Id(3), Id(1), Id(3), Id(4), Id(5)], cultures: vec![Id(7), Id(8)] });
}

#[test]
fn an_invalid_group_and_a_valid_empty_group_have_different_primary_rules() {
    let input = |members| Input::Ordinary {
        primary: Id(4),
        members,
        promoted: vec![Id(7)],
        cores: vec![core(4, true, false), core(8, true, true), core(2, true, false)],
    };
    assert_eq!(compute(&input(None)), Output { related: vec![Id(4), Id(7)], cultures: vec![Id(2)] });
    assert_eq!(compute(&input(Some(vec![]))), Output { related: vec![Id(7)], cultures: vec![Id(2)] });
}

#[test]
fn assimilation_keeps_first_non_colonial_occurrence_of_each_culture_and_group() {
    let owned = |culture, group, colonial| Owned { culture: Id(culture), group: Id(group), colonial };
    let input = Input::Assimilation(vec![owned(1, 4, true), owned(2, 6, false), owned(2, 6, false), owned(3, 6, false), owned(1, 4, false), owned(5, 8, true)]);
    assert_eq!(compute(&input), Output { cultures: vec![Id(2), Id(3), Id(1)], related: vec![Id(6), Id(4)] });
}

#[test]
fn collection_handles_modded_lists_beyond_both_inline_capacities() {
    let input = Input::Assimilation((0..501).rev().map(|i| Owned { culture: Id(i), group: Id(i / 2), colonial: false }).collect());
    let output = compute(&input);
    assert_eq!(output.cultures, (0..501).rev().map(Id).collect::<Vec<_>>());
    assert_eq!(output.related, (0..251).rev().map(Id).collect::<Vec<_>>());
}
