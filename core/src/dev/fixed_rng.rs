//! A developer build's test switch `fixed-rng-seed`: fixes the opening random
//! seed chosen for each new game (`0xad0880`) without setting EU4's `-seed`
//! flag (`[0x23581c0]`), so the AI stage stays multi-threaded and Harmony's
//! per-country AI streams stay active (docs/game/day/random.md).
use super::options;
use crate::native::{hooks::Call, points::Point};

/// `0xad0880()`: picks a new campaign's global RNG seed (`[0x23494b4]`) and
/// resets the global draw count (`[0x23494b0] = 0`).
const PICK_SEED: usize = 0xad0880;
/// Global RNG seed stored by `0xad0880` and copied into the campaign seed command (`0x847960`).
const GLOBAL_SEED: usize = 0x23494b4;
/// Global RNG draw counter reset by `0xad0880`.
const GLOBAL_COUNT: usize = 0x23494b0;

fn after_pick_seed(call: &mut Call) {
    let Some(seed) = options::options().test_switches.fixed_rng_seed else { return };
    let m = call.memory();
    unsafe {
        *(m.at(GLOBAL_SEED) as *mut u32) = seed;
        *(m.at(GLOBAL_COUNT) as *mut u32) = 0;
    }
    log!("test switch fixed-rng-seed: applied seed {seed} (count=0, multi-threaded AI kept)");
}

/// Whether `fixed-rng-seed` is configured in `dev.toml`.
pub(crate) fn chosen() -> bool {
    options::options().test_switches.fixed_rng_seed.is_some()
}

/// Dependency points for `fixed-rng-seed`, verified in every developer build's
/// offline check.
pub(crate) fn points() -> Vec<Point> {
    vec![
        Point::observe(PICK_SEED, "48 83 ec 28 80 3d 35 79 88 01 00 74 1b 8b 05 31", "new-game RNG seed pick", 0, None, Some(after_pick_seed)),
        Point::keep(0xad0893, "89 05 1b 8c 87 01 c7 05 0d 8c 87 01 00 00 00 00", "new-game RNG seed and count stores").uses(&[GLOBAL_SEED, GLOBAL_COUNT]),
    ]
}
