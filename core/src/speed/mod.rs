//! Speed-up implementations (loading, saving, AI checks, modifier sums,
//! POPS polling). The `SpeedUp` descriptor and switch queries live in
//! `native::speed_up`, while the complete `ALL` registry is assembled at the
//! top level so `speed` and `render` remain independent siblings.

use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) mod ai_strategy;
pub(crate) mod army_checks;
pub(crate) mod country_knowledge;
pub(crate) mod daily_strength;
pub(crate) mod loading;
pub(crate) mod loading_times;
pub(crate) mod modifier_set;
pub(crate) mod modifier_sums;
pub(crate) mod opinion_cache;
pub(crate) mod pool;
pub(crate) mod pops;
pub(crate) mod regiment_upkeep;
pub(crate) mod saving;
pub(crate) mod settlement_growth;
pub(crate) mod support_checks;
pub(crate) mod threat_queries;
pub(crate) mod trade_range;

/// Monotonic campaign/world generation incremented whenever the game resets,
/// reloads, or replaces the world (`Happening::WorldReset`,
/// `Happening::CampaignChanges`, `Happening::ResetWithHistory`).
///
/// Speed-ups that keep per-thread or global caches keyed by campaign IDs MUST
/// invalidate against [`world_generation`] rather than comparing raw `WORLD`
/// pointers: main-menu loads reset `CWorld` in place (same pointer) and
/// in-game loads free and reallocate a same-sized `CWorld` (frequent heap ABA
/// reuse).
static WORLD_GENERATION: AtomicU64 = AtomicU64::new(1);

/// Advances [`world_generation`] so every cross-call speed-up cache discards
/// entries from the previous campaign or world state.
pub(crate) fn on_world_reset() {
    WORLD_GENERATION.fetch_add(1, Ordering::Release);
}

/// Returns the current monotonic world generation (always `>= 1`).
#[inline]
pub(crate) fn world_generation() -> u64 {
    WORLD_GENERATION.load(Ordering::Acquire)
}
