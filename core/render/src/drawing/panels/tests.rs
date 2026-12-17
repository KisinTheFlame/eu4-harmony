use super::*;

fn navigation() -> Navigation {
    let mut controls = Controls { last: 2, shield: 42, ..Default::default() };
    let mut ready = [false; 14];
    for i in [0, 2, 3, 4] {
        ready[i] = true;
        controls.roots.pages[i] = i + 100;
        controls.roots.tabs[i] = i + 200;
        controls.close[i] = i + 300;
    }
    Navigation { controls, ready, player: Tag(1), binding: 7, generation: actions::generation() }
}

#[test]
fn a_single_publication_can_open_switch_close_and_reopen_the_last_page() {
    let nav = navigation();
    let mut selection = nav.controls.selection();
    assert!(nav.resolve(selection, 200).is_none());
    assert!(nav.resolve(selection, 302).is_none());
    for (button, expected) in [(42, Some(2)), (200, Some(0)), (204, Some(4)), (304, None), (42, Some(4)), (42, None)] {
        let intent = nav.resolve(selection, button).unwrap();
        assert_eq!(intent.before, selection);
        selection = intent.after;
        assert_eq!(selection.selected(), expected);
    }
    assert_eq!(nav.controls.selection().selected(), None);
}

#[test]
fn a_missing_page_or_another_pages_close_button_stays_native() {
    let mut nav = navigation();
    let court = Selection { last: 2, open: true };
    nav.ready[4] = false;
    for button in [0, 204, 304, 999] {
        assert!(nav.resolve(court, button).is_none());
    }
}

#[test]
fn a_loan_can_only_reuse_the_same_players_continuously_hidden_page() {
    let mut old = navigation();
    let mut controls = navigation().controls;
    assert!(old.same_binding(old.player, &controls));
    assert!(can_inherit(&old, 0, &controls.roots, 4));
    assert!(!can_inherit(&old, 1 << 4, &controls.roots, 4));
    assert!(!can_inherit(&old, 0, &controls.roots, 1));
    controls.roots.selected = Some(4);
    assert!(!can_inherit(&old, 0, &controls.roots, 4));
    controls.roots.selected = None;
    old.controls.roots.selected = Some(4);
    assert!(!can_inherit(&old, 0, &controls.roots, 4));
    assert!(!old.same_binding(Tag(2), &controls));
    controls.roots.pages[4] += 100;
    assert!(!old.same_binding(old.player, &controls));
}

#[test]
fn a_release_after_rebinding_or_an_intervening_open_cannot_reverse_a_toggle() {
    let nav = navigation();
    let mut live = navigation().controls;
    let intent = nav.resolve(live.selection(), live.shield).unwrap();
    assert!(nav.accepts_release(&live, live.shield, intent));
    live.roots.selected = Some(2);
    assert!(!nav.accepts_release(&live, live.shield, intent));
    live.roots.selected = None;
    live.roots.tabs[2] += 1;
    assert!(!nav.accepts_release(&live, live.shield, intent));
}
