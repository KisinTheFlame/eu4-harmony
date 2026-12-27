use super::fixture::{bound_entry, province_row};
use super::*;
use crate::host::PanelBus as _;

#[test]
fn row_categories_select_their_native_child_controls() {
    use OutlinerCategory::*;
    let mut key = province_row(183).key;
    for (category, template) in [
        (Estates, &b"outliner_standard_entry"[..]),
        (DiplomacyConstructions, b"outliner_standard_entry"),
        (MerchantConstructions, b"outliner_merchant_entry"),
        (Sieges, b"outliner_siege_entry"),
        (EnemySieges, b"outliner_siege_entry"),
        (Armies, b"outliner_unit_entry"),
        (Navies, b"outliner_unit_entry"),
        (ColonistsEnroute, b"outliner_buildcolony_entry"),
        (Colonies, b"outliner_province_entry"),
        (ArmyRecruitments, b"outliner_buildarmy_entry"),
        (NavyRecruitments, b"outliner_buildnavy_entry"),
    ] {
        key.category = category;
        assert_eq!(Identity::Item(key).template(), template);
    }
}

#[test]
fn reusing_a_button_for_another_province_invalidates_the_press() {
    use crate::panels::{self, DisplayedObjectId, PanelPress};
    use eu4_harmony_core_native::objects::campaign::Tag;
    let _guard = panels::test_publication_lock();
    let bus = panel_bus();
    let root = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(1))).unwrap().root();
    let m = Memory { base: 0 };
    let first = province_row(1);
    let next = province_row(183);
    let button = DisplayedObjectId::from_addr(1);
    let entry = bound_entry(button.addr(), &first);
    let held = entry.lifetime;
    let list = 1;
    OWNED.store(list, Ordering::Release);
    DISPLAY.set(Display { list, root: Some(root), entries: vec![entry] });
    let local = PanelPress::capture(button, false).unwrap();
    assert!(local.matches(button, false));
    assert!(!local.matches(button, true));
    assert!(HELD.get().is_none());
    let mut entry = DISPLAY.take().entries.pop().unwrap();
    entry.button = 0;
    for row in [&first, &next] {
        let want = Desired { position: 0, identity: Identity::Item(row.key), title: &row.label, row: Some(row) };
        entry.update(&WidgetPass::new(&m, &|| true), &want).unwrap();
        assert_eq!(entry.lifetime == held, row.key == first.key);
    }
    let super::super::PanelTarget::Row(press) = local.target else { panic!() };
    assert!(!bus.validate_press(press.stamp, entry.lifetime));
    OWNED.store(0, Ordering::Release);
    reset();
}
