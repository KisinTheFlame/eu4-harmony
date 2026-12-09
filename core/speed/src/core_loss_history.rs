//! Exact cache for the three province-history scans inside `CORELOSS`
//! (`0x302ee0`, `docs/game/day/monthly-update.md`).
//!
//! For every core in `country + 0x1378` owned by another country (neither a
//! subject nor at war), `0x302ee0` runs three history scans (`0x302ff2..0x303114`):
//! 1. Reverse scan of `prov + 0x88..+0x90` (owner history) for `last_owned_date`.
//! 2. Recursive walk of the province history tree `prov + 0x30` via `0x9fa230`
//!    for `last_lost_date` (stored at `[rbp - 0x7c]`).
//! 3. Reverse scan of `prov + 0xa0..+0xa8` (core history) for `last_core_date`
//!    (stored in `ebx`).
//!
//! By 1780, dead countries accumulate hundreds of unowned historical cores and
//! province history trees grow large, causing `0x302ee0` to spend ~8.60 ms/mo
//! on dead countries plus ~2.15 ms/mo on living countries (~10.75 ms/mo total)
//! re-computing the exact same `(last_lost_date, last_core_date)` pair every
//! month for decades before any core can expire.
//!
//! Because `0x302ff2..0x303114` depends solely on `(country_tag, prov)` and the
//! province's history containers (`+0x88..+0x90`, `+0xa0..+0xa8`, and the
//! `CHistory` list at `prov + 0x30` — whose live gameplay additions append to
//! the current date's tail node via `0x7e7cd0`, see `docs/game/program/loading.md`),
//! caching `(last_lost_date, last_core_date)` per `(country_idx, prov_id)` skips
//! all three history scans whenever the province's history has not changed —
//! while leaving all culture, modifier, truce, expiry-date, prestige,
//! notification, and core-removal logic at `0x303114+` untouched.
//!
//! Checked mode (`speed::checked`) runs the original history scans on cache
//! hits and verifies both `(last_lost_date, last_core_date)` outputs match
//! bit-for-bit.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::campaign::{
    countries::LIST as COUNTRIES_LIST,
    country::TAG as COUNTRY_TAG,
    globals::{COUNTRY_MANAGER, WORLD},
    province::{
        CORE_HISTORY as PROV_CORE_HIST_B, HISTORY_ENTRY_DATE as ENTRY_DATE_OFF, HISTORY_ENTRY_TAG as ENTRY_TAG_OFF, ID as PROVINCE_ID,
        OWNER_HISTORY as PROV_OWNER_HIST_B,
    },
    tag,
};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::{self as speed, SpeedUp};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct FastHash(u64);

impl Hasher for FastHash {
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0.rotate_left(5) ^ b as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.0 = (self.0.rotate_left(5) ^ (i as u32 as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    #[inline]
    fn write_i16(&mut self, i: i16) {
        self.0 = (self.0.rotate_left(5) ^ (i as u16 as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHash>>;

/// Start of the three history scans inside `0x302ee0` (24 bytes).
const HIST_SCAN_START: usize = 0x302ff2;
/// `cmp rcx, rdx; je 0x303071` immediately after `0x302ff2..0x30300a`.
const HIST_SCAN_FALLBACK: usize = 0x30300a;
/// End of the three history scans inside `0x302ee0` (14 bytes).
const HIST_SCAN_END: usize = 0x303114;
/// Immediately after `mov rax, [COUNTRY_MANAGER]; mov rdx, [rax+0x118]`.
const HIST_SCAN_AFTER_END: usize = 0x303122;

const MAX_CACHE_ENTRIES: usize = 65_536;

/// Offsets of province history containers (`CProvince`).
const PROV_OWNER_HIST_E: usize = PROV_OWNER_HIST_B + 8;
const PROV_CORE_HIST_E: usize = PROV_CORE_HIST_B + 8;
/// Embedded `CHistory` at `prov + 0x30`: list head `+0x20`, tail `+0x28`, count `+0x30`.
const PROV_TREE: usize = 0x30;
const TREE_NODE_CHILDREN_HEAD: usize = 0x20;
const TREE_NODE_CHILDREN_TAIL: usize = 0x28;
const TREE_NODE_CHILDREN_COUNT: usize = 0x30;
const PROV_TREE_HEAD: usize = PROV_TREE + TREE_NODE_CHILDREN_HEAD;
const PROV_TREE_TAIL: usize = PROV_TREE + TREE_NODE_CHILDREN_TAIL;
const PROV_TREE_COUNT: usize = PROV_TREE + TREE_NODE_CHILDREN_COUNT;

resume!(FALLBACK_RESUME: HIST_SCAN_FALLBACK_AT = HIST_SCAN_FALLBACK);
resume!(AFTER_END_RESUME: HIST_SCAN_AFTER_END_AT = HIST_SCAN_AFTER_END);
static COUNTRY_MANAGER_PTR_AT: AtomicUsize = AtomicUsize::new(0);

#[inline]
fn ensure_country_mgr_addr() {
    if COUNTRY_MANAGER_PTR_AT.load(Ordering::Relaxed) == 0 {
        let m = eu4_harmony_core_native::hooked_memory();
        COUNTRY_MANAGER_PTR_AT.store(m.at(COUNTRY_MANAGER), Ordering::Relaxed);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct VecTailSig {
    begin: usize,
    end: usize,
    last_ptr: usize,
    last_date: i32,
    last_tag: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ProvHistSig {
    owner_hist: VecTailSig,
    core_hist: VecTailSig,
    tree_head: usize,
    tree_tail: usize,
    tree_count: u32,
    tail_child_head: usize,
    tail_child_tail: usize,
    tail_child_count: u32,
}

#[derive(Clone, Copy)]
struct CachedDates {
    sig: ProvHistSig,
    last_lost_date: i32,
    last_core_date: i32,
}

#[derive(Clone, Copy)]
struct PendingStore {
    key: (i16, i32),
    sig: ProvHistSig,
    world_gen: u64,
    world_ptr: usize,
    /// When `checked` mode observed a cache hit, holds the cached values to
    /// compare against the game's scan results at `0x303114`.
    checked_expected: Option<(i32, i32)>,
}

#[derive(Default)]
struct CoreHistCache {
    world_gen: u64,
    world_ptr: usize,
    entries: FastMap<(i16, i32), CachedDates>,
    pending: Option<PendingStore>,
}

impl CoreHistCache {
    #[inline]
    fn sync(&mut self, world_gen: u64, world_ptr: usize) {
        if self.world_gen != world_gen || self.world_ptr != world_ptr {
            self.entries.clear();
            self.pending = None;
            self.world_gen = world_gen;
            self.world_ptr = world_ptr;
        }
    }
}

thread_local! {
    static CACHE: RefCell<CoreHistCache> = RefCell::new(CoreHistCache::default());
}

#[inline]
fn tag_idx(t: u64) -> i16 {
    (t >> tag::INDEX) as i16
}

#[inline]
unsafe fn read_vec_tail(begin_addr: usize, end_addr: usize) -> VecTailSig {
    let begin = unsafe { *(begin_addr as *const usize) };
    let end = unsafe { *(end_addr as *const usize) };
    if begin != 0 && end > begin {
        let last_ptr = unsafe { *((end - 8) as *const usize) };
        let (last_date, last_tag) = if last_ptr != 0 {
            (unsafe { *((last_ptr + ENTRY_DATE_OFF) as *const i32) }, unsafe { *((last_ptr + ENTRY_TAG_OFF) as *const u64) })
        } else {
            (0, 0)
        };
        VecTailSig { begin, end, last_ptr, last_date, last_tag }
    } else {
        VecTailSig { begin, end, last_ptr: 0, last_date: 0, last_tag: 0 }
    }
}

#[inline]
unsafe fn read_prov_hist_sig(prov: usize) -> ProvHistSig {
    let owner_hist = unsafe { read_vec_tail(prov + PROV_OWNER_HIST_B, prov + PROV_OWNER_HIST_E) };
    let core_hist = unsafe { read_vec_tail(prov + PROV_CORE_HIST_B, prov + PROV_CORE_HIST_E) };
    let tree_head = unsafe { *((prov + PROV_TREE_HEAD) as *const usize) };
    let tree_tail = unsafe { *((prov + PROV_TREE_TAIL) as *const usize) };
    let tree_count = unsafe { *((prov + PROV_TREE_COUNT) as *const u32) };
    let (tail_child_head, tail_child_tail, tail_child_count) = if tree_tail != 0 {
        let node = unsafe { *(tree_tail as *const usize) };
        if node != 0 {
            (unsafe { *((node + TREE_NODE_CHILDREN_HEAD) as *const usize) }, unsafe { *((node + TREE_NODE_CHILDREN_TAIL) as *const usize) }, unsafe {
                *((node + TREE_NODE_CHILDREN_COUNT) as *const u32)
            })
        } else {
            (0, 0, 0)
        }
    } else {
        (0, 0, 0)
    };
    ProvHistSig { owner_hist, core_hist, tree_head, tree_tail, tree_count, tail_child_head, tail_child_tail, tail_child_count }
}

/// Called at `0x302ff2` before the three history scans.
/// Returns `(1 << 32) | (last_core_date as u32)` on an unchecked cache hit
/// (writing `last_lost_date` into `*out_lost`), or `0` to let the game run its
/// own scans and record the result at `0x303114`.
#[called_by_game]
unsafe extern "C" fn lookup_core_history(country: usize, prov: usize, out_lost: *mut i32) -> u64 {
    ensure_country_mgr_addr();
    if country == 0 || prov == 0 {
        CACHE.with(|c| c.borrow_mut().pending = None);
        return 0;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let world = unsafe { *(m.at(WORLD) as *const usize) };
    if world == 0 {
        CACHE.with(|c| c.borrow_mut().pending = None);
        return 0;
    }
    let cidx = tag_idx(unsafe { *((country + COUNTRY_TAG) as *const u64) });
    let prov_id = unsafe { *((prov + PROVINCE_ID) as *const i32) };
    let key = (cidx, prov_id);
    let sig = unsafe { read_prov_hist_sig(prov) };
    let world_gen = super::world_generation();
    let checked = speed::checked(&SPEED_UP);

    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        cache.sync(world_gen, world);
        if let Some(hit) = cache.entries.get(&key).copied().filter(|e| e.sig == sig) {
            if !checked {
                cache.pending = None;
                unsafe {
                    *out_lost = hit.last_lost_date;
                }
                return (1u64 << 32) | (hit.last_core_date as u32 as u64);
            }
            cache.pending = Some(PendingStore { key, sig, world_gen, world_ptr: world, checked_expected: Some((hit.last_lost_date, hit.last_core_date)) });
            return 0;
        }
        cache.pending = Some(PendingStore { key, sig, world_gen, world_ptr: world, checked_expected: None });
        0
    })
}

/// Called at `0x303114` after the game finishes the three history scans.
#[called_by_game]
unsafe extern "C" fn record_core_history(last_lost_date: i32, last_core_date: i32) {
    ensure_country_mgr_addr();
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        let Some(p) = cache.pending.take() else {
            return;
        };
        if let Some((exp_lost, exp_core)) = p.checked_expected {
            speed::compared(&SPEED_UP, exp_lost == last_lost_date && exp_core == last_core_date, || {
                format!("core-loss-history country={} prov={}: cached=({exp_lost}, {exp_core}), game=({last_lost_date}, {last_core_date})", p.key.0, p.key.1)
            });
        }
        cache.sync(p.world_gen, p.world_ptr);
        if cache.entries.len() >= MAX_CACHE_ENTRIES {
            cache.entries.clear();
        }
        cache.entries.insert(p.key, CachedDates { sig: p.sig, last_lost_date, last_core_date });
    });
}

#[unsafe(naked)]
extern "C" fn hist_scan_start_stub() {
    std::arch::naked_asm!(
        // Game state at `0x302ff2`: `r12 = country`, `r13 = prov`, `r10 = [r12 + 0x20]`.
        // Note: `call_rust!` stores game `rbp` at `[rbp]`, so `[game_rbp - 0x7c]` is
        // passed by loading `rax = [rbp]` and computing `lea r8, [rax - 0x7c]`.
        // On cache hit, `lookup_core_history` writes `last_lost_date` to `[game_rbp - 0x7c]`
        // and returns `(1 << 32) | (last_core_date as u32)` in `rax` (`0` on miss).
        call_rust!(
            "mov rcx, r12",
            "mov rdx, r13",
            "mov rax, [rbp]",
            "lea r8, [rax - 0x7c]",
            call lookup_core_history -> rax,
        ),
        "test rax, rax",
        "jne 2f",
        // Cache miss (or checked mode): execute original `0x302ff2..0x30300a` and continue.
        "mov dword ptr [rbp + 0x1a0], 0x29c77f8",
        "mov r10, [r12 + {tag_off}]",
        "mov rcx, [r13 + {owner_hist_e}]",
        "mov rdx, [r13 + {owner_hist_b}]",
        "jmp qword ptr [rip + {fallback}]",
        // Cache hit: `[rbp - 0x7c]` holds `last_lost_date`, `eax` holds `last_core_date`.
        // Execute `0x303114..0x303122` (`mov rax, [COUNTRY_MANAGER]; mov rdx, [rax+0x118]`)
        // and jump straight to `0x303122` (bypassing `hist_scan_end_stub`).
        "2:",
        "mov ebx, eax",
        "mov r10, [r12 + {tag_off}]",
        "mov rax, qword ptr [rip + {country_mgr_addr}]",
        "mov rax, [rax]",
        "mov rdx, [rax + {countries_list}]",
        "jmp qword ptr [rip + {after_end}]",
        owner_hist_e = const PROV_OWNER_HIST_E,
        owner_hist_b = const PROV_OWNER_HIST_B,
        tag_off = const COUNTRY_TAG,
        countries_list = const COUNTRIES_LIST,
        lookup_core_history = sym lookup_core_history,
        fallback = sym HIST_SCAN_FALLBACK_AT,
        country_mgr_addr = sym COUNTRY_MANAGER_PTR_AT,
        after_end = sym HIST_SCAN_AFTER_END_AT,
    );
}

#[unsafe(naked)]
extern "C" fn hist_scan_end_stub() {
    std::arch::naked_asm!(
        // At `0x303114`, `[rbp - 0x7c]` holds `last_lost_date` and `ebx` holds `last_core_date`.
        call_rust!(
            "mov rax, [rbp]",
            "mov ecx, [rax - 0x7c]",
            "mov edx, ebx",
            call record_core_history
        ),
        "mov r10, [r12 + {tag_off}]",
        "mov rax, qword ptr [rip + {country_mgr_addr}]",
        "mov rax, [rax]",
        "mov rdx, [rax + {countries_list}]",
        "jmp qword ptr [rip + {after_end}]",
        tag_off = const COUNTRY_TAG,
        countries_list = const COUNTRIES_LIST,
        record_core_history = sym record_core_history,
        country_mgr_addr = sym COUNTRY_MANAGER_PTR_AT,
        after_end = sym HIST_SCAN_AFTER_END_AT,
    );
}

/// Checked, every core-loss history cache hit still executes the game's three
/// history scans and verifies both output dates match bit-for-bit.
pub const SPEED_UP: SpeedUp = SpeedUp::new("core-loss-history", "frames", points, true);

fn points() -> Vec<Point> {
    vec![
        Point::jump(
            HIST_SCAN_START,
            "c7 85 a0 01 00 00 f8 77 9c 02 49 8b 8d 90 00 00 00 49 8b 95 88 00 00 00",
            "core loss province owner history scan start",
            hist_scan_start_stub as *const () as usize,
            &FALLBACK_RESUME,
        )
        .uses(&[PROV_OWNER_HIST_E, PROV_OWNER_HIST_B]),
        Point::keep(HIST_SCAN_FALLBACK, "48 3b ca 74 62 4d 8b c2 49 c1 e8 20", "core loss owner history loop compare"),
        Point::keep(
            0x303090,
            "4d 8d 45 30 48 8d 55 84 49 8b cd e8 90 71 6f 00 bb f8 77 9c 02",
            "core loss province history tree offset, last_lost_date stack slot, and ebx init",
        )
        .uses(&[PROV_TREE]),
        Point::keep(0x3030aa, "49 8b 8d a8 00 00 00 49 8b 95 a0 00 00 00", "core loss core history vector bounds").uses(&[PROV_CORE_HIST_E, PROV_CORE_HIST_B]),
        Point::keep(0x9fa27b, "48 89 5c 24 68 49 8b 58 20", "province history tree child list head").uses(&[TREE_NODE_CHILDREN_HEAD]),
        Point::jump(
            HIST_SCAN_END,
            "48 8b 05 b5 a7 03 02 48 8b 90 18 01 00 00",
            "core loss after history scans loads country manager",
            hist_scan_end_stub as *const () as usize,
            &AFTER_END_RESUME,
        )
        .uses(&[COUNTRY_MANAGER, COUNTRIES_LIST]),
        Point::keep(HIST_SCAN_AFTER_END, "49 8b 85 68 04 00 00 48 c1 e8 20 48 0f bf c0", "core loss owner lookup after history scans"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_hist_cache_invalidates_on_world_generation() {
        let mut cache = CoreHistCache::default();
        let sig = ProvHistSig {
            owner_hist: VecTailSig { begin: 1, end: 9, last_ptr: 2, last_date: 100, last_tag: 3 },
            core_hist: VecTailSig { begin: 0, end: 0, last_ptr: 0, last_date: 0, last_tag: 0 },
            tree_head: 10,
            tree_tail: 20,
            tree_count: 2,
            tail_child_head: 30,
            tail_child_tail: 40,
            tail_child_count: 1,
        };
        cache.sync(1, 0x1000);
        cache.entries.insert((5, 183), CachedDates { sig, last_lost_date: 50_000_000, last_core_date: 49_000_000 });
        assert_eq!(cache.entries.len(), 1);
        cache.sync(2, 0x1000);
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn read_prov_hist_sig_detects_tail_entry_and_child_list_changes() {
        let mut entry = [0u64; 16];
        let entry_base = entry.as_mut_ptr() as usize;
        unsafe {
            *((entry_base + ENTRY_DATE_OFF) as *mut i32) = 50_000_000;
            *((entry_base + ENTRY_TAG_OFF) as *mut u64) = 0x0100_0005_4652_4100;
        }
        let owner_vec = [entry_base];
        let mut tail_node = [0u64; 8];
        let tail_node_base = tail_node.as_mut_ptr() as usize;
        unsafe {
            *((tail_node_base + TREE_NODE_CHILDREN_HEAD) as *mut usize) = 0xaaa0;
            *((tail_node_base + TREE_NODE_CHILDREN_TAIL) as *mut usize) = 0xbbb0;
            *((tail_node_base + TREE_NODE_CHILDREN_COUNT) as *mut u32) = 2;
        }
        let tail_list_link = [tail_node_base];

        let mut prov = [0u64; 32];
        let prov_base = prov.as_mut_ptr() as usize;
        unsafe {
            *((prov_base + PROV_OWNER_HIST_B) as *mut usize) = owner_vec.as_ptr() as usize;
            *((prov_base + PROV_OWNER_HIST_E) as *mut usize) = owner_vec.as_ptr().add(1) as usize;
            *((prov_base + PROV_TREE_HEAD) as *mut usize) = tail_list_link.as_ptr() as usize;
            *((prov_base + PROV_TREE_TAIL) as *mut usize) = tail_list_link.as_ptr() as usize;
            *((prov_base + PROV_TREE_COUNT) as *mut u32) = 1;
        }

        let s1 = unsafe { read_prov_hist_sig(prov_base) };
        assert_eq!(s1.owner_hist.last_date, 50_000_000);
        assert_eq!(s1.tail_child_count, 2);

        unsafe { *((tail_node_base + TREE_NODE_CHILDREN_COUNT) as *mut u32) = 3 };
        let s2 = unsafe { read_prov_hist_sig(prov_base) };
        assert_ne!(s1, s2);
    }
}
