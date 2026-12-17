//! The constructor refreshes its new page before the first scheduled
//! frame. Only its own assimilation collection can use this scope. In
//! particular this never enables ordinary pages or a nested frame.
use super::super::{current, generation};
use crate::drawing::WORLD_EXECUTOR;
use eu4_harmony_core_native::{hooked_memory, objects::gui::functions::GOVERNMENT_CULTURES, points::Point};
use std::cell::Cell;

const RETURN: usize = 0xf3344f;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf33447, "48 8b cf e8 11 04 00 00", "initialize government controls during construction"),
        Point::keep(RETURN, "90 48 8b c7", "return the new government page"),
        Point::keep(0xf3467a, "48 ff 60 48", "tail call the first government refresh"),
        Point::replace_hook(GOVERNMENT_CULTURES, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "scope the first government refresh", &INITIAL),
    ]
}

#[derive(Clone, Copy)]
struct Scope {
    page: usize,
    generation: u64,
}

thread_local! {
    static INITIAL_PAGE: Cell<Option<Scope>> = const { Cell::new(None) };
}

impl Scope {
    fn active(self, page: usize) -> bool {
        self.accepts(page, current, || WORLD_EXECUTOR.busy())
    }

    fn accepts(self, page: usize, current: impl FnOnce(u64) -> bool, busy: impl FnOnce() -> bool) -> bool {
        self.page == page && current(self.generation) && !busy()
    }
}

pub(in crate::drawing::ui) fn active(page: usize) -> bool {
    INITIAL_PAGE.get().is_some_and(|scope| scope.active(page))
}

replace_hook! {
    INITIAL(ctx) => {
        let scope = Scope { page: ctx.rcx, generation: generation() };
        if unsafe { *(ctx.stack_addr(0) as *const usize) } != hooked_memory().at(RETURN) {
            return unsafe { super::development::scoped(ctx.rcx, INITIAL.original()) };
        }
        if !scope.active(ctx.rcx) || INITIAL_PAGE.get().is_some() {
            return Replace::Original;
        }
        INITIAL_PAGE.set(Some(scope));
        let refresh: unsafe extern "C" fn(usize) = unsafe { INITIAL.original() };
        unsafe { refresh(ctx.rcx) };
        INITIAL_PAGE.take();
        Replace::Return
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_page_on_the_idle_main_thread_can_collect_during_construction() {
        let scope = Scope { page: 17, generation: 4 };
        let current = |generation| generation == 4;
        assert!(scope.accepts(17, current, || false));
        assert!(!scope.accepts(18, current, || false));
        assert!(!scope.accepts(17, |generation| generation == 5, || false));
        assert!(!scope.accepts(17, |_| false, || false));
        assert!(!scope.accepts(17, current, || true));
    }
}
