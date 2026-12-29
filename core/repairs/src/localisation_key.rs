//! Rejects 32-bit FNV-1 false hash collisions in `0x14b34a0` (localisation
//! lookup): the game resolves keys solely by their 32-bit signed FNV-1 hash
//! (`0x16fb030`) without comparing the original key string. Callers across the
//! UI and scripts routinely pass already-localized text or arbitrary names to
//! `0x14b34a0` expecting misses to return the input unchanged (for instance
//! `0x1058c10` double-localizes `0x7a42e0`'s reform title). Under UTF-8 game
//! text, `"强力专制"` (the Chinese translation of `enforced_autocracy_reform`)
//! hashes to `0x33766eb6`, colliding with `"flavor_vij.EVTDESC9"` and
//! substituting an unrelated event description as the reform title.
//!
//! Every writer into the localisation arena (`0x16fa8d0`, `0x16faae0`,
//! `0x16fb940`) appends `key\0val\0` consecutively to `[LOCALISATION] + 0x20`.
//! Right after `0x14b34fe: call 0x16fb030` returns (`0x14b3503`), this repair
//! verifies that the bytes immediately preceding `rax` in the arena match the
//! requested key (`rdi`), taking the miss branch (`0x14b3672`) on mismatch so
//! the input string is returned unchanged.
//!
//! Scope limits: existence-only helpers (`0x16fd8c0`, `0x14b9130`) and direct
//! inline callers of `0x16fb030` remain hash-only; and if two distinct real
//! `.yml` keys collide on 32-bit FNV-1, `0x16fb030` still returns only the
//! first sorted entry in `collection + 0x20`, so looking up the second key now
//! misses (returning the raw key) rather than silently returning the first
//! key's text.
use eu4_harmony_core_native::game_string::{self, LOCALISATION, LOCALISATION_ARENA, LOCALISATION_ARENA_END};
use eu4_harmony_core_native::points::Point;

/// Inside `0x14b34a0` (`LOCALIZE_AT`), immediately after `0x14b34fe: call 0x16fb030`:
/// `mov rbx, rax; test rax, rax; je 0x14b3672`.
const LOOKUP_CHECK: usize = 0x14b3503;
/// Hit continuation inside `0x14b34a0` (`mov eax, 0x10010; call __chkstk`).
const LOOKUP_HIT: usize = 0x14b350f;
/// Miss continuation inside `0x14b34a0` (copies original key `rdi` into `rsi`).
const LOOKUP_MISS: usize = 0x14b3672;

pub(super) const REPAIR: super::Repair = super::Repair { points, ..super::Repair::NONE };

/// Verifies that a non-null `0x16fb030` value pointer `val` in `store`'s arena
/// was stored under `key`, returning `val` on match or `0` on mismatch.
#[inline]
unsafe fn verify_lookup_result(store: usize, val: usize, key: *const u8) -> usize {
    if val == 0 || store == 0 {
        return 0;
    }
    let arena_begin = *(store.wrapping_add(LOCALISATION_ARENA) as *const usize);
    let arena_end = *(store.wrapping_add(LOCALISATION_ARENA_END) as *const usize);
    if game_string::localisation_key_matches_cstr(arena_begin, arena_end, val, key) {
        val
    } else {
        0
    }
}

mid_hook! {
    /// Replaces `0x14b3503..0x14b350f` (`mov rbx, rax; test rax, rax; je 0x14b3672`).
    ///
    /// At `0x14b3503`, `rax` is `0x16fb030`'s result and `rdi` holds the
    /// requested C-string key (saved at `0x14b34cc`). `0x14b3672` expects
    /// `rax == 0` (used for zero-initializing `std::string` and scanning for
    /// NUL), while `0x14b350f` expects `rbx == val`.
    VERIFY_KEY(ctx) -> Found = LOOKUP_HIT, NotFound = LOOKUP_MISS => {
        if ctx.rax == 0 {
            ctx.rbx = 0;
            return Exit::NotFound;
        }
        let store = unsafe { *(eu4_harmony_core_native::hooked_memory().at(LOCALISATION) as *const usize) };
        let verified = unsafe { verify_lookup_result(store, ctx.rax, ctx.rdi as *const u8) };
        if verified != 0 {
            ctx.rbx = verified;
            Exit::Found
        } else {
            ctx.rax = 0;
            ctx.rbx = 0;
            Exit::NotFound
        }
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14b34ccusize, "48 8b fa 4c 8b da", "localisation lookup saves key pointer in rdi"),
        Point::mid_hook(LOOKUP_CHECK, "48 8b d8 48 85 c0 0f 84 63 01 00 00", "localisation lookup verifies matched key before returning value", &VERIFY_KEY),
        Point::keep(LOOKUP_HIT, "b8 10 00 01 00 e8 d7 02 58 00", "localisation lookup hit continuation"),
        Point::keep(LOOKUP_MISS, "48 89 06 49 c7 c0 ff ff ff ff 88 06 48 89 46 10", "localisation lookup miss continuation"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct FakeStore {
        _active: usize,
        _cols: [usize; 3],
        arena_begin: usize,
        arena_end: usize,
    }

    #[test]
    fn verify_lookup_result_accepts_exact_key_and_rejects_hash_collision() {
        let mut arena = Vec::new();
        arena.extend_from_slice(b"flavor_vij.EVTDESC9\0");
        let val_offset = arena.len();
        arena.extend_from_slice(b"The emperor Sri Krishna Deva Raya...\0");
        arena.extend_from_slice(b"INCOME_IN_TRADE\0");
        let trade_val_offset = arena.len();
        arena.extend_from_slice(b"We made \xa7Y$VAL$\xa7!\xa4 in trade.\0");

        let store = FakeStore { _active: 0, _cols: [0; 3], arena_begin: arena.as_ptr() as usize, arena_end: arena.as_ptr() as usize + arena.len() };
        let store_addr = &raw const store as usize;
        let val_ptr = store.arena_begin + val_offset;
        let trade_val_ptr = store.arena_begin + trade_val_offset;

        unsafe {
            assert_eq!(verify_lookup_result(store_addr, val_ptr, c"flavor_vij.EVTDESC9".as_ptr().cast()), val_ptr);
            assert_eq!(verify_lookup_result(store_addr, val_ptr, c"强力专制".as_ptr().cast()), 0);
            // `$`-bearing value collision (`"全屏模式"` -> 0xcac08589 == `INCOME_IN_TRADE`) is
            // rejected before the `$VAR$` substitution path runs.
            assert_eq!(verify_lookup_result(store_addr, trade_val_ptr, c"INCOME_IN_TRADE".as_ptr().cast()), trade_val_ptr);
            assert_eq!(verify_lookup_result(store_addr, trade_val_ptr, c"全屏模式".as_ptr().cast()), 0);
            assert_eq!(verify_lookup_result(store_addr, 0, c"flavor_vij.EVTDESC9".as_ptr().cast()), 0);
            assert_eq!(verify_lookup_result(0, val_ptr, c"flavor_vij.EVTDESC9".as_ptr().cast()), 0);
        }
    }
}
