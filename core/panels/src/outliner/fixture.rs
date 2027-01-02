use super::*;
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_domain::{outliner::Target, ProvinceId};

pub fn province_row(id: u32) -> Row {
    let province = ProvinceId::new(id).unwrap();
    Row {
        key: OutlinerRowKey { category: OutlinerCategory::Provinces, target: Target::Province(province) },
        label: GameText::empty(),
        info: GameText::empty(),
        tooltip: GameText::from_bytes("Siege").unwrap(),
        delayed: GameText::empty(),
        confirmation: None,
        progress: None,
        frame: 1,
        left: Open::Province(province),
        right: None,
    }
}

pub(super) fn bound_entry(button: usize, row: &Row) -> Entry {
    Entry {
        native: 0,
        root: 0,
        identity: Identity::Item(row.key),
        position: 0,
        button,
        lifetime: panel_bus().next_binding_lifetime(),
        text: None,
        value: None,
        unit_initialized: false,
        frame: None,
        action: Some(row.left),
    }
}

pub fn bind(button: usize, root: PublicationRoot) {
    let entry = bound_entry(button, &province_row(183));
    OWNED.store(1, Ordering::Release);
    DISPLAY.set(Display { list: 1, root: Some(root), entries: vec![entry] });
}
pub fn rebind() {
    DISPLAY.with_borrow_mut(|d| d.entries[0].identity = Identity::Item(province_row(1).key));
}
pub fn clear() {
    OWNED.store(0, Ordering::Release);
    reset();
}
