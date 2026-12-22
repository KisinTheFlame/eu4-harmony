//! Native ledger filter sampling while the ledger awaits snapshot migration.
mod data;
mod ledger;
mod refresh;

use eu4_harmony_core_native::objects::campaign::Tag;
use eu4_harmony_core_native::points::Point;
use refresh::Refresh;
pub(super) use refresh::{frame, owner, suspend};
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
mod tests;

pub(super) fn points() -> Vec<Point> {
    let mut points = data::points();
    points.extend(ledger::points());
    points
}

static GENERATION: AtomicU64 = AtomicU64::new(0);

fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

pub(super) fn reset() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}
