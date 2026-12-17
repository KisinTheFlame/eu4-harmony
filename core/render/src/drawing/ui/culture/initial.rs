//! The constructor refreshes its new page before the first scheduled
//! frame. Only its own assimilation collection can use this scope. In
//! particular this never enables ordinary pages or a nested frame.
use super::super::refresh;
use eu4_harmony_core_native::{hooked_memory, objects::gui::functions::GOVERNMENT_CULTURES, points::Point};

const RETURN: usize = 0xf3344f;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf33447, "48 8b cf e8 11 04 00 00", "initialize government controls during construction"),
        Point::keep(RETURN, "90 48 8b c7", "return the new government page"),
        Point::keep(0xf3467a, "48 ff 60 48", "tail call the first government refresh"),
        Point::replace_hook(GOVERNMENT_CULTURES, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "scope the first government refresh", &INITIAL),
    ]
}

replace_hook! {
    INITIAL(ctx) => {
        let m = hooked_memory();
        if unsafe { *(ctx.stack_addr(0) as *const usize) } != m.at(RETURN) {
            return unsafe { super::development::scoped(ctx.rcx, INITIAL.original()) };
        }
        let Some(_initial) = refresh::initial(&m, ctx.rcx) else { return Replace::Original };
        let refresh: unsafe extern "C" fn(usize) = unsafe { INITIAL.original() };
        unsafe { refresh(ctx.rcx) };
        Replace::Return
    }
}
