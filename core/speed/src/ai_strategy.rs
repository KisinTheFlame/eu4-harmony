//! Faster AI strategy recalculation (`0x182580`):
//!
//! Replaces the fine-grained engine thread-pool dispatches `0x191f30` (province
//! conquest scoring inside `0x187ad0`) and `0x191a60` (decision scoring inside
//! `0x1829b0`) with the shared [`crate::loading::pool`]. This removes
//! per-country heap allocations, global mutex (`0x242b8e0`) lock contention,
//! and condition-variable wake-ups while keeping each country's full
//! `0x182580` recalculation serial in exact country order (`0x18b370` reads
//! other countries' `country + 0x698` rival lists through `0x3d1c30`,
//! `0x17b400` clears `strategy + 0x2c0`, and `0x184180` updates attitudes on
//! `country + 0x1510` read by later countries; native `0x193270` and
//! `0x193010` sort the parallel province and decision outputs by index).
//!
//! When OOS sync logging is enabled (`*(0x14d4c80() + 0x38) & 1 != 0`), both
//! hooks fall back verbatim to the game's original code.
use crate::pool::Work;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::objects::campaign::{functions::STATIC_LOGGER_INIT, globals::RANDOM_FORBIDDEN};
use eu4_harmony_core_native::points::{Function, Point};
use eu4_harmony_core_native::speed_up::SpeedUp;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

const PARALLEL_CONQUEST: usize = 0x191f30;
const PARALLEL_DECISIONS: usize = 0x191a60;
const SCORE_CONQUEST_PROV: usize = 0x187c00;
const SCORE_DECISION: usize = 0x183100;

const CONQUEST_CHUNK: usize = 128;
const DECISION_CHUNK: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(60);

type ParallelDispatchFn = unsafe extern "C" fn(usize, usize);
type ScoreConquestFn = unsafe extern "C" fn(usize, usize) -> i32;
type ScoreDecisionFn = unsafe extern "C" fn(usize, u32, usize);

static ORIG_PARALLEL_CONQUEST: Function<ParallelDispatchFn> = Function::new();
static ORIG_PARALLEL_DECISIONS: Function<ParallelDispatchFn> = Function::new();
static SCORE_CONQUEST_FN: Function<ScoreConquestFn> = Function::new();
static SCORE_DECISION_FN: Function<ScoreDecisionFn> = Function::new();

/// Replaces `CAIStrategy` fine-grained province and decision pool dispatches
/// while preserving exact per-country execution order and index-sorted outputs.
pub const SPEED_UP: SpeedUp = SpeedUp::new("ai-strategy", "ai", points, false);

fn points() -> Vec<Point> {
    vec![
        Point::replace(
            PARALLEL_CONQUEST,
            "48 89 5c 24 10 48 89 74 24 20 55 57 41 54 41 56 41 57 48 8d 6c",
            "AI strategy province conquest parallel dispatch",
            parallel_conquest_dispatch as ParallelDispatchFn,
            &ORIG_PARALLEL_CONQUEST,
        ),
        Point::replace(
            PARALLEL_DECISIONS,
            "48 89 5c 24 10 48 89 74 24 20 55 57 41 54 41 56 41 57 48 8d 6c",
            "AI strategy decision parallel dispatch",
            parallel_decisions_dispatch as ParallelDispatchFn,
            &ORIG_PARALLEL_DECISIONS,
        ),
        Point::keep(SCORE_CONQUEST_PROV, "48 89 54 24 10 48 89 4c 24 08 55 53 56 57 41 54", "score province for conquest").recorded(SCORE_CONQUEST_FN.slot()),
        Point::keep(SCORE_DECISION, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56", "score decision for AI strategy").recorded(SCORE_DECISION_FN.slot()),
    ]
}

#[inline]
unsafe fn oos_logging_enabled() -> bool {
    let m = eu4_harmony_core_native::hooked_memory();
    let logger = STATIC_LOGGER_INIT.call(&m, []).unwrap_or(0);
    logger != 0 && (unsafe { *((logger + 0x38) as *const u8) } & 1) != 0
}

#[inline]
fn mxcsr() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{}]", in(reg) &mut value, options(nostack)) };
    value
}

#[inline]
fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{}]", in(reg) &value, options(nostack)) };
}

struct ConquestWork {
    provs: usize,
    count: usize,
    strategy: usize,
    out_count: usize,
    out_buf: usize,
    mxcsr: u32,
    next: AtomicUsize,
    abandoned: AtomicBool,
}

impl Work for ConquestWork {
    fn work(&self, on_worker: bool) {
        if on_worker {
            set_mxcsr(self.mxcsr);
        }
        let provs = self.provs as *const usize;
        let out_count = unsafe { &*(self.out_count as *const AtomicI32) };
        let out_buf = self.out_buf as *mut [i32; 2];
        let score_fn = SCORE_CONQUEST_FN.get();
        let mut local: Vec<[i32; 2]> = Vec::with_capacity(64);
        loop {
            if self.abandoned.load(Ordering::Relaxed) {
                return;
            }
            let start = self.next.fetch_add(CONQUEST_CHUNK, Ordering::Relaxed);
            if start >= self.count {
                break;
            }
            let end = (start + CONQUEST_CHUNK).min(self.count);
            for idx in start..end {
                let prov = unsafe { *provs.add(idx) };
                let score = unsafe { score_fn(self.strategy, prov) };
                if score > 0 {
                    local.push([idx as i32, score]);
                }
            }
        }
        if !local.is_empty() {
            let base = out_count.fetch_add(local.len() as i32, Ordering::Relaxed) as usize;
            unsafe {
                std::ptr::copy_nonoverlapping(local.as_ptr(), out_buf.add(base), local.len());
            }
        }
    }

    fn abandon(&self) {
        self.abandoned.store(true, Ordering::Relaxed);
    }
}

struct DecisionWork {
    decisions: usize,
    count: usize,
    closure: usize,
    mxcsr: u32,
    next: AtomicUsize,
    abandoned: AtomicBool,
}

impl Work for DecisionWork {
    fn work(&self, on_worker: bool) {
        if on_worker {
            set_mxcsr(self.mxcsr);
        }
        let decisions = self.decisions as *const usize;
        let score_fn = SCORE_DECISION_FN.get();
        loop {
            if self.abandoned.load(Ordering::Relaxed) {
                return;
            }
            let start = self.next.fetch_add(DECISION_CHUNK, Ordering::Relaxed);
            if start >= self.count {
                return;
            }
            let end = (start + DECISION_CHUNK).min(self.count);
            for idx in start..end {
                let dec = unsafe { *decisions.add(idx) };
                unsafe { score_fn(self.closure, idx as u32, dec) };
            }
        }
    }

    fn abandon(&self) {
        self.abandoned.store(true, Ordering::Relaxed);
    }
}

#[called_by_game]
unsafe extern "C" fn parallel_conquest_dispatch(vec_ptr: usize, closure: usize) {
    eu4_harmony_core_base::guarded("AI strategy conquest dispatch", || {
        if vec_ptr == 0 || closure == 0 {
            return;
        }
        let begin = unsafe { *(vec_ptr as *const usize) };
        let end = unsafe { *((vec_ptr + 8) as *const usize) };
        if begin == 0 || end <= begin {
            return;
        }
        let count = (end - begin) / std::mem::size_of::<usize>();
        if count == 0 {
            return;
        }
        if unsafe { oos_logging_enabled() } {
            unsafe { ORIG_PARALLEL_CONQUEST.get()(vec_ptr, closure) };
            return;
        }

        let strategy = unsafe { *(closure as *const usize) };
        let out_count_ptr = unsafe { *(*((closure + 8) as *const *const *mut i32)) };
        let out_buf_ptr = unsafe { *(*((closure + 0x10) as *const *const *mut [i32; 2])) };

        let m = eu4_harmony_core_native::hooked_memory();
        let forbidden = m.at(RANDOM_FORBIDDEN) as *mut u8;
        let prev_forbidden = unsafe { *forbidden };
        unsafe { *forbidden = 1 };

        let initial_count = unsafe { *out_count_ptr } as usize;
        let pool = crate::loading::pool();
        let ran = if count >= CONQUEST_CHUNK && !pool.is_broken() {
            let work = Arc::new(ConquestWork {
                provs: begin,
                count,
                strategy,
                out_count: out_count_ptr as usize,
                out_buf: out_buf_ptr as usize,
                mxcsr: mxcsr(),
                next: AtomicUsize::new(0),
                abandoned: AtomicBool::new(false),
            });
            pool.run_draining(work, TIMEOUT, "ai-strategy: conquest pool timed out").is_some()
        } else {
            false
        };
        if !ran {
            let provs = begin as *const usize;
            let score_fn = SCORE_CONQUEST_FN.get();
            let mut n = initial_count;
            for idx in 0..count {
                let prov = unsafe { *provs.add(idx) };
                let score = unsafe { score_fn(strategy, prov) };
                if score > 0 {
                    unsafe { *out_buf_ptr.add(n) = [idx as i32, score] };
                    n += 1;
                }
            }
            unsafe { *out_count_ptr = n as i32 };
        }

        unsafe { *forbidden = prev_forbidden };
    });
}

#[called_by_game]
unsafe extern "C" fn parallel_decisions_dispatch(vec_ptr: usize, closure: usize) {
    eu4_harmony_core_base::guarded("AI strategy decision dispatch", || {
        if vec_ptr == 0 || closure == 0 {
            return;
        }
        let begin = unsafe { *(vec_ptr as *const usize) };
        let end = unsafe { *((vec_ptr + 8) as *const usize) };
        if begin == 0 || end <= begin {
            return;
        }
        let count = (end - begin) / std::mem::size_of::<usize>();
        if count == 0 {
            return;
        }
        if unsafe { oos_logging_enabled() } {
            unsafe { ORIG_PARALLEL_DECISIONS.get()(vec_ptr, closure) };
            return;
        }

        let m = eu4_harmony_core_native::hooked_memory();
        let forbidden = m.at(RANDOM_FORBIDDEN) as *mut u8;
        let prev_forbidden = unsafe { *forbidden };
        unsafe { *forbidden = 1 };

        let pool = crate::loading::pool();
        let ran = if count >= DECISION_CHUNK && !pool.is_broken() {
            let work =
                Arc::new(DecisionWork { decisions: begin, count, closure, mxcsr: mxcsr(), next: AtomicUsize::new(0), abandoned: AtomicBool::new(false) });
            pool.run_draining(work, TIMEOUT, "ai-strategy: decision pool timed out").is_some()
        } else {
            false
        };
        if !ran {
            let decisions = begin as *const usize;
            let score_fn = SCORE_DECISION_FN.get();
            for idx in 0..count {
                let dec = unsafe { *decisions.add(idx) };
                unsafe { score_fn(closure, idx as u32, dec) };
            }
        }

        unsafe { *forbidden = prev_forbidden };
    });
}
