use super::Page;
use std::cell::Cell;
use std::sync::Arc;

#[test]
fn same_values_share_one_calculation_and_repeated_refreshes_can_use_it() {
    let page = Page::<Vec<u8>, u8>::new();
    let submit = |input| page.resolve(input, || true, |input| input[0]).unwrap();
    let first = submit(vec![3, 1]);
    assert_eq!(*first, 3);
    assert!(Arc::ptr_eq(&first, &submit(vec![3, 1])));
    assert_eq!(page.resolve(vec![3, 1], || false, |_| panic!("invalid frame")), None);
    assert_eq!(*submit(vec![1, 3]), 1);
    assert!(!Arc::ptr_eq(&first, &submit(vec![3, 1])));
}

#[test]
fn reset_revokes_cached_and_in_progress_answers_even_when_the_input_repeats() {
    let page = Page::new();
    let current = Cell::new(true);
    let valid = || current.get();
    let first = page.resolve(7, valid, |_| 100).unwrap();
    let revoked = page.resolve(8, valid, |_| {
        current.set(false);
        page.clear();
        200
    });
    assert!(revoked.is_none());
    assert!(page.previous(|_| ()).is_none());
    assert_eq!(*first, 100);
    current.set(true);
    assert_eq!(page.resolve(7, valid, |_| 300).as_deref(), Some(&300));
}
