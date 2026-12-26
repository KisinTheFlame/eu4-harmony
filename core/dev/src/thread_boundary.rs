//! Hardware data breakpoints belong only to the OS main thread. The exception
//! path records raw addresses. Only an ordinary frame or transition names them.
use eu4_harmony_core_base::{called_by_game, current_thread_role, main_thread, stack, thread_id};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{campaign::globals, World},
    probes::{self, Boundary},
};
use eu4_harmony_core_render::drawing;
use std::{
    cell::Cell,
    collections::HashSet,
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering},
        Mutex, Once,
    },
};
use windows_sys::Win32::Foundation::EXCEPTION_SINGLE_STEP;
use windows_sys::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, RaiseException, CONTEXT, CONTEXT_DEBUG_REGISTERS_AMD64, EXCEPTION_POINTERS};

const DR_SYNC_CODE: u32 = 0xE048_4452;
static MAIN_TID: AtomicU32 = AtomicU32::new(0);
static STRICT_MAIN_NO_WORLD: AtomicBool = AtomicBool::new(false);
static TOTAL_VIOLATIONS: AtomicU64 = AtomicU64::new(0);
static OVERFLOW_VIOLATIONS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Default)]
struct Registers {
    address: [u64; 4],
    dr7: u64,
}

thread_local! {
    static DESIRED: Cell<Option<Registers>> = const { Cell::new(None) };
    static ARMED_WORLD: Cell<Option<usize>> = const { Cell::new(None) };
}

fn sync(addresses: [usize; 4]) {
    let mut registers = Registers::default();
    for (n, addr) in addresses.into_iter().enumerate() {
        if addr != 0 && addr & 7 == 0 {
            registers.address[n] = addr as u64;
            // Local enable, read/write (11), eight bytes (10).
            registers.dr7 |= (1 << (n * 2)) | (0b1011 << (16 + n * 4));
        }
    }
    DESIRED.set(Some(registers));
    unsafe { RaiseException(DR_SYNC_CODE, 0, 0, std::ptr::null()) };
    DESIRED.set(None);
}

fn install_handler() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let handle = unsafe { AddVectoredExceptionHandler(1, Some(veh_handler)) };
        assert!(!handle.is_null(), "thread-boundary: AddVectoredExceptionHandler failed: {}", std::io::Error::last_os_error());
    });
}

pub(super) fn start(_m: &Memory) {
    install_handler();
    MAIN_TID.store(main_thread(), Ordering::Release);
    probes::install_thread_boundary(probes::ThreadBoundaryProbes { arm_main, disarm_main, check, poll, unbound });
}

fn arm_main(m: &Memory, live_world: usize) {
    if thread_id() != MAIN_TID.load(Ordering::Acquire) {
        return;
    }
    if ARMED_WORLD.get() == Some(live_world) {
        STRICT_MAIN_NO_WORLD.store(true, Ordering::Release);
        return;
    }
    let countries = m.at(globals::COUNTRY_MANAGER);
    let provinces = if live_world != 0 && live_world & 7 == 0 { live_world + World::PROVINCES } else { 0 };
    sync([m.at(globals::WORLD), countries, countries + 8, provinces]);
    ARMED_WORLD.set(Some(live_world));
    STRICT_MAIN_NO_WORLD.store(true, Ordering::Release);
}

fn disarm_main() {
    STRICT_MAIN_NO_WORLD.store(false, Ordering::Release);
    if thread_id() != MAIN_TID.load(Ordering::Acquire) || ARMED_WORLD.take().is_none() {
        return;
    }
    sync([0; 4]);
    poll();
}

#[called_by_game]
unsafe extern "system" fn veh_handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    let code = unsafe { (*(*info).ExceptionRecord).ExceptionCode };
    let ctx = unsafe { &mut *(*info).ContextRecord };
    if code as u32 == DR_SYNC_CODE {
        let Some(regs) = DESIRED.get() else { return 0 };
        [ctx.Dr0, ctx.Dr1, ctx.Dr2, ctx.Dr3] = regs.address;
        ctx.Dr6 = 0;
        ctx.Dr7 = regs.dr7;
        ctx.ContextFlags |= CONTEXT_DEBUG_REGISTERS_AMD64;
        return -1;
    }
    if code != EXCEPTION_SINGLE_STEP || thread_id() != MAIN_TID.load(Ordering::Relaxed) || ctx.Dr6 & 15 == 0 {
        return 0;
    }
    let fired = (ctx.Dr6 & 15) as u8;
    ctx.Dr6 &= !0x0fff;
    ctx.EFlags |= 0x1_0000;
    if STRICT_MAIN_NO_WORLD.load(Ordering::Acquire) {
        for n in 0..4 {
            if fired & (1 << n) != 0 {
                record(n, ctx);
            }
        }
    }
    -1
}

const KINDS: [&str; 10] = [
    "main_world",
    "main_country_manager",
    "main_country_manager_next",
    "main_provinces",
    "main_session_post",
    "main_native_ingame_frame",
    "sim_renderer_scene",
    "sim_camera_update",
    "sim_dialog_construct",
    "sim_window_gui",
];

fn check(site: Boundary) {
    use Boundary::*;
    let kind = match site {
        MainSessionPost => 4,
        MainNativeIngameFrame => 5,
        SimRendererScene => 6,
        SimCameraUpdate => 7,
        SimDialogConstruct => 8,
        SimWindowGui => 9,
    };
    let violation = match site {
        MainSessionPost | MainNativeIngameFrame => STRICT_MAIN_NO_WORLD.load(Ordering::Acquire) && thread_id() == MAIN_TID.load(Ordering::Relaxed),
        _ => current_thread_role().in_simulation_domain() && drawing::in_staged_game_session() && !drawing::sim_parked_in_main_handoff(),
    };
    if violation {
        record(kind, &stack::Context::capture().0);
    }
}

const EMPTY: u8 = 0;
const WRITING: u8 = 1;
const READY: u8 = 2;
const DEPTH: usize = 12;

struct Slot {
    state: AtomicU8,
    kind: AtomicU8,
    frames: [AtomicU64; DEPTH],
    count: AtomicU64,
    logged_count: AtomicU64,
}

impl Slot {
    const fn new() -> Self {
        Self {
            state: AtomicU8::new(EMPTY),
            kind: AtomicU8::new(u8::MAX),
            frames: [const { AtomicU64::new(u64::MAX) }; DEPTH],
            count: AtomicU64::new(0),
            logged_count: AtomicU64::new(0),
        }
    }

    // Writers with the same prefix can finish one another's entry. Each
    // word is assigned once, in order, so even reentry needs no spin lock
    // and two simultaneous hits on the same stack share one counter.
    fn matches(&self, kind: u8, frames: &[u64; DEPTH]) -> bool {
        if self.state.load(Ordering::Acquire) == READY {
            return self.kind.load(Ordering::Relaxed) == kind && self.frames.iter().zip(frames).all(|(slot, &pc)| slot.load(Ordering::Relaxed) == pc);
        }
        let _ = self.state.compare_exchange(EMPTY, WRITING, Ordering::Relaxed, Ordering::Relaxed);
        if self.kind.compare_exchange(u8::MAX, kind, Ordering::Relaxed, Ordering::Relaxed).is_err_and(|old| old != kind) {
            return false;
        }
        for (slot, &pc) in self.frames.iter().zip(frames) {
            if slot.compare_exchange(u64::MAX, pc, Ordering::Relaxed, Ordering::Relaxed).is_err_and(|old| old != pc) {
                return false;
            }
        }
        self.state.store(READY, Ordering::Release);
        true
    }
}

static SLOTS: [Slot; 64] = [const { Slot::new() }; 64];

fn record(kind: u8, ctx: &CONTEXT) {
    let mut frames = [0; DEPTH];
    stack::walk(ctx, &mut frames);
    TOTAL_VIOLATIONS.fetch_add(1, Ordering::Relaxed);
    for slot in &SLOTS {
        if slot.matches(kind, &frames) {
            slot.count.fetch_add(1, Ordering::Release);
            return;
        }
    }
    OVERFLOW_VIOLATIONS.fetch_add(1, Ordering::Relaxed);
}

pub(super) fn poll() {
    if !probes::thread_boundary_enabled() {
        return;
    }
    for slot in &SLOTS {
        if slot.state.load(Ordering::Acquire) != READY {
            continue;
        }
        let count = slot.count.load(Ordering::Acquire);
        if count > slot.logged_count.load(Ordering::Relaxed) && slot.logged_count.fetch_max(count, Ordering::Relaxed) < count {
            let kind = KINDS[slot.kind.load(Ordering::Relaxed) as usize];
            let frames = slot.frames.each_ref().map(|f| f.load(Ordering::Relaxed));
            log!("thread-boundary: violation kind={} count={} stack={}", kind, count, stack::describe(&frames));
        }
    }
    let overflow = OVERFLOW_VIOLATIONS.swap(0, Ordering::Relaxed);
    if overflow != 0 {
        log!("thread-boundary: violation kind=overflow count={overflow} stack=unavailable");
    }
}

pub(super) fn session_ended() {
    if probes::thread_boundary_enabled() {
        poll();
        let total = TOTAL_VIOLATIONS.swap(0, Ordering::Relaxed);
        log!("thread-boundary: summary violations={total}");
    }
}

fn unbound(name: &[u8]) {
    static SEEN: Mutex<Option<HashSet<Vec<u8>>>> = Mutex::new(None);
    let first = SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(name.to_vec());
    if first {
        log!("thread-boundary: unbound button activated name={}", String::from_utf8_lossy(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A single read-modify-write instruction traps only once. Observe the
    // counter between passes so optimized builds also test both accesses.
    fn touch(addresses: [usize; 4]) -> u64 {
        let values = addresses.map(|addr| unsafe { (addr as *const u64).read_volatile() });
        let after_reads = TOTAL_VIOLATIONS.load(Ordering::Acquire);
        for (addr, value) in addresses.into_iter().zip(values) {
            unsafe { (addr as *mut u64).write_volatile(value + 1) };
        }
        after_reads
    }

    #[test]
    fn all_four_data_breakpoints_trap_reads_and_writes_until_disarmed() {
        install_handler();
        MAIN_TID.store(thread_id(), Ordering::Release);
        let mut words = Box::new([0u64; 4]);
        let addresses = std::array::from_fn(|i| std::ptr::addr_of_mut!(words[i]) as usize);
        STRICT_MAIN_NO_WORLD.store(true, Ordering::Release);
        sync(addresses);
        // A second thread can access the very same addresses without a
        // single step. The handler would pass its exception on to Windows.
        let other = std::thread::spawn(move || touch(addresses)).join();
        let reads = touch(addresses);
        sync([0; 4]);
        let armed = TOTAL_VIOLATIONS.load(Ordering::Acquire);
        // Keep recording enabled to catch a failed hardware disarm.
        let disarmed_reads = touch(addresses);
        STRICT_MAIN_NO_WORLD.store(false, Ordering::Release);
        MAIN_TID.store(0, Ordering::Release);
        assert_eq!(other.unwrap(), 0);
        assert_eq!(reads, 4);
        assert_eq!(armed, 8);
        assert_eq!(disarmed_reads, armed);
        assert_eq!(TOTAL_VIOLATIONS.load(Ordering::Acquire), armed);
        let mut hits = [0; 4];
        for slot in &SLOTS {
            if slot.state.load(Ordering::Acquire) == READY {
                assert_ne!(slot.frames[0].load(Ordering::Relaxed), 0);
                assert_ne!(slot.frames[1].load(Ordering::Relaxed), 0);
                hits[slot.kind.load(Ordering::Relaxed) as usize] += slot.count.load(Ordering::Relaxed);
            }
        }
        assert_eq!(hits, [2; 4]);
        assert_eq!(*words, [3; 4]);
    }

    #[test]
    fn concurrent_hits_share_a_slot_only_when_the_kind_and_entire_stack_match() {
        let slot = Slot::new();
        let frames = [42; DEPTH];
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    assert!(slot.matches(1, &frames));
                    slot.count.fetch_add(1, Ordering::Release);
                });
            }
        });
        assert_eq!(slot.count.load(Ordering::Acquire), 4);
        assert!(!slot.matches(2, &frames));
        let mut other = frames;
        other[DEPTH - 1] += 1;
        assert!(!slot.matches(1, &other));
    }
}
