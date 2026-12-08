//! Null ruler-personality pointers in `CMonarch`'s personality vector
//! (`+0x80..+0x88`): `CMonarch::AddPersonality` (`0xa4f890`) intentionally
//! pushes `nullptr` ("null/random personality") for unselected random
//! personality slots in the Nation Designer (and when `GetRandomPersonality`
//! `0xa4f9f0` finds no eligible trait). The Nation Designer's own icon,
//! tooltip, and validator (`0x1279d90`, `0x127a550`, `0xa502e0`) check for
//! null entries, but the monarch tooltip builder `0xa4c2f0` (called from the
//! lobby country panel `0x1123b50` when hovering over a custom nation's ruler,
//! and from court/diplomacy views) dereferences them unconditionally: at
//! `0xa4d499` it loads `rsi = [r13]` and immediately reads `[rsi]` at
//! `0xa4d49d`, crashing with an access violation reading `0x0`.
//!
//! Skipping null entries to `0xa4d5d8` advances the personality loop cleanly.
//! In-game court readers (`0xed26c0`, `0xed0400`, `0xecfd20`) and save writing
//! (`0xa4a750`) only run after Nation Designer finalization (`0x4684f0`)
//! resolves random slots; they are documented in docs/game/countries/names.md.
use eu4_harmony_core_native::points::Point;

/// Monarch tooltip (`0xa4c2f0`): loads `rsi = [r13]`, then dereferences `[rsi]`.
const TOOLTIP_LOAD: usize = 0xa4d499;
/// Monarch tooltip: `call qword ptr [rax + 0x40]` after loading vtable and `rcx`.
const TOOLTIP_NAME_CALL: usize = 0xa4d4a3;
/// Monarch tooltip: loop increment (`add r13, 8; mov rax, [rbp+0x310]; jmp 0xa4d490`).
const TOOLTIP_NEXT: usize = 0xa4d5d8;

/// The repair as the world reset sees it ([`super::REPAIRS`]): it counts
/// nothing.
pub(super) const REPAIR: super::Repair = super::Repair { points, ..super::Repair::NONE };

resume!(TOOLTIP_RESUME: TOOLTIP_NAME_AT = TOOLTIP_NAME_CALL, TOOLTIP_NEXT_AT = TOOLTIP_NEXT);

/// Replaces `0xa4d499..0xa4d4a3` in `0xa4c2f0`:
/// `mov rsi, [r13]; mov rax, [rsi]; mov rcx, rsi`.
///
/// When `*r13 == 0`, jumps to [`TOOLTIP_NEXT`] (`0xa4d5d8`), where `rax`,
/// `rcx`, and `rsi` are dead and `r13` advances to the next entry.
#[unsafe(naked)]
extern "C" fn tooltip_guard_stub() {
    std::arch::naked_asm!(
        "mov rsi, [r13]",
        "test rsi, rsi",
        "jz 2f",
        "mov rax, [rsi]",
        "mov rcx, rsi",
        "jmp qword ptr [rip + {present}]",
        "2:",
        "jmp qword ptr [rip + {skip}]",
        present = sym TOOLTIP_NAME_AT,
        skip = sym TOOLTIP_NEXT_AT,
    );
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            0xa4d47busize,
            "4c 8b ab 80 00 00 00 48 8b 83 88 00 00 00 48 89 85 10 03 00 00 4c 3b e8 0f 84 4f 01 00 00",
            "monarch tooltip personality loop header",
        ),
        Point::jump(
            TOOLTIP_LOAD,
            "49 8b 75 00 48 8b 06 48 8b ce",
            "monarch tooltip loads personality pointer",
            tooltip_guard_stub as *const () as usize,
            &TOOLTIP_RESUME,
        ),
        Point::keep(TOOLTIP_NAME_CALL, "ff 50 40 48 8b d8", "monarch tooltip reads personality name"),
        Point::keep(TOOLTIP_NEXT, "49 83 c5 08 48 8b 85 10 03 00 00 e9 a8 fe ff ff", "monarch tooltip advances personality loop"),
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
    extern "C" fn run_tooltip_stub(slot_ptr: *const usize) -> usize {
        std::arch::naked_asm!(
            "push r13",
            "push rsi",
            "lea r9, [rip + 2f]",
            "mov [rip + {present}], r9",
            "lea r9, [rip + 3f]",
            "mov [rip + {skip}], r9",
            "mov r13, rcx",
            "jmp {stub}",
            "2:",
            // Present path: verify rcx == rsi and return the loaded vtable pointer (rax).
            "cmp rcx, rsi",
            "je 4f",
            "mov rax, 0xbad",
            "jmp 4f",
            "3:",
            // Null path: return 0.
            "xor eax, eax",
            "4:",
            "pop rsi",
            "pop r13",
            "ret",
            present = sym TOOLTIP_NAME_AT,
            skip = sym TOOLTIP_NEXT_AT,
            stub = sym tooltip_guard_stub,
        );
    }

    #[cfg(not(miri))]
    #[test]
    fn guard_skips_null_personalities_and_forwards_present_ones() {
        let fake_vtable = 0x1234_5678usize;
        let fake_personality = &raw const fake_vtable as usize;
        let entries = [0usize, fake_personality];

        assert_eq!(run_tooltip_stub(entries.as_ptr()), 0);
        assert_eq!(run_tooltip_stub(unsafe { entries.as_ptr().add(1) }), fake_vtable);

        TOOLTIP_NAME_AT.store(0, Ordering::Release);
        TOOLTIP_NEXT_AT.store(0, Ordering::Release);
    }
}
