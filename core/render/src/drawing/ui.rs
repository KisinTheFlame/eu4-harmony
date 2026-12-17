//! Native page refreshes own the widgets, input order and one-shot effects.
//! Capture only what a page asks for while the game owns the world on
//! this thread. Compute rows from values. Bind them on that same refresh,
//! before the scheduler seals the frame for presentation.
mod culture;
mod data;
mod ledger;
mod opinions;
mod page;
mod refresh;

use eu4_harmony_core_native::objects::campaign::Tag;
use eu4_harmony_core_native::points::Point;
use page::Page;
use refresh::{Refresh, View};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
mod tests;

pub(super) fn points() -> Vec<Point> {
    let mut points = data::points();
    points.extend(culture::points());
    points.extend(ledger::points());
    points.extend(opinions::points());
    points
}

static CULTURE: Page<culture::Input, culture::Output> = Page::new();
static OPINIONS: Page<opinions::Request, opinions::Selection> = Page::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Outside,
    Scheduled(u64),
    Suspended,
}

thread_local! {
    static FRAME: Cell<Access> = const { Cell::new(Access::Outside) };
}

pub(super) struct Frame(Access);

impl Drop for Frame {
    fn drop(&mut self) {
        refresh::revoke();
        FRAME.set(self.0);
    }
}

// Only the scheduler can open a frame. An unmediated native call nested
// inside one must not inherit access. Restoration cannot undo a reset.
pub(super) fn frame() -> Frame {
    refresh::revoke();
    Frame(FRAME.replace(Access::Scheduled(generation())))
}

pub(super) fn suspend() -> Frame {
    refresh::revoke();
    Frame(FRAME.replace(Access::Suspended))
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
