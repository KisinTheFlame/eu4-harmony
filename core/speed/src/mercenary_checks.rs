//! Reorders duplicate-company filtering ahead of trigger evaluation in
//! `CCountry::UpdateAvailableMercenaries` (`0x4109f0`,
//! `docs/game/day/monthly-update.md`).
//!
//! Inside `0x4109f0`, the candidate loop (`0x4112d0..0x411bb5`) runs for every
//! mercenary company definition in the database (~60–80 companies × every
//! living country each month). In vanilla, it evaluates the full scripted
//! trigger `0x8fcc00(def, tag, 0)` first, and only *after* `0x8fcc00` returns
//! true does it scan `country + 0x23f0` (`count` at `+0x23fc`) to check
//! whether `def` is already in the country's available mercenary list — and
//! if so, skips straight to the next candidate (`0x411ba7`).
//!
//! Checking membership in `country + 0x23f0` *before* calling `0x8fcc00`
//! avoids re-evaluating `0x8fcc00` for every already-available company on every
//! monthly tick (~14–25 companies per country). The game's own code only uses
//! `0x8fcc00`'s boolean return value here; companies already in `country + 0x23f0`
//! never allocate or mutate state when `0x8fcc00` returns either true or false.
//!
//! Checked mode (`speed::checked`, via `SpeedUp::with_compare`) records the
//! country's available-mercenary count before letting the game's original
//! `0x8fcc00` + duplicate-check path run, and verifies at `0x411ba7` that the
//! available list count did not change.
use eu4_harmony_core_native::objects::campaign::country::TAG as COUNTRY_TAG;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::SpeedUp;

/// Start of the candidate-check loop body inside `0x4109f0` (`0x4112d0..0x4112e2`, 18 bytes).
const MERC_LOOP_CHECK: usize = 0x4112d0;
/// `call 0x8fcc00` immediately following the 18-byte setup at `0x4112d0`.
const MERC_CALL_TRIGGER: usize = 0x4112e2;
/// Next-iteration target (`0x411ba7`: `add r13, 8; cmp r13, [rbp+0x28]; jne 0x4112d0`).
const MERC_LOOP_NEXT: usize = 0x411ba7;
/// First instruction after the candidate loop (`0x411bb5`).
#[cfg(feature = "dev")]
const MERC_LOOP_DONE: usize = 0x411bb5;

/// `country + 0x23f0`: data pointer to `CMercenaryCompany*` array of available companies.
const COUNTRY_AVAILABLE_MERCS: usize = 0x23f0;
/// `country + 0x23fc`: `i32` count of entries in `country + 0x23f0`.
const COUNTRY_AVAILABLE_MERCS_COUNT: usize = 0x23fc;
/// `company + 0x28`: pointer to `CMercenaryCompanyDefinition`.
const MERC_COMPANY_DEF: usize = 0x28;

resume!(MERC_RESUME: MERC_CALL_TRIGGER_AT = MERC_CALL_TRIGGER, MERC_LOOP_NEXT_AT = MERC_LOOP_NEXT);

/// Returns `true` if `def` is already present in `country`'s available
/// mercenary company list (`country + 0x23f0`, count at `+0x23fc`).
#[cfg(any(feature = "dev", test))]
#[inline]
unsafe fn is_company_available(country: usize, def: usize) -> bool {
    let count = unsafe { *((country + COUNTRY_AVAILABLE_MERCS_COUNT) as *const i32) };
    if count <= 0 {
        return false;
    }
    let data = unsafe { *((country + COUNTRY_AVAILABLE_MERCS) as *const *const usize) };
    if data.is_null() {
        return false;
    }
    for i in 0..(count as usize) {
        let entry = unsafe { *data.add(i) };
        if entry != 0 && unsafe { *((entry + MERC_COMPANY_DEF) as *const usize) } == def {
            return true;
        }
    }
    false
}

#[unsafe(naked)]
extern "C" fn mercenary_check_stub() {
    std::arch::naked_asm!(
        // Original instructions at `0x4112d0`:
        //   mov r15, [r13]        ; def = *iter
        //   mov rdx, [r12]        ; country = *country_ptr
        //   xor r8d, r8d
        //   mov rdx, [rdx + 0x20] ; tag
        //   mov rcx, r15
        // Live registers preserved across the check: r12, r13, r15.
        // Scratch registers free before `0x4112e2`: rax, rcx, rdx, r8.
        "mov r15, [r13]",
        "mov rdx, [r12]",
        "movsxd rcx, dword ptr [rdx + {count}]",
        "test rcx, rcx",
        "jle 3f",
        "mov rax, [rdx + {mercs}]",
        "test rax, rax",
        "je 3f",
        "lea rcx, [rax + rcx*8]",
        "2:",
        "mov r8, [rax]",
        "test r8, r8",
        "je 5f",
        "cmp [r8 + {def_off}], r15",
        "je 4f",
        "5:",
        "add rax, 8",
        "cmp rax, rcx",
        "jne 2b",
        // Not yet in available list: complete original argument setup and call `0x8fcc00`.
        "3:",
        "xor r8d, r8d",
        "mov rdx, [rdx + {tag_off}]",
        "mov rcx, r15",
        "jmp qword ptr [rip + {call_trigger}]",
        // Already in the available list: skip `0x8fcc00` and advance to next candidate.
        "4:",
        "jmp qword ptr [rip + {loop_next}]",
        mercs = const COUNTRY_AVAILABLE_MERCS,
        count = const COUNTRY_AVAILABLE_MERCS_COUNT,
        def_off = const MERC_COMPANY_DEF,
        tag_off = const COUNTRY_TAG,
        call_trigger = sym MERC_CALL_TRIGGER_AT,
        loop_next = sym MERC_LOOP_NEXT_AT,
    );
}

#[cfg(feature = "dev")]
mod compare {
    use super::*;
    use eu4_harmony_core_base::called_by_game;
    use eu4_harmony_core_native::speed_up as speed;
    use std::cell::Cell;

    resume!(COMPARE_CHECK_RESUME: COMPARE_CALL_TRIGGER_AT = MERC_CALL_TRIGGER);
    resume!(COMPARE_NEXT_RESUME: COMPARE_LOOP_DONE_AT = MERC_LOOP_DONE);

    thread_local! {
        static PENDING_SKIP: Cell<Option<(usize, i32)>> = const { Cell::new(None) };
    }

    #[called_by_game]
    unsafe extern "C" fn on_candidate_start(country: usize, def: usize) {
        if country != 0 && unsafe { is_company_available(country, def) } {
            let count = unsafe { *((country + COUNTRY_AVAILABLE_MERCS_COUNT) as *const i32) };
            PENDING_SKIP.set(Some((country, count)));
        } else {
            PENDING_SKIP.set(None);
        }
    }

    #[called_by_game]
    unsafe extern "C" fn on_candidate_next() {
        if let Some((country, before)) = PENDING_SKIP.take() {
            let after = unsafe { *((country + COUNTRY_AVAILABLE_MERCS_COUNT) as *const i32) };
            speed::compared(&SPEED_UP, after == before, || format!("mercenary-checks: available count changed on duplicate candidate ({before} -> {after})"));
        }
    }

    #[unsafe(naked)]
    extern "C" fn checked_check_stub() {
        std::arch::naked_asm!(
            "mov r15, [r13]",
            call_rust!(
                "mov rcx, [r12]",
                "mov rdx, r15",
                call on_candidate_start
            ),
            "mov rdx, [r12]",
            "xor r8d, r8d",
            "mov rdx, [rdx + {tag_off}]",
            "mov rcx, r15",
            "jmp qword ptr [rip + {call_trigger}]",
            tag_off = const COUNTRY_TAG,
            on_candidate_start = sym on_candidate_start,
            call_trigger = sym COMPARE_CALL_TRIGGER_AT,
        );
    }

    #[unsafe(naked)]
    extern "C" fn checked_next_stub() {
        std::arch::naked_asm!(
            call_rust!(call on_candidate_next),
            "add r13, 8",
            "cmp r13, [rbp + 0x28]",
            "jne 2f",
            "jmp qword ptr [rip + {loop_done}]",
            "2:",
            "jmp {loop_top}",
            on_candidate_next = sym on_candidate_next,
            loop_done = sym COMPARE_LOOP_DONE_AT,
            loop_top = sym checked_check_stub,
        );
    }

    pub(super) fn replace_compare_points(points: &mut Vec<Point>) {
        points.retain(|p| !matches!(p.place, eu4_harmony_core_native::points::Place::Rva(MERC_LOOP_CHECK | MERC_LOOP_NEXT)));
        points.push(
            Point::jump(
                MERC_LOOP_CHECK,
                "4d 8b 7d 00 49 8b 14 24 45 33 c0 48 8b 52 20 49 8b cf",
                "mercenary availability loop prepares 0x8fcc00 call (checked)",
                checked_check_stub as *const () as usize,
                &COMPARE_CHECK_RESUME,
            )
            .uses(&[COUNTRY_TAG]),
        );
        points.push(Point::jump(
            MERC_LOOP_NEXT,
            "49 83 c5 08 4c 3b 6d 28 0f 85 1b f7 ff ff",
            "mercenary availability loop increment (checked)",
            checked_next_stub as *const () as usize,
            &COMPARE_NEXT_RESUME,
        ));
        points.push(Point::keep(MERC_LOOP_DONE, "48 8b 9c 24 b0 01 00 00 48 81 c4 70 01 00 00", "mercenary availability loop epilogue"));
    }
}

/// Checked, every duplicate candidate runs the game's original `0x8fcc00` +
/// duplicate-check path and verifies at `0x411ba7` that the available list
/// count is unchanged.
#[cfg(feature = "dev")]
pub const SPEED_UP: SpeedUp = SpeedUp::new("mercenary-checks", "frames", points, true).with_compare(compare::replace_compare_points);
#[cfg(not(feature = "dev"))]
pub const SPEED_UP: SpeedUp = SpeedUp::new("mercenary-checks", "frames", points, true);

fn points() -> Vec<Point> {
    vec![
        Point::jump(
            MERC_LOOP_CHECK,
            "4d 8b 7d 00 49 8b 14 24 45 33 c0 48 8b 52 20 49 8b cf",
            "mercenary availability loop prepares 0x8fcc00 call",
            mercenary_check_stub as *const () as usize,
            &MERC_RESUME,
        )
        .uses(&[COUNTRY_TAG]),
        Point::keep(MERC_CALL_TRIGGER, "e8 19 b9 4e 00 84 c0 0f 84 b8 08 00 00", "mercenary availability trigger call"),
        Point::keep(MERC_LOOP_NEXT, "49 83 c5 08 4c 3b 6d 28 0f 85 1b f7 ff ff", "mercenary availability loop increment"),
        Point::keep(0x4112f3, "48 8b 81 f0 23 00 00 48 63 89 fc 23 00 00", "mercenary availability country list bounds")
            .uses(&[COUNTRY_AVAILABLE_MERCS, COUNTRY_AVAILABLE_MERCS_COUNT]),
        Point::keep(0x411310, "48 8b 08 4c 39 79 28 0f 84 8a 08 00 00", "mercenary company definition pointer").uses(&[MERC_COMPANY_DEF]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn available_list_finds_matching_definition() {
        let mut comp_a = [0usize; 8];
        let mut comp_b = [0usize; 8];
        comp_a[MERC_COMPANY_DEF / 8] = 0x1111;
        comp_b[MERC_COMPANY_DEF / 8] = 0x2222;
        let entries = [comp_a.as_ptr() as usize, comp_b.as_ptr() as usize];
        let mut country = vec![0u64; 0x2410 / 8];
        let base = country.as_mut_ptr() as usize;
        unsafe {
            *((base + COUNTRY_AVAILABLE_MERCS) as *mut usize) = entries.as_ptr() as usize;
            *((base + COUNTRY_AVAILABLE_MERCS_COUNT) as *mut i32) = 2;
            assert!(is_company_available(base, 0x2222));
            assert!(!is_company_available(base, 0x3333));
        }
    }
}
