//! A developer build's test switch `fixed-rng-seed`: fixes the opening random
//! seed and private generators without setting EU4's `-seed`
//! flag (`[0x23581c0]`), so the AI stage stays multi-threaded and Harmony's
//! per-country AI streams stay active (docs/game/day/random.md).
use super::options;
use eu4_harmony_core_native::{
    hooks::Call,
    points::{GameFunction, Point},
};

/// `0xad0880()`: picks a new campaign's global RNG seed (`[0x23494b4]`) and
/// resets the global draw count (`[0x23494b0] = 0`).
const PICK_SEED: usize = 0xad0880;
/// `0x14c6f50(generator, seed)`: initializes a 624-word Mersenne Twister.
const SEED_RNG: GameFunction<2> = GameFunction::at(0x14c6f50);
/// Global RNG seed stored by `0xad0880` and copied into the campaign seed command (`0x847960`).
const GLOBAL_SEED: usize = 0x23494b4;
/// Global RNG draw counter reset by `0xad0880`.
const GLOBAL_COUNT: usize = 0x23494b0;
const EVENT_OPTION_SEED_SITE: usize = 0x6f035e;
const EVENT_OPTION_SEED_DONE: usize = 0x6f0365;
/// `0x74d652`: convergence point of both `-seed` (`0x74d646: jmp 0x74d652`) and
/// `_time64` (`0x74d64f: mov rdx, rax`) branches (`lea rcx, [rdi+0xb90]`).
const WORLD_SEED_SITE: usize = 0x74d652;
const WORLD_SEED_DONE: usize = 0x74d659;
/// `0x144ad5a`: convergence point of both `-seed` (`0x144ad4e: jmp 0x144ad5a`)
/// and `_time64` (`0x144ad57: mov rdx, rax`) branches (`lea rcx, [rbp-0x60]; call 0x14c6f50`).
const LEADER_DIALOG_SEED_SITE: usize = 0x144ad5a;
const LEADER_DIALOG_SEED_DONE: usize = 0x144ad63;
/// `0x2cfce4`: convergence point of both `-seed` (`0x2cfcd8: jmp 0x2cfce4`) and
/// `_time64` (`0x2cfce1: mov rdx, rax`) branches (`lea rcx, [rbp+0x50]; call 0x14c6f50`).
const SHIP_NAME_SEED_SITE: usize = 0x2cfce4;
const SHIP_NAME_SEED_DONE: usize = 0x2cfced;

fn after_pick_seed(call: &mut Call) {
    let Some(seed) = options::options().test_switches.fixed_rng_seed else { return };
    let m = call.memory();
    unsafe {
        *(m.at(GLOBAL_SEED) as *mut u32) = seed;
        *(m.at(GLOBAL_COUNT) as *mut u32) = 0;
    }
    log!("test switch fixed-rng-seed: applied seed {seed} (count=0, multi-threaded AI kept)");
}

// The event's native seed already includes the country and province offset.
fn event_seed(fixed: Option<u32>, native: u32, offset: u32) -> u32 {
    fixed.map_or(native, |seed| seed.wrapping_add(offset))
}

#[test]
fn only_the_fixed_event_seed_needs_the_scope_offset() {
    assert_eq!(event_seed(None, 37, 5), 37);
    assert_eq!(event_seed(Some(0), 37, 5), 5);
    assert_eq!(event_seed(Some(u32::MAX), 37, 5), 4);
}

mid_hook! {
    EVENT_OPTION_SEED(ctx) -> Seed = EVENT_OPTION_SEED_DONE => {
        ctx.set_edx(event_seed(options::options().test_switches.fixed_rng_seed, ctx.eax(), ctx.ebx()));
        ctx.rcx = ctx.stack_addr(0x20);
        Exit::Seed
    }
}

mid_hook! {
    WORLD_SEED(ctx) -> Seed = WORLD_SEED_DONE => {
        if let Some(seed) = options::options().test_switches.fixed_rng_seed {
            ctx.rdx = seed as usize;
        }
        ctx.rcx = ctx.rdi.wrapping_add(0xb90);
        Exit::Seed
    }
}

mid_hook! {
    LEADER_DIALOG_SEED(ctx) -> Done = LEADER_DIALOG_SEED_DONE => {
        let m = eu4_harmony_core_native::hooked_memory();
        let seed = options::options().test_switches.fixed_rng_seed.map_or(ctx.rdx, |seed| seed as usize);
        let _ = SEED_RNG.call(&m, [ctx.rbp.wrapping_sub(0x60), seed]);
        Exit::Done
    }
}

mid_hook! {
    SHIP_NAME_SEED(ctx) -> Done = SHIP_NAME_SEED_DONE => {
        let m = eu4_harmony_core_native::hooked_memory();
        let seed = options::options().test_switches.fixed_rng_seed.map_or(ctx.rdx, |seed| seed as usize);
        let _ = SEED_RNG.call(&m, [ctx.rbp.wrapping_add(0x50), seed]);
        Exit::Done
    }
}

/// Applies the configured fixed seed to pure-domain private RNG consumers.
pub fn apply() {
    eu4_harmony_core_world::domain::internal::leader_prompt::set_fixed_seed(options::options().test_switches.fixed_rng_seed);
}

/// Whether `fixed-rng-seed` is configured in `dev.toml`.
pub fn chosen() -> bool {
    options::options().test_switches.fixed_rng_seed.is_some()
}

/// Dependency points for `fixed-rng-seed`, verified in every developer build's
/// offline check.
pub fn points() -> Vec<Point> {
    vec![
        Point::observe(PICK_SEED, "48 83 ec 28 80 3d 35 79 88 01 00 74 1b 8b 05 31", "new-game RNG seed pick", 0, None, Some(after_pick_seed)),
        Point::keep(0xad0893, "89 05 1b 8c 87 01 c7 05 0d 8c 87 01 00 00 00 00", "new-game RNG seed and count stores").uses(&[GLOBAL_SEED, GLOBAL_COUNT]),
        Point::keep(SEED_RNG, "40 53 48 83 ec 20 48 8b d9 85 d2 75 69 83 3d fc", "seed a Mersenne Twister generator"),
        Point::mid_hook(EVENT_OPTION_SEED_SITE, "8b d0 48 8d 4c 24 20", "AI event option seed", &EVENT_OPTION_SEED),
        Point::mid_hook(WORLD_SEED_SITE, "48 8d 8f 90 0b 00 00", "world generator seed", &WORLD_SEED),
        Point::mid_hook(LEADER_DIALOG_SEED_SITE, "48 8d 4d a0 e8 ed c1 07 00", "leader naming dialog wall-clock seed", &LEADER_DIALOG_SEED),
        Point::mid_hook(SHIP_NAME_SEED_SITE, "48 8d 4d 50 e8 63 72 1f 01", "local ship name wall-clock seed", &SHIP_NAME_SEED),
    ]
}
