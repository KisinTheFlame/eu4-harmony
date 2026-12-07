//! Fast computation of per-country province-relation flags inside
//! `CCountry::RefreshKnowledge` (`0x93fe30`, `docs/game/countries/country-knowledge.md`).
//!
//! Inside `0x93fe30`, the outer loop visits every other living country `B`, and
//! the inner loop (`0x941dc7..0x941fd7`) walks every province owned by `B`
//! (all ~3,500+ inhabited provinces on Earth per call!) to compute four boolean
//! flags stored in `A.relations[B]+0x45`:
//! - bit `0x10`: `B` owns a province in `A`'s primary culture group;
//! - bit `0x08`: `B` owns a province where `A` has a core (`p+0x490..+0x498`);
//! - bit `0x04`: `B` owns a province where `A` has a claim (`p+0x4c0`);
//! - bit `0x40`: `overlord(B) != A` and `B` owns a province separated/overseas
//!   from both capitals (`0x9fabe0`, or `B` has `tag::KIND == 1`) that either
//!   lies in `A`'s Treaty of Tordesillas colonial region or borders `A` / a
//!   `0x121`-subject of `A` (`0xa1d330`).
//!
//! In vanilla, `0x3d7c00` (overlord), `0x9fabe0` (twice), and `0xa1d330`
//! (neighbor walk) execute on every province of every country on every
//! `RefreshKnowledge` call (even when recruiting one regiment).
//!
//! Precomputing one small per-call index once per `RefreshKnowledge(A)`:
//! - `border_candidates`: walking only the neighbors of provinces owned by `A`
//!   and `A`'s `0x121`-subjects (discovered from the full country table
//!   `COUNTRY_MANAGER+0x118`, matching `0xa1d330` even before
//!   `BuildActiveCountries` runs) so `0x3d7c00`, `0x9fabe0`, and `0xa1d330`
//!   run only on actual border countries and provinces.
//!
//! Culture group, core (`p+0x490..+0x498`, read directly from the authoritative
//! province core vector so transient `ChangeTags` states match bit for bit),
//! claim, and Catholic Tordesillas checks run in a tight single pass with early
//! exit, eliminating ~98% of `0xa1d330` / `0x9fabe0` / `0x3d7c00` calls.
//!
//! Checked mode (`speed::checked`) compares all four flags for every `(A, B)`
//! pair against the game's original per-province logic.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::campaign::{
    adjacency::{KIND as ADJ_KIND, SIZE as ADJ_STRIDE},
    countries,
    country::{
        CAPITAL as COUNTRY_CAPITAL, OVERLORD as COUNTRY_OVERLORD, OWNED as COUNTRY_OWNED_DATA, OWNED_COUNT as COUNTRY_OWNED_COUNT,
        PRIMARY_CULTURE as COUNTRY_PRIMARY_CULTURE, RELATIONS as COUNTRY_RELATIONS, RELATION_SIZE as COUNTRY_RELATION_STRIDE,
        STATE_RELIGION as COUNTRY_RELIGION, TAG as COUNTRY_TAG,
    },
    country_diplomacy::{SUBJECTS as DIPLO_SUBJECTS, SUBJECT_COUNT as DIPLO_SUBJECT_COUNT},
    functions::{IS_SEPARATED as PROVINCE_OVERSEAS_FN, PAPACY_CURIA},
    geometry::ADJACENT as GEOM_ADJ_BEGIN,
    globals::{COUNTRY_MANAGER, WORLD},
    province::{
        CLAIMS as PROVINCE_CLAIMS_HEAD, CORES as PROVINCE_CORES_BEGIN, CULTURE as PROVINCE_CULTURE, GEOMETRY as PROVINCE_GEOM, OWNER as PROVINCE_OWNER,
        SIZE as PROVINCE_SIZE,
    },
    religion::PAPACY as RELIGION_PAPACY,
    tag,
    world::{COUNTRIES_COUNT as WORLD_COUNTRIES_COUNT, PROVINCES as WORLD_PROVINCES},
};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::{self as speed, SpeedUp};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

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
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    #[inline]
    fn write_i16(&mut self, i: i16) {
        self.0 = (self.0 ^ (i as u16 as u64)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<FastHash>>;

const OUTER_LOOP_ENTRY: usize = 0x94145f;
const OUTER_LOOP_ENTRY_DONE: usize = 0x94146e;
const LOOP_START: usize = 0x941dc7;
const LOOP_DONE: usize = 0x941fd7;

const OVERLORD_TAG_FN: usize = 0x3d7c00;
const PROVINCE_BORDERS_TAG_FN: usize = 0xa1d330;

const CULTURE_GROUP: usize = 0x88;
const COUNTRY_IS_SUBJECT: usize = COUNTRY_OVERLORD + 7;
const COUNTRY_RELATIONS_END: usize = COUNTRY_RELATIONS + 8;
const SUBJECT_TYPE_EXTENDS_BORDER: usize = 0x121;
const WORLD_PROVINCES_END: usize = WORLD_PROVINCES + 8;

const GEOM_ADJ_END: usize = GEOM_ADJ_BEGIN + 8;
const PROVINCE_CORES_END: usize = PROVINCE_CORES_BEGIN + 8;
const PROVINCE_COLONIAL_REGION: usize = 0x8a0;
const CURIA_TORDESILLAS_ARRAY: usize = 0x78;

const FLAG_SAME_CULTURE_GROUP: u32 = 1 << 0;
const FLAG_HAS_CORE: u32 = 1 << 1;
const FLAG_HAS_BORDER: u32 = 1 << 2;
const FLAG_HAS_CLAIM: u32 = 1 << 3;

#[derive(Default)]
struct RefreshContext {
    active_country: usize,
    a_tag: u64,
    a_idx: i16,
    a_culture_group: usize,
    a_capital: usize,
    papacy: usize,
    curia_tordesillas: usize,
    provinces_base: usize,
    province_count: usize,
    border_candidates: FastMap<i16, Vec<usize>>,
    dirty_owners: Vec<i16>,
}

#[derive(Default)]
struct RefreshStack {
    ctx: RefreshContext,
}

thread_local! {
    static STATE: RefCell<RefreshStack> = RefCell::new(RefreshStack::default());
}

#[inline]
fn tag_idx(t: u64) -> i16 {
    (t >> tag::INDEX) as i16
}

#[inline]
fn tag_valid(t: u64) -> bool {
    ((t >> tag::VALID) as u8) != 0
}

/// Checks whether subject `subject` has a subject-type flag `+0x121 != 0` with
/// its overlord (`0xa1d330` logic).
unsafe fn subject_extends_border(subject: usize) -> bool {
    if unsafe { *((subject + COUNTRY_IS_SUBJECT) as *const u8) } == 0 {
        return false;
    }
    let overlord_idx = tag_idx(unsafe { *((subject + COUNTRY_OVERLORD) as *const u64) });
    if overlord_idx < 0 {
        return false;
    }
    let rel_base = unsafe { *((subject + COUNTRY_RELATIONS) as *const usize) };
    let rel_end = unsafe { *((subject + COUNTRY_RELATIONS_END) as *const usize) };
    let rel_count = rel_end.saturating_sub(rel_base) / COUNTRY_RELATION_STRIDE;
    if rel_base == 0 || (overlord_idx as usize) >= rel_count {
        return false;
    }
    let rel = rel_base + (overlord_idx as usize) * COUNTRY_RELATION_STRIDE;
    let diplo_obj = unsafe { *(rel as *const usize) };
    if diplo_obj == 0 {
        return false;
    }
    let target_kind = tag_idx(unsafe { *((rel + 0x10) as *const u64) }) as i32;
    let pairs_ptr = unsafe { *((diplo_obj + DIPLO_SUBJECTS) as *const *const i32) };
    let pairs_count = unsafe { *((diplo_obj + DIPLO_SUBJECT_COUNT) as *const i32) };
    if pairs_ptr.is_null() || pairs_count <= 0 {
        return false;
    }
    for i in 0..(pairs_count as usize) {
        let entry = unsafe { pairs_ptr.add(i * 4) };
        if unsafe { *entry } == target_kind {
            let obj = unsafe { *((entry as usize + 8) as *const usize) };
            if obj != 0 {
                let stype = unsafe { *((obj + 0x40) as *const usize) };
                return stype != 0 && unsafe { *((stype + SUBJECT_TYPE_EXTENDS_BORDER) as *const u8) } != 0;
            }
            return false;
        }
    }
    false
}

#[inline]
unsafe fn province_has_core_of(prov: usize, country_idx: i16) -> bool {
    let mut cur = unsafe { *((prov + PROVINCE_CORES_BEGIN) as *const *const u64) };
    let end = unsafe { *((prov + PROVINCE_CORES_END) as *const *const u64) };
    while cur != end {
        if tag_idx(unsafe { *cur }) == country_idx {
            return true;
        }
        cur = unsafe { cur.add(1) };
    }
    false
}

#[inline]
unsafe fn province_has_claim_of(prov: usize, country_idx: i16) -> bool {
    let mut node = unsafe { *((prov + PROVINCE_CLAIMS_HEAD) as *const usize) };
    while node != 0 {
        if tag_idx(unsafe { *(node as *const u64) }) == country_idx {
            return true;
        }
        node = unsafe { *((node + 0x10) as *const usize) };
    }
    false
}

unsafe fn init_header(m: &eu4_harmony_core_native::memory::Memory, ctx: &mut RefreshContext, country_a: usize, world: usize) {
    ctx.active_country = country_a;
    ctx.a_tag = unsafe { *((country_a + COUNTRY_TAG) as *const u64) };
    ctx.a_idx = tag_idx(ctx.a_tag);
    let primary_culture = unsafe { *((country_a + COUNTRY_PRIMARY_CULTURE) as *const usize) };
    ctx.a_culture_group = if primary_culture != 0 { unsafe { *((primary_culture + CULTURE_GROUP) as *const usize) } } else { 0 };
    ctx.a_capital = unsafe { *((country_a + COUNTRY_CAPITAL) as *const usize) };
    let religion = unsafe { *((country_a + COUNTRY_RELIGION) as *const usize) };
    ctx.papacy = if religion != 0 { unsafe { *((religion + RELIGION_PAPACY) as *const usize) } } else { 0 };
    ctx.curia_tordesillas = if ctx.papacy != 0 {
        type CuriaFn = unsafe extern "C" fn(usize) -> usize;
        let get_curia: CuriaFn = unsafe { std::mem::transmute(m.at(PAPACY_CURIA.rva())) };
        let curia = unsafe { get_curia(ctx.papacy) };
        if curia != 0 {
            unsafe { *((curia + CURIA_TORDESILLAS_ARRAY) as *const usize) }
        } else {
            0
        }
    } else {
        0
    };
    let provinces_base = unsafe { *((world + WORLD_PROVINCES) as *const usize) };
    let provinces_end = unsafe { *((world + WORLD_PROVINCES_END) as *const usize) };
    ctx.provinces_base = provinces_base;
    ctx.province_count = if provinces_base != 0 { provinces_end.saturating_sub(provinces_base) / PROVINCE_SIZE } else { 0 };
}

unsafe fn prepare_context(m: &eu4_harmony_core_native::memory::Memory, ctx: &mut RefreshContext, country_a: usize, world: usize) {
    unsafe { init_header(m, ctx, country_a, world) };
    for owner in ctx.dirty_owners.drain(..) {
        if let Some(v) = ctx.border_candidates.get_mut(&owner) {
            v.clear();
        }
    }
    // Tag index 0 (`REB` / `---`) is shared by every uncolonized, wasteland,
    // and sea province, which are not listed in `COUNTRY_OWNED_DATA`. Fall back
    // to the exact per-province scan for `a_idx == 0`.
    if ctx.a_idx == 0 {
        return;
    }

    // Collect every foreign province adjacent to A or a `0x121`-subject of A.
    // Scan the full country table (`COUNTRY_MANAGER + 0x118`, matching `0xa1d330`)
    // rather than `world + 0x1d08` (active countries), because history setup
    // (`0x75f110`) and cede-province effects (`0x62fbc0`) invoke
    // `RefreshKnowledge` before rebuilding the active-country cache.
    let mut sources = Vec::with_capacity(8);
    sources.push(country_a);

    let country_mgr = unsafe { *(m.at(COUNTRY_MANAGER) as *const usize) };
    if let Some((countries_data, countries_count)) = unsafe { countries::list_and_count(country_mgr) } {
        let countries_data = countries_data as *const usize;
        for i in 0..countries_count {
            let c = unsafe { *countries_data.add(i) };
            if c == 0 || c == country_a {
                continue;
            }
            if unsafe { *((c + COUNTRY_IS_SUBJECT) as *const u8) } != 0
                && tag_idx(unsafe { *((c + COUNTRY_OVERLORD) as *const u64) }) == ctx.a_idx
                && unsafe { subject_extends_border(c) }
            {
                sources.push(c);
            }
        }
    }

    for src in sources {
        let owned_ptr = unsafe { *((src + COUNTRY_OWNED_DATA) as *const *const i32) };
        let owned_count = unsafe { *((src + COUNTRY_OWNED_COUNT) as *const i32) };
        if owned_ptr.is_null() || owned_count <= 0 {
            continue;
        }
        for i in 0..(owned_count as usize) {
            let q_id = unsafe { *owned_ptr.add(i) };
            if q_id < 0 || (q_id as usize) >= ctx.province_count {
                continue;
            }
            let q = ctx.provinces_base + (q_id as usize) * PROVINCE_SIZE;
            let geom = unsafe { *((q + PROVINCE_GEOM) as *const usize) };
            if geom == 0 {
                continue;
            }
            let adj_begin = unsafe { *((geom + GEOM_ADJ_BEGIN) as *const usize) };
            let adj_end = unsafe { *((geom + GEOM_ADJ_END) as *const usize) };
            let mut cur = adj_begin;
            while cur + ADJ_STRIDE <= adj_end {
                let adj_type = unsafe { *((cur + ADJ_KIND) as *const i32) };
                if adj_type != 3 {
                    let nbr_id = unsafe { *(cur as *const i32) };
                    if nbr_id >= 0 && (nbr_id as usize) < ctx.province_count {
                        let p = ctx.provinces_base + (nbr_id as usize) * PROVINCE_SIZE;
                        let owner_tag = unsafe { *((p + PROVINCE_OWNER) as *const u64) };
                        // Skip uncolonized/wasteland/sea provinces (`tag::VALID == 0`), whose
                        // `tag_idx == 0` would otherwise pollute `border_candidates[0]` and
                        // falsely trigger `has_border` when `country_b` is `REB` (`b_idx == 0`).
                        if tag_valid(owner_tag) {
                            let owner_idx = tag_idx(owner_tag);
                            if owner_idx != ctx.a_idx {
                                let list = ctx.border_candidates.entry(owner_idx).or_default();
                                if list.is_empty() {
                                    ctx.dirty_owners.push(owner_idx);
                                }
                                if !list.contains(&p) {
                                    list.push(p);
                                }
                            }
                        }
                    }
                }
                cur += ADJ_STRIDE;
            }
        }
    }
}

#[inline]
unsafe fn overlord_matches(m: &eu4_harmony_core_native::memory::Memory, country_b: usize, a_idx: i16) -> bool {
    type OverlordFn = unsafe extern "C" fn(usize, *mut u64, u8) -> *mut u64;
    let f: OverlordFn = unsafe { std::mem::transmute(m.at(OVERLORD_TAG_FN)) };
    let mut tmp = [0u64; 4];
    let res = unsafe { f(country_b, tmp.as_mut_ptr(), 1) };
    tag_idx(unsafe { *res }) == a_idx
}

#[inline]
unsafe fn province_overseas(m: &eu4_harmony_core_native::memory::Memory, prov: usize, capital: usize) -> bool {
    type OverseasFn = unsafe extern "C" fn(usize, usize, u8) -> u8;
    let f: OverseasFn = unsafe { std::mem::transmute(m.at(PROVINCE_OVERSEAS_FN.rva())) };
    let val = unsafe { f(prov, capital, 1) };
    val != 0
}

#[inline]
unsafe fn province_borders_tag(m: &eu4_harmony_core_native::memory::Memory, prov: usize, a_tag: u64) -> bool {
    type BordersFn = unsafe extern "C" fn(usize, u64) -> u8;
    let f: BordersFn = unsafe { std::mem::transmute(m.at(PROVINCE_BORDERS_TAG_FN)) };
    let val = unsafe { f(prov, a_tag) };
    val != 0
}

#[inline]
unsafe fn province_is_tordesillas_of(ctx: &RefreshContext, prov: usize) -> bool {
    if ctx.curia_tordesillas == 0 {
        return false;
    }
    let col = unsafe { *((prov + PROVINCE_COLONIAL_REGION) as *const usize) };
    if col == 0 {
        return false;
    }
    let inner = unsafe { *((col + 0x10) as *const usize) };
    if inner == 0 {
        return false;
    }
    let region_idx = unsafe { *((inner + 0x10) as *const u32) } as usize;
    let holder_tag = unsafe { *((ctx.curia_tordesillas + region_idx * 8) as *const u64) };
    tag_idx(holder_tag) == ctx.a_idx
}

/// Reference implementation matching the game's original `0x941dc7..0x941fd7`
/// loop bit for bit, used in `checked` mode and as a re-entrancy fallback.
unsafe fn eval_native_flags(m: &eu4_harmony_core_native::memory::Memory, ctx: &RefreshContext, country_b: usize) -> u32 {
    let owned_ptr = unsafe { *((country_b + COUNTRY_OWNED_DATA) as *const *const i32) };
    let owned_count = unsafe { *((country_b + COUNTRY_OWNED_COUNT) as *const i32) };
    if owned_ptr.is_null() || owned_count <= 0 {
        return 0;
    }
    let b_tag = unsafe { *((country_b + COUNTRY_TAG) as *const u64) };
    let b_kind = (b_tag >> tag::KIND) as u8;
    let b_capital = unsafe { *((country_b + COUNTRY_CAPITAL) as *const usize) };

    let mut same_cg = false;
    let mut has_core = false;
    let mut has_claim = false;
    let mut has_border = false;

    for i in 0..(owned_count as usize) {
        let pid = unsafe { *owned_ptr.add(i) };
        if pid < 0 || (pid as usize) >= ctx.province_count {
            continue;
        }
        let prov = ctx.provinces_base + (pid as usize) * PROVINCE_SIZE;
        if !same_cg {
            let cult = unsafe { *((prov + PROVINCE_CULTURE) as *const usize) };
            if cult != 0 && unsafe { *((cult + CULTURE_GROUP) as *const usize) } == ctx.a_culture_group {
                same_cg = true;
            }
        }
        if !has_core && unsafe { province_has_core_of(prov, ctx.a_idx) } {
            has_core = true;
        }
        if !has_claim && unsafe { province_has_claim_of(prov, ctx.a_idx) } {
            has_claim = true;
        }
        if !has_border
            && !unsafe { overlord_matches(m, country_b, ctx.a_idx) }
            && (b_kind == 1 || unsafe { province_overseas(m, prov, b_capital) })
            && unsafe { province_overseas(m, prov, ctx.a_capital) }
            && (unsafe { province_is_tordesillas_of(ctx, prov) } || unsafe { province_borders_tag(m, prov, ctx.a_tag) })
        {
            has_border = true;
        }
    }

    pack_flags(same_cg, has_core, has_border, has_claim)
}

#[inline]
fn pack_flags(same_cg: bool, has_core: bool, has_border: bool, has_claim: bool) -> u32 {
    (if same_cg { FLAG_SAME_CULTURE_GROUP } else { 0 })
        | (if has_core { FLAG_HAS_CORE } else { 0 })
        | (if has_border { FLAG_HAS_BORDER } else { 0 })
        | (if has_claim { FLAG_HAS_CLAIM } else { 0 })
}

unsafe fn eval_fast_flags(m: &eu4_harmony_core_native::memory::Memory, ctx: &RefreshContext, country_b: usize) -> u32 {
    if ctx.a_idx == 0 {
        return unsafe { eval_native_flags(m, ctx, country_b) };
    }
    let owned_ptr = unsafe { *((country_b + COUNTRY_OWNED_DATA) as *const *const i32) };
    let owned_count = unsafe { *((country_b + COUNTRY_OWNED_COUNT) as *const i32) };
    if owned_ptr.is_null() || owned_count <= 0 {
        return 0;
    }
    let b_tag = unsafe { *((country_b + COUNTRY_TAG) as *const u64) };
    let b_idx = tag_idx(b_tag);
    let b_kind = (b_tag >> tag::KIND) as u8;
    let b_capital = unsafe { *((country_b + COUNTRY_CAPITAL) as *const usize) };

    // 1. `has_border` via border candidates first (avoids calling `0x3d7c00`,
    //    `0x9fabe0`, and `0xa1d330` on non-bordering countries altogether).
    let mut has_border = false;
    let mut checked_overlord = false;
    let mut b_is_a_subject = false;
    if let Some(cands) = ctx.border_candidates.get(&b_idx) {
        if !cands.is_empty() {
            checked_overlord = true;
            b_is_a_subject = unsafe { overlord_matches(m, country_b, ctx.a_idx) };
            if !b_is_a_subject {
                for &prov in cands {
                    if (b_kind == 1 || unsafe { province_overseas(m, prov, b_capital) })
                        && unsafe { province_overseas(m, prov, ctx.a_capital) }
                        && unsafe { province_borders_tag(m, prov, ctx.a_tag) }
                    {
                        has_border = true;
                        break;
                    }
                }
            }
        }
    }

    // 2. Tight scan for `same_cg`, `has_core` (authoritative `p+0x490` vector,
    //    matching `0x941e5a` even during `ChangeTags` before `A+0x1378` is
    //    rebuilt), `has_claim`, and (only for Catholic A) Treaty of Tordesillas.
    let need_tordesillas = !has_border && ctx.curia_tordesillas != 0;
    let mut same_cg = false;
    let mut has_core = false;
    let mut has_claim = false;
    for i in 0..(owned_count as usize) {
        let pid = unsafe { *owned_ptr.add(i) };
        if pid < 0 || (pid as usize) >= ctx.province_count {
            continue;
        }
        let prov = ctx.provinces_base + (pid as usize) * PROVINCE_SIZE;
        if !same_cg {
            let cult = unsafe { *((prov + PROVINCE_CULTURE) as *const usize) };
            if cult != 0 && unsafe { *((cult + CULTURE_GROUP) as *const usize) } == ctx.a_culture_group {
                same_cg = true;
            }
        }
        if !has_core && unsafe { province_has_core_of(prov, ctx.a_idx) } {
            has_core = true;
        }
        if !has_claim && unsafe { province_has_claim_of(prov, ctx.a_idx) } {
            has_claim = true;
        }
        if need_tordesillas && !has_border && unsafe { province_is_tordesillas_of(ctx, prov) } {
            if !checked_overlord {
                checked_overlord = true;
                b_is_a_subject = unsafe { overlord_matches(m, country_b, ctx.a_idx) };
            }
            if !b_is_a_subject && (b_kind == 1 || unsafe { province_overseas(m, prov, b_capital) }) && unsafe { province_overseas(m, prov, ctx.a_capital) } {
                has_border = true;
            }
        }
        if same_cg && has_core && has_claim && (!need_tordesillas || has_border) {
            break;
        }
    }

    pack_flags(same_cg, has_core, has_border, has_claim)
}

#[called_by_game]
extern "C" fn reset_context_for_country(_country_a: usize) {
    STATE.with(|cell| {
        if let Ok(mut st) = cell.try_borrow_mut() {
            st.ctx.active_country = 0;
        }
    });
}

#[called_by_game]
unsafe extern "C" fn relation_flags_for_stub(country_a: usize, country_b: usize) -> u32 {
    let m = eu4_harmony_core_native::hooked_memory();
    let world = unsafe { *(m.at(WORLD) as *const usize) };
    if world == 0 || country_a == 0 || country_b == 0 {
        return 0;
    }
    STATE.with(|cell| {
        let Ok(mut st) = cell.try_borrow_mut() else {
            // Unexpected re-entrancy: fall back to a stack-local native pass
            // rather than panicking across the FFI boundary.
            let mut tmp = RefreshContext::default();
            unsafe { init_header(&m, &mut tmp, country_a, world) };
            return unsafe { eval_native_flags(&m, &tmp, country_b) };
        };
        if st.ctx.active_country != country_a {
            unsafe { prepare_context(&m, &mut st.ctx, country_a, world) };
        }
        let ours = unsafe { eval_fast_flags(&m, &st.ctx, country_b) };
        if speed::checked(&SPEED_UP) {
            let game = unsafe { eval_native_flags(&m, &st.ctx, country_b) };
            speed::compared(&SPEED_UP, ours == game, || {
                let b_idx = tag_idx(unsafe { *((country_b + COUNTRY_TAG) as *const u64) });
                format!("country knowledge flags A={} B={b_idx}: fast={ours:#x}, game={game:#x}", st.ctx.a_idx)
            });
        }
        ours
    })
}

resume!(OUTER_LOOP_RESUME: OUTER_LOOP_ENTRY_DONE_AT = OUTER_LOOP_ENTRY_DONE);
resume!(RELATION_FLAGS_RESUME: RELATION_FLAGS_DONE_AT = LOOP_DONE);

#[unsafe(naked)]
extern "C" fn outer_loop_entry_stub() {
    std::arch::naked_asm!(
        "movsxd rax, dword ptr [rax + 0x1d14]",
        "lea r14, [rsi + rax * 8]",
        "mov qword ptr [rbp - 0x80], r14",
        call_rust!(
            "mov rcx, rdi",
            call reset_context_for_country,
        ),
        "jmp qword ptr [rip + {done}]",
        reset_context_for_country = sym reset_context_for_country,
        done = sym OUTER_LOOP_ENTRY_DONE_AT,
    );
}

#[unsafe(naked)]
extern "C" fn relation_flags_stub() {
    std::arch::naked_asm!(
        call_rust!(
            "mov rcx, rdi",
            "mov rdx, r12",
            call relation_flags_for_stub -> eax,
        ),
        "mov r15d, eax",
        "and r15d, 1",
        "mov ecx, eax",
        "shr ecx, 1",
        "and ecx, 1",
        "mov r8d, eax",
        "shr r8d, 2",
        "and r8d, 1",
        "mov r9d, eax",
        "shr r9d, 3",
        "and r9d, 1",
        "jmp qword ptr [rip + {done}]",
        relation_flags_for_stub = sym relation_flags_for_stub,
        done = sym RELATION_FLAGS_DONE_AT,
    );
}

/// Checked, every `(A, B)` relation flag bitmask is compared against the game's
/// original per-province loop.
pub const SPEED_UP: SpeedUp = SpeedUp::new("country-knowledge", "frames", points, true);

fn points() -> Vec<Point> {
    vec![
        Point::jump(
            OUTER_LOOP_ENTRY,
            "48 63 80 14 1d 00 00 4c 8d 34 c6 4c 89 75 80",
            "country knowledge outer country loop entry",
            outer_loop_entry_stub as *const () as usize,
            &OUTER_LOOP_RESUME,
        )
        .uses(&[WORLD_COUNTRIES_COUNT]),
        Point::keep(OUTER_LOOP_ENTRY_DONE, "49 3b f6 0f 84 3a 0c 00 00", "country knowledge outer country loop check"),
        Point::jump(
            LOOP_START,
            "45 32 ff 32 c9 45 32 c0 44 88 85 40 02 00 00",
            "country knowledge per-country province flag loop",
            relation_flags_stub as *const () as usize,
            &RELATION_FLAGS_RESUME,
        ),
        Point::keep(LOOP_DONE, "41 f6 df 1a d2 80 e2 10 41 0f b6 45 45 24 ef 0a d0", "country knowledge flag bitmask store"),
        Point::keep(OVERLORD_TAG_FN, "40 53 48 83 ec 20 4c 8b 89 f0 18 00 00 45 0f b6 d0", "country overlord tag helper"),
        Point::keep(PROVINCE_BORDERS_TAG_FN, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 48 89 7c", "province borders country or subject"),
        Point::keep(0xa1d455, "80 b8 21 01 00 00 00 74 10 49 8b 82 f0 18 00 00", "subject type extends border flag")
            .uses(&[SUBJECT_TYPE_EXTENDS_BORDER, COUNTRY_OVERLORD]),
        Point::keep(0x941dde, "4d 8b a4 24 38 13 00 00 4c 8b 54 24 40 49 63 82 44 13 00 00", "country knowledge owned province list")
            .uses(&[COUNTRY_OWNED_DATA, COUNTRY_OWNED_COUNT]),
        Point::keep(0x941e2c, "48 8b 87 28 12 00 00 48 8b 88 88 00 00 00 48 8b 86 40 04 00 00", "country knowledge culture group check").uses(&[
            COUNTRY_PRIMARY_CULTURE,
            CULTURE_GROUP,
            PROVINCE_CULTURE,
        ]),
        Point::keep(0x941e5a, "48 8b 86 98 04 00 00 48 8b 96 90 04 00 00", "country knowledge province core scan")
            .uses(&[PROVINCE_CORES_BEGIN, PROVINCE_CORES_END]),
        Point::keep(0x941ea8, "48 8b 86 c0 04 00 00 48 85 c0", "country knowledge province claim scan").uses(&[PROVINCE_CLAIMS_HEAD]),
        Point::keep(0x941f45, "4c 8b b6 a0 08 00 00", "country knowledge province colonial region").uses(&[PROVINCE_COLONIAL_REGION]),
        Point::keep(0x941f66, "49 8b 4e 10 8b 51 10 48 8b 40 78", "country knowledge curia tordesillas array").uses(&[CURIA_TORDESILLAS_ARRAY]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_packing_works_for_all_bits() {
        assert_eq!(pack_flags(true, false, false, false), FLAG_SAME_CULTURE_GROUP);
        assert_eq!(pack_flags(false, true, false, false), FLAG_HAS_CORE);
        assert_eq!(pack_flags(false, false, true, false), FLAG_HAS_BORDER);
        assert_eq!(pack_flags(false, false, false, true), FLAG_HAS_CLAIM);
        assert_eq!(pack_flags(true, true, true, true), 0x0f);
    }
}
