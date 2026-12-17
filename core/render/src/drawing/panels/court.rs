//! Supply the court and government pages from the game's opening sequence.
//! The caller holds the world for a live player. Leave navigation, slides and
//! the dismissal of secondary windows to the normal input path.
use super::ROOT;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::gui::{
        classes::GOVERNMENT_VIEW as GOVERNMENT,
        functions::{FIND_WINDOW, GOVERNMENT_CONTROLS as CONTROLS, GOVERNMENT_CULTURES as CULTURES},
        window,
    },
    points::{GameFunction, Point},
};

const REFORM_CHOOSER: usize = 0x500;
const CHOOSER_WINDOW: usize = 0x10;
const COURT: usize = 0x1d3a168;
const FAMILY: GameFunction<1> = GameFunction::at(0xed2be0);
const ACTIONS: GameFunction<1> = GameFunction::at(0xed1ad0);

pub(super) const COURT_PAGE: super::HiddenPage = super::HiddenPage { index: 2, prepare, reusable };
pub(super) const GOVERNMENT_PAGE: super::HiddenPage = super::HiddenPage { index: 3, prepare, reusable };

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xed0abb, "48 8d 05 a6 96 e6 00 48 89 07", "court page class").uses(&[COURT]),
        Point::keep(0xf32e1e, "48 8d 05 23 ec e0 00 48 89 07", "government page class").uses(&[GOVERNMENT]),
        Point::keep(0xf37d43, "49 8b 86 00 05 00 00 48 8b 48 10 80 b9 f5 00 00 00 00", "reform chooser visibility").uses(&[
            REFORM_CHOOSER,
            CHOOSER_WINDOW,
            window::OPEN,
        ]),
        Point::method(COURT, 0x48, FAMILY.rva(), "court family refresh"),
        Point::method(COURT, 0x50, ACTIONS.rva(), "court action update"),
        Point::keep(FAMILY, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57 48 8d 6c 24 a0", "refresh the ruling family and national focus"),
        Point::keep(ACTIONS, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57 48 8b ec", "update court controls and action availability"),
        // The culture hooks already check the two government function bodies.
        Point::method(GOVERNMENT, 0x48, CULTURES.rva(), "government culture refresh"),
        Point::method(GOVERNMENT, 0x50, CONTROLS.rva(), "government controls update"),
    ]
}

fn closed(m: &Memory, root: usize) -> Result<bool> {
    Ok(root != 0 && m.u8(root + window::DEAD)? == 0 && m.u8(root + window::OPEN)? == 0)
}

fn reusable(m: &Memory, page: usize) -> Result<bool> {
    Ok(updates(m, page).is_ok())
}

fn updates(m: &Memory, page: usize) -> Result<[GameFunction<1>; 2]> {
    super::check()?;
    let class = m.ptr(page)?;
    let root = m.ptr(page + ROOT)?;
    let (child, updates): (&[u8], _) = if class == m.at(COURT) {
        (b"court_select", [FAMILY, ACTIONS])
    } else if class == m.at(GOVERNMENT) {
        let chooser = m.ptr(page + REFORM_CHOOSER)?;
        if chooser == 0 || !closed(m, m.ptr(chooser + CHOOSER_WINDOW)?)? {
            return Err("government reform chooser unavailable or open".into());
        }
        (b"modifier_view", [CULTURES, CONTROLS])
    } else {
        return Err("unknown court or government page".into());
    };
    if !super::hidden(m, page)? || m.vslot(root, window::FIND_WINDOW)? != m.at(FIND_WINDOW) {
        return Err("unexpected court or government window".into());
    }
    // Both names fit in the inline buffer. The lookup borrows it.
    let mut name = game_string::empty();
    unsafe { game_string::set_inline(name.as_mut_ptr().cast(), child) };
    let overlay = FIND_WINDOW.call(m, [root, name.as_ptr() as usize, 0])?;
    super::check()?;
    // An open advisor selector would walk the candidate list. An open
    // modifier window suppresses the government's ordinary culture refresh.
    if !closed(m, overlay)? {
        return Err("court or government subwindow unavailable or open".into());
    }
    Ok(updates)
}

fn prepare(m: &Memory, page: usize) -> Result<()> {
    let updates = updates(m, page)?;
    let class = m.ptr(page)?;
    let root = m.ptr(page + ROOT)?;
    for update in updates {
        update.call(m, [page])?;
        super::check()?;
        if m.ptr(page)? != class || m.ptr(page + ROOT)? != root || !super::hidden(m, page)? {
            return Err("country page changed during refresh".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::classes,
        test_image::{Image, Object},
    };

    extern "C" fn child(root: usize, name: usize, _: usize) -> usize {
        let m = Memory { base: 0 };
        let offset = match game_string::read(&m, name).as_deref() {
            Ok(b"court_select") => 8,
            Ok(b"modifier_view") => 16,
            _ => return 0,
        };
        m.ptr(root + offset).unwrap_or_default()
    }

    extern "C" fn record<const STEP: u8>(page: *mut u8) {
        // Use spare bytes of the test page to record order and to request
        // retirement of its window during a nested native update.
        unsafe {
            *page.add(8) = *page.add(8) * 10 + STEP;
            if *page.add(9) != 0 {
                page.add(ROOT).write_bytes(0, size_of::<usize>());
            }
        }
    }

    #[test]
    fn hidden_pages_refresh_in_opening_order_without_dismissing_other_views() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let _scope = crate::drawing::ui::test_prepare(&image);
        image
            .u64(classes::WINDOW + window::FIND_WINDOW, m.at(FIND_WINDOW) as u64)
            .function(FIND_WINDOW.rva(), child as *const ())
            .function(FAMILY.rva(), record::<1> as *const ())
            .function(ACTIONS.rva(), record::<2> as *const ())
            .function(CULTURES.rva(), record::<3> as *const ())
            .function(CONTROLS.rva(), record::<4> as *const ());
        let window = || Object::new(window::OPEN + 1).u64(0, m.at(classes::WINDOW) as u64);
        let advisors = window();
        let modifiers = window();
        let reforms = window();
        let root = window().u64(8, advisors.at() as u64).u64(16, modifiers.at() as u64);
        let chooser = Object::new(CHOOSER_WINDOW + 8).u64(CHOOSER_WINDOW, reforms.at() as u64);
        let page = Object::new(REFORM_CHOOSER + 8).u64(ROOT, root.at() as u64).points_to(REFORM_CHOOSER, chooser);
        assert!(prepare(m, page.at()).is_err());
        for (class, secondary, expected) in [(COURT, &advisors, 12), (GOVERNMENT, &modifiers, 34), (GOVERNMENT, &reforms, 34)] {
            page.set(0, &m.at(class).to_le_bytes());
            page.set(8, &[0]);
            root.set(window::OPEN, &[1]);
            assert!(prepare(m, page.at()).is_err());
            root.set(window::OPEN, &[0]);
            secondary.set(window::OPEN, &[1]);
            assert!(prepare(m, page.at()).is_err());
            assert_eq!(m.u8(page.at() + 8).unwrap(), 0);
            secondary.set(window::OPEN, &[0]);
            prepare(m, page.at()).unwrap();
            assert_eq!(m.u8(page.at() + 8).unwrap(), expected);
        }
        page.set(8, &[0, 1]);
        assert!(prepare(m, page.at()).is_err());
        assert_eq!(m.u8(page.at() + 8).unwrap(), 3);
    }
}
