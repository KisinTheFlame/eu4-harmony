//! What the framework holds in memory, for the log: every allocation the core
//! makes goes through [`Counting`], which keeps a running total of the bytes
//! asked for, and [`private_bytes`] reads what the whole process has
//! committed. The difference between two moments shows how much of a change
//! was the framework's own heap and how much the game's, Direct3D's or the
//! driver's. Counting costs two relaxed atomic operations per allocation.
#[cfg(not(miri))]
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::System::Memory::{GetProcessHeaps, HeapSummary, HEAP_SUMMARY};
#[cfg(not(miri))]
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
#[cfg(not(miri))]
use windows_sys::Win32::System::Threading::GetCurrentProcess;

#[cfg(not(miri))]
pub struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static BLOCKS: AtomicUsize = AtomicUsize::new(0);

#[cfg(not(miri))]
fn grew(size: usize) {
    let now = LIVE.fetch_add(size, Ordering::Relaxed) + size;
    PEAK.fetch_max(now, Ordering::Relaxed);
}

#[cfg(not(miri))]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc(layout);
        if !p.is_null() {
            grew(layout.size());
            BLOCKS.fetch_add(1, Ordering::Relaxed);
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = System.alloc_zeroed(layout);
        if !p.is_null() {
            grew(layout.size());
            BLOCKS.fetch_add(1, Ordering::Relaxed);
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
        System.dealloc(p, layout);
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        BLOCKS.fetch_sub(1, Ordering::Relaxed);
    }

    unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let q = System.realloc(p, layout, size);
        if !q.is_null() {
            LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
            grew(size);
        }
        q
    }
}

/// Bytes the framework's heap holds now, not counting the allocator's own
/// overhead per block.
pub fn live() -> usize {
    LIVE.load(Ordering::Relaxed)
}

/// How many blocks the framework's heap holds now.
pub fn blocks() -> usize {
    BLOCKS.load(Ordering::Relaxed)
}

/// Bytes the whole process has committed for itself (private bytes).
#[cfg(miri)]
pub fn private_bytes() -> usize {
    0
}

/// Bytes the whole process has committed for itself (private bytes).
#[cfg(not(miri))]
pub fn private_bytes() -> usize {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32, ..unsafe { std::mem::zeroed() } };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS, counters.cb) };
    if ok == 0 {
        0
    } else {
        counters.PrivateUsage
    }
}

/// Allocated and committed byte totals for one or more Windows process heaps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapBytes {
    pub allocated: usize,
    pub committed: usize,
}

impl HeapBytes {
    /// Totals allocated and committed bytes across a snapshot of process heaps.
    pub fn sum(heaps: &[ProcessHeap]) -> Self {
        heaps
            .iter()
            .fold(Self::default(), |total, heap| Self { allocated: total.allocated + heap.bytes.allocated, committed: total.committed + heap.bytes.committed })
    }
}

/// Summary of one Windows process heap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessHeap {
    pub handle: usize,
    pub bytes: HeapBytes,
}

/// What the process's heaps hold, the game's and the framework's alike: the
/// bytes allocated from them and the bytes they have committed. Private
/// bytes beyond the committed are Direct3D's, the driver's and other
/// allocations of whole pages.
pub fn heaps() -> HeapBytes {
    HeapBytes::sum(&each_heap())
}

/// Each heap of the process: its handle, the bytes allocated from it and
/// the bytes it has committed.
pub fn each_heap() -> Vec<ProcessHeap> {
    let mut handles = vec![std::ptr::null_mut(); 64];
    let count = unsafe { GetProcessHeaps(handles.len() as u32, handles.as_mut_ptr()) } as usize;
    handles.truncate(count.min(handles.len()));
    handles
        .iter()
        .filter_map(|&heap| {
            let mut summary = HEAP_SUMMARY { cb: std::mem::size_of::<HEAP_SUMMARY>() as u32, ..unsafe { std::mem::zeroed() } };
            (unsafe { HeapSummary(heap, 0, &mut summary) } != 0)
                .then_some(ProcessHeap { handle: heap as usize, bytes: HeapBytes { allocated: summary.cbAllocated, committed: summary.cbCommitted } })
        })
        .collect()
}

const MB: f64 = 1024.0 * 1024.0;

/// Both, now, for the log.
pub fn summary() -> String {
    format!(
        "process private {:.0} MB; framework heap {:.1} MB in {} blocks (peak {:.1} MB)",
        private_bytes() as f64 / MB,
        live() as f64 / MB,
        BLOCKS.load(Ordering::Relaxed),
        PEAK.load(Ordering::Relaxed) as f64 / MB
    )
}

/// What a piece of work changed: private bytes and framework heap, in MB.
pub struct Change {
    private: usize,
    live: usize,
}

impl Change {
    pub fn begin() -> Self {
        Self { private: private_bytes(), live: live() }
    }

    pub fn end(&self) -> String {
        let delta = |now: usize, then: usize| (now as f64 - then as f64) / MB;
        format!("private {:+.1} MB, framework heap {:+.1} MB", delta(private_bytes(), self.private), delta(live(), self.live))
    }
}

/// Private bytes, and what the heaps hold of them, now, for the log.
pub fn split() -> String {
    let total = heaps();
    let private = private_bytes();
    format!(
        "process private {:.0} MB: heaps {:.0} MB allocated of {:.0} MB committed, {:.0} MB outside the heaps; framework heap {:.1} MB",
        private as f64 / MB,
        total.allocated as f64 / MB,
        total.committed as f64 / MB,
        private.saturating_sub(total.committed) as f64 / MB,
        live() as f64 / MB
    )
}
