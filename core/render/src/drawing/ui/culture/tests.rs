use super::*;

#[test]
fn construction_has_only_one_chance_to_collect() {
    let page = Page::new();
    let input = |culture| Input::Assimilation(vec![Owned { culture: Id(culture), group: Id(1), colonial: false }]);
    let collect = |culture| rows(&page, input(culture), Some(|| true));
    assert_eq!(collect(1), None);
    page.compute(|_| panic!("an empty slot must stay empty"));

    page.prefetch(input(1), || true);
    assert_eq!(collect(1), None);
    assert_eq!(collect(2), None);
    page.compute(compute);
    assert_eq!(collect(1).unwrap().cultures, [Id(1)]);
    assert_eq!(collect(2), None);
    page.compute(|_| panic!("a miss must not queue a second calculation"));
    assert_eq!(rows(&page, input(1), Some(|| false)), None);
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
fn the_worker_handles_modded_lists_beyond_both_inline_capacities() {
    let input = Input::Assimilation((0..501).rev().map(|i| Owned { culture: Id(i), group: Id(i / 2), colonial: false }).collect());
    let output = compute(&input);
    assert_eq!(output.cultures, (0..501).rev().map(Id).collect::<Vec<_>>());
    assert_eq!(output.related, (0..251).rev().map(Id).collect::<Vec<_>>());
}
