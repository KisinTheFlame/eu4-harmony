//! Native values shared by panel projection and the drawing hooks that declare them.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::functions::NO, gui::classes::CALLBACK_DIALOG},
    points::GameFunction,
};
use std::sync::OnceLock;

pub const APP_SERVICES: usize = 0x348;
pub const PROVINCE_SELECTABLE: usize = 0x10;
pub const IDLER_MAP: usize = 0x11c0;
pub const SAVE_SETTINGS: GameFunction<1> = GameFunction::at(0x155a590);
pub const MAKE: GameFunction<5> = GameFunction::at(0x10a03f0);
pub const TABLE: usize = 0x1d2aba8;
pub const NOTICE_TABLE: usize = 0x1d65a28;
pub const POPUP_VTABLE: usize = 0x1d25410;
pub const TRIBUTE: usize = 0x1d547b8;
pub const SELECT_SHORTCUT: GameFunction<2> = GameFunction::at(0x1249820);
pub const SHORTCUTS: usize = 0x290;
pub const TUTORIAL_SHORTCUTS: usize = 0x2a8;
pub const MARKERS: usize = 0x70;
pub const MARKER_COUNT: usize = 0x7c;
pub const MARKER_SIZE: usize = 0x1400;

pub const CALLBACK_DIALOG_EXCLUSIVE_SLOT: usize = 0x08;
pub const CALLBACK_DIALOG_EXCLUSIVE_METHOD: usize = 0x2c6b60;
const CALLBACK_DIALOG_SLOTS: usize = 15;

static NON_EXCLUSIVE_CALLBACK_DIALOG: OnceLock<(usize, Box<[usize; CALLBACK_DIALOG_SLOTS]>)> = OnceLock::new();

pub fn is_callback_dialog_vtable(m: &Memory, vt: usize) -> bool {
    vt == m.at(CALLBACK_DIALOG) || NON_EXCLUSIVE_CALLBACK_DIALOG.get().is_some_and(|(base, words)| *base == m.base && words.as_ptr() as usize == vt)
}

fn build_non_exclusive_dialog_vtable(m: &Memory) -> [usize; CALLBACK_DIALOG_SLOTS] {
    let src = m.at(CALLBACK_DIALOG);
    let mut table = [0usize; CALLBACK_DIALOG_SLOTS];
    for (i, slot) in table.iter_mut().enumerate() {
        *slot = m.ptr(src + i * 8).unwrap_or(0);
    }
    table[CALLBACK_DIALOG_EXCLUSIVE_SLOT / 8] = m.at(NO);
    table
}

/// Non-confirmation modal forms constructed via [`MAKE`] (such as
/// `DeclareWarDialog`, `CustomizeColony`, and `ConfirmCreateClientState`) must
/// answer `false` from virtual slot `+0x08` (`0x8f450`, matching
/// `CSendDiplomacyWindow` `0x1d3c180`), so `QUEUE_POPUP` (`0x6ecae0`) does not
/// reject and destroy a child `DefaultConfirm` confirmation opened from them.
pub fn install_non_exclusive_dialog_vtable(m: &Memory, dialog_addr: usize) -> Result<()> {
    if m.base == 0 || eu4_harmony_core_native::memory().is_none_or(|live| live.base != m.base) {
        return Ok(());
    }
    let (base, words) = NON_EXCLUSIVE_CALLBACK_DIALOG.get_or_init(|| (m.base, Box::new(build_non_exclusive_dialog_vtable(m))));
    if *base == m.base && words[0] != 0 {
        let vt_addr = words.as_ptr() as usize;
        m.write(dialog_addr, &vt_addr.to_le_bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Image;

    #[test]
    fn non_exclusive_dialog_vtable_overrides_only_exclusive_confirm_slot() {
        eu4_harmony_core_native::points::register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        for i in 0..CALLBACK_DIALOG_SLOTS {
            let fn_rva = if i == CALLBACK_DIALOG_EXCLUSIVE_SLOT / 8 { CALLBACK_DIALOG_EXCLUSIVE_METHOD } else { 0x10a05b0 + i * 0x10 };
            image.u64(CALLBACK_DIALOG + i * 8, (m.base + fn_rva) as u64);
        }
        let built = build_non_exclusive_dialog_vtable(m);
        assert_eq!(built[0], m.base + 0x10a05b0);
        assert_eq!(built[CALLBACK_DIALOG_EXCLUSIVE_SLOT / 8], m.at(NO));
        for (i, &slot) in built.iter().enumerate().skip(2) {
            assert_eq!(slot, m.base + 0x10a05b0 + i * 0x10);
        }
        assert!(is_callback_dialog_vtable(m, m.at(CALLBACK_DIALOG)));
        assert!(!is_callback_dialog_vtable(m, m.at(TABLE)));
    }
}
