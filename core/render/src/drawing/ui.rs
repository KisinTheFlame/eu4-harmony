//! Native page refreshes own the widgets, input order and one-shot effects.
//! Both pages compute their lists from owned values on the same thread
//! and reuse the most recent answer while the input stays equal.
mod culture;
mod opinions;
mod page;

use eu4_harmony_core_native::points::Point;
use page::Page;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
mod tests;

pub(super) fn points() -> Vec<Point> {
    let mut points = culture::points();
    points.extend(opinions::points());
    points
}

static CULTURE: Page<culture::Input, culture::Output> = Page::new();
static OPINIONS: Page<opinions::Request, opinions::Selection> = Page::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static FRAME: Cell<Option<u64>> = const { Cell::new(None) };
}

pub(super) struct Frame(Option<u64>);

impl Drop for Frame {
    fn drop(&mut self) {
        FRAME.set(self.0);
    }
}

// Only the scheduler can open a frame. An unmediated native call nested
// inside one must not inherit access. Restoration cannot undo a reset.
pub(super) fn frame() -> Frame {
    Frame(FRAME.replace(Some(generation())))
}

pub(super) fn suspend() -> Frame {
    Frame(FRAME.take())
}

fn active() -> bool {
    FRAME.get().is_some_and(current) && super::main_holds()
}

fn current(captured: u64) -> bool {
    super::on_main() && super::drawing_on() && captured == generation()
}

fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub(super) fn reset() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
    CULTURE.clear();
    OPINIONS.clear();
}

pub(super) fn log_stats() {
    CULTURE.log("culture");
    OPINIONS.log("opinions");
}
