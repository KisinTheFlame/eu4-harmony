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

pub(super) use data::{advisor, diplomacy_target, displayed_war_taxes, player, DiplomacyTarget, Seat, RELATIONS_DIRTY};
use eu4_harmony_core_native::objects::campaign::Tag;
use eu4_harmony_core_native::points::Point;
use page::Page;
#[cfg(test)]
pub(super) use refresh::test_owner;
use refresh::Refresh;
pub(super) use refresh::{can_update_hidden, check, frame, owner, prepare, suspend};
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

// Record only the final installation or the branch that actually hands
// the list back to the game. Rates are independent by source and reason.
#[cfg(feature = "dev")]
fn sample(page: &'static str, outcome: &'static str, reason: &'static str) {
    use std::{
        collections::HashMap,
        sync::{LazyLock, Mutex},
    };
    type Key = (&'static str, &'static str, &'static str, &'static str);
    static COUNTS: LazyLock<Mutex<HashMap<Key, u64>>> = LazyLock::new(Mutex::default);
    let source = refresh::source();
    let count = {
        let mut counts = COUNTS.lock().unwrap_or_else(|e| e.into_inner());
        let count = counts.entry((source, page, outcome, reason)).or_default();
        *count += 1;
        *count
    };
    if super::display_test::trace_samples() || count.is_power_of_two() {
        log!("drawing: ui sample source={source} page={page} outcome={outcome} reason={reason} count={count}");
    }
}

fn installed(_page: &'static str) {
    #[cfg(feature = "dev")]
    sample(_page, "hit", "installed");
}

fn fallback(_page: &'static str, _reason: &'static str) {
    #[cfg(feature = "dev")]
    {
        sample(_page, "rejected", _reason);
        sample(_page, "fallback", _reason);
    }
}

#[cfg(test)]
pub(super) struct TestDraft {
    _scope: refresh::Scope,
    _owner: refresh::TestOwner,
    _world: eu4_harmony_core_native::test_image::Object,
}

#[cfg(test)]
pub(super) fn test_prepare(image: &eu4_harmony_core_native::test_image::Image) -> TestDraft {
    use eu4_harmony_core_native::{
        objects::{campaign::globals, World},
        test_image::Object,
    };
    let world = Object::new(World::CLEARING + 1);
    image.u64(globals::WORLD, world.at() as u64);
    let owner = test_owner(image.memory(), 1);
    TestDraft { _scope: prepare(1).unwrap(), _owner: owner, _world: world }
}
