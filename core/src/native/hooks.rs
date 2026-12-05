//! MinHook binding, used only by [`points`](crate::native::points): hooks are created
//! from dependency point declarations, enabled together, and removed again
//! only when startup is undone. Once startup succeeds they stay for the life of
//! the game process.
//!
//! [`create`] installs a plain detour (used for replacements and jumps).
//! [`observe`] installs an observer, the native code's, that calls Rust
//! before/after the original game function without a Rust frame on the stack
//! while it runs. There can be any number of them.
//!
//! An observer is the seam's: a plain Rust function given a [`Call`], the
//! observed call's arguments and result and the game's memory. The seam runs
//! it under [`guarded`](crate::base::guarded), so a panic in it is logged, the
//! player is told and the game ends, and never crosses into the game's code
//! (ADR framework-succeeds-or-fails-as-a-whole). Every other function the
//! game calls is marked `#[called_by_game]`, which does the same.
use crate::base::called_by_game;
use crate::{base::Result, native::memory::Memory};
use std::sync::Mutex;

extern "C" {
    fn MH_Initialize() -> i32;
    fn MH_CreateHook(target: *mut u8, detour: *mut u8, original: *mut *mut u8) -> i32;
    fn MH_RemoveHook(target: *mut u8) -> i32;
    fn MH_QueueEnableHook(target: *mut u8) -> i32;
    fn MH_ApplyQueued() -> i32;
    fn eu4h_observer_new(argc: u32, observers: usize, thunk: *mut usize) -> *mut Slot;
    fn eu4h_observer_setup(slot: *mut Slot, original: usize, before: Option<Native>, after: Option<Native>);
    fn eu4h_observer_seal();
    #[cfg(test)]
    fn eu4h_hook_frame_layout(out: *mut usize);
}
const MH_OK: i32 = 0;
const MH_ERROR_ALREADY_INITIALIZED: i32 = 1;

/// The native code's slot of one observed function.
#[repr(C)]
struct Slot {
    _private: [u8; 0],
}

/// Maximum number of observers combined on one target function, matching
/// `kObserverStates` in `native.cpp` so each observer has its own per-call
/// state word on the stack.
pub const MAX_OBSERVERS: usize = 8;

/// Byte length of each runtime observer stub emitted by `eu4h_observer_new`,
/// matching `kStub` in `native.cpp`.
pub const OBSERVER_STUB_LEN: usize = 32;

/// Arguments, result, and per-observer call state of an observed call, as the
/// native code fills them in; `fault` is 1 when the original left through an
/// exception, in which case `result` is meaningless. The original is called
/// with `args` as the "before" observers leave them. `observers` is the
/// `Observers` of the observed function, 0 in a test's frame.
#[repr(C)]
pub struct HookFrame {
    args: [usize; 12],
    result: usize,
    return_address: usize,
    observers: usize,
    fault: usize,
    state: [usize; MAX_OBSERVERS],
}

#[cfg(test)]
impl HookFrame {
    /// A call with these arguments, as a test gives an observer.
    pub fn new(args: &[usize]) -> Self {
        let mut all = [0; 12];
        all[..args.len()].copy_from_slice(args);
        Self { args: all, result: 0, return_address: 0, observers: 0, fault: 0, state: [0; MAX_OBSERVERS] }
    }

    /// The same call, returned from the original with `result`.
    pub fn returned(mut self, result: usize) -> Self {
        self.result = result;
        self
    }

    /// The same call, left through an exception.
    pub fn faulted(mut self) -> Self {
        self.fault = 1;
        self.result = !0;
        self
    }

    /// The same call, made from `return_address`.
    #[cfg(feature = "dev")]
    pub fn from(mut self, return_address: usize) -> Self {
        self.return_address = return_address;
        self
    }

    /// Argument `index` as the call now has it.
    pub fn arg(&self, index: usize) -> usize {
        self.args[index]
    }
}

/// A value an argument or a result is read as: the argument's register or
/// stack slot, cut to the type's size.
pub trait Word: Copy {
    fn from_word(word: usize) -> Self;
}

macro_rules! words {
    ($($t:ty),*) => {$(impl Word for $t {
        fn from_word(word: usize) -> Self {
            word as $t
        }
    })*};
}
words!(usize, isize, u64, i64, u32, i32, u16, i16, u8, i8);

impl Word for bool {
    fn from_word(word: usize) -> Self {
        word as u8 != 0
    }
}

impl<T> Word for *const T {
    fn from_word(word: usize) -> Self {
        word as *const T
    }
}

impl<T> Word for *mut T {
    fn from_word(word: usize) -> Self {
        word as *mut T
    }
}

/// What an observer is given: one call of the function it observes.
pub struct Call<'a> {
    frame: &'a mut HookFrame,
    memory: Memory,
    slot: usize,
}

impl<'a> Call<'a> {
    /// A call of a function in the game whose image is `memory`.
    #[cfg(test)]
    pub fn new(frame: &'a mut HookFrame, memory: Memory) -> Self {
        Self::at_slot(frame, memory, 0)
    }

    fn at_slot(frame: &'a mut HookFrame, memory: Memory, slot: usize) -> Self {
        Self { frame, memory, slot }
    }

    /// The game's memory.
    pub fn memory(&self) -> Memory {
        self.memory
    }

    /// Argument `index` (from 0), as a machine word.
    pub fn arg(&self, index: usize) -> usize {
        self.frame.args[index]
    }

    /// Argument `index` (from 0), read as `T`.
    pub fn arg_as<T: Word>(&self, index: usize) -> T {
        T::from_word(self.frame.args[index])
    }

    /// Changes argument `index` before the original is called with it; only
    /// a "before" observer's change reaches the original.
    pub fn set_arg(&mut self, index: usize, value: usize) {
        self.frame.args[index] = value;
    }

    /// This observer's per-call state word on the stack, zero-initialized on
    /// entry and isolated from other observers sharing the same target.
    pub fn state(&self) -> usize {
        self.frame.state[self.slot]
    }

    /// Stores a per-call state word for this observer's paired "after"
    /// callback (which always runs via `__finally`, even if the original
    /// unwinds through an exception).
    pub fn set_state(&mut self, value: usize) {
        self.frame.state[self.slot] = value;
    }

    /// What the original returned, `None` when it left through an exception;
    /// in a "before" observer, 0.
    pub fn result(&self) -> Option<usize> {
        (self.frame.fault == 0).then_some(self.frame.result)
    }

    /// The result read as `T`, `None` when the original left through an
    /// exception.
    pub fn result_as<T: Word>(&self) -> Option<T> {
        self.result().map(T::from_word)
    }

    /// Whether the original left through an exception.
    pub fn faulted(&self) -> bool {
        self.frame.fault != 0
    }

    /// Where the observed function returns to: in the code that called it.
    pub fn caller(&self) -> usize {
        self.frame.return_address
    }

    /// The function observed, by its address.
    pub fn observed(&self) -> Option<usize> {
        self.frame.observers().map(|o| o.target)
    }
}

/// A function the framework runs before or after every call of an observed
/// function.
pub type Observer = fn(&mut Call);

/// What the native code calls: the seam's own two functions.
type Native = extern "C" fn(*mut HookFrame);

/// One observer attached to a target function.
#[derive(Clone, Copy)]
pub struct ObservedEntry {
    pub what: &'static str,
    pub before: Option<Observer>,
    pub after: Option<Observer>,
}

/// Addresses produced when installing an observer hook on one target function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservedHook {
    pub thunk: usize,
    pub original: usize,
}

/// The observers of one function, the function, and the game it is in.
/// Never freed, as the native code's slot is not.
struct Observers {
    entries: &'static [ObservedEntry],
    target: usize,
    base: usize,
}

impl HookFrame {
    fn observers(&self) -> Option<&'static Observers> {
        unsafe { (self.observers as *const Observers).as_ref() }
    }
}

/// Runs `observer` on one call, guarded.
#[cfg(test)]
pub fn run(what: &str, frame: &mut HookFrame, memory: Memory, observer: Observer) {
    crate::base::guarded(what, || observer(&mut Call::new(frame, memory)));
}

fn run_slot(what: &str, frame: &mut HookFrame, memory: Memory, slot: usize, observer: Observer) {
    crate::base::guarded(what, || observer(&mut Call::at_slot(frame, memory, slot)));
}

#[called_by_game]
extern "C" fn before(frame: *mut HookFrame) {
    let frame = unsafe { &mut *frame };
    let Some(observers) = frame.observers() else { return };
    let memory = Memory { base: observers.base };
    for (slot, entry) in observers.entries.iter().enumerate() {
        if let Some(observer) = entry.before {
            run_slot(entry.what, frame, memory, slot, observer);
        }
    }
}

#[called_by_game]
extern "C" fn after(frame: *mut HookFrame) {
    let frame = unsafe { &mut *frame };
    let Some(observers) = frame.observers() else { return };
    let memory = Memory { base: observers.base };
    // Run after-observers in reverse (LIFO) order so paired before/after
    // observers nest cleanly like stack frames.
    for (slot, entry) in observers.entries.iter().enumerate().rev() {
        if let Some(observer) = entry.after {
            run_slot(entry.what, frame, memory, slot, observer);
        }
    }
}

struct Registry {
    targets: Vec<usize>,
}
static REGISTRY: Mutex<Registry> = Mutex::new(Registry { targets: Vec::new() });

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

fn create_locked(registry: &mut Registry, target: usize, detour: usize) -> Result<usize> {
    if registry.targets.contains(&target) {
        return Err(format!("duplicate hook on {target:#x}"));
    }
    if registry.targets.is_empty() {
        let code = unsafe { MH_Initialize() };
        if code != MH_OK && code != MH_ERROR_ALREADY_INITIALIZED {
            return Err(format!("MH_Initialize failed: {code}"));
        }
    }
    let mut original = std::ptr::null_mut();
    let code = unsafe { MH_CreateHook(target as *mut u8, detour as *mut u8, &mut original) };
    if code != MH_OK {
        return Err(format!("MH_CreateHook({target:#x}) failed: {code}"));
    }
    registry.targets.push(target);
    Ok(original as usize)
}

/// Installs `detour` on `target` and returns the trampoline to the original code.
/// Hooks are created disabled; [`enable_all`] turns them on together.
pub fn create(target: usize, detour: usize) -> Result<usize> {
    create_locked(&mut registry(), target, detour)
}

/// Observes a game function taking `argc` integer/pointer arguments, in the
/// game whose image is `memory`, with one or more combined observers.
pub fn observe_many(target: usize, argc: u32, memory: Memory, entries: &[ObservedEntry]) -> Result<ObservedHook> {
    if argc > 12 {
        return Err(format!("an observer forwards at most 12 arguments, not {argc}"));
    }
    if entries.is_empty() {
        return Err("cannot observe a function with no observers".into());
    }
    if entries.len() > MAX_OBSERVERS {
        return Err(format!("at most {MAX_OBSERVERS} observers can share one target, not {}", entries.len()));
    }
    let mut registry = registry();
    let entries: &'static [ObservedEntry] = Box::leak(entries.to_vec().into_boxed_slice());
    let observers: &'static Observers = Box::leak(Box::new(Observers { entries, target, base: memory.base }));
    let mut thunk = 0;
    let slot = unsafe { eu4h_observer_new(argc, observers as *const Observers as usize, &mut thunk) };
    if slot.is_null() {
        return Err("cannot make an observer's stub".into());
    }
    let original = create_locked(&mut registry, target, thunk)?;
    let has_before = entries.iter().any(|e| e.before.is_some());
    let has_after = entries.iter().any(|e| e.after.is_some());
    unsafe { eu4h_observer_setup(slot, original, has_before.then_some(self::before), has_after.then_some(self::after)) };
    Ok(ObservedHook { thunk, original })
}

/// Enables the hooks on `targets` in one step, with the game's threads
/// suspended once. The observers' stubs may run from then on, so no more
/// are written beside them.
pub fn enable(targets: &[usize]) -> Result<()> {
    unsafe { eu4h_observer_seal() };
    // Nothing queued: MinHook, perhaps never initialized, has nothing to apply.
    if targets.is_empty() {
        return Ok(());
    }
    for &target in targets {
        let code = unsafe { MH_QueueEnableHook(target as *mut u8) };
        if code != MH_OK {
            return Err(format!("MH_QueueEnableHook({target:#x}) failed: {code}"));
        }
    }
    match unsafe { MH_ApplyQueued() } {
        MH_OK => Ok(()),
        code => Err(format!("MH_ApplyQueued failed: {code}")),
    }
}

/// Removes a hook created by [`create`] or [`observe`], disabling it first if
/// it is enabled, which restores the original code. An observer's slot and
/// stub are not freed: a thread may still be in them.
pub fn remove(target: usize) {
    let mut registry = registry();
    let code = unsafe { MH_RemoveHook(target as *mut u8) };
    if code != MH_OK {
        log!("MH_RemoveHook({target:#x}) failed: {code}");
    }
    registry.targets.retain(|&t| t != target);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame the native observers fill in is laid out as Rust reads it.
    #[test]
    fn the_hook_frame_is_the_native_code_s() {
        let mut native = [0usize; 7];
        unsafe { eu4h_hook_frame_layout(native.as_mut_ptr()) };
        use std::mem::{offset_of, size_of};
        let ours = [
            size_of::<HookFrame>(),
            offset_of!(HookFrame, result),
            offset_of!(HookFrame, return_address),
            offset_of!(HookFrame, observers),
            offset_of!(HookFrame, fault),
            offset_of!(HookFrame, state),
            OBSERVER_STUB_LEN,
        ];
        assert_eq!(native, ours);
    }

    #[test]
    fn combined_observers_run_before_in_order_after_in_reverse_with_isolated_state() {
        static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
        fn first_before(call: &mut Call) {
            assert_eq!(call.state(), 0);
            call.set_state(100 + call.arg(0));
            EVENTS.lock().unwrap().push(format!("first_before:{}", call.state()));
        }
        fn first_after(call: &mut Call) {
            EVENTS.lock().unwrap().push(format!("first_after:{}", call.state()));
        }
        fn second_before(call: &mut Call) {
            assert_eq!(call.state(), 0);
            call.set_state(200 + call.arg(0));
            EVENTS.lock().unwrap().push(format!("second_before:{}", call.state()));
        }
        fn second_after(call: &mut Call) {
            EVENTS.lock().unwrap().push(format!("second_after:{}", call.state()));
        }

        EVENTS.lock().unwrap().clear();
        let entries = Box::leak(Box::new([
            ObservedEntry { what: "first", before: Some(first_before), after: Some(first_after) },
            ObservedEntry { what: "second", before: Some(second_before), after: Some(second_after) },
        ]));
        let observers = Box::leak(Box::new(Observers { entries, target: 0x1000, base: 0 }));
        let mut frame = HookFrame::new(&[7]);
        frame.observers = observers as *const Observers as usize;
        before(&mut frame);
        after(&mut frame);
        assert_eq!(*EVENTS.lock().unwrap(), ["first_before:107", "second_before:207", "second_after:207", "first_after:107"]);
    }

    fn reads(call: &mut Call) {
        let total = call.arg(0) + call.arg_as::<u32>(1) as usize + call.result().unwrap_or(1000);
        call.set_arg(2, total + call.memory().base);
    }

    /// An observer is a plain function a test calls with a frame of its own.
    #[test]
    fn an_observer_is_given_the_call_and_the_memory() {
        let mut frame = HookFrame::new(&[1, 0x1_0000_0002]).returned(30);
        run("reads", &mut frame, Memory { base: 400 }, reads);
        assert_eq!(frame.arg(2), 433);
        let mut frame = HookFrame::new(&[1, 2]).faulted();
        run("reads", &mut frame, Memory { base: 0 }, reads);
        assert_eq!(frame.arg(2), 1003);
    }

    fn panics(_: &mut Call) {
        panic!("boom");
    }

    /// A panic in an observer ends the game through the fatal path, named
    /// by what it observes, and goes no further.
    #[test]
    fn a_panic_in_an_observer_is_fatal() {
        let mut frame = HookFrame::new(&[]);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run("observed thing", &mut frame, Memory { base: 0 }, panics)));
        let payload = caught.unwrap_err();
        assert_eq!(payload.downcast_ref::<String>().map(String::as_str), Some("fatal: observed thing: boom"));
    }

    /// "C-unwind", so that the test's fatal path, which panics, may leave it.
    #[crate::base::called_by_game]
    extern "C-unwind" fn halves(value: usize) -> usize {
        assert!(value.is_multiple_of(2), "{value} is odd");
        value / 2
    }

    /// A function the game calls runs guarded: its panic takes the fatal path.
    #[test]
    fn a_panic_in_a_function_the_game_calls_is_fatal() {
        assert_eq!(halves(8), 4);
        let payload = std::panic::catch_unwind(|| halves(3)).unwrap_err();
        assert_eq!(payload.downcast_ref::<String>().map(String::as_str), Some("fatal: eu4_harmony_core::native::hooks::tests::halves: 3 is odd"));
    }

    /// Every function with a body that the game's code may call, an
    /// `extern` one, is marked `#[called_by_game]`, or is a naked stub that
    /// calls one through `call_rust!`: none can let a panic into the game's
    /// code. The proxy's bootstrap catches its own, as under the loader lock
    /// it cannot tell the player.
    #[test]
    fn every_function_the_game_calls_is_guarded() {
        fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).unwrap().map(std::result::Result::unwrap) {
                let path = entry.path();
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(path);
                }
            }
        }
        /// Whether `file` is a module built only for tests, such as the game's
        /// memory as a test lays it out: declared under `#[cfg(test)]` in
        /// its parent, whose stand-ins for the game's functions the game never
        /// calls.
        fn for_tests(src: &std::path::Path, file: &std::path::Path) -> bool {
            let mut cur = file;
            while let Some(dir) = cur.parent() {
                let stem = if cur.file_name().and_then(|s| s.to_str()) == Some("mod.rs") {
                    dir.file_name().and_then(|s| s.to_str())
                } else {
                    cur.file_stem().and_then(|s| s.to_str())
                };
                let search_dir = if cur.file_name().and_then(|s| s.to_str()) == Some("mod.rs") { dir.parent() } else { Some(dir) };
                if let (Some(parent_dir), Some(stem)) = (search_dir, stem) {
                    let parents = [parent_dir.join("mod.rs"), parent_dir.join("lib.rs"), parent_dir.with_extension("rs")];
                    let matched = parents.iter().filter_map(|p| std::fs::read_to_string(p).ok()).any(|text| {
                        let lines: Vec<&str> = text.lines().map(str::trim).collect();
                        lines.windows(2).any(|w| {
                            w[0] == "#[cfg(test)]"
                                && [format!("mod {stem};"), format!("pub mod {stem};"), format!("pub(crate) mod {stem};"), format!("pub(super) mod {stem};")]
                                    .iter()
                                    .any(|d| w[1] == d)
                        })
                    });
                    if matched {
                        return true;
                    }
                }
                if dir == src {
                    break;
                }
                cur = dir;
            }
            false
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        let mut bare = Vec::new();
        for file in files.into_iter().filter(|f| !for_tests(&src, f)) {
            let text = std::fs::read_to_string(&file).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            // A file's tests, at its end, call nothing of the game's.
            let tests = lines.windows(2).position(|w| w[0].trim() == "#[cfg(test)]" && w[1].starts_with("mod tests")).unwrap_or(lines.len());
            for (n, line) in lines[..tests].iter().enumerate() {
                let code = line.trim_start();
                let code = match code.strip_prefix("pub") {
                    Some(rest) if rest.starts_with('(') => rest.split_once(") ").map_or(code, |(_, after)| after),
                    Some(rest) => rest.trim_start(),
                    None => code,
                };
                let code = code.strip_prefix("unsafe ").unwrap_or(code);
                if !(code.starts_with("extern \"C\" fn ") || code.starts_with("extern \"system\" fn ")) || code.contains("eu4_harmony_bootstrap") {
                    continue;
                }
                // A declaration has no body.
                let ends = lines[n..].iter().find(|l| l.trim_end().ends_with('{') || l.trim_end().ends_with(';'));
                if ends.is_some_and(|l| l.trim_end().ends_with(';')) {
                    continue;
                }
                let attributes = lines[..n].iter().rev().map(|l| l.trim()).take_while(|l| l.starts_with("#[") || l.starts_with("//"));
                if !attributes.into_iter().any(|a| a == "#[called_by_game]" || a == "#[unsafe(naked)]") {
                    bare.push(format!("{}:{}", file.display(), n + 1));
                }
            }
        }
        assert!(bare.is_empty(), "functions the game calls that are not #[called_by_game]: {bare:#?}");
    }
}
