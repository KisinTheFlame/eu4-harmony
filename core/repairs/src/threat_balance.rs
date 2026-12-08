//! What the AI's threat-weighted combat balance check (`0x973520`, called from
//! `0x9713d0` during route queries with the threat-aware policy `0x1c3af78`)
//! divides by zero on, in vanilla's own code: it computes the Q15 weighted
//! harmonic mean `(1 + w) / (1/R + w * T)`, where `R` (`r15`) is the army
//! strength ratio, `T` (`*param_21`) is the province threat, and `w` is
//! `NDefines.NAI.ACCEPTABLE_BALANCE_THREAT_WEIGHT` (`[0x233fc4c]`, vanilla
//! 1.0). When a mod lowers `w` below 1.0 (for example to 0.0) and an army has
//! a large advantage (`R > 32768.0`, i.e. `r15 > 0x40000000`), `0x40000000 /
//! r15` truncates to 0 and the Q15 denominator `r10` becomes 0, causing
//! `idiv r10` at `0x973b93` to fault with `EXCEPTION_INT_DIVIDE_BY_ZERO`
//! (docs/game/military/routes.md).
//!
//! When `r10 == 0`, skip the division and keep `r15` unchanged: for `w == 0`
//! that is the exact mathematical value `(1 + 0) / (1/R + 0) = R`, and for
//! `0 < w < 1` with a truncated zero denominator `R` already exceeds 32768.0.
use eu4_harmony_core_native::points::Point;

/// Reads `NDefines.NAI.ACCEPTABLE_BALANCE_THREAT_WEIGHT` (`[0x233fc4c]`) and
/// branches to [`DIV_DONE`] when the Q15 threat is negative.
const THREAT_WEIGHT_LOAD: usize = 0x973b30;
/// Q15 weighted harmonic mean numerator and `idiv r10` (`0x973b84..0x973b99`).
const DIV_START: usize = 0x973b84;
/// Join point after the threat-weighted balance calculation (`0x973b99`),
/// where `r15` is stored to `*out_ratio` and compared with `rbx`.
const DIV_DONE: usize = 0x973b99;

/// The repair as the world reset sees it ([`super::REPAIRS`]): it counts
/// nothing.
pub(super) const REPAIR: super::Repair = super::Repair { points, ..super::Repair::NONE };

resume!(DIV_RESUME: DIV_DONE_AT = DIV_DONE);

/// Replaces `0x973b84..0x973b99` in `0x973520`.
///
/// On entry: `rax` points to the Q15 threat weight (`w_q15`), `r10` holds the
/// Q15 denominator `((T * w_q15) >> 15) + (0x40000000 / r15)`, and `r15` holds
/// the unweighted Q15 strength ratio `R`. When `r10 != 0`, replays the original
/// six instructions verbatim; when `r10 == 0`, skips the division so `r15`
/// remains `R`. At `0x973b99`, `rax` and `eflags` are immediately overwritten
/// and `rdx` is dead.
#[unsafe(naked)]
extern "C" fn threat_balance_div_stub() {
    std::arch::naked_asm!(
        "test r10, r10",
        "jz 2f",
        "mov rax, [rax]",
        "add rax, 0x8000",
        "shl rax, 0xf",
        "cqo",
        "idiv r10",
        "mov r15, rax",
        "2:",
        "jmp qword ptr [rip + {done}]",
        done = sym DIV_DONE_AT,
    );
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            THREAT_WEIGHT_LOAD,
            "44 8b 1d 15 c1 9c 01 4c 8b 95 e0 00 00 00 49 83 3a 00 7c 55",
            "combat balance check reads ACCEPTABLE_BALANCE_THREAT_WEIGHT",
        ),
        Point::jump(
            DIV_START,
            "48 8b 00 48 05 00 80 00 00 48 c1 e0 0f 48 99 49 f7 fa 4c 8b f8",
            "combat balance check divides by Q15 threat-weighted denominator",
            threat_balance_div_stub as *const () as usize,
            &DIV_RESUME,
        ),
        Point::keep(DIV_DONE, "48 8b 45 b8 4c 89 38 4c 3b fb", "combat balance check stores and compares ratio"),
    ]
}

#[cfg(test)]
mod tests {
    #[cfg(not(miri))]
    use super::*;
    #[cfg(not(miri))]
    use std::sync::atomic::Ordering;

    #[cfg(not(miri))]
    #[unsafe(naked)]
    extern "C" fn run_stub(weight_ptr: *const i64, denom: i64, ratio: i64) -> i64 {
        std::arch::naked_asm!(
            "push r15",
            "lea r9, [rip + 2f]",
            "mov [rip + {done}], r9",
            "mov rax, rcx",
            "mov r10, rdx",
            "mov r15, r8",
            "jmp {stub}",
            "2:",
            "mov rax, r15",
            "pop r15",
            "ret",
            done = sym DIV_DONE_AT,
            stub = sym threat_balance_div_stub,
        );
    }

    #[cfg(not(miri))]
    #[test]
    fn stub_guards_zero_denominator_and_matches_nonzero_division() {
        // Zero denominator with w = 0.0 (reproducing observed crash ratios):
        // keeps R unchanged instead of faulting.
        let w_zero = 0i64;
        assert_eq!(run_stub(&raw const w_zero, 0, 0x4058_92db), 0x4058_92db);
        assert_eq!(run_stub(&raw const w_zero, 0, 0x43f7_1da5), 0x43f7_1da5);
        assert_eq!(run_stub(&raw const w_zero, 0, 0x4839_f291), 0x4839_f291);

        // Zero denominator with 0 < w < 1 (truncated below Q15 resolution):
        // keeps R unchanged instead of faulting.
        let w_half = 0x4000i64;
        assert_eq!(run_stub(&raw const w_half, 0, 0x4000_0001), 0x4000_0001);

        // Vanilla w = 1.0 (0x8000), R = 2.0 (0x10000), T = 1.0 (0x8000):
        // denom = 0x8000 + 0x40000000 / 0x10000 = 0xc000;
        // result = ((0x8000 + 0x8000) << 15) / 0xc000 = 0xaaaa (4/3 in Q15).
        let w_one = 0x8000i64;
        assert_eq!(run_stub(&raw const w_one, 0xc000, 0x10000), 0xaaaa);

        // Non-zero denominator with w = 0.0, R = 2.0 (0x10000):
        // denom = 0x40000000 / 0x10000 = 0x4000;
        // result = (0x8000 << 15) / 0x4000 = 0x10000 (exact R).
        assert_eq!(run_stub(&raw const w_zero, 0x4000, 0x10000), 0x10000);

        DIV_DONE_AT.store(0, Ordering::Release);
    }
}
