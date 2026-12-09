//! Where the day goes into the interface's or the graphics' code (a
//! developer build with `[crossings] enabled = true`; a player build has none
//! of this), for off-main-thread simulation: each crossing (GLOSSARY)
//! a day or autosave reaches, by its call stack and how often.
//!
//! While the daily update runs on the main thread, between two of the game's
//! points for a frame inside a day (`0x769ea0`), the code of the interface and
//! the graphics is not executable: the game's own (`eu4\source\graphics`), the
//! engine's GUI and graphics, its graphics back end, animation, particles and
//! sound, and `d3d9.dll` and `d3dx9_43.dll`. A call into it stops at an
//! exception handler, which counts the call's stack and makes that page
//! executable again for the rest of the stretch; at the next point, and at
//! the day's end, every page is executable again, and the next stretch
//! begins with them all not. So each crossing is counted at least once in a
//! stretch it comes in, the first call into each page of it; a crossing into
//! a page an earlier one opened in the same stretch is not seen, which many
//! days make up for. What the day writes of the interface's data without
//! calling its code is not seen at all.
//!
//! dev.toml's `[crossings]` says how many days pass between two reports in
//! the framework log (`report-every`), each the stacks counted since the
//! start, most first.
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::memory::PAGE;
use eu4_harmony_core_native::objects::campaign::functions::{DAILY_UPDATE, DAILY_UPDATE_BYTES, DO_AUTOSAVE, DO_AUTOSAVE_BYTES};
use eu4_harmony_core_native::points::Point;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{AddVectoredExceptionHandler, RtlLookupFunctionEntry, CONTEXT, EXCEPTION_POINTERS};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_EXECUTE_READ, PAGE_READONLY};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;

const FRAMES: usize = 32;
const STACKS: usize = 4096;

/// The code of the interface, graphics, and SDL window/input subsystem in
/// `eu4.exe`, as RVAs: the game's `eu4\source\graphics\` and the code after it
/// up to the engine's (no source file named there, the units' models among it),
/// the engine's graphics and GUI (`clausewitzlib\graphics`), its animation,
/// sound, particles and graphics back end (`pdx_anim`, `pdx_audio`,
/// `pdx_particle`, `pdx_gfx`), plus SDL's video/window/mouse core
/// (`0x174f000..0x1755000`) and Windows IME/keyboard/window/cursor backend
/// (`0x1764000..0x1769000`)—deliberately excluding `operator delete`
/// (`0x17394f0`), SDL's Windows mutex/semaphore/condvar primitives
/// (`0x17559c0..0x1755fff`), `SDL_free` (`0x175da20`), and SDL thread/TLS
/// helpers (`0x1761000..0x1764000`).
const GAME_RANGES: [(usize, usize); 6] =
    [(0xde6000, 0x14a6000), (0x14d9000, 0x1500000), (0x1540000, 0x1640000), (0x169e000, 0x16fb000), (0x174f000, 0x1755000), (0x1764000, 0x1769000)];
/// Functions in those ranges that are no part of the interface or the
/// graphics, read in the code: a spin wait (`SwitchToThread`) the parallel
/// stages and the flags take, a clock, a string's helper, a number's
/// formatting, and a table of the tick profiler's. A call into them opens
/// their page and is not counted.
const NOT_PRESENTATION: [usize; 5] = [
    eu4_harmony_core_native::objects::application::functions::SPIN,
    0x15e4f00,
    0x16f7a20,
    eu4_harmony_core_native::objects::application::functions::CRT_SSCANF,
    0x1580370,
];
/// Modules whose code is the graphics' too.
const MODULES: [&str; 2] = ["d3d9.dll", "d3dx9_43.dll"];

/// One stack counted.
struct Stack {
    frames: [u64; FRAMES],
    count: u64,
    thread: u32,
    date: i32,
}

/// The ranges made not executable, as addresses: start, end, and the
/// protection each page goes back to.
static RANGES: OnceLock<Vec<(usize, usize)>> = OnceLock::new();
static STACKS_SEEN: Mutex<Vec<Stack>> = Mutex::new(Vec::new());
/// A stretch is on: the pages were made not executable.
static ON: AtomicBool = AtomicBool::new(false);
/// Nesting depth of active scanned world operations (`DAILY_UPDATE` and
/// `DO_AUTOSAVE`).
static ACTIVE_DEPTH: AtomicU32 = AtomicU32::new(0);
static DAYS: AtomicUsize = AtomicUsize::new(0);
static AUTOSAVES: AtomicUsize = AtomicUsize::new(0);
static FAULTS: AtomicU64 = AtomicU64::new(0);
static STRETCHES: AtomicU64 = AtomicU64::new(0);
static DATE: AtomicU32 = AtomicU32::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
static SIM_CONFLICT_LOGGED: AtomicBool = AtomicBool::new(false);

fn report_every() -> usize {
    super::options::options().crossings.report_every.max(1)
}

/// The code ranges, found once: `eu4.exe`'s and each module's code section.
fn ranges() -> &'static [(usize, usize)] {
    RANGES.get_or_init(|| {
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        BASE.store(base, Ordering::Relaxed);
        let mut out: Vec<(usize, usize)> = GAME_RANGES.iter().map(|&(lo, hi)| (base + lo, base + hi)).collect();
        for module in MODULES {
            let name: Vec<u16> = module.encode_utf16().chain([0]).collect();
            let at = unsafe { GetModuleHandleW(name.as_ptr()) } as usize;
            if at == 0 {
                log!("crossings: {module} is not loaded, its code is not watched");
                continue;
            }
            // The module's .text: from its section table.
            let image = unsafe { std::slice::from_raw_parts(at as *const u8, PAGE) };
            let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().unwrap_or_default()) as usize;
            let sections = u16::from_le_bytes([image[pe + 6], image[pe + 7]]) as usize;
            let table = pe + 24 + u16::from_le_bytes([image[pe + 20], image[pe + 21]]) as usize;
            for i in 0..sections {
                let s = table + 40 * i;
                let characteristics = u32::from_le_bytes(image[s + 36..s + 40].try_into().unwrap_or_default());
                // IMAGE_SCN_MEM_EXECUTE
                if characteristics & 0x2000_0000 != 0 {
                    let va = u32::from_le_bytes(image[s + 12..s + 16].try_into().unwrap_or_default()) as usize;
                    let size = u32::from_le_bytes(image[s + 8..s + 12].try_into().unwrap_or_default()) as usize;
                    out.push((at + va, (at + va + size + PAGE - 1) & !(PAGE - 1)));
                }
            }
        }
        out
    })
}

fn protect_all(protection: u32) {
    for &(lo, hi) in ranges() {
        let mut old = 0u32;
        unsafe { VirtualProtect(lo as _, hi - lo, protection, &mut old) };
    }
}

fn watched(address: usize) -> bool {
    ranges().iter().any(|&(lo, hi)| (lo..hi).contains(&address))
}

/// The return addresses of the calls `context` is in, its own address
/// first.
fn frames(context: &CONTEXT) -> [u64; FRAMES] {
    let mut out = [0u64; FRAMES];
    eu4_harmony_core_base::stack::walk(context, &mut out);
    out
}

const CONTINUE_EXECUTION: i32 = -1;
const CONTINUE_SEARCH: i32 = 0;

#[called_by_game]
unsafe extern "system" fn handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    let (record, context) = (&*(*info).ExceptionRecord, &*(*info).ContextRecord);
    // An execution of a page that is not executable.
    if record.ExceptionCode != EXCEPTION_ACCESS_VIOLATION || record.NumberParameters < 2 || record.ExceptionInformation[0] != 8 {
        return CONTINUE_SEARCH;
    }
    let address = record.ExceptionInformation[1];
    if !watched(address) {
        return CONTINUE_SEARCH;
    }
    let mut old = 0u32;
    VirtualProtect((address & !(PAGE - 1)) as _, PAGE, PAGE_EXECUTE_READ, &mut old);
    let base = BASE.load(Ordering::Relaxed);
    let mut image = 0u64;
    let entry = RtlLookupFunctionEntry(address as u64, &mut image, std::ptr::null_mut());
    if !entry.is_null() && image as usize == base && NOT_PRESENTATION.contains(&((*entry).BeginAddress as usize)) {
        return CONTINUE_EXECUTION;
    }
    if !ON.load(Ordering::Acquire) {
        // The stretch ended while this call was on its way.
        return CONTINUE_EXECUTION;
    }
    FAULTS.fetch_add(1, Ordering::Relaxed);
    let frames = frames(context);
    let thread = GetCurrentThreadId();
    let mut stacks = STACKS_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = stacks.iter_mut().find(|s| s.frames == frames && s.thread == thread) {
        s.count += 1;
    } else if stacks.len() < STACKS {
        stacks.push(Stack { frames, count: 1, thread, date: DATE.load(Ordering::Relaxed) as i32 });
    }
    CONTINUE_EXECUTION
}

thread_local! {
    /// Per-thread stack of prior `ON` states saved by [`enter_scan`] and
    /// restored by [`exit_scan`], preventing underflow on unwind and ensuring
    /// nested scans (such as `DO_AUTOSAVE` invoked during a `CheckFrame`
    /// pause) re-arm page protection cleanly.
    static SCAN_STACK: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

/// A scanned stretch begins: from the start of a day or autosave, and as each
/// check for a frame inside a day returns.
fn begin() {
    if ACTIVE_DEPTH.load(Ordering::Acquire) > 0 {
        STRETCHES.fetch_add(1, Ordering::Relaxed);
        protect_all(PAGE_READONLY);
        ON.store(true, Ordering::Release);
    }
}

/// A stretch ends: at each check for a frame, and at the day's or autosave's end.
fn end() {
    if ON.swap(false, Ordering::AcqRel) {
        protect_all(PAGE_EXECUTE_READ);
    }
}

/// The daily update begins (`DAILY_UPDATE`).
fn daily_before(call: &mut Call) {
    enter_scan(&call.memory());
}

/// The daily update has returned (`DAILY_UPDATE`).
fn daily_after(_call: &mut Call) {
    exit_scan(false);
}

/// An autosave begins (`DO_AUTOSAVE`).
fn autosave_before(call: &mut Call) {
    enter_scan(&call.memory());
}

/// An autosave has returned (`DO_AUTOSAVE`).
fn autosave_after(_call: &mut Call) {
    exit_scan(true);
}

/// Enters a scanned world operation (`DAILY_UPDATE` or `DO_AUTOSAVE`).
fn enter_scan(m: &eu4_harmony_core_native::memory::Memory) {
    if !eu4_harmony_core_base::is_world_thread() {
        return;
    }
    if eu4_harmony_core_base::is_sim_thread() {
        // Process-wide PAGE_READONLY would fault the OS main thread during
        // concurrent L1 drawing and hide real simulation-thread crossings.
        if !SIM_CONFLICT_LOGGED.swap(true, Ordering::Relaxed) {
            log!("crossings: disabled while the simulation thread runs concurrently; add \"drawing-thread\" to dev.toml [game-paths] to count day crossings");
        }
        return;
    }
    if let Ok(w) = eu4_harmony_core_world::world_context_any(m) {
        DATE.store(w.date as u32, Ordering::Relaxed);
    }
    let was_on = ON.load(Ordering::Acquire);
    SCAN_STACK.with(|s| s.borrow_mut().push(was_on));
    ACTIVE_DEPTH.fetch_add(1, Ordering::AcqRel);
    if !was_on {
        begin();
    }
}

/// Exits a scanned world operation (`DAILY_UPDATE` or `DO_AUTOSAVE`).
fn exit_scan(is_autosave: bool) {
    if !eu4_harmony_core_base::is_world_thread() || eu4_harmony_core_base::is_sim_thread() {
        return;
    }
    let Some(was_on) = SCAN_STACK.with(|s| s.borrow_mut().pop()) else {
        return;
    };
    ACTIVE_DEPTH.fetch_sub(1, Ordering::AcqRel);
    if !was_on {
        end();
    }
    if is_autosave {
        let autosaves = AUTOSAVES.fetch_add(1, Ordering::Relaxed) + 1;
        log!("crossings: scanned autosave #{autosaves}");
        return;
    }
    let days = DAYS.fetch_add(1, Ordering::Relaxed) + 1;
    if days.is_multiple_of(report_every()) {
        report(days);
    }
}

/// The check for a frame inside a day begins (`drawing`, which hooks it).
pub fn check_before() {
    if eu4_harmony_core_base::is_world_thread() && !eu4_harmony_core_base::is_sim_thread() {
        end();
    }
}

/// The check for a frame inside a day returns.
pub fn check_after() {
    if eu4_harmony_core_base::is_world_thread() && !eu4_harmony_core_base::is_sim_thread() {
        begin();
    }
}

fn report(days: usize) {
    let stacks = STACKS_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let main = eu4_harmony_core_base::main_thread();
    let sim = eu4_harmony_core_base::sim_thread();
    let mut order: Vec<&Stack> = stacks.iter().collect();
    order.sort_by_key(|s| std::cmp::Reverse(s.count));
    log!(
        "crossings after {days} day(s): {} stacks, {} calls into the interface's or the graphics' code in {} stretches",
        stacks.len(),
        FAULTS.load(Ordering::Relaxed),
        STRETCHES.load(Ordering::Relaxed)
    );
    for s in order {
        let thread = if s.thread == main {
            "main".to_string()
        } else if sim != 0 && s.thread == sim {
            "sim".to_string()
        } else {
            format!("thread {}", s.thread)
        };
        let date = eu4_harmony_remote::Date(s.date).to_string();
        log!("crossing: {} time(s), {thread}, first {date}: {}", s.count, eu4_harmony_core_base::stack::describe(&s.frames));
    }
}

/// The handler, installed as startup installs the points.
pub fn start() {
    let _ = ranges();
    if unsafe { AddVectoredExceptionHandler(1, Some(handler)) }.is_null() {
        log!("crossings: no exception handler, nothing is counted");
        return;
    }
    log!("crossings: watching the day's calls into {} code ranges, a report every {} day(s)", ranges().len(), report_every());
}

/// Observes the daily update (combined with `session::day`'s observer on
/// `DAILY_UPDATE`) and `DO_AUTOSAVE` (`0x5cbb00`), the two game entries
/// offloaded to the simulation thread. The check for a frame inside a day is
/// still observed via `probes` by `render::drawing`, which calls
/// [`check_before`] and [`check_after`].
pub fn points() -> Vec<Point> {
    vec![
        Point::observe(DAILY_UPDATE, DAILY_UPDATE_BYTES, "crossings: daily update", 1, Some(daily_before), Some(daily_after)),
        Point::observe(DO_AUTOSAVE, DO_AUTOSAVE_BYTES, "crossings: autosave", 0, Some(autosave_before), Some(autosave_after)),
    ]
}
