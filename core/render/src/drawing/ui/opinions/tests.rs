use super::*;

fn select_rows(page: &Page<Request, Selection>, input: Input, filter: Filter, query: Vec<u8>) -> Option<Binding> {
    Sample { input, filter }.select(page, || true, query)
}

fn pair(target: Tag, country: Tag) -> Pair {
    Pair { target, country }
}

pub(in crate::drawing::ui::opinions) fn tag(i: u64) -> Tag {
    Tag((i << 32) | 0x0100_0000_0000_0000)
}

fn candidate(i: u64, name: &[u8], towards_target: i16, from_target: i16) -> Candidate {
    Candidate { tag: tag(i), visible: Some(Details { name: name.to_vec(), towards_target, from_target }) }
}

fn input() -> Input {
    Input {
        viewer: tag(7),
        target: tag(9),
        countries: vec![
            candidate(1, b"Beta", 10, -2),
            Candidate { tag: tag(8), visible: None },
            candidate(2, b"Alpha", 10, 17),
            candidate(3, b"Alpha", -5, 100),
            candidate(33, b"Zeta", 0, 0),
        ],
        filters: Filters { neighbors: vec![2, 2], neighbor_bits: 34, hostile: vec![1], special: [2, 12, 23], additional: vec![3], human: vec![2, 3] },
    }
}

fn table() -> Arc<Table> {
    Arc::new(build(input()))
}

fn order(selection: &Selection, sort: i32, reverse: bool) -> Vec<usize> {
    let mut position = selection.order(sort, reverse).unwrap();
    let mut result = vec![0; selection.count];
    for (index, ordinal) in selection.ordinal.iter().enumerate() {
        if let Some(n) = ordinal {
            result[position(index)] = *n;
        }
    }
    result
}

#[test]
fn assignment_and_both_sort_directions_preserve_native_ties() {
    let all = Selection::new(table(), &Filter::All, b"");
    assert_eq!(all.ordinal, [Some(0), None, Some(1), Some(2), Some(3)]);
    assert_eq!(order(&all, 0, false), [1, 2, 0, 3]);
    assert_eq!(order(&all, 0, true), [3, 0, 1, 2]);
    assert_eq!(order(&all, 1, false), [0, 1, 3, 2]);
    assert_eq!(order(&all, 1, true), [2, 3, 0, 1]);
    assert!(all.order(2, false).is_none());
}

#[test]
fn the_last_neighbor_word_can_have_unused_high_bits() {
    let filters = Filters { neighbors: vec![0, u32::MAX], neighbor_bits: 33, ..Default::default() };
    assert!(filters.matches(tag(9), tag(32)).neighbor);
    assert!(!filters.matches(tag(9), tag(34)).neighbor);
}

#[test]
fn each_filter_and_query_renumbers_the_matching_rows_only() {
    let shared = table();
    let kept = |filter, query: &[u8]| {
        let selection =
            Selection::new(shared.clone(), &if filter == 3 { Filter::Access(vec![false, false, false, true, false]) } else { Filter::new(filter) }, query);
        selection.ordinal.iter().enumerate().filter_map(|(i, ordinal)| ordinal.map(|_| shared.input.countries[i].tag.index())).collect::<Vec<_>>()
    };
    assert_eq!(kept(1, b""), [1, 33]);
    assert_eq!(kept(2, b""), [1, 2, 3]);
    assert_eq!(kept(3, b""), [3]);
    assert_eq!(kept(4, b""), [2, 3]);
    assert_eq!(kept(2, b"alp"), [2, 3]);
    assert!(kept(1, b"alp").is_empty());
    let filtered = Selection::new(shared, &Filter::All, b"eta");
    assert_eq!(order(&filtered, 0, true), [1, 0]);
}

#[test]
fn search_folds_accents_but_name_sort_uses_original_bytes() {
    let table = Arc::new(build(Input {
        viewer: tag(7),
        target: tag(9),
        countries: vec![candidate(1, "Éire".as_bytes(), 0, 0), candidate(2, b"Aire", 0, 0)],
        filters: Filters::default(),
    }));
    let matches = Selection::new(table, &Filter::All, b"ire");
    assert_eq!(order(&matches, 0, false), [1, 0]);
    // ASCII lowercase runs before accent folding. An uppercase accented
    // letter becomes an uppercase ASCII letter after that first pass.
    assert_eq!(Selection::new(matches.table.clone(), &Filter::All, b"eire").count, 0);
    assert_eq!(Selection::new(matches.table, &Filter::All, b"Eire").count, 1);
}

#[test]
fn signed_opinion_text_uses_native_color_and_sign() {
    assert_eq!(Column::new(0).text(), b"\xa7R0");
    assert_eq!(Column::new(i16::MIN).text(), b"\xa7R-32768");
    assert_eq!(Column::new(i16::MAX).text(), b"\xa7G+32767");
    let first = table();
    let row = first.rows[0].as_ref().unwrap();
    assert_eq!(row.towards_target.text(), b"\xa7G+10");
    assert_eq!(row.from_target.text(), b"\xa7R-2");
}

#[test]
fn the_selection_drives_binding_and_leaves_the_native_cursor_at_the_first_unprocessed_country() {
    let mut refresh = select_rows(&Page::new(), input(), Filter::Human, Vec::new()).unwrap();
    assert_eq!(refresh.advance(tag(7), tag(9), 5), Some(Step::Bind { skip: 2, country: tag(2) }));
    assert_eq!(refresh.name(pair(tag(9), tag(2))), Some(b"Alpha".as_slice()));
    assert_eq!(refresh.name(pair(tag(9), tag(3))), None);
    assert_eq!(refresh.name(pair(tag(9), Tag(tag(2).0 | 1))), None);
    assert_eq!(refresh.name(pair(tag(5), tag(2))), None);
    assert_eq!(refresh.next, 3);
    assert_eq!(refresh.advance(tag(7), tag(9), 2), None);
    let columns = refresh.columns(pair(tag(9), tag(2))).unwrap();
    assert_eq!(columns.towards.text(), b"\xa7G+10");
    assert_eq!(columns.from.text(), b"\xa7G+17");
    assert!(refresh.columns(pair(tag(9), tag(2))).is_none());
    assert_eq!(refresh.advance(tag(7), tag(9), 2), Some(Step::Bind { skip: 0, country: tag(3) }));
    refresh.columns(pair(tag(9), tag(3))).unwrap();
    assert_eq!(refresh.advance(tag(7), tag(9), 1), Some(Step::Done));
    assert_eq!(refresh.next, 5);
    let mut none = select_rows(&Page::new(), input(), Filter::Neighbors, b"alp".to_vec()).unwrap();
    assert_eq!(none.advance(tag(7), tag(9), 5), Some(Step::Done));
    assert_eq!(none.next, 5);
}

#[test]
fn a_mismatched_view_or_range_never_advances_the_binding_cursor() {
    let mut refresh = select_rows(&Page::new(), input(), Filter::All, Vec::new()).unwrap();
    assert_eq!(refresh.advance(tag(6), tag(9), 5), None);
    assert_eq!(refresh.advance(tag(7), Tag(tag(9).0 | 1), 5), None);
    assert_eq!(refresh.advance(tag(7), tag(9), 6), None);
    assert_eq!(refresh.next, 0);
    assert_eq!(refresh.advance(tag(7), tag(9), 5), Some(Step::Bind { skip: 0, country: tag(1) }));
}

#[test]
fn a_renamed_country_uses_the_new_unfolded_display_bytes_only_in_the_new_refresh() {
    let page = Page::new();
    let mut first = select_rows(&page, input(), Filter::All, Vec::new()).unwrap();
    let mut changed = input();
    let name = "Éire with a long name".as_bytes();
    changed.countries[0].visible.as_mut().unwrap().name = name.to_vec();
    let mut second = select_rows(&page, changed, Filter::All, b"ire".to_vec()).unwrap();
    for (refresh, expected) in [(&mut first, b"Beta".as_slice()), (&mut second, name)] {
        assert_eq!(refresh.advance(tag(7), tag(9), 5), Some(Step::Bind { skip: 0, country: tag(1) }));
        assert_eq!(refresh.name(pair(tag(9), tag(1))).unwrap(), expected);
    }
}

#[test]
fn edits_keep_the_table_but_live_opinion_and_access_changes_invalidate_the_answer() {
    let page = Page::new();
    let select = |input, filter, query: &[u8]| select_rows(&page, input, filter, query.to_vec()).unwrap().selection;
    let full = select(input(), Filter::All, b"");
    assert!(Arc::ptr_eq(&full, &select(input(), Filter::All, b"")));
    let filtered = select(input(), Filter::Hostile, b"alp");
    assert!(Arc::ptr_eq(&full.table, &filtered.table));
    assert_eq!(filtered.count, 2);

    let granted = select(input(), Filter::Access(vec![false, false, false, true, false]), b"alp");
    let withdrawn = select(input(), Filter::Access(vec![false; 5]), b"alp");
    assert_eq!(granted.count, 1);
    assert_eq!(withdrawn.count, 0);
    assert!(Arc::ptr_eq(&full.table, &withdrawn.table));
    assert_eq!(order(&withdrawn, 0, true), Vec::<usize>::new());

    let mut changed = input();
    changed.countries[2].visible.as_mut().unwrap().towards_target += 1;
    let fresh = select(changed, Filter::Hostile, b"alp");
    assert!(!Arc::ptr_eq(&full.table, &fresh.table));
    page.clear();
    let reset = select(input(), Filter::All, b"");
    assert!(!Arc::ptr_eq(&fresh.table, &reset.table));
}

#[test]
fn every_filter_and_search_binds_in_country_order_and_sorts_the_incoming_chain_stably() {
    let page = Page::new();
    let cases = [
        (Filter::All, &[0, 2, 3, 4][..]),
        (Filter::Neighbors, &[0, 4]),
        (Filter::Hostile, &[0, 2, 3]),
        (Filter::Access(vec![true, false, false, true, true]), &[0, 3, 4]),
        (Filter::Human, &[2, 3]),
    ];
    for (filter, members) in cases {
        for query in ["", "alp", "eta", "absent"] {
            let source = input();
            let details = |i: usize| source.countries[i].visible.as_ref().unwrap();
            let wanted =
                members.iter().copied().filter(|&i| String::from_utf8_lossy(&details(i).name).to_ascii_lowercase().contains(query)).collect::<Vec<_>>();
            let mut binding = select_rows(&page, input(), filter.clone(), query.as_bytes().to_vec()).unwrap();
            let mut next = 0;
            for &index in &wanted {
                let country = source.countries[index].tag;
                let pair = Pair { target: source.target, country };
                let step = binding.advance(source.viewer, source.target, source.countries.len() - next);
                assert_eq!(step, Some(Step::Bind { skip: index - next, country }));
                assert_eq!(binding.name(pair), Some(details(index).name.as_slice()));
                let columns = binding.columns(pair).unwrap();
                assert_eq!(columns.towards.value, i32::from(details(index).towards_target));
                assert_eq!(columns.from.value, i32::from(details(index).from_target));
                next = index + 1;
            }
            assert_eq!(binding.advance(source.viewer, source.target, source.countries.len() - next), Some(Step::Done));
            let incoming: Vec<_> = wanted.into_iter().rev().collect();
            for sort in [0, 1] {
                for reverse in [true, false] {
                    let mut expected = incoming.clone();
                    expected.sort_by(|&a, &b| {
                        let cmp = if sort == 0 { details(a).name.cmp(&details(b).name) } else { details(b).towards_target.cmp(&details(a).towards_target) };
                        if reverse {
                            cmp.reverse()
                        } else {
                            cmp
                        }
                    });
                    let mut position = binding.positions(sort, reverse).unwrap();
                    let mut actual = vec![usize::MAX; incoming.len()];
                    for &index in &incoming {
                        let row = BoundRow {
                            pair: pair(source.target, source.countries[index].tag),
                            towards: details(index).towards_target.into(),
                            from: details(index).from_target.into(),
                        };
                        actual[position(row).unwrap()] = index;
                    }
                    assert_eq!(actual, expected);
                }
            }
        }
    }
}

pub(in crate::drawing::ui::opinions) fn completed() -> Binding {
    Binding { selection: Arc::new(Selection::new(table(), &Filter::Human, b"")), next: 5, applied: 2 }
}

pub(in crate::drawing::ui::opinions) fn column(value: i16) -> Column {
    Column::new(value)
}
