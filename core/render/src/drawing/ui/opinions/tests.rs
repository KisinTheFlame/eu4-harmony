use super::super::*;
use super::{select_rows, Page, Refresh, FROM_TARGET, ROW_COUNTRY, ROW_INTERFACE, ROW_TARGET, TOWARDS_TARGET};
use eu4_harmony_core_native::memory::Memory;

fn tag(i: u64) -> Tag {
    Tag((i << 32) | 0x0100_0000_0000_0000)
}

fn candidate(i: u64, name: &[u8], towards_target: i16, from_target: i16) -> Candidate {
    Candidate { tag: tag(i), visible: Some(Details { name: name.to_vec(), towards_target, from_target }) }
}

fn input() -> Input {
    Input {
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
    Arc::new(build(&input()))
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
        selection.ordinal.iter().enumerate().filter_map(|(i, ordinal)| ordinal.map(|_| shared.slots[i].tag.index())).collect::<Vec<_>>()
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
    let table = Arc::new(build(&Input {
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
    let row = first.slots[0].row.as_ref().unwrap();
    assert_eq!(row.towards_target.text(), b"\xa7G+10");
    assert_eq!(row.from_target.text(), b"\xa7R-2");
}

#[test]
fn validates_every_native_row_before_reordering_any_links() {
    let m = Memory { base: 0 };
    let selection = Arc::new(Selection::new(table(), &Filter::Human, b""));
    let refresh = Refresh { selection, next: 5, applied: 2 };
    let mut rows = [[0u8; 0x158]; 2];
    let mut nodes = [[0usize; 3]; 2];
    for (i, slot) in refresh.selection.table.slots[2..4].iter().enumerate() {
        let row = slot.row.as_ref().unwrap();
        rows[i][ROW_TARGET..ROW_TARGET + 8].copy_from_slice(&tag(9).0.to_le_bytes());
        rows[i][ROW_COUNTRY..ROW_COUNTRY + 8].copy_from_slice(&slot.tag.0.to_le_bytes());
        rows[i][TOWARDS_TARGET..TOWARDS_TARGET + 4].copy_from_slice(&row.towards_target.value.to_le_bytes());
        rows[i][FROM_TARGET..FROM_TARGET + 4].copy_from_slice(&row.from_target.value.to_le_bytes());
        nodes[i][0] = rows[i].as_ptr() as usize + ROW_INTERFACE;
    }
    let first = nodes[0].as_ptr() as usize;
    let last = nodes[1].as_ptr() as usize;
    nodes[0][2] = last;
    let head = std::ptr::from_ref(&first) as usize;
    assert_eq!(refresh.ordered_nodes(&m, head, 1, true), Some(vec![last, first]));
    rows[1][ROW_COUNTRY] ^= 1;
    assert!(refresh.ordered_nodes(&m, head, 1, true).is_none());
    assert_eq!(nodes[0][2], last);
    rows[1][ROW_COUNTRY] ^= 1;
    nodes[1][2] = first;
    assert!(refresh.ordered_nodes(&m, head, 1, true).is_none());
    nodes[0][2] = 0;
    let reversed = std::ptr::from_ref(&last) as usize;
    // The names tie. The sort chain, not the country table, decides.
    assert_eq!(refresh.ordered_nodes(&m, reversed, 0, false), Some(vec![last, first]));
    assert_eq!(refresh.ordered_nodes(&m, reversed, 0, true), Some(vec![last, first]));
    assert_eq!(refresh.ordered_nodes(&m, reversed, 1, false), Some(vec![first, last]));
    std::hint::black_box((rows, nodes));
}

#[test]
fn withdrawn_access_returns_the_refresh_to_native_even_when_the_edit_is_ready() {
    let page = Page::new();
    let select = |query: &[u8], granted: bool| {
        select_rows(
            &page,
            || true,
            tag(9),
            Filter::new(3),
            query.to_vec(),
            |filter| {
                *filter = Filter::Access(vec![false, false, false, granted, false]);
                Ok(input())
            },
        )
        .unwrap()
    };
    assert!(select(b"", true).is_none());
    page.compute(compute);
    let first = select(b"", true).unwrap();
    assert_eq!(first.selection.count, 1);

    let result = select_rows(
        &page,
        || true,
        tag(9),
        Filter::new(3),
        b"alp".to_vec(),
        |filter| {
            let mut finished = false;
            page.compute(|request| {
                assert_eq!(request.query, b"alp");
                let preview = compute(request);
                assert_eq!(preview.count, 1);
                finished = true;
                preview
            });
            assert!(finished);
            *filter = Filter::Access(vec![false; 5]);
            Ok(input())
        },
    )
    .unwrap();
    assert!(result.is_none());
    page.compute(compute);
    let confirmed = select(b"alp", false).unwrap();
    assert_eq!(confirmed.selection.count, 0);
    assert!(Arc::ptr_eq(&first.selection.table, &confirmed.selection.table));
}

#[test]
fn edits_keep_the_table_but_live_opinion_and_access_changes_invalidate_the_answer() {
    let first = Request::checked(None, input(), Filter::All, vec![]);
    let full = compute(&first);
    assert!(first.edit(&Filter::All, b"").is_none());
    let edit = first.edit(&Filter::Hostile, b"alp").unwrap();
    let filtered = compute(&edit);
    assert!(Arc::ptr_eq(&full.table, &filtered.table));
    assert_eq!(filtered.count, 2);
    let confirmed = Request::checked(Some(first.source.clone()), input(), Filter::Hostile, b"alp".to_vec());
    assert!(edit == confirmed);
    let mut changed = input();
    changed.countries[2].visible.as_mut().unwrap().towards_target += 1;
    let fresh = Request::checked(Some(first.source.clone()), changed, Filter::Hostile, b"alp".to_vec());
    assert!(fresh != edit);
    assert!(!Arc::ptr_eq(&filtered.table, &compute(&fresh).table));

    // Entering access needs a live sample, even when all grants are false.
    let access = Filter::new(3);
    assert!(edit.edit(&access, b"").is_none());
    let grants = Filter::Access(vec![false, false, false, true, false]);
    let granted = Request::checked(Some(first.source.clone()), input(), grants, vec![]);
    let preview = granted.edit(&access, b"alp").unwrap();
    let withdrawn = Request::checked(Some(first.source.clone()), input(), Filter::Access(vec![false; 5]), b"alp".to_vec());
    assert!(preview != withdrawn);
    let before = compute(&preview);
    let after = compute(&withdrawn);
    assert_eq!(before.count, 1);
    assert_eq!(after.count, 0);
    assert!(Arc::ptr_eq(&full.table, &after.table));
    assert_eq!(order(&after, 0, true), Vec::<usize>::new());

    let reset = Request::checked(None, input(), Filter::All, vec![]);
    assert!(reset != first);
}
