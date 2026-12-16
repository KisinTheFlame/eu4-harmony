//! The constructor refreshes its new page before the first scheduled
//! frame. Only its own assimilation collection can use this scope. In
//! particular this never enables ordinary pages or a nested frame.
use super::super::{GENERATION, RUNNING, WORKER};
use super::{Input, Output, CULTURE};
use crate::drawing::{drawing_on, on_main, WORLD_EXECUTOR};
use eu4_harmony_core_native::{hooked_memory, points::Point};
use std::{cell::Cell, sync::atomic::Ordering, sync::Arc};

const RETURN: usize = 0xf3344f;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf33447, "48 8b cf e8 11 04 00 00", "initialize government controls during construction"),
        Point::keep(RETURN, "90 48 8b c7", "return the new government page"),
        Point::keep(0xf3467a, "48 ff 60 48", "tail call the first government refresh"),
        Point::replace_hook(0xf37b30, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20", "scope the first government refresh", &INITIAL),
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Scope {
    page: usize,
    generation: u64,
}

thread_local! {
    static INITIAL_PAGE: Cell<Option<Scope>> = const { Cell::new(None) };
}

fn idle() -> bool {
    on_main() && drawing_on() && RUNNING.load(Ordering::Acquire) && !WORLD_EXECUTOR.busy()
}

pub(super) fn active(page: usize) -> bool {
    INITIAL_PAGE.get() == Some(Scope { page, generation: GENERATION.load(Ordering::Acquire) }) && idle()
}

replace_hook! {
    INITIAL(ctx) => {
        if unsafe { *(ctx.stack_addr(0) as *const usize) } != hooked_memory().at(RETURN) || !idle() || INITIAL_PAGE.get().is_some() {
            return Replace::Original;
        }
        INITIAL_PAGE.set(Some(Scope { page: ctx.rcx, generation: GENERATION.load(Ordering::Acquire) }));
        let refresh: unsafe extern "C" fn(usize) = unsafe { INITIAL.original() };
        unsafe { refresh(ctx.rcx) };
        INITIAL_PAGE.take();
        Replace::Return
    }
}

pub(super) fn prefetch(page: usize, input: Input) {
    CULTURE.submit(
        input,
        || active(page),
        || {
            if let Some(worker) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                worker.notify();
            }
        },
    );
}

// One opportunity to collect. Never queue a second calculation after a
// miss, since the native gate has already closed for this value.
pub(super) fn answer(page: usize, input: &Input) -> Option<Arc<Output>> {
    let slot = CULTURE.lock();
    let rows = slot.as_ref().filter(|job| active(page) && job.input == *input).and_then(|job| job.output.get().cloned());
    if rows.is_none() {
        CULTURE.missed.fetch_add(1, Ordering::Relaxed);
    }
    rows
}
