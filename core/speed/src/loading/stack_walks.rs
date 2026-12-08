//! Skip diagnostic `StackWalk64` (`0x14d6110`) captures left on hot release
//! loading paths:
//!
//! 1. `0x2e4690` (`0x2e4f8e`): when initializing a new game, countries missing
//!    a default sub-unit definition capture a 100-frame `StackWalk64` trace
//!    before logging `" had no default sub-unit defined for '...'"` (~40–50 ms
//!    across all countries at campaign start). Skipping `0x14d6110` leaves the
//!    already-empty stack-local `std::string` untouched and still logs the
//!    warning line without the trace.
//! 2. `0xa41570` (`0xa415ce..0xa4161f` and `0xa41efd..0xa41f02`):
//!    `CalculateNeighborPaths` (called when loading a save with built canals
//!    via `0x78fe60 -> 0x78f250`) captures a 100-frame `StackWalk64` trace and
//!    sends both `"CalculateNeighborPaths Stack:\n%s"` and per-edge
//!    `"Neighbor Cost: %d, %d, %d, %d, %d"` lines through
//!    `0x17122a0 -> OutputDebugStringA` (~80–90 ms on an 1820 save). Skipping
//!    these diagnostic log calls leaves all simulation and map-path state
//!    identical.
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::SpeedUp;

const SUBUNIT_STACK_CALL: usize = 0x2e4f8e;
const SUBUNIT_STACK_NEXT: usize = 0x2e4f93;

const NEIGHBOR_STACK_CALL: usize = 0xa415ce;
const NEIGHBOR_STACK_NEXT: usize = 0xa4161f;

const NEIGHBOR_COST_LOG_CALL: usize = 0xa41efd;
const NEIGHBOR_COST_LOG_NEXT: usize = 0xa41f02;

pub const SPEED_UP: SpeedUp = SpeedUp::new("stack-walks", "loading", points, false);

fn points() -> Vec<Point> {
    vec![
        Point::jump(
            SUBUNIT_STACK_CALL,
            "e8 7d 11 1f 01",
            "skip StackWalk64 on missing default sub-unit log",
            skip_subunit_stack as *const () as usize,
            &SUBUNIT_RESUME,
        ),
        Point::keep(SUBUNIT_STACK_NEXT, "e8 a8 cd 42 01 48 8b f8", "missing default sub-unit log continues"),
        Point::jump(
            NEIGHBOR_STACK_CALL,
            "e8 3d 4b a9 00",
            "skip StackWalk64 and OutputDebugStringA in CalculateNeighborPaths",
            skip_neighbor_stack as *const () as usize,
            &NEIGHBOR_RESUME,
        ),
        Point::keep(NEIGHBOR_STACK_NEXT, "48 8b 3d b2 e8 8f 01", "CalculateNeighborPaths continues after diagnostic log"),
        Point::jump(
            NEIGHBOR_COST_LOG_CALL,
            "e8 9e 03 cd 00",
            "skip per-edge Neighbor Cost OutputDebugStringA in CalculateNeighborPaths",
            skip_neighbor_cost_log as *const () as usize,
            &NEIGHBOR_COST_RESUME,
        ),
        Point::keep(NEIGHBOR_COST_LOG_NEXT, "4d 8b 85 68 01 00 00", "CalculateNeighborPaths continues after neighbor cost log"),
    ]
}

resume!(SUBUNIT_RESUME: SUBUNIT_CONTINUE = SUBUNIT_STACK_NEXT);
resume!(NEIGHBOR_RESUME: NEIGHBOR_CONTINUE = NEIGHBOR_STACK_NEXT);
resume!(NEIGHBOR_COST_RESUME: NEIGHBOR_COST_CONTINUE = NEIGHBOR_COST_LOG_NEXT);

#[unsafe(naked)]
extern "C" fn skip_subunit_stack() {
    std::arch::naked_asm!(
        "jmp qword ptr [rip + {next}]",
        next = sym SUBUNIT_CONTINUE,
    );
}

#[unsafe(naked)]
extern "C" fn skip_neighbor_stack() {
    std::arch::naked_asm!(
        "jmp qword ptr [rip + {next}]",
        next = sym NEIGHBOR_CONTINUE,
    );
}

#[unsafe(naked)]
extern "C" fn skip_neighbor_cost_log() {
    std::arch::naked_asm!(
        "jmp qword ptr [rip + {next}]",
        next = sym NEIGHBOR_COST_CONTINUE,
    );
}
