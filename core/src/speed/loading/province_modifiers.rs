//! Parallel whole-map province modifier rebuilds (`0x9f9500`) across four
//! batch call sites in new-game setup and save loading:
//!
//! 1. `0x7760b0` pass 1 (`0x776454..0x77649e`, `RebuildCachedData` — runs once
//!    in new-game init and twice in save loads).
//! 2. `0x7760b0` pass 2 (`0x7767bc..0x776800`, second whole-map pass inside the
//!    same `RebuildCachedData`).
//! 3. `0x773a30` (`0x773adf..0x773b09`, end of new-game setup).
//! 4. `0x773b20` L527 (`0x7743a5..0x7743ba`, hoisted out of the discovery/winter
//!    province loop into one whole-map parallel batch at loop exit).
//!
//! Audit of `0x9f9500` (`0x95c560` + `0x9f95d0` + `0x960330` and all 36
//! contributors in `0x1cd0430..0x1cd0550`):
//! - Each call uses a 9 KB stack-local temporary and writes only to its own
//!   province (`province + 0x988..`).
//! - Contributors `0x95d630` and `0x95f050` call `0x93d750` (country modifiers)
//!   which lazily recomputes if `*(country + 0x28c0) != 2`. Before dispatching
//!   workers, the main thread pre-warms any non-ready country modifier set so
//!   every worker call to `0x93d750` is a pure read.
//! - Contributor `0x95f750` and `0x9f9500` toggle `RANDOM_FORBIDDEN` (`0x1fd10c4`)
//!   only when OOS sync logging is enabled (`*(0x14d4c80() + 0x38) & 1 != 0`).
//!   We fall back to serial when OOS logging is on, and hold `RANDOM_FORBIDDEN`
//!   at `1` across the parallel batch.
use crate::base::called_by_game;
use crate::native::objects::campaign::{
    country::MODIFIERS as COUNTRY_MODIFIERS,
    functions::{COUNTRY_MODIFIERS as COUNTRY_MODIFIERS_FN, REBUILD_PROVINCE_MODIFIERS, STATIC_LOGGER_INIT},
    globals::RANDOM_FORBIDDEN,
    province::SIZE as PROVINCE_SIZE,
    world::{PROVINCES as WORLD_PROVINCES, PROVINCE_PTRS as WORLD_PROVINCE_PTRS},
};
use crate::native::points::Point;
use crate::native::speed_up::SpeedUp;
use crate::speed::pool::Work;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const CACHED_DATA_PASS1_START: usize = 0x776454;
const CACHED_DATA_PASS1_DONE: usize = 0x77649e;

const CACHED_DATA_PASS2_START: usize = 0x7767bc;
const CACHED_DATA_PASS2_DONE: usize = 0x776800;

const SETUP_773A30_START: usize = 0x773adf;
const SETUP_773A30_DONE: usize = 0x773b09;

const SETUP_L527_CALL: usize = 0x7743a5;
const SETUP_L527_EXIT: usize = 0x7743ba;
const SETUP_L527_LOOP_HEAD: usize = 0x7740c0;

const WORLD_PROVINCE_SLOTS_BEGIN: usize = 0x1c90;
const WORLD_PROVINCE_SLOTS_END: usize = 0x1c98;
const WORLD_PROVINCE_PTRS_COUNT: usize = 0x1ce4;
const WORLD_ALL_COUNTRIES_BEGIN: usize = 0x1ce8;
const WORLD_ALL_COUNTRIES_END: usize = 0x1cf0;

const MODIFIER_STATE_READY: u32 = 2;
const CHUNK_SIZE: usize = 64;
const PARALLEL_THRESHOLD: usize = 128;
const TIMEOUT: Duration = Duration::from_secs(60);

/// Parallelizes whole-map `0x9f9500` province modifier rebuild loops in new-game
/// setup and `RebuildCachedData` (`0x7760b0`).
pub const SPEED_UP: SpeedUp = SpeedUp::new("province-modifiers", "loading", points, false);

fn points() -> Vec<Point> {
    vec![
        Point::jump(
            CACHED_DATA_PASS1_START,
            "41 8b df 48 8b 87 98 1c 00 00 48 2b 87 90 1c 00 00 48 c1 f8 03 3b c3 7e 31",
            "RebuildCachedData pass 1 province modifier loop",
            cached_data_pass1_stub as *const () as usize,
            &PASS1_RESUME,
        ),
        Point::keep(CACHED_DATA_PASS1_DONE, "48 8b 9f e8 1c 00 00 48 8b b7 f0 1c 00 00", "after RebuildCachedData pass 1"),
        Point::jump(
            CACHED_DATA_PASS2_START,
            "49 2b d0 48 c1 fa 03 83 fa 01 7e 38 0f 1f 84 00 00 00 00 00",
            "RebuildCachedData pass 2 province modifier loop",
            cached_data_pass2_stub as *const () as usize,
            &PASS2_RESUME,
        ),
        Point::keep(CACHED_DATA_PASS2_DONE, "48 8b 87 f0 1c 00 00 48 2b 87 e8 1c 00 00", "after RebuildCachedData pass 2"),
        Point::jump(
            SETUP_773A30_START,
            "48 8b 9d d8 1c 00 00 8b 95 e4 1c 00 00 48 63 c2 48 8d 3c c3 48 3b df 74 11",
            "0x773a30 province modifier loop",
            setup_773a30_stub as *const () as usize,
            &SETUP_773A30_RESUME,
        ),
        Point::keep(SETUP_773A30_DONE, "48 8b 5c 24 58 48 8b 6c 24 60 48 83 c4 30", "after 0x773a30 province modifier loop"),
        Point::jump(
            SETUP_L527_CALL,
            "49 8b ce e8 53 51 28 00 49 83 c4 08 4d 3b e5 0f 85 06 fd ff ff",
            "new-game L527 province modifier call hoisted to batch",
            setup_l527_stub as *const () as usize,
            &SETUP_L527_RESUME,
        ),
        Point::keep(SETUP_L527_EXIT, "33 ff b2 01 4c 8b ad 20 02 00 00 49 8b cd", "after new-game L527 province loop"),
        Point::keep(SETUP_L527_LOOP_HEAD, "4d 8b 34 24 49 8d be f8 08 00 00", "new-game L527 province loop head"),
    ]
}

#[inline]
unsafe fn oos_logging_enabled() -> bool {
    let m = crate::native::hooked_memory();
    let logger = STATIC_LOGGER_INIT.call(&m, []).unwrap_or(0);
    logger != 0 && (unsafe { *((logger + 0x38) as *const u8) } & 1) != 0
}

/// Ensures every country's modifier set (`country + 0x28c0`) is in ready state
/// (`== 2`) on the main thread before workers run `0x95d630`/`0x95f050 -> 0x93d750`.
unsafe fn prewarm_country_modifiers(world: usize) {
    let begin = unsafe { *((world + WORLD_ALL_COUNTRIES_BEGIN) as *const usize) };
    let end = unsafe { *((world + WORLD_ALL_COUNTRIES_END) as *const usize) };
    if begin == 0 || end <= begin {
        return;
    }
    let count = (end - begin) / std::mem::size_of::<usize>();
    let countries = begin as *const usize;
    let m = crate::native::hooked_memory();
    for i in 0..count {
        let c = unsafe { *countries.add(i) };
        if c != 0 {
            let mods = c + COUNTRY_MODIFIERS;
            if unsafe { *(mods as *const u32) } != MODIFIER_STATE_READY {
                let _ = COUNTRY_MODIFIERS_FN.call(&m, [mods]);
            }
        }
    }
}

struct RangeWork {
    base: usize,
    start_idx: usize,
    total: usize,
    next: AtomicUsize,
    abandoned: AtomicBool,
}

impl Work for RangeWork {
    fn work(&self, _on_worker: bool) {
        let m = crate::native::hooked_memory();
        loop {
            if self.abandoned.load(Ordering::Relaxed) {
                return;
            }
            let offset = self.next.fetch_add(CHUNK_SIZE, Ordering::Relaxed);
            if offset >= self.total {
                return;
            }
            let end = (offset + CHUNK_SIZE).min(self.total);
            for k in offset..end {
                let prov = self.base + (self.start_idx + k) * PROVINCE_SIZE;
                let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [prov]);
            }
        }
    }

    fn abandon(&self) {
        self.abandoned.store(true, Ordering::Relaxed);
    }
}

struct PtrListWork {
    ptrs: usize,
    count: usize,
    next: AtomicUsize,
    abandoned: AtomicBool,
}

impl Work for PtrListWork {
    fn work(&self, _on_worker: bool) {
        let ptrs = self.ptrs as *const usize;
        let m = crate::native::hooked_memory();
        loop {
            if self.abandoned.load(Ordering::Relaxed) {
                return;
            }
            let start = self.next.fetch_add(CHUNK_SIZE, Ordering::Relaxed);
            if start >= self.count {
                return;
            }
            let end = (start + CHUNK_SIZE).min(self.count);
            for i in start..end {
                let prov = unsafe { *ptrs.add(i) };
                if prov != 0 {
                    let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [prov]);
                }
            }
        }
    }

    fn abandon(&self) {
        self.abandoned.store(true, Ordering::Relaxed);
    }
}

unsafe fn rebuild_range_by_id(world: usize, start_idx: usize) {
    if world == 0 {
        return;
    }
    let slots_begin = unsafe { *((world + WORLD_PROVINCE_SLOTS_BEGIN) as *const usize) };
    let slots_end = unsafe { *((world + WORLD_PROVINCE_SLOTS_END) as *const usize) };
    if slots_end <= slots_begin {
        return;
    }
    let prov_count = (slots_end - slots_begin) / std::mem::size_of::<usize>();
    if prov_count <= start_idx {
        return;
    }
    let base = unsafe { *((world + WORLD_PROVINCES) as *const usize) };
    if base == 0 {
        return;
    }
    let total = prov_count - start_idx;
    let pool = crate::speed::loading::pool();
    let m = crate::native::hooked_memory();

    if total < PARALLEL_THRESHOLD || pool.is_broken() || unsafe { oos_logging_enabled() } {
        for idx in start_idx..prov_count {
            let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [base + idx * PROVINCE_SIZE]);
        }
        return;
    }

    unsafe { prewarm_country_modifiers(world) };
    let forbidden = m.at(RANDOM_FORBIDDEN) as *mut u8;
    let prev = unsafe { *forbidden };
    unsafe { *forbidden = 1 };

    let work = Arc::new(RangeWork { base, start_idx, total, next: AtomicUsize::new(0), abandoned: AtomicBool::new(false) });
    let ran = pool.run_draining(work, TIMEOUT, "province-modifiers: range pool timed out").is_some();
    unsafe { *forbidden = prev };

    if !ran {
        for idx in start_idx..prov_count {
            let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [base + idx * PROVINCE_SIZE]);
        }
    }
}

unsafe fn rebuild_ptr_list(world: usize) {
    if world == 0 {
        return;
    }
    let ptrs = unsafe { *((world + WORLD_PROVINCE_PTRS) as *const usize) };
    let count = unsafe { *((world + WORLD_PROVINCE_PTRS_COUNT) as *const i32) };
    if ptrs == 0 || count <= 0 {
        return;
    }
    let count = count as usize;
    let pool = crate::speed::loading::pool();
    let m = crate::native::hooked_memory();

    if count < PARALLEL_THRESHOLD || pool.is_broken() || unsafe { oos_logging_enabled() } {
        let slice = ptrs as *const usize;
        for i in 0..count {
            let p = unsafe { *slice.add(i) };
            if p != 0 {
                let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [p]);
            }
        }
        return;
    }

    unsafe { prewarm_country_modifiers(world) };
    let forbidden = m.at(RANDOM_FORBIDDEN) as *mut u8;
    let prev = unsafe { *forbidden };
    unsafe { *forbidden = 1 };

    let work = Arc::new(PtrListWork { ptrs, count, next: AtomicUsize::new(0), abandoned: AtomicBool::new(false) });
    let ran = pool.run_draining(work, TIMEOUT, "province-modifiers: ptr list pool timed out").is_some();
    unsafe { *forbidden = prev };

    if !ran {
        let slice = ptrs as *const usize;
        for i in 0..count {
            let p = unsafe { *slice.add(i) };
            if p != 0 {
                let _ = REBUILD_PROVINCE_MODIFIERS.call(&m, [p]);
            }
        }
    }
}

#[called_by_game]
unsafe extern "C" fn rebuild_range_entry(world: usize, start_idx: u32) {
    crate::base::guarded("province modifiers range", || unsafe {
        rebuild_range_by_id(world, start_idx as usize);
    });
}

#[called_by_game]
unsafe extern "C" fn rebuild_ptr_list_entry(world: usize) {
    crate::base::guarded("province modifiers ptr list", || unsafe {
        rebuild_ptr_list(world);
    });
}

resume!(PASS1_RESUME: PASS1_DONE_AT = CACHED_DATA_PASS1_DONE);
resume!(PASS2_RESUME: PASS2_DONE_AT = CACHED_DATA_PASS2_DONE);
resume!(SETUP_773A30_RESUME: SETUP_773A30_DONE_AT = SETUP_773A30_DONE);
resume!(
    SETUP_L527_RESUME:
    SETUP_L527_EXIT_AT = SETUP_L527_EXIT,
    SETUP_L527_NEXT_AT = SETUP_L527_LOOP_HEAD
);

#[unsafe(naked)]
extern "C" fn cached_data_pass1_stub() {
    std::arch::naked_asm!(
        call_rust!(
            "mov rcx, rdi",
            "mov edx, r15d",
            call rebuild_range_entry,
        ),
        "jmp qword ptr [rip + {done}]",
        rebuild_range_entry = sym rebuild_range_entry,
        done = sym PASS1_DONE_AT,
    );
}

#[unsafe(naked)]
extern "C" fn cached_data_pass2_stub() {
    std::arch::naked_asm!(
        call_rust!(
            "mov rcx, rdi",
            "mov edx, 1",
            call rebuild_range_entry,
        ),
        "jmp qword ptr [rip + {done}]",
        rebuild_range_entry = sym rebuild_range_entry,
        done = sym PASS2_DONE_AT,
    );
}

#[unsafe(naked)]
extern "C" fn setup_773a30_stub() {
    std::arch::naked_asm!(
        call_rust!(
            "mov rcx, [rbp]",
            call rebuild_ptr_list_entry,
        ),
        "jmp qword ptr [rip + {done}]",
        rebuild_ptr_list_entry = sym rebuild_ptr_list_entry,
        done = sym SETUP_773A30_DONE_AT,
    );
}

#[unsafe(naked)]
extern "C" fn setup_l527_stub() {
    std::arch::naked_asm!(
        "add r12, 8",
        "cmp r12, r13",
        "jne 2f",
        call_rust!(
            "mov rcx, [rbp]",
            "mov rcx, [rcx + 0x220]",
            call rebuild_ptr_list_entry,
        ),
        "jmp qword ptr [rip + {exit}]",
        "2:",
        "jmp qword ptr [rip + {next}]",
        rebuild_ptr_list_entry = sym rebuild_ptr_list_entry,
        exit = sym SETUP_L527_EXIT_AT,
        next = sym SETUP_L527_NEXT_AT,
    );
}
