use super::super::*;
use super::{Refresh, FROM_TARGET, ROW_COUNTRY, ROW_INTERFACE, ROW_TARGET, TOWARDS_TARGET};
use eu4_harmony_core_native::memory::Memory;

fn tag(i: u64) -> Tag {
    Tag((i << 32) | 0x0100_0000_0000_0000)
}

fn candidate(i: u64, name: &[u8], towards_target: i16, from_target: i16) -> Candidate {
    Candidate { tag: tag(i), visible: Some(Details { name: name.to_vec(), towards_target, from_target, access: i == 3 }) }
}

fn table() -> Arc<Output> {
    Arc::new(compute(&Input {
        target: tag(9),
        countries: vec![
            candidate(1, b"Beta", 10, -2),
            Candidate { tag: tag(8), visible: None },
            candidate(2, b"Alpha", 10, 17),
            candidate(3, b"Alpha", -5, 100),
            candidate(33, b"Zeta", 0, 0),
        ],
        filters: Filters { neighbors: vec![2, 2], neighbor_bits: 34, hostile: vec![1], special: [2, 12, 23], additional: vec![3], human: vec![2, 3] },
    }))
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
    let all = Selection::new(table(), 0, b"");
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
    assert!(filters.matches(tag(9), tag(32), false).neighbor);
    assert!(!filters.matches(tag(9), tag(34), false).neighbor);
}

#[test]
fn each_filter_and_query_renumbers_the_matching_rows_only() {
    let shared = table();
    let kept = |filter, query: &[u8]| {
        let selection = Selection::new(shared.clone(), filter, query);
        selection.ordinal.iter().enumerate().filter_map(|(i, ordinal)| ordinal.map(|_| shared.slots[i].tag.index())).collect::<Vec<_>>()
    };
    assert_eq!(kept(1, b""), [1, 33]);
    assert_eq!(kept(2, b""), [1, 2, 3]);
    assert_eq!(kept(3, b""), [3]);
    assert_eq!(kept(4, b""), [2, 3]);
    assert_eq!(kept(2, b"alp"), [2, 3]);
    assert!(kept(1, b"alp").is_empty());
    let filtered = Selection::new(shared, 0, b"eta");
    assert_eq!(order(&filtered, 0, true), [1, 0]);
}

#[test]
fn search_folds_accents_but_name_sort_uses_original_bytes() {
    let table = Arc::new(compute(&Input {
        target: tag(9),
        countries: vec![candidate(1, "Éire".as_bytes(), 0, 0), candidate(2, b"Aire", 0, 0)],
        filters: Filters::default(),
    }));
    let matches = Selection::new(table, 0, b"ire");
    assert_eq!(order(&matches, 0, false), [1, 0]);
    // ASCII lowercase runs before accent folding. An uppercase accented
    // letter becomes an uppercase ASCII letter after that first pass.
    assert_eq!(Selection::new(matches.table.clone(), 0, b"eire").count, 0);
    assert_eq!(Selection::new(matches.table, 0, b"Eire").count, 1);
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
    let selection = Selection::new(table(), 4, b"");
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
