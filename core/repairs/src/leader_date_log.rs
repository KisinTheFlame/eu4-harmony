//! Deduplicates repeated `[leader.cpp:1409]: Leader with negative working years`
//! stack-trace error logs in `CLeader::CheckDeath` (`0x868e80`).
//!
//! `0x868e80(leader, out_result, rand)` is called once per game day for every
//! country leader (`0x2ee280` at `0x2f0291`) and every mercenary company leader
//! (`0x8fe350` at `0x8fecf7`). It computes `working_years = world->year -
//! year(leader->activation_date)` and checks `working_years < 0` at `0x868f60`.
//!
//! When the player sets the current date earlier than existing leaders'
//! activation dates (for example via the `date` console command to a year
//! before `1444`), all ~4,400 starting and mercenary leaders have negative
//! working years. On every single game day, vanilla enters `0x868f68..0x869056`
//! for each of those leaders, capturing a 100-frame `StackWalk64` trace via
//! `0x14d6110` (`dbghelp.dll!SymGetModuleInfo` + `StackWalk64`) and flushing
//! ~35 lines to `error.log` via `0x17122a0` (~12 MiB of `error.log` per game
//! day), slowing speed 5 by ~30x before jumping straight to the normal
//! early-return block at `0x869061` (`{ died = false, reason = "" }`).
//!
//! Letting the first occurrence per session log vanilla's single diagnostic
//! line via `0x17122a0` (skipping the `0x14d6110` `StackWalk64` call by leaving
//! the stack-local trace `std::string` empty) preserves diagnostic visibility
//! for mod authors without loading `dbghelp.dll` or polluting `error.log` with
//! anonymous frames, while skipping all subsequent repeats in the same session
//! straight to `0x869061`. Normal gameplay (`working_years >= 0`) takes
//! `jns 0x869058` at `0x868f62` and never executes this hook.
use eu4_harmony_core_native::{memory::Memory, mid_hook::MidContext, points::Point};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// `test edi, edi; jns 0x869058` in `0x868e80`: branches past the negative
/// working-years error log whenever `working_years >= 0`.
const WORKING_YEARS_CHECK: usize = 0x868f60;
/// Entry to the negative working-years log branch (`0x868f68..0x868f74`, 12 bytes):
/// `mov [rbp+7], rsi; mov qword ptr [rbp+0x1f], 0xf`.
const NEGATIVE_YEARS_LOG_ENTRY: usize = 0x868f68;
/// `StackWalk64` call inside the negative working-years branch (`0x868f74..0x868f8d`),
/// skipped even on the first occurrence per session.
const NEGATIVE_YEARS_STACK_WALK: usize = 0x868f74;
/// Start of the `error.log` write (`0x868fa0`), immediately after `0x14d6110`
/// and its trailing newline append (`0x932f0`).
const NEGATIVE_YEARS_ERROR_LOG: usize = 0x868fa0;
/// Tail of the log branch (`jmp 0x869061`) followed by the normal `< 5` years
/// check (`cmp edi, 5; jge 0x8690fa`).
const NEGATIVE_YEARS_LOG_END: usize = 0x869056;
/// Common early-return block (`{ died = false, reason = "" }`) reached after
/// both `working_years < 0` and `0 <= working_years < 5`.
const EARLY_RETURN_NOT_DEAD: usize = 0x869061;

/// Lock-free per-session gate allowing the first negative working-years log
/// through to vanilla's `StackWalk64` + `error.log` writer and counting
/// suppressed repeats until the next world reset.
struct SessionGate {
    logged: AtomicBool,
    suppressed: AtomicU64,
}

impl SessionGate {
    const fn new() -> Self {
        Self { logged: AtomicBool::new(false), suppressed: AtomicU64::new(0) }
    }

    /// Returns `true` only on the first call since creation or [`Self::reset`].
    #[inline]
    fn should_log(&self) -> bool {
        if !self.logged.swap(true, Ordering::AcqRel) {
            true
        } else {
            self.suppressed.fetch_add(1, Ordering::Relaxed);
            false
        }
    }

    /// Resets the gate for a new session and returns the number of suppressed
    /// repeated logs since the previous reset.
    fn reset(&self) -> u64 {
        self.logged.store(false, Ordering::Release);
        self.suppressed.swap(0, Ordering::AcqRel)
    }
}

static GATE: SessionGate = SessionGate::new();

/// Initializes the stack-local `std::string` at `[rbp+7]` (buffer `+0x07`,
/// size `+0x17`, capacity `+0x1f`) as an empty SSO string so `0x868fa0` logs
/// the `[leader.cpp:1409]` line without running `0x14d6110` (`StackWalk64`).
#[inline]
unsafe fn init_empty_trace_string(ctx: &MidContext) {
    unsafe {
        std::ptr::write_unaligned(ctx.frame_addr(0x07) as *mut u64, 0);
        std::ptr::write_unaligned(ctx.frame_addr(0x17) as *mut u64, 0);
        std::ptr::write_unaligned(ctx.frame_addr(0x1f) as *mut u64, 0xf);
    }
}

mid_hook! {
    /// Intercepts the negative working-years log branch at `0x868f68`.
    /// Lets the first hit per session write vanilla's `error.log` warning line
    /// at `0x868fa0` with an empty stack-trace string; skips repeats directly
    /// to the shared `{ died = false, reason = "" }` return block (`0x869061`).
    NEGATIVE_YEARS_LOG_HOOK(ctx) -> Log = NEGATIVE_YEARS_ERROR_LOG, Skip = EARLY_RETURN_NOT_DEAD => {
        if GATE.should_log() {
            unsafe { init_empty_trace_string(ctx) };
            Exit::Log
        } else {
            Exit::Skip
        }
    }
}

fn on_world_reset(_m: &Memory, _world: usize) {
    let skipped = GATE.reset();
    if skipped > 0 {
        log!("repair: skipped {skipped} repeated negative leader working-years error logs since the last world reset");
    }
}

pub(super) const REPAIR: super::Repair = super::Repair { points, world_reset: Some(on_world_reset), ..super::Repair::NONE };

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(WORKING_YEARS_CHECK, "85 ff 0f 89 f0 00 00 00", "leader death check negative working years branch"),
        Point::mid_hook(NEGATIVE_YEARS_LOG_ENTRY, "48 89 75 07 48 c7 45 1f 0f 00 00 00", "leader negative working years log entry", &NEGATIVE_YEARS_LOG_HOOK),
        Point::keep(
            NEGATIVE_YEARS_STACK_WALK,
            "4c 89 65 17 66 c7 45 07 0a 00 33 d2 44 8d 42 64 48 8d 4d 07 e8 83 d1 c6 00",
            "leader negative working years stack walk call",
        ),
        Point::keep(
            NEGATIVE_YEARS_ERROR_LOG,
            "48 8d 0d 99 2c 45 01 48 89 4d d7 c7 45 df 81 05 00 00 c7 45 e3 00 10 00 00 4c 8d 55 07 48 83 7d 1f 10",
            "leader negative working years error log write",
        ),
        Point::keep(NEGATIVE_YEARS_LOG_END, "eb 09 83 ff 05 0f 8d 99 00 00 00", "leader negative working years log jump and <5 years check"),
        Point::keep(EARLY_RETURN_NOT_DEAD, "48 89 75 07 66 0f 6f 05 23 8c 55 01 f3 0f 7f 45 17 c6 45 07 00", "leader death check early return not dead"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_gate_logs_once_counts_repeats_and_resets() {
        let gate = SessionGate::new();
        assert!(gate.should_log(), "first occurrence in a session must log");
        assert!(!gate.should_log(), "second occurrence must be suppressed");
        assert!(!gate.should_log(), "third occurrence must be suppressed");
        assert_eq!(gate.reset(), 2);
        assert_eq!(gate.reset(), 0);
        assert!(gate.should_log(), "first occurrence after reset must log again");
        assert_eq!(gate.reset(), 0);
    }

    #[test]
    fn session_gate_allows_exactly_one_winner_under_concurrent_access() {
        let gate = std::sync::Arc::new(SessionGate::new());
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let gate = std::sync::Arc::clone(&gate);
                std::thread::spawn(move || (0..256).filter(|_| gate.should_log()).count())
            })
            .collect();
        let winners: usize = handles.into_iter().map(|h| h.join().unwrap()).sum();
        assert_eq!(winners, 1);
        assert_eq!(gate.reset(), 8 * 256 - 1);
    }

    #[test]
    fn init_empty_trace_string_writes_exact_sso_slots() {
        let mut frame = [0xaau8; 0x30];
        let mut ctx: MidContext = unsafe { std::mem::zeroed() };
        ctx.rbp = frame.as_mut_ptr() as usize;

        unsafe { init_empty_trace_string(&ctx) };

        let slot_07 = u64::from_le_bytes(frame[0x07..0x0f].try_into().unwrap());
        let slot_17 = u64::from_le_bytes(frame[0x17..0x1f].try_into().unwrap());
        let slot_1f = u64::from_le_bytes(frame[0x1f..0x27].try_into().unwrap());
        assert_eq!(slot_07, 0);
        assert_eq!(slot_17, 0);
        assert_eq!(slot_1f, 0xf);
        assert_eq!(frame[0x06], 0xaa);
        assert_eq!(frame[0x0f], 0xaa);
        assert_eq!(frame[0x16], 0xaa);
        assert_eq!(frame[0x27], 0xaa);
    }
}
