use super::Page;
use std::sync::atomic::{AtomicBool, Ordering};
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
    static PAGE: Page<u8, i32> = Page::new();
    static CURRENT: AtomicBool = AtomicBool::new(true);
    let valid = || CURRENT.load(Ordering::Acquire);
    let first = PAGE.resolve(7, valid, |_| 100).unwrap();
    let revoked = PAGE.resolve(8, valid, |_| {
        CURRENT.store(false, Ordering::Release);
        PAGE.clear();
        200
    });
    assert!(revoked.is_none());
    assert!(PAGE.previous(|_| ()).is_none());
    assert_eq!(*first, 100);
    CURRENT.store(true, Ordering::Release);
    assert_eq!(PAGE.resolve(7, valid, |_| 300).as_deref(), Some(&300));
}
