use super::super::rows::tests::{completed, tag};
use super::{ordered_nodes, FROM_TARGET, ROW_COUNTRY, ROW_INTERFACE, ROW_TARGET, TOWARDS_TARGET};
use eu4_harmony_core_native::memory::Memory;

#[test]
fn validates_every_native_row_before_reordering_any_links() {
    let m = Memory { base: 0 };
    let refresh = completed();
    let mut rows = [[0u8; 0x158]; 2];
    let mut nodes = [[0usize; 3]; 2];
    for (i, (country, towards, from)) in [(tag(2), 10i32, 17i32), (tag(3), -5, 100)].into_iter().enumerate() {
        rows[i][ROW_TARGET..ROW_TARGET + 8].copy_from_slice(&tag(9).0.to_le_bytes());
        rows[i][ROW_COUNTRY..ROW_COUNTRY + 8].copy_from_slice(&country.0.to_le_bytes());
        rows[i][TOWARDS_TARGET..TOWARDS_TARGET + 4].copy_from_slice(&towards.to_le_bytes());
        rows[i][FROM_TARGET..FROM_TARGET + 4].copy_from_slice(&from.to_le_bytes());
        nodes[i][0] = rows[i].as_ptr() as usize + ROW_INTERFACE;
    }
    let first = nodes[0].as_ptr() as usize;
    let last = nodes[1].as_ptr() as usize;
    nodes[0][2] = last;
    let head = std::ptr::from_ref(&first) as usize;
    assert_eq!(ordered_nodes(&refresh, &m, head, 1, true), Some(vec![last, first]));
    rows[1][ROW_COUNTRY] ^= 1;
    assert!(ordered_nodes(&refresh, &m, head, 1, true).is_none());
    assert_eq!(nodes[0][2], last);
    rows[1][ROW_COUNTRY] ^= 1;
    nodes[1][2] = first;
    assert!(ordered_nodes(&refresh, &m, head, 1, true).is_none());
    nodes[0][2] = 0;
    let reversed = std::ptr::from_ref(&last) as usize;
    // The names tie. The sort chain, not the country table, decides.
    assert_eq!(ordered_nodes(&refresh, &m, reversed, 0, false), Some(vec![last, first]));
    assert_eq!(ordered_nodes(&refresh, &m, reversed, 0, true), Some(vec![last, first]));
    assert_eq!(ordered_nodes(&refresh, &m, reversed, 1, false), Some(vec![first, last]));
    std::hint::black_box((rows, nodes));
}

#[test]
fn a_revoked_text_lookup_never_writes_and_the_caller_owns_each_cache_store() {
    use eu4_harmony_core_native::{
        objects::{gui::functions::TEXT_SET, GuiListEntry, GuiWindow},
        test_image::{Image, Object},
    };

    extern "C" fn find(window: usize, _: *const std::ffi::c_char) -> usize {
        window + 8
    }
    extern "C" fn set(control: usize, _: *mut u8, _: u8) {
        unsafe { *(control as *mut u8) = 1 };
    }
    eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
    let image = Image::new();
    image.function(TEXT_SET.rva(), set as *const ());
    let m = image.memory();
    let methods = Object::new(GuiWindow::FIND_TEXT + 8).u64(GuiWindow::FIND_TEXT, find as *const () as u64);
    let window = Object::new(16).points_to(0, methods);
    let row = Object::new(0x158).u64(GuiListEntry::WINDOW, window.at() as u64);
    for (valid, expected) in [(false, super::Change::Deferred), (true, super::Change::Written)] {
        let updated = unsafe { super::set_column(m, row.at(), TOWARDS_TARGET, c"country_opinion", super::super::rows::tests::column(-42), || valid) };
        assert_eq!(updated, expected);
        assert_eq!(m.u8(window.at() + 8).unwrap(), u8::from(valid));
        assert_eq!(m.i32(row.at() + TOWARDS_TARGET).unwrap(), 0);
    }
}
