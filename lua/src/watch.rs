//! The time limit (ADR an-error-does-not-stop-an-extension): a stretch of Lua
//! that runs for more than [`LIMIT`] without waiting is stopped with an error.
//!
//! A count hook set for the whole stretch would slow Lua 5.4 by 50 to 80%
//! in tight loops, whatever its interval (measured 2026-11-03), so a thread
//! of its own watches instead, and only once the limit has passed sets a
//! hook on the running Lua thread, which raises the error at its next
//! instruction and at every one after until the stretch ends. `lua_sethook`
//! is the one Lua call made to be called from outside the thread running the
//! state. It sets the hook on that one thread, and Lua gives a thread the
//! hook only when it is made, so the sandbox's `coroutine.resume` and
//! `coroutine.wrap` tell the watcher which coroutine of the mod's own runs
//! ([`resume`]).
//!
//! The hook runs between Lua's instructions, so it cannot stop a call into
//! one of Lua's own C functions while that runs: a pattern that backtracks
//! without end in `string.find`, `match`, `gmatch` or `gsub`
//! (`s:find(".-.-.-.-x")` on a long `s`) holds the game until it returns.
//! Nothing can stop C code from another thread safely, and bounding the
//! matcher's work would take a matcher of the framework's own in place of
//! Lua's, which is not worth its cost. Other long C calls, such as building
//! a long string or sorting a large table, take time in proportion to their
//! data, which the memory limit bounds.
use mlua::ffi;
use std::{
    sync::Mutex,
    thread::ThreadId,
    time::{Duration, Instant},
};

/// The longest a stretch may run without waiting.
pub const LIMIT: Duration = Duration::from_secs(1);

/// How often the watcher looks.
const LOOK: Duration = Duration::from_millis(50);

/// The message of the error a stopped stretch raises.
pub const STOPPED: &str = "stopped: it ran for more than 1 s without waiting (the time limit)";

/// A stretch running: the Lua thread it runs on, and the one its error is
/// written on if that is another, since when, and whether the hook is set on
/// them. Or a coroutine of the mod's own it resumed, which runs within the
/// stretch and since its start.
struct Running<T> {
    thread: T,
    state: usize,
    also: Option<usize>,
    since: Instant,
    hooked: bool,
    coroutine: bool,
}

impl<T> Running<T> {
    fn set_hooks(&self, on: bool, hook: &mut impl FnMut(usize, bool)) {
        hook(self.state, on);
        if let Some(also) = self.also {
            hook(also, on);
        }
    }
}

/// Deterministic ledger tracking active Lua stretches and resumed coroutines,
/// inherited deadlines, and per-`lua_State*` hook reference counts behind a
/// hook callback seam.
struct WatchLedger<T> {
    running: Vec<Running<T>>,
}

impl<T> WatchLedger<T> {
    const fn new() -> Self {
        Self { running: Vec::new() }
    }
}

impl<T: Copy + Eq> WatchLedger<T> {
    /// Whether any active entry still requires the timeout hook on `state`.
    fn is_hooked(&self, state: usize) -> bool {
        self.running.iter().any(|r| r.hooked && (r.state == state || r.also == Some(state)))
    }

    /// Clears the timeout hook on `state` only when no remaining active entry
    /// still requires it.
    fn unhook_if_clear(&self, state: usize, hook: &mut impl FnMut(usize, bool)) {
        if !self.is_hooked(state) {
            hook(state, false);
        }
    }

    fn start(&mut self, thread: T, state: usize, also: Option<usize>, now: Instant, hook: &mut impl FnMut(usize, bool)) {
        // A nested stretch (such as `spawn` running until its first wait) shares
        // its caller's synchronous turn on the game thread, so it inherits the
        // outer deadline instead of resetting the time limit.
        let outer = self.running.iter().rev().find(|r| r.thread == thread);
        let since = outer.map_or(now, |o| o.since.min(now));
        let hooked = outer.is_some_and(|o| o.hooked) || self.is_hooked(state) || also.is_some_and(|a| self.is_hooked(a));
        let entry = Running { thread, state, also, since, hooked, coroutine: false };
        if hooked {
            entry.set_hooks(true, hook);
        } else {
            self.unhook_if_clear(state, hook);
            if let Some(also) = also {
                self.unhook_if_clear(also, hook);
            }
        }
        self.running.push(entry);
    }

    fn end(&mut self, thread: T, hook: &mut impl FnMut(usize, bool)) -> bool {
        let mut stopped = false;
        while let Some(at) = self.running.iter().rposition(|r| r.thread == thread) {
            let entry = self.running.remove(at);
            if entry.hooked {
                self.unhook_if_clear(entry.state, hook);
                if let Some(also) = entry.also {
                    self.unhook_if_clear(also, hook);
                }
                stopped = true;
            }
            if !entry.coroutine {
                break;
            }
        }
        stopped
    }

    fn resume(&mut self, thread: T, state: usize, hook: &mut impl FnMut(usize, bool)) {
        let Some(outer) = self.running.iter().rev().find(|r| r.thread == thread) else { return };
        let since = outer.since;
        let hooked = outer.hooked || self.is_hooked(state);
        hook(state, hooked);
        self.running.push(Running { thread, state, also: None, since, hooked, coroutine: true });
    }

    fn resumed(&mut self, thread: T, state: usize, hook: &mut impl FnMut(usize, bool)) {
        let Some(at) = self.running.iter().rposition(|r| r.thread == thread && r.coroutine && r.state == state) else { return };
        if self.running.remove(at).hooked {
            self.unhook_if_clear(state, hook);
        }
    }

    fn tick(&mut self, now: Instant, limit: Duration, hook: &mut impl FnMut(usize, bool)) {
        // Every entry past the limit, including stretches waiting for one they
        // started or a coroutine they resumed, raises the error as soon as it
        // runs again.
        for entry in &mut self.running {
            if !entry.hooked && now.saturating_duration_since(entry.since) > limit {
                entry.hooked = true;
                entry.set_hooks(true, hook);
            }
        }
    }
}

/// The stretches running and the coroutines they resumed, the innermost of
/// each thread last: a stretch may start another, as `spawn` does, which
/// runs until it first waits. In the game only the main thread runs Lua;
/// tests run several.
static LEDGER: Mutex<WatchLedger<ThreadId>> = Mutex::new(WatchLedger::new());

fn ledger() -> std::sync::MutexGuard<'static, WatchLedger<ThreadId>> {
    LEDGER.lock().unwrap_or_else(|e| e.into_inner())
}

/// Sets the hook on `state`, or takes it off.
fn native_hook(state: usize, on: bool) {
    let state = state as *mut ffi::lua_State;
    match on {
        true => unsafe { ffi::lua_sethook(state, Some(time_up), ffi::LUA_MASKCOUNT, 1) },
        false => unsafe { ffi::lua_sethook(state, None, 0, 0) },
    }
}

/// RAII guard for a watched Lua stretch: guarantees [`end`] runs even if the
/// guarded Rust code returns early or unwinds.
pub struct WatchGuard {
    active: bool,
}

impl WatchGuard {
    pub fn start(state: *const std::ffi::c_void, also: Option<*const std::ffi::c_void>) -> Self {
        start(state, also);
        Self { active: true }
    }

    /// Ends the watched stretch and returns whether the time limit stopped it.
    pub fn finish(mut self) -> bool {
        self.active = false;
        end()
    }
}

impl Drop for WatchGuard {
    fn drop(&mut self) {
        if self.active {
            let _ = end();
        }
    }
}

/// Ensures the background Lua time-limit watcher thread is running.
/// Returns an I/O error if spawning the thread fails so callers can log it;
/// subsequent calls retry spawning instead of permanently disabling the limit.
pub fn ensure_started() -> std::io::Result<()> {
    static STARTED: Mutex<bool> = Mutex::new(false);
    let mut started = STARTED.lock().unwrap_or_else(|e| e.into_inner());
    if *started {
        return Ok(());
    }
    std::thread::Builder::new().name("eu4-harmony lua watch".into()).spawn(watch)?;
    *started = true;
    Ok(())
}

/// A stretch begins on the Lua thread `state` (a `lua_State*`), its error to
/// be written on `also`: mlua writes it as text on the thread that resumed
/// the stretch, which runs the error's `__tostring`, if it has one, there. A
/// thread Lua made while the hook was set has it too, from its maker; it is
/// taken off unless an enclosing entry still requires the hook on it.
pub fn start(state: *const std::ffi::c_void, also: Option<*const std::ffi::c_void>) {
    let _ = ensure_started();
    let mut all = ledger();
    let here = std::thread::current().id();
    all.start(here, state as usize, also.map(|p| p as usize), Instant::now(), &mut native_hook);
}

/// The stretch has ended; whether the time limit stopped it. The hook, if
/// set, is taken off here, before the state runs anything else, and not
/// before; so is that of every coroutine it resumed that an error left
/// behind, provided no enclosing entry still requires a hook on that state.
pub fn end() -> bool {
    let mut all = ledger();
    let here = std::thread::current().id();
    all.end(here, &mut native_hook)
}

/// The running stretch resumes `state`, a coroutine of the mod's own, which
/// is watched as the stretch, with the hook set on it when it is set on the
/// stretch or already required by an enclosing entry for `state`.
pub fn resume(state: *const std::ffi::c_void) {
    let mut all = ledger();
    let here = std::thread::current().id();
    all.resume(here, state as usize, &mut native_hook);
}

/// Whether `state` currently has an active timeout hook recorded by the
/// watcher.
pub fn is_state_hooked(state: *const std::ffi::c_void) -> bool {
    ledger().is_hooked(state as usize)
}

/// The coroutine `state` resumed has given control back, by yielding,
/// returning or an error.
pub fn resumed(state: *const std::ffi::c_void) {
    let mut all = ledger();
    let here = std::thread::current().id();
    all.resumed(here, state as usize, &mut native_hook);
}

fn watch() {
    loop {
        std::thread::sleep(LOOK);
        ledger().tick(Instant::now(), LIMIT, &mut native_hook);
    }
}

/// The hook: the error, which unwinds the stretch to the host as any error
/// does. It stays set until the stretch ends, so an error caught by `pcall`
/// is raised again at the next instruction, and the stretch cannot go on.
unsafe extern "C-unwind" fn time_up(state: *mut ffi::lua_State, _: *mut ffi::lua_Debug) {
    ffi::lua_pushlstring(state, STOPPED.as_ptr().cast(), STOPPED.len());
    ffi::lua_error(state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct FakeHooks {
        active: HashMap<usize, bool>,
        calls: Vec<(usize, bool)>,
    }

    impl FakeHooks {
        fn hook(&mut self, state: usize, on: bool) {
            self.active.insert(state, on);
            self.calls.push((state, on));
        }

        fn is_on(&self, state: usize) -> bool {
            self.active.get(&state).copied().unwrap_or(false)
        }
    }

    #[test]
    fn nested_spawn_inherits_outer_deadline_and_propagates_timeout_hook() {
        let mut ledger = WatchLedger::<u32>::new();
        let mut hooks = FakeHooks::default();
        let t0 = Instant::now();

        ledger.start(1, 0x100, Some(0x900), t0, &mut |s, on| hooks.hook(s, on));
        assert!(!hooks.is_on(0x100));
        assert!(!hooks.is_on(0x900));

        // Nested spawn starts 600 ms later; it inherits t0 rather than resetting the limit.
        ledger.start(1, 0x200, None, t0 + Duration::from_millis(600), &mut |s, on| hooks.hook(s, on));
        ledger.tick(t0 + Duration::from_millis(1000), LIMIT, &mut |s, on| hooks.hook(s, on));
        assert!(!hooks.is_on(0x100));
        assert!(!hooks.is_on(0x200));

        // 1 ms past t0 + LIMIT, both outer and inner stretches get hooked.
        ledger.tick(t0 + Duration::from_millis(1001), LIMIT, &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x100));
        assert!(hooks.is_on(0x900));
        assert!(hooks.is_on(0x200));

        // Ending inner stretch unhooks inner state while keeping outer hooked.
        assert!(ledger.end(1, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x200));
        assert!(hooks.is_on(0x100));
        assert!(hooks.is_on(0x900));

        // Ending outer stretch unhooks outer and `also`.
        assert!(ledger.end(1, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x100));
        assert!(!hooks.is_on(0x900));
    }

    #[test]
    fn self_resumed_coroutine_cannot_clear_enclosing_timeout_hook() {
        let mut ledger = WatchLedger::<u32>::new();
        let mut hooks = FakeHooks::default();
        let t0 = Instant::now();

        ledger.start(1, 0x100, None, t0, &mut |s, on| hooks.hook(s, on));
        ledger.tick(t0 + Duration::from_millis(1001), LIMIT, &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x100));

        // Coroutine attempts to resume the already-hooked enclosing state itself.
        ledger.resume(1, 0x100, &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x100));
        ledger.resumed(1, 0x100, &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x100), "enclosing stretch still requires timeout hook on 0x100");

        assert!(ledger.end(1, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x100));
    }

    #[test]
    fn ending_stretch_unwinds_and_unhooks_abandoned_coroutines_only_for_its_own_thread() {
        let mut ledger = WatchLedger::<u32>::new();
        let mut hooks = FakeHooks::default();
        let t0 = Instant::now();

        // Thread 1 starts a stretch and resumes two nested coroutines, one of which
        // shares a state with an active stretch on thread 2.
        ledger.start(1, 0x100, None, t0, &mut |s, on| hooks.hook(s, on));
        ledger.start(2, 0x300, None, t0, &mut |s, on| hooks.hook(s, on));
        ledger.resume(1, 0x200, &mut |s, on| hooks.hook(s, on));
        ledger.resume(1, 0x300, &mut |s, on| hooks.hook(s, on));

        ledger.tick(t0 + Duration::from_millis(1001), LIMIT, &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x100) && hooks.is_on(0x200) && hooks.is_on(0x300));

        // Thread 1 unwinds without calling `resumed`: 0x100 and 0x200 clear, while
        // 0x300 stays hooked because thread 2 still holds it.
        assert!(ledger.end(1, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x100));
        assert!(!hooks.is_on(0x200));
        assert!(hooks.is_on(0x300));

        // Thread 1 now has nothing left on its stack.
        assert!(!ledger.end(1, &mut |s, on| hooks.hook(s, on)));

        // Ending thread 2 clears 0x300.
        assert!(ledger.end(2, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x300));
    }

    #[test]
    fn starting_a_fresh_stretch_inside_an_already_hooked_outer_stretch_keeps_hooks_on() {
        let mut ledger = WatchLedger::<u32>::new();
        let mut hooks = FakeHooks::default();
        let t0 = Instant::now();

        ledger.start(1, 0x100, None, t0, &mut |s, on| hooks.hook(s, on));
        ledger.tick(t0 + Duration::from_millis(1001), LIMIT, &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x100));

        // A nested spawn starting after the outer stretch timed out is hooked immediately.
        ledger.start(1, 0x200, None, t0 + Duration::from_millis(1010), &mut |s, on| hooks.hook(s, on));
        assert!(hooks.is_on(0x200));
        assert!(ledger.end(1, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x200));
        assert!(hooks.is_on(0x100));
        assert!(ledger.end(1, &mut |s, on| hooks.hook(s, on)));
        assert!(!hooks.is_on(0x100));
    }

    // Exercises `mlua`'s C Lua state creation, which Miri cannot run via FFI.
    #[cfg(not(miri))]
    #[test]
    fn watch_guard_drop_clears_entry_even_without_finish() {
        let lua = mlua::Lua::new();
        let main = crate::sandbox::main_state(&lua);
        {
            let _guard = WatchGuard::start(main, None);
            assert!(ledger().running.iter().any(|r| r.state == main as usize));
        }
        assert!(!ledger().running.iter().any(|r| r.state == main as usize));
        assert!(!end());
    }
}
