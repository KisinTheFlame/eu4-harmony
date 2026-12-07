//! Filtered country-modifier merge in unit regiment upkeep (`0xd54600`,
//! `docs/game/countries/modifiers.md`).
//!
//! For every regiment in a unit, `0xd54600` constructs a stack-allocated
//! pair-mode `CModifier` (inline capacity 8 pairs), merges the regiment's drill
//! and unit-type modifiers, merges the entire 646-slot country modifier set at
//! `0xd546f7` (`call 0x8ea420`), optionally merges mercenary company modifiers,
//! calls `0xaebeb0(regiment, &local_108, 0)`, and immediately destroys
//! `local_108`.
//!
//! Reading `0xaebeb0` to its end shows that with `param_3 == 0` (no tooltip),
//! it only ever queries 8 modifier IDs: `0x15b`, `0x15c`, `0x1fa`, `0x201`,
//! `0x202`, `0x203`, `0x204`, and `0x23f`. Merging only those 8 IDs from the
//! country's `by_modifier` set (when none of their `modifier_type` records has
//! a custom `+0x40` transform callback) avoids scanning 646 slots and overflowing
//! the 8-pair stack buffer onto the heap for every regiment.
//!
//! In checked mode (`speed::checked`), `0xd5474c` evaluates `0xaebeb0` before
//! and after merging the remaining 638 country modifiers into `local_108` and
//! verifies that every regiment's upkeep matches the game's answer.
use super::modifier_set::{self, LiveModifierSet, MergeSource, ModifierSetView, ModifierStorage};
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::campaign::modifier_type::{SIZE as MODIFIER_TYPE_SIZE, TYPES as MODIFIER_TYPES};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::{self as speed, SpeedUp};
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

/// `lea rdx, [rax+8]; lea rcx, [rsp+0x60]; call 0x8ea420` inside `0xd54600`.
const UPKEEP_COUNTRY_MERGE: usize = 0xd546f7;
const UPKEEP_COUNTRY_MERGE_DONE: usize = 0xd54705;

/// `xor r8d, r8d; lea rdx, [rsp+0x60]; mov rcx, rbx; call 0xaebeb0` inside `0xd54600`.
const UPKEEP_CALC_CALL: usize = 0xd5474c;
const UPKEEP_CALC_DONE: usize = 0xd5475c;

/// Regiment upkeep computation (`0xaebeb0(regiment, modifier_set, tooltip_out)`).
const REGIMENT_UPKEEP_FN: usize = 0xaebeb0;

/// The 8 modifier IDs read by `0xaebeb0` when `param_3 == 0`.
const UPKEEP_MODIFIERS: [i32; 8] = [0x15b, 0x15c, 0x1fa, 0x201, 0x202, 0x203, 0x204, 0x23f];
/// Offset of the optional value-transform object pointer inside a `modifier_type` record.
const MODIFIER_TRANSFORM_OFFSET: usize = 0x40;

resume!(MERGE_RESUME: UPKEEP_COUNTRY_MERGE_DONE_AT = UPKEEP_COUNTRY_MERGE_DONE);
resume!(CALC_RESUME: UPKEEP_CALC_DONE_AT = UPKEEP_CALC_DONE);
static UPKEEP_FN_AT: AtomicUsize = AtomicUsize::new(0);
/// Non-zero once checked mode is observed so the unchecked path skips `call_rust!`.
static CHECKED_FLAG: AtomicU8 = AtomicU8::new(0);

thread_local! {
    /// Country modifier set that was filtered for the current regiment when `checked` is active.
    static PENDING_CHECK_COUNTRY_MODS: Cell<usize> = const { Cell::new(0) };
}

/// Returns true when every one of the 8 upkeep modifier definitions has a null
/// `+0x40` transform object, guaranteeing `0xaebeb0` cannot read any other
/// modifier ID from `param_2`.
#[inline]
unsafe fn upkeep_transforms_absent() -> bool {
    let m = eu4_harmony_core_native::hooked_memory();
    let base = unsafe { *(m.at(MODIFIER_TYPES) as *const usize) };
    if base == 0 {
        return false;
    }
    for &id in &UPKEEP_MODIFIERS {
        let transform = unsafe { *((base + (id as usize) * MODIFIER_TYPE_SIZE + MODIFIER_TRANSFORM_OFFSET) as *const usize) };
        if transform != 0 {
            return false;
        }
    }
    true
}

#[called_by_game]
unsafe extern "C" fn filter_country_modifiers(set: usize, country_mods: usize) {
    let checked = speed::checked(&SPEED_UP);
    if checked {
        CHECKED_FLAG.store(1, Ordering::Relaxed);
    }
    if set == 0 || country_mods == 0 {
        PENDING_CHECK_COUNTRY_MODS.with(|c| c.set(0));
        return;
    }
    if set == country_mods {
        PENDING_CHECK_COUNTRY_MODS.with(|c| c.set(0));
        unsafe { modifier_set::sum_live(set, country_mods, false, false, |_, _, _| {}) };
        return;
    }
    let mut dst = unsafe { LiveModifierSet::from_native(set) };
    let src = unsafe { ModifierSetView::from_native(country_mods) };
    if dst.by_modifier() || !src.by_modifier() || src.count() <= 0x23f || !src.has_pairs() || !unsafe { upkeep_transforms_absent() } {
        log_once!(
            "regiment-upkeep: fast path skipped (dst_by_mod={}, src_by_mod={}, src_count={}, has_pairs={}); falling back to full modifier sum",
            dst.by_modifier(),
            src.by_modifier(),
            src.count(),
            src.has_pairs()
        );
        PENDING_CHECK_COUNTRY_MODS.with(|c| c.set(0));
        unsafe { modifier_set::merge_into(&mut dst, MergeSource::Other(src), false, false, |_, _, _| {}) };
        return;
    }

    unsafe { modifier_set::merge_selected_by_modifier(&mut dst, src, &UPKEEP_MODIFIERS) };
    PENDING_CHECK_COUNTRY_MODS.with(|c| c.set(if checked { country_mods } else { 0 }));
}

#[called_by_game]
unsafe extern "C" fn checked_upkeep_calc(regiment: usize, set: usize) -> i32 {
    type UpkeepFn = unsafe extern "C" fn(usize, usize, usize) -> i32;
    let upkeep: UpkeepFn = unsafe { std::mem::transmute(UPKEEP_FN_AT.load(Ordering::Acquire)) };
    let fast = unsafe { upkeep(regiment, set, 0) };
    let country_mods = PENDING_CHECK_COUNTRY_MODS.with(|c| c.replace(0));
    if country_mods != 0 && speed::checked(&SPEED_UP) {
        // Merge every non-upkeep country modifier into `set` and re-evaluate
        // `0xaebeb0` to verify that omitting them cannot change the answer.
        let src = unsafe { ModifierSetView::from_native(country_mods) };
        if !src.has_pairs() {
            return fast;
        }
        let mut dst = unsafe { LiveModifierSet::from_native(set) };
        unsafe { modifier_set::merge_excluding_by_modifier(&mut dst, src, &UPKEEP_MODIFIERS) };
        let game = unsafe { upkeep(regiment, set, 0) };
        speed::compared(&SPEED_UP, fast == game, || format!("regiment upkeep for {regiment:#x}: filtered {fast}, full merge {game}"));
    }
    fast
}

#[unsafe(naked)]
extern "C" fn filter_country_modifiers_stub() {
    std::arch::naked_asm!(
        // `call_rust!` saves game `rbp` at `[rbp]` and game `rsp` at `rbp + 8`,
        // so `local_108` at `[game_rsp + 0x60]` is `[rbp + 0x68]`.
        call_rust!(
            "lea rcx, [rbp + 0x68]",
            "lea rdx, [rax + 8]",
            call filter_country_modifiers
        ),
        "jmp qword ptr [rip + {done}]",
        filter_country_modifiers = sym filter_country_modifiers,
        done = sym UPKEEP_COUNTRY_MERGE_DONE_AT,
    );
}

#[unsafe(naked)]
extern "C" fn upkeep_calc_stub() {
    std::arch::naked_asm!(
        "cmp byte ptr [rip + {checked}], 0",
        "jne 2f",
        "xor r8d, r8d",
        "lea rdx, [rsp + 0x60]",
        "mov rcx, rbx",
        "call qword ptr [rip + {upkeep_fn}]",
        "jmp qword ptr [rip + {done}]",
        "2:",
        call_rust!(
            "mov rcx, rbx",
            "lea rdx, [rbp + 0x68]",
            call checked_upkeep_calc -> eax,
        ),
        "jmp qword ptr [rip + {done}]",
        checked = sym CHECKED_FLAG,
        upkeep_fn = sym UPKEEP_FN_AT,
        checked_upkeep_calc = sym checked_upkeep_calc,
        done = sym UPKEEP_CALC_DONE_AT,
    );
}

/// Checked, every regiment's upkeep is verified against a full country-modifier merge.
pub const SPEED_UP: SpeedUp = SpeedUp::new("regiment-upkeep", "frames", points, true);

fn points() -> Vec<Point> {
    vec![
        Point::jump(
            UPKEEP_COUNTRY_MERGE,
            "48 8d 50 08 48 8d 4c 24 60 e8 1b 5d b9 ff",
            "unit upkeep merges country modifiers into regiment modifier set",
            filter_country_modifiers_stub as *const () as usize,
            &MERGE_RESUME,
        ),
        Point::keep(UPKEEP_COUNTRY_MERGE_DONE, "48 8b 4b 40 48 85", "unit upkeep after country modifier merge"),
        Point::jump(
            UPKEEP_CALC_CALL,
            "45 33 c0 48 8d 54 24 60 48 8b cb e8 54 77 d9 ff",
            "unit upkeep calls regiment upkeep without tooltip",
            upkeep_calc_stub as *const () as usize,
            &CALC_RESUME,
        ),
        Point::keep(UPKEEP_CALC_DONE, "44 03 e0", "unit upkeep accumulates regiment upkeep"),
        Point::keep(REGIMENT_UPKEEP_FN, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56 41 57 48 8b", "regiment upkeep computation").recorded(&UPKEEP_FN_AT),
    ]
}

#[cfg(test)]
mod tests {
    extern "C" fn capture_args(local_set: usize, country_mods: usize) -> usize {
        local_set ^ country_mods.rotate_left(17)
    }

    #[unsafe(naked)]
    extern "C" fn stack_and_rax_probe(_game_rax: usize) -> usize {
        std::arch::naked_asm!(
            "sub rsp, 0x80",
            "mov rax, rcx",
            // Save expected `[game_rsp + 0x60]` in r10 before `call_rust!`.
            "lea r10, [rsp + 0x60]",
            call_rust!(
                "lea rcx, [rbp + 0x68]",
                "lea rdx, [rax + 8]",
                call capture_args -> rax,
            ),
            "lea r11, [rcx + 8]",
            "rol r11, 17",
            "xor r10, r11",
            "xor rax, r10",
            "add rsp, 0x80",
            "ret",
            capture_args = sym capture_args,
        );
    }

    #[test]
    fn stub_reads_game_rsp_plus_0x60_and_rax_plus_8_through_call_rust() {
        assert_eq!(stack_and_rax_probe(0x1234_5678_0000), 0);
    }
}
