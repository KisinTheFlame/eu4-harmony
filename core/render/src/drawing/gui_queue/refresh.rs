//! Both previews and commits execute set_country_name (0x2aff50). The
//! simulation owns the name tables, flag registry, colors and history.
//! Its map capture also consumes the native names-due store at 0x2afff7.
//! Only the final GUI manager store belongs to the input thread.
use crate::drawing::{on_sim_work, panels, prepare, GUI_MANAGER};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    hooked_memory,
    memory::Memory,
    objects::{Application, GraphicalMap, GuiManager, InGameIdler, World},
    points::Point,
};

use prepare::IDLER_COLORS_DUE as COLORS_DUE;
const COUNTRY_CHANGED: usize = 0x518;
const SAVED_RBX: usize = 0x60;

// The two calls to 0x6ea0b0 only arm a timer when the current mode
// matches. While paused the command may be the last capture before the
// deadline, so include its colors in the same publication as its flag.
fn schedule_colors(m: &Memory, idler: usize) -> Result<()> {
    if matches!(m.u32(idler + InGameIdler::MODE)?, 0 | 1) {
        m.write(idler + COLORS_DUE, &[1])?;
        m.write(idler + prepare::IDLER_COLORS_AT, &0u64.to_le_bytes())?;
    }
    Ok(())
}

mid_hook! {
    COLORS(ctx) -> Native = 0x2b0003, Country = 0x2b0015 => {
        if on_sim_work() && panels::uses_ordered_inputs() {
            if let Err(e) = schedule_colors(&hooked_memory(), ctx.rdi) {
                log_once!("drawing: could not schedule country colors: {e}");
            }
            return Exit::Country;
        }
        ctx.rdx = 0;
        ctx.rcx = ctx.rdi;
        Exit::Native
    }
}

mid_hook! {
    GUI(ctx) -> Native = 0x2b0169, Done = 0x2b0175 => {
        if on_sim_work() && panels::uses_ordered_inputs() {
            // The skipped instructions restore RBX between loading the GUI
            // singleton and writing its byte. RDI is popped by the epilogue.
            ctx.rbx = unsafe { *(ctx.stack_addr(SAVED_RBX as isize) as *const usize) };
            super::enqueue(super::Item::RefreshCountry);
            return Exit::Done;
        }
        let m = hooked_memory();
        ctx.rax = m.ptr(m.at(GUI_MANAGER)).unwrap_or_default();
        Exit::Native
    }
}

pub(super) fn refresh(m: &Memory, _idler: usize) -> Result<()> {
    // Resolve the current GUI only at delivery. Its input pass clears this
    // byte at 0x10b4f00, independently of keyboard focus.
    let manager = GuiManager::current(m)?.ok_or("missing GUI manager for country refresh")?;
    m.write(manager.addr() + COUNTRY_CHANGED, &[1])
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x2aff50, "48 89 5c 24 08 57 48 83 ec 50", "Save registers for a country name change"),
        Point::keep(
            0x2affdd,
            "48 8b b8 00 1e 00 00 48 8b 87 30 03 00 00 48 8b 90 60 03 00 00 48 85 d2 74 07 c6 82 a0 25 00 00 01",
            "Keep the map manager in RDI and mark country names due",
        )
        .uses(&[World::MAP_MANAGER, InGameIdler::APPLICATION, Application::MAP, GraphicalMap::NAMES_DUE]),
        Point::mid_hook(0x2afffe, "33 d2 48 8b cf", "Publish country colors with the flag", &COLORS),
        Point::keep(0x2b0003, "e8 a8 a0 43 00 ba 01 00 00 00 48 8b cf e8 9b a0 43 00", "Schedule native colors for modes zero and one").uses(&[0x6ea0b0]),
        Point::keep(0x6ea0c9, "c6 41 34 01", "Request a map color update").uses(&[COLORS_DUE]),
        Point::keep(0x6ea124, "48 03 d0 48 89 53 38", "Set the map color deadline").uses(&[prepare::IDLER_COLORS_AT]),
        Point::keep(0x2b0015, "48 8b 05 b4 d8 08 02", "Continue with the country flag and color"),
        Point::mid_hook_after_call(0x2b0162, "48 8b 05 87 93 09 02", "Queue the country change before loading the GUI manager", &GUI).uses(&[GUI_MANAGER]),
        Point::keep(0x2b0169, "48 8b 5c 24 60 c6 80 18 05 00 00 01", "Restore RBX and notify the native GUI").uses(&[SAVED_RBX, COUNTRY_CHANGED]),
        Point::keep(0x2b0175, "48 83 c4 50 5f c3", "Return after changing a country"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn country_colors_are_due_on_the_next_capture_only_in_the_two_native_modes() {
        let m = Memory { base: 0 };
        for mode in [0, 1, 2, u32::MAX] {
            for pending in [0, 1] {
                let idler = Object::new(prepare::IDLER_COLORS_AT + 8).u32(InGameIdler::MODE, mode).u8(COLORS_DUE, pending).u64(prepare::IDLER_COLORS_AT, 42);
                schedule_colors(&m, idler.at()).unwrap();
                assert_eq!(m.u8(idler.at() + COLORS_DUE), Ok(if mode <= 1 { 1 } else { pending }));
                assert_eq!(m.u64(idler.at() + prepare::IDLER_COLORS_AT), Ok(if mode <= 1 { 0 } else { 42 }));
            }
        }
    }

    #[test]
    fn refresh_uses_only_the_current_gui_manager() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let manager = Object::new(COUNTRY_CHANGED + 2).u8(COUNTRY_CHANGED + 1, 17);
        image.u64(GUI_MANAGER, 0);
        assert!(refresh(m, 0).is_err());
        image.u64(GUI_MANAGER, manager.at() as u64);
        refresh(m, 0).unwrap();
        assert_eq!(m.bytes(manager.at() + COUNTRY_CHANGED - 1, 3), Ok(vec![0, 1, 17]));
    }
}
