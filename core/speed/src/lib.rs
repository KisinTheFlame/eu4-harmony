//! Speed-up implementations (loading, saving, AI checks, modifier sums,
//! POPS polling). The `SpeedUp` descriptor and switch queries live in
//! `eu4_harmony_core_native::speed_up`, while the complete `ALL` registry is
//! assembled in `eu4-harmony-core` so `speed` and `render` remain independent
//! siblings.

#[macro_use]
extern crate eu4_harmony_core_base;
#[macro_use]
extern crate eu4_harmony_core_native;

use std::sync::atomic::{AtomicU64, Ordering};

pub mod ai_strategy;
pub mod army_checks;
pub mod country_knowledge;
pub mod daily_strength;
mod hazard;
pub mod loading;
pub mod loading_times;
pub mod modifier_set;
pub mod modifier_sums;
pub mod opinion_cache;
pub mod pool;
pub mod pops;
pub mod regiment_upkeep;
pub mod saving;
pub mod settlement_growth;
pub mod support_checks;
pub mod threat_queries;
pub mod trade_range;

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
pub fn on_world_reset() {
    WORLD_GENERATION.fetch_add(1, Ordering::Release);
    loading::ui_textures::clear_preload();
}

/// Returns the current monotonic world generation (always `>= 1`).
#[inline]
pub fn world_generation() -> u64 {
    WORLD_GENERATION.load(Ordering::Acquire)
}
