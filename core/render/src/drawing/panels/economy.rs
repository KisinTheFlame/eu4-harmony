//! Prepare the real economy page under world ownership. Monthly ledger
//! entries cannot supply the preview based on the player's current sliders.
use super::ROOT;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    points::{GameFunction, Point},
};

pub(super) const CLASS: usize = 0x1d38d68;
const MAINTENANCE: GameFunction<1> = GameFunction::at(0xeb7840);
const ROWS: GameFunction<1> = GameFunction::at(0xeb7cb0);
const BALANCE: GameFunction<1> = GameFunction::at(0xeb4280);
const SLIDER_CHANGED: usize = 0xd0;
const SLIDER_VALUE: usize = 0xe8;

pub(super) const PAGE: super::HiddenPage = super::HiddenPage { index: 0, prepare, reusable };

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xeb2ca7, "48 8d 05 ba 60 e8 00 48 89 06", "economy page class").uses(&[CLASS]),
        Point::keep(0xeb2cc6, "48 89 ae d0 00 00 00", "economy slider change handler").uses(&[SLIDER_CHANGED]),
        Point::keep(0xeb2ce2, "48 89 ae e8 00 00 00", "economy slider value handler").uses(&[SLIDER_VALUE]),
        Point::keep(0xeb3d09, "e8 32 3b 00 00 48 8b 03 48 8b cb ff 50 48 48 8b 03 48 8b cb ff 50 50", "economy updates before opening"),
        Point::method(CLASS, 0x48, ROWS.rva(), "economy page refresh"),
        Point::method(CLASS, 0x50, BALANCE.rva(), "economy page update"),
        Point::keep(MAINTENANCE, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 70", "seed maintenance costs"),
        Point::keep(ROWS, "48 89 4c 24 08 55 53 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 38 c6 ff ff", "refresh the economy rows and controls"),
        Point::keep(BALANCE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "update the economy balance and loans"),
    ]
}

fn reusable(m: &Memory, page: usize) -> Result<bool> {
    Ok(m.ptr(page)? == m.at(CLASS) && super::hidden(m, page)? && m.ptr(page + SLIDER_CHANGED)? == 0 && m.ptr(page + SLIDER_VALUE)? == 0)
}

/// The caller holds the hidden page in a normal frame with a live player.
/// Follow the opening sequence up to the root's show call. The game keeps
/// the current slider values for the same country. Its value setter notifies
/// two empty handlers on a country change. Refuse any other binding before
/// touching the page. Slot +0x38 would post maintenance commands.
fn prepare(m: &Memory, page: usize) -> Result<()> {
    super::check()?;
    let root = m.ptr(page + ROOT)?;
    if m.ptr(page)? != m.at(CLASS) || !super::hidden(m, page)? {
        return Err("unexpected economy page".into());
    }
    for update in [MAINTENANCE, ROWS, BALANCE] {
        if m.ptr(page + SLIDER_CHANGED)? != 0 || m.ptr(page + SLIDER_VALUE)? != 0 {
            return Err("unexpected economy slider handlers".into());
        }
        update.call(m, [page])?;
        super::check()?;
        if m.ptr(page)? != m.at(CLASS) || m.ptr(page + ROOT)? != root || !super::hidden(m, page)? {
            return Err("economy page changed during refresh".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::objects::gui::{classes, window};
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn only_a_known_page_with_idle_value_handlers_runs_the_three_updates_in_order() {
        extern "C" fn record<const STEP: u8>(page: *mut u8) {
            // The test page records the call order after its class pointer.
            unsafe {
                let order = page.add(8);
                *order = *order * 10 + STEP;
            }
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image
            .function(MAINTENANCE.rva(), record::<1> as *const ())
            .function(ROWS.rva(), record::<2> as *const ())
            .function(BALANCE.rva(), record::<3> as *const ());
        let m = image.memory();
        let _scope = crate::drawing::ui::test_prepare(&image);
        let root = Object::new(window::OPEN + 1).u64(0, m.at(classes::WINDOW) as u64);
        let page = Object::new(SLIDER_VALUE + 8).u64(ROOT, root.at() as u64);
        assert!(prepare(m, page.at()).is_err());
        page.set(0, &m.at(CLASS).to_le_bytes());
        root.set(window::OPEN, &[1]);
        assert!(prepare(m, page.at()).is_err());
        root.set(window::OPEN, &[0]);
        for slot in [SLIDER_CHANGED, SLIDER_VALUE] {
            page.set(slot, &[1]);
            assert!(prepare(m, page.at()).is_err());
            page.set(slot, &[0]);
        }
        assert_eq!(m.u8(page.at() + 8).unwrap(), 0);
        prepare(m, page.at()).unwrap();
        assert_eq!(m.u8(page.at() + 8).unwrap(), 123);

        extern "C" fn detach(page: *mut u8) {
            unsafe { page.add(ROOT).write_bytes(0, size_of::<usize>()) };
        }
        image.function(MAINTENANCE.rva(), detach as *const ());
        page.set(8, &[0]);
        assert!(prepare(m, page.at()).is_err());
        assert_eq!(m.u8(page.at() + 8).unwrap(), 0);
    }
}
