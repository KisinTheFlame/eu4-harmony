//! Bounded event collection on the game's clock, with deterministic replay.
//! Hot calls keep timestamps and associations only; report calculation happens
//! after taking the collection out of the lock. No game memory is read here.
//!
//! External edges sit behind two narrow internal seams:
//! - [`Clock`]: the game's monotonic instant ([`RealClock`]) or a controlled
//!   clock in tests;
//! - [`ProbePoster`]: Win32 `PostMessageW` ([`Win32Poster`]) or an in-memory
//!   recorder in tests.
//!
//! Both window collection and asynchronous input-probe state live inside one
//! [`Collector`] so the entire lifecycle is driven and verified through one
//! interface all the way to [`Report`].
use eu4_harmony_core_base::thread_id;
use eu4_harmony_core_native::probes::{Interaction, InteractionStart, SealedSubmission, Submission};
use eu4_harmony_core_world::{fail, GResult, Status};
use eu4_harmony_remote::performance::{Observed, Report};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Condvar, Mutex,
    },
    time::{Duration, Instant},
};

mod account;
mod interaction;
mod overlap;

/// At 144 submissions/s this holds ten minutes plus updates and day events.
/// A higher frame rate limit or unlimited drawing may exceed it; overflow is explicit in the report.
const MAX_EVENTS: usize = 262_144;

/// Virtual key and scan code (`VK_F15`, scan `0x66`) posted asynchronously to
/// measure real Windows-queue -> WndProc -> `0x830fd0` -> Present latency
/// without triggering any in-game hotkey or disturbing the virtual cursor.
const PROBE_VK: usize = 0x7E;
const PROBE_SCAN: isize = 0x66;
const PROBE_KEYDOWN_LPARAM: isize = 1 | (PROBE_SCAN << 16);
const PROBE_KEYUP_LPARAM: isize = 1 | (PROBE_SCAN << 16) | (1 << 30) | (1 << 31);

/// Lock-free hot-path probe phase mirror (`PROBE_OFF`: disabled,
/// `PROBE_ACTIVE`: enabled and watching `VK_F15` arrivals,
/// `PROBE_AWAITING_CONSUME`: pumped and waiting for `0x830fd0` return).
const PROBE_OFF: u8 = 0;
const PROBE_ACTIVE: u8 = 1;
const PROBE_AWAITING_CONSUME: u8 = 2;

/// The clock the collection reads at its edge.
trait Clock {
    fn now(&self) -> Instant;
}

/// The game's monotonic clock.
struct RealClock;

impl Clock for RealClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// The asynchronous Win32 input-probe edge.
trait ProbePoster {
    /// Posts one probe key pair to `hwnd_raw`, returning whether the initial
    /// keydown message was accepted by the queue.
    fn post_probe(&self, hwnd_raw: isize) -> bool;
}

struct Win32Poster;

impl ProbePoster for Win32Poster {
    fn post_probe(&self, hwnd_raw: isize) -> bool {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_KEYDOWN, WM_KEYUP};
        let hwnd = hwnd_raw as HWND;
        let posted = unsafe { PostMessageW(hwnd, WM_KEYDOWN, PROBE_VK, PROBE_KEYDOWN_LPARAM) } != 0;
        if posted {
            unsafe { PostMessageW(hwnd, WM_KEYUP, PROBE_VK, PROBE_KEYUP_LPARAM) };
        }
        posted
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Context {
    session: u64,
    speed: u32,
    paused: bool,
    target_us: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProbeStage {
    Posted,
    Pumped,
    Consumed,
    Prepared { target_update: u64 },
}

#[derive(Clone, Copy, Debug)]
struct InFlightProbe {
    id: u64,
    generation: u64,
    stage: ProbeStage,
}

struct ProbeState {
    active_gen: u64,
    stale_unpumped: u64,
    in_flight: Option<InFlightProbe>,
}

impl ProbeState {
    const fn new() -> Self {
        Self { active_gen: 0, stale_unpumped: 0, in_flight: None }
    }

    fn reset(&mut self, active_gen: u64) {
        self.active_gen = active_gen;
        self.stale_unpumped = 0;
        self.in_flight = None;
    }

    fn phase_flag(&self) -> u8 {
        if self.active_gen == 0 {
            PROBE_OFF
        } else if self.in_flight.is_some_and(|p| matches!(p.stage, ProbeStage::Pumped)) {
            PROBE_AWAITING_CONSUME
        } else {
            PROBE_ACTIVE
        }
    }
}

struct State {
    context: Option<Context>,
    generation: u64,
    window: Option<Window>,
    probe: ProbeState,
}

impl State {
    const fn new() -> Self {
        Self { context: None, generation: 0, window: None, probe: ProbeState::new() }
    }
}

struct Window {
    generation: u64,
    began: Instant,
    seconds: u32,
    input_probe: bool,
    initial: Context,
    current: Context,
    next_update: u64,
    next_input: u64,
    prepared: Option<u64>,
    events: Vec<Event>,
    dropped: u64,
    truncated_at: Option<u64>,
    observed: Observed,
    overlap: overlap::Overlap,
    local: interaction::Local,
    capacity: usize,
}

impl Window {
    fn new(generation: u64, began: Instant, seconds: u32, input_probe: bool, context: Context, capacity: usize) -> Self {
        Self {
            generation,
            began,
            seconds,
            input_probe,
            initial: context,
            current: context,
            next_update: 0,
            next_input: 0,
            prepared: None,
            events: Vec::with_capacity(capacity),
            dropped: 0,
            truncated_at: None,
            observed: Observed::default(),
            overlap: overlap::Overlap::default(),
            local: interaction::Local::default(),
            capacity,
        }
    }

    fn elapsed(&self, now: Instant) -> u64 {
        micros(now.saturating_duration_since(self.began))
    }

    fn deadline(&self) -> u64 {
        u64::from(self.seconds) * 1_000_000
    }

    fn push(&mut self, at: u64, kind: Kind) {
        self.local.observe(kind);
        match &kind {
            Kind::DayEnds { faulted: false, .. } => {
                self.observed.completed_days += 1;
                if eu4_harmony_core_base::is_sim_thread() {
                    self.overlap.day_finished(at, thread_id());
                }
            }
            Kind::Submitted { success: true, .. } => self.observed.successful_submissions += 1,
            Kind::Submitted { success: false, .. } => self.observed.failed_submissions += 1,
            Kind::Prepared { .. } => {
                self.observed.prepared_updates += 1;
                self.overlap.prepared(at, thread_id());
            }
            _ => {}
        }
        if self.events.len() < self.capacity {
            self.events.push(Event { at, kind });
        } else {
            self.dropped += 1;
            self.truncated_at = Some(self.truncated_at.map_or(at, |old| old.min(at)));
        }
    }

    fn submission_ends(&mut self, at: u64, submission: Submission, success: bool, main: bool) -> Option<u64> {
        // A frame from an earlier collection (or none) can return in this
        // window. Count the return but never reuse the old update or timing.
        let (began, update) =
            if submission.sealed.generation == self.generation { (submission.began.map(|t| self.elapsed(t)), submission.sealed.update) } else { (None, None) };
        if success && !main {
            if let Some(began) = began {
                self.overlap.presented(began, at, thread_id());
                if let Some(frame) = submission.sealed.local {
                    self.local.presented(frame, self.interaction_start(), thread_id());
                }
            }
        }
        self.push(at, Kind::Submitted { began, update, success, main });
        success.then_some(update).flatten()
    }
}

#[derive(Clone, Copy, Debug)]
struct Event {
    at: u64,
    kind: Kind,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Context(Context),
    DayBegins { date: i32 },
    DayEnds { date: i32, faulted: bool },
    Prepared { id: u64 },
    Invalidated { id: u64 },
    Submitted { began: Option<u64>, update: Option<u64>, success: bool, main: bool },
    InputPosted { id: u64 },
    InputPostFailed { id: u64 },
    InputPumped { id: u64 },
    InputConsumed { id: u64 },
    InputTimedOut { id: u64 },
    Interruption(&'static str),
}

/// The collection: its window and input-probe state behind one lock, cheap
/// atomic gates for hot callers, and narrow internal seams at the clock and
/// Win32 message-posting edges.
struct Collector<C: Clock, P: ProbePoster> {
    state: Mutex<State>,
    probe_wake: Condvar,
    active: AtomicBool,
    probe_phase: AtomicU8,
    clock: C,
    poster: P,
}

/// The game's collection, on the game's clock and Win32 message queue.
static COLLECTOR: Collector<RealClock, Win32Poster> = Collector::new(RealClock, Win32Poster);
/// Thin background timer thread waking [`COLLECTOR`] to post probe keys.
static PROBE_WORKER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

impl<C: Clock, P: ProbePoster> Collector<C, P> {
    const fn new(clock: C, poster: P) -> Self {
        Self {
            state: Mutex::new(State::new()),
            probe_wake: Condvar::new(),
            active: AtomicBool::new(false),
            probe_phase: AtomicU8::new(PROBE_OFF),
            clock,
            poster,
        }
    }

    /// A cheap gate before a caller reads game memory for a measurement.
    fn active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    fn sync_probe_phase(&self, probe: &ProbeState) {
        self.probe_phase.store(probe.phase_flag(), Ordering::Release);
    }

    fn deactivate_probe_locked(&self, state: &mut State) {
        state.probe.reset(0);
        self.probe_phase.store(PROBE_OFF, Ordering::Release);
        self.probe_wake.notify_all();
    }

    /// Disarms input-probe state and wakes any sleeping probe timer thread
    /// before joining it.
    fn deactivate_probe(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.deactivate_probe_locked(&mut state);
    }

    /// Updates the initial context even while collection is off. Changes within
    /// the window split its timeline rather than mixing unrelated intervals.
    fn context(&self, session: u64, speed: u32, paused: bool, target_interval: Option<Duration>) {
        let now = self.clock.now();
        let context = Context { session, speed, paused, target_us: target_interval.map(micros).filter(|&us| us != 0) };
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.context = Some(context);
        if let Some(window) = state.window.as_mut() {
            let at = window.elapsed(now);
            if at >= window.deadline() {
                self.active.store(false, Ordering::Relaxed);
                self.deactivate_probe_locked(&mut state);
            } else if context != window.current {
                window.push(at, Kind::Context(context));
                if context.session != window.current.session {
                    window.prepared = None;
                }
                window.current = context;
            }
        }
    }

    /// Starts one window; even an expired window must be collected before a new
    /// one can replace it, so a second client cannot silently discard its report.
    fn begin(&self, seconds: u32, input_probe: bool) -> GResult<u64> {
        if !(1..=600).contains(&seconds) {
            return fail(Status::InvalidArgument, "performance collection lasts from 1 to 600 seconds");
        }
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.window.is_some() {
            return fail(Status::Rejected, "collect the previous performance window with performance.end first");
        }
        let Some(context) = state.context.filter(|c| c.session != 0 && (1..=5).contains(&c.speed)) else {
            return fail(Status::NotReady, "performance collection needs the current game's context");
        };
        state.generation = state.generation.wrapping_add(1).max(1);
        let generation = state.generation;
        // Reserve the bounded storage before the timestamp: its allocation must
        // not be charged to the measured window.
        let mut window = Window::new(generation, self.clock.now(), seconds, input_probe, context, MAX_EVENTS);
        window.began = self.clock.now();
        state.window = Some(window);
        state.probe.reset(if input_probe { generation } else { 0 });
        self.sync_probe_phase(&state.probe);
        self.active.store(true, Ordering::Relaxed);
        Ok(generation)
    }

    /// Takes the timeline out of the lock before sorting and computing statistics.
    /// The deadline, not this request's queueing delay, bounds a finished window.
    fn end(&self) -> GResult<Report> {
        let (window, now) = {
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let now = self.clock.now();
            self.deactivate_probe_locked(&mut state);
            let Some(window) = state.window.take() else {
                return fail(Status::Rejected, "no performance window to collect");
            };
            self.active.store(false, Ordering::Relaxed);
            (window, now)
        };
        let elapsed = window.elapsed(now).min(window.deadline());
        window.overlap.log(window.generation);
        window.local.log(window.generation);
        Ok(account::report(window, elapsed))
    }

    fn with_state_window(&self, now: Instant, f: impl FnOnce(&mut Window, &mut ProbeState, u64)) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let State { window, probe, .. } = &mut *state;
        let Some(window) = window.as_mut() else { return };
        // A caller may have observed ACTIVE before the previous window ended,
        // then waited until a new window was installed. Do not backdate it into
        // that new collection.
        if now < window.began {
            return;
        }
        let at = window.elapsed(now);
        if at >= window.deadline() {
            self.active.store(false, Ordering::Relaxed);
            probe.reset(0);
            self.probe_phase.store(PROBE_OFF, Ordering::Release);
            self.probe_wake.notify_all();
            return;
        }
        f(window, probe, at);
    }

    fn record(&self, kind: Kind) {
        if self.active() {
            let now = self.clock.now();
            self.with_state_window(now, |w, _, at| w.push(at, kind));
        }
    }

    fn prepared(&self) {
        if !self.active() {
            return;
        }
        let now = self.clock.now();
        self.with_state_window(now, |w, probe, at| {
            w.next_update += 1;
            let id = w.next_update;
            w.prepared = Some(id);
            w.push(at, Kind::Prepared { id });
            if let Some(in_flight) = probe.in_flight.as_mut() {
                if in_flight.generation == w.generation && matches!(in_flight.stage, ProbeStage::Consumed) {
                    in_flight.stage = ProbeStage::Prepared { target_update: id };
                }
            }
        });
    }

    fn invalidated(&self) {
        if self.active() {
            let now = self.clock.now();
            self.with_state_window(now, |w, _, at| {
                if let Some(id) = w.prepared.take() {
                    w.push(at, Kind::Invalidated { id });
                }
            });
        }
    }

    fn seal_submission(&self, prepared_main: bool) -> SealedSubmission {
        let mut sealed = SealedSubmission::default();
        if self.active() {
            self.with_state_window(self.clock.now(), |w, _, at| {
                sealed.generation = w.generation;
                sealed.update = w.prepared;
                if prepared_main && w.local.pending() {
                    sealed.local = w.local.seal(w.interaction_start(), thread_id());
                }
                w.overlap.sealed(at, thread_id());
            });
        }
        sealed
    }

    fn replay_begins(&self) {
        if self.active() {
            self.with_state_window(self.clock.now(), |w, _, at| w.overlap.replay_begins(at, thread_id()));
        }
    }

    fn begin_sealed_submission(&self, sealed: SealedSubmission) -> Submission {
        Submission { sealed, began: self.active().then(|| self.clock.now()) }
    }

    fn submission_ends(&self, submission: Submission, success: bool, main_thread: bool) {
        if !self.active() {
            return;
        }
        let now = self.clock.now();
        self.with_state_window(now, |w, probe, at| {
            if let Some(update_id) = w.submission_ends(at, submission, success, main_thread) {
                let completed = probe
                    .in_flight
                    .is_some_and(|p| p.generation == w.generation && matches!(p.stage, ProbeStage::Prepared { target_update } if update_id >= target_update));
                if completed {
                    probe.in_flight = None;
                    self.sync_probe_phase(probe);
                    self.probe_wake.notify_all();
                }
            }
        });
    }

    /// Allocates and posts one asynchronous probe key through [`ProbePoster`].
    /// Returns the probe ID if accepted by the queue, or `None` if inactive,
    /// superseded, or rejected by the queue.
    fn trigger_probe(&self, generation: u64, hwnd_raw: isize) -> Option<u64> {
        if !self.active() {
            return None;
        }
        let now = self.clock.now();
        let mut posted_id = None;
        self.with_state_window(now, |w, probe, at| {
            if w.generation == generation && probe.active_gen == generation && probe.in_flight.is_none() {
                w.next_input += 1;
                let id = w.next_input;
                w.push(at, Kind::InputPosted { id });
                probe.in_flight = Some(InFlightProbe { id, generation, stage: ProbeStage::Posted });
                self.sync_probe_phase(probe);
                posted_id = Some(id);
            }
        });
        let id = posted_id?;
        if self.poster.post_probe(hwnd_raw) {
            return Some(id);
        }
        let fail_now = self.clock.now();
        self.with_state_window(fail_now, |w, probe, at| {
            if probe.in_flight.is_some_and(|p| p.generation == generation && p.id == id) {
                probe.in_flight = None;
                self.sync_probe_phase(probe);
                self.probe_wake.notify_all();
            }
            if w.generation == generation {
                w.push(at, Kind::InputPostFailed { id });
            }
        });
        None
    }

    /// Expires an in-flight probe that did not reach first submission in time,
    /// tracking unpumped timeouts so a late `VK_F15` arrival cannot contaminate
    /// the next probe.
    fn timeout_probe(&self, generation: u64, id: u64) {
        let now = self.clock.now();
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let State { window, probe, .. } = &mut *state;
        let Some(old) = probe.in_flight.filter(|p| p.generation == generation && p.id == id) else {
            return;
        };
        probe.in_flight = None;
        if matches!(old.stage, ProbeStage::Posted) {
            probe.stale_unpumped += 1;
        }
        self.sync_probe_phase(probe);
        if let Some(w) = window.as_mut().filter(|w| w.generation == generation && now >= w.began) {
            let at = w.elapsed(now);
            if at < w.deadline() {
                w.push(at, Kind::InputTimedOut { id });
            } else {
                self.active.store(false, Ordering::Relaxed);
                probe.reset(0);
                self.probe_phase.store(PROBE_OFF, Ordering::Release);
                self.probe_wake.notify_all();
            }
        }
    }

    /// Called from `window_input::procedure` on non-injected Windows messages.
    fn input_pumped(&self, message: u32, wparam: usize) {
        use windows_sys::Win32::UI::WindowsAndMessaging::WM_KEYDOWN;
        if message != WM_KEYDOWN || wparam != PROBE_VK || self.probe_phase.load(Ordering::Acquire) == PROBE_OFF {
            return;
        }
        let now = self.clock.now();
        self.with_state_window(now, |w, probe, at| {
            if probe.active_gen != w.generation {
                return;
            }
            // Discard late arrivals belonging to an earlier probe that timed out
            // before ever reaching WndProc.
            if probe.stale_unpumped > 0 {
                probe.stale_unpumped -= 1;
                return;
            }
            let Some(in_flight) = probe.in_flight.as_mut() else {
                return;
            };
            if in_flight.generation != w.generation || !matches!(in_flight.stage, ProbeStage::Posted) {
                return;
            }
            in_flight.stage = ProbeStage::Pumped;
            let id = in_flight.id;
            self.sync_probe_phase(probe);
            w.push(at, Kind::InputPumped { id });
        });
    }

    /// Called after `0x830fd0` returns on the main thread.
    fn input_consumed(&self) {
        if self.probe_phase.load(Ordering::Acquire) != PROBE_AWAITING_CONSUME {
            return;
        }
        let now = self.clock.now();
        self.with_state_window(now, |w, probe, at| {
            let Some(in_flight) = probe.in_flight.as_mut() else {
                self.sync_probe_phase(probe);
                return;
            };
            if in_flight.generation != w.generation || !matches!(in_flight.stage, ProbeStage::Pumped) {
                return;
            }
            in_flight.stage = ProbeStage::Consumed;
            let id = in_flight.id;
            self.sync_probe_phase(probe);
            w.push(at, Kind::InputConsumed { id });
        });
    }

    fn wait_probe_delay(&self, generation: u64, delay: Duration) -> bool {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.probe.active_gen != generation || !self.active() {
            return false;
        }
        let (guard, _) = self.probe_wake.wait_timeout(guard, delay).unwrap_or_else(|e| e.into_inner());
        guard.probe.active_gen == generation && self.active()
    }

    fn wait_probe_or_timeout(&self, generation: u64, id: u64, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut timed_out = false;
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            while guard.probe.active_gen == generation && guard.probe.in_flight.is_some_and(|p| p.id == id) {
                let Some(rem) = deadline.checked_duration_since(Instant::now()) else {
                    timed_out = true;
                    break;
                };
                let (next, _) = self.probe_wake.wait_timeout(guard, rem).unwrap_or_else(|e| e.into_inner());
                guard = next;
            }
        }
        if timed_out {
            self.timeout_probe(generation, id);
        }
    }
}

fn stop_probe_worker() {
    COLLECTOR.deactivate_probe();
    if let Some(handle) = PROBE_WORKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = handle.join();
    }
}

fn start_probe_worker(generation: u64) {
    // Join any previous window's probe worker before launching a new one so a
    // stray message from an older window can never leak across.
    if let Some(handle) = PROBE_WORKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = handle.join();
    }
    let Some(hwnd) = eu4_harmony_core_render::window_input::window() else {
        COLLECTOR.deactivate_probe();
        return;
    };
    let hwnd_raw = hwnd as isize;
    match std::thread::Builder::new().name("eu4-harmony input-probe".into()).spawn(move || {
        run_probe_worker(generation, hwnd_raw);
    }) {
        Ok(handle) => *PROBE_WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle),
        Err(_) => COLLECTOR.deactivate_probe(),
    }
}

fn run_probe_worker(generation: u64, hwnd_raw: isize) {
    let mut rng: u64 = 0x9e37_79b9_7f4a_7c15 ^ generation.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mut next_delay_ms = || -> u64 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        130 + (rng % 161)
    };
    while COLLECTOR.wait_probe_delay(generation, Duration::from_millis(next_delay_ms())) {
        if let Some(id) = COLLECTOR.trigger_probe(generation, hwnd_raw) {
            COLLECTOR.wait_probe_or_timeout(generation, id, Duration::from_secs(2));
        }
    }
}

/// A cheap gate before a caller reads game memory for a measurement.
pub fn active() -> bool {
    COLLECTOR.active()
}

/// Updates the initial context even while collection is off. Changes within
/// the window split its timeline rather than mixing unrelated intervals.
pub fn context(session: u64, speed: u32, paused: bool, target_interval: Option<Duration>) {
    COLLECTOR.context(session, speed, paused, target_interval);
}

/// Starts one window; even an expired window must be collected before a new
/// one can replace it, so a second client cannot silently discard its report.
pub fn begin(seconds: u32, input_probe: bool) -> GResult<()> {
    let generation = COLLECTOR.begin(seconds, input_probe)?;
    if input_probe {
        start_probe_worker(generation);
    } else if let Some(handle) = PROBE_WORKER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = handle.join();
    }
    Ok(())
}

/// Takes the timeline out of the lock before sorting and computing statistics.
/// The deadline, not this request's queueing delay, bounds a finished window.
pub fn end() -> GResult<Report> {
    stop_probe_worker();
    COLLECTOR.end()
}

pub fn day_begins(date: i32) {
    COLLECTOR.record(Kind::DayBegins { date });
}

pub fn day_ends(date: i32, faulted: bool) {
    COLLECTOR.record(Kind::DayEnds { date, faulted });
}

/// Publishes an update for both drawing-thread and main-thread drawing paths.
pub fn prepared() {
    COLLECTOR.prepared();
}

/// The prepared data is no longer eligible for new submissions. A frame
/// already in flight keeps its token and can still submit that earlier update.
pub fn invalidated() {
    COLLECTOR.invalidated();
}

pub fn begin_interaction() -> InteractionStart {
    let mut start = InteractionStart::default();
    if COLLECTOR.active() && eu4_harmony_core_base::is_main_thread() {
        COLLECTOR.with_state_window(COLLECTOR.clock.now(), |w, _, _| start = w.interaction_start());
    }
    start
}

pub fn end_interaction(start: InteractionStart, changes: Interaction) {
    if start.generation == 0 {
        return;
    }
    COLLECTOR.with_state_window(COLLECTOR.clock.now(), |w, _, _| w.local.handled(start, w.interaction_start(), changes));
}

pub fn seal_submission(prepared_main: bool) -> SealedSubmission {
    COLLECTOR.seal_submission(prepared_main)
}

pub fn replay_begins() {
    COLLECTOR.replay_begins();
}

pub fn begin_sealed_submission(sealed: SealedSubmission) -> Submission {
    COLLECTOR.begin_sealed_submission(sealed)
}

/// Call immediately after the actual submission returns. Waiting for this
/// module's lock is excluded as well.
pub fn submission_ends(submission: Submission, success: bool, main_thread: bool) {
    COLLECTOR.submission_ends(submission, success, main_thread);
}

/// Called from `window_input::procedure` on non-injected Windows messages.
pub fn input_pumped(message: u32, wparam: usize) {
    COLLECTOR.input_pumped(message, wparam);
}

/// Called after `0x830fd0` returns on the main thread.
pub fn input_consumed() {
    COLLECTOR.input_consumed();
}

/// Explicit point markers; paired labels such as save_begin/save_end retain
/// their timings and remain in the inclusive performance measurements.
pub fn interruption(kind: &'static str) {
    COLLECTOR.record(Kind::Interruption(kind));
}

fn micros(duration: Duration) -> u64 {
    duration.as_micros().min(u128::from(u64::MAX)) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{atomic::AtomicUsize, Arc};

    #[test]
    fn returns_from_before_the_window_count_without_old_entry_or_update() {
        let before = Instant::now();
        let began = before + Duration::from_millis(1);
        let context = Context { session: 1, speed: 5, paused: true, target_us: None };
        let mut w = Window::new(2, began, 1, false, context, 20);
        w.push(0, Kind::Prepared { id: 1 });
        w.submission_ends(1_000, Submission::default(), true, false);
        let old_token = || Submission { sealed: SealedSubmission { generation: 1, update: Some(1), local: None }, began: Some(before) };
        w.submission_ends(2_000, old_token(), true, false);
        w.submission_ends(3_000, old_token(), false, false);
        let current =
            Submission { sealed: SealedSubmission { generation: 2, update: Some(1), local: None }, began: Some(began + Duration::from_micros(3_500)) };
        w.submission_ends(4_000, current, true, false);
        let r = account::report(w, 10_000);
        assert!(r.complete);
        assert_eq!(r.observed.successful_submissions, 3);
        assert_eq!(r.observed.failed_submissions, 1);
        let s = &r.segments[0];
        assert_eq!(s.drawing.successful_submissions, 3);
        assert_eq!(s.drawing.failed_submissions, 1);
        assert_eq!(s.drawing.initial_submission_wait_ms, 1.0);
        assert_eq!(s.drawing.unattributed_submissions, 2);
        assert_eq!(s.drawing.call_duration.samples, 1);
        assert_eq!(s.drawing.call_duration.max_ms, Some(0.5));
        assert_eq!(s.interface.submitted_updates, 1);
        assert_eq!(s.interface.first_submission_delay.max_ms, Some(4.0));
        assert_eq!(s.interface.age.unknown_ms, 4.0);
    }

    /// A clock the test advances, so the lifecycle is driven through its
    /// interface without touching the state or the wall clock.
    #[derive(Clone)]
    struct FakeClock(Arc<Mutex<Instant>>);

    impl FakeClock {
        fn new() -> Self {
            Self(Arc::new(Mutex::new(Instant::now())))
        }

        fn advance(&self, by: Duration) {
            *self.0.lock().unwrap() += by;
        }
    }

    impl Clock for FakeClock {
        fn now(&self) -> Instant {
            *self.0.lock().unwrap()
        }
    }

    #[derive(Clone)]
    struct MockPoster {
        succeed: Arc<AtomicBool>,
        posts: Arc<AtomicUsize>,
    }

    impl MockPoster {
        fn new(succeed: bool) -> Self {
            Self { succeed: Arc::new(AtomicBool::new(succeed)), posts: Arc::new(AtomicUsize::new(0)) }
        }
    }

    impl ProbePoster for MockPoster {
        fn post_probe(&self, _hwnd_raw: isize) -> bool {
            self.posts.fetch_add(1, Ordering::Relaxed);
            self.succeed.load(Ordering::Acquire)
        }
    }

    #[test]
    fn lifecycle_rejects_replacement_caps_the_deadline_and_discards_old_token_associations() {
        let clock = FakeClock::new();
        let c = Collector::new(clock.clone(), MockPoster::new(true));
        assert_eq!(c.begin(0, false).unwrap_err().status, Status::InvalidArgument);
        assert_eq!(c.begin(601, false).unwrap_err().status, Status::InvalidArgument);
        assert_eq!(c.begin(1, false).unwrap_err().status, Status::NotReady);
        c.context(1, 5, true, Some(Duration::from_millis(10)));
        c.begin(1, false).unwrap();
        assert!(c.active());
        assert_eq!(c.begin(1, false).unwrap_err().status, Status::Rejected);
        c.prepared();
        clock.advance(Duration::from_millis(100));
        // A change within the session splits the timeline; the prepared update
        // stays eligible.
        c.context(1, 4, false, None);
        let old_token = c.begin_sealed_submission(c.seal_submission(false));
        clock.advance(Duration::from_millis(200));
        // A new session clears the prepared update and splits again.
        c.context(2, 4, false, None);
        // The deadline passes: the next recorder deactivates the collection.
        clock.advance(Duration::from_secs(2));
        c.prepared();
        assert!(!c.active());
        assert_eq!(c.begin(1, false).unwrap_err().status, Status::Rejected);
        let report = c.end().unwrap();
        assert_eq!(report.elapsed_ms, 1000.0);
        assert!(report.reached_deadline);
        assert_eq!(report.recorded_events, 3);
        assert_eq!(report.segments.len(), 3);
        assert_eq!(c.end().unwrap_err().status, Status::Rejected);
        c.begin(1, false).unwrap();
        c.submission_ends(old_token, true, false);
        // Keep the return strictly before the half-open window's end without
        // depending on the clock advancing between these calls.
        clock.advance(Duration::from_millis(1));
        let report = c.end().unwrap();
        assert_eq!(report.observed.successful_submissions, 1);
        assert_eq!(report.segments[0].drawing.unattributed_submissions, 1);
        assert_eq!(report.segments[0].drawing.call_duration.samples, 0);
        assert!(!report.reached_deadline);
        assert!(!c.active());
    }

    #[test]
    fn the_worker_times_only_present_and_preserves_the_sealed_update() {
        let clock = FakeClock::new();
        let c = Collector::new(clock.clone(), MockPoster::new(true));
        c.context(1, 5, false, None);
        c.begin(10, false).unwrap();
        c.prepared();
        let sealed = c.seal_submission(false);
        clock.advance(Duration::from_millis(7));
        c.invalidated();
        c.prepared();
        std::thread::scope(|scope| {
            let c = &c;
            let clock = &clock;
            scope.spawn(move || {
                c.replay_begins();
                clock.advance(Duration::from_millis(3));
                let token = c.begin_sealed_submission(sealed);
                clock.advance(Duration::from_millis(2));
                c.submission_ends(token, true, false);
            });
        });
        clock.advance(Duration::from_millis(1));
        let report = c.end().unwrap();
        let s = &report.segments[0];
        assert_eq!(s.interface.submitted_updates, 1);
        assert_eq!(s.interface.pending_updates, 1);
        assert_eq!(s.interface.first_submission_delay.max_ms, Some(12.0));
        assert_eq!(s.drawing.call_duration.max_ms, Some(2.0));
        assert_eq!(s.drawing.main_thread_submissions, 0);
    }

    #[test]
    fn a_session_change_clears_the_prepared_update_for_new_submissions() {
        let clock = FakeClock::new();
        let c = Collector::new(clock.clone(), MockPoster::new(true));
        c.context(1, 5, true, None);
        c.begin(10, false).unwrap();
        c.prepared();
        // A submission while the update is prepared carries it.
        let with_update = c.begin_sealed_submission(c.seal_submission(false));
        c.submission_ends(with_update, true, false);
        clock.advance(Duration::from_millis(100));
        c.context(2, 5, true, None);
        // After the session change the prepared update is gone: a new
        // submission carries none.
        let without_update = c.begin_sealed_submission(c.seal_submission(false));
        c.submission_ends(without_update, true, false);
        clock.advance(Duration::from_millis(100));
        let report = c.end().unwrap();
        assert_eq!(report.observed.successful_submissions, 2);
        // The first segment's submission was attributed to an update; the
        // second session's was not.
        assert_eq!(report.segments[0].interface.submitted_updates, 1);
        assert_eq!(report.segments[1].interface.submitted_updates, 0);
    }

    #[test]
    fn input_probe_end_to_end_handles_post_failure_timeout_stale_arrival_and_report_stats() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{WM_KEYDOWN, WM_KEYUP};
        let clock = FakeClock::new();
        let poster = MockPoster::new(false);
        let c = Collector::new(clock.clone(), poster.clone());
        c.context(1, 5, true, None);
        let generation = c.begin(10, true).unwrap();

        // Stale generation is ignored.
        assert_eq!(c.trigger_probe(generation + 99, 1), None);

        // Failed PostMessageW removes the failed probe and leaves slot open.
        assert_eq!(c.trigger_probe(generation, 1), None);
        poster.succeed.store(true, Ordering::Release);

        // Probe 1 times out before reaching WndProc; its late arrival is discarded.
        clock.advance(Duration::from_millis(10));
        let p1 = c.trigger_probe(generation, 1).expect("probe 1 posted");
        clock.advance(Duration::from_millis(2000));
        c.timeout_probe(generation, p1);

        // Probe 2 starts; wrong key/message and probe 1's late VK_F15 are ignored.
        clock.advance(Duration::from_millis(10));
        let _p2 = c.trigger_probe(generation, 1).expect("probe 2 posted");
        c.input_pumped(WM_KEYUP, PROBE_VK);
        c.input_pumped(WM_KEYDOWN, 0x41);
        c.input_pumped(WM_KEYDOWN, PROBE_VK); // discarded as stale_unpumped from probe 1

        // Live probe 2 pumps -> consumes -> prepares -> ignores earlier update -> submits.
        clock.advance(Duration::from_millis(2));
        c.input_pumped(WM_KEYDOWN, PROBE_VK);
        c.input_pumped(WM_KEYDOWN, PROBE_VK); // duplicate pump ignored
        clock.advance(Duration::from_millis(3));
        c.input_consumed();
        c.input_consumed(); // duplicate consume ignored
        let earlier_frame = c.seal_submission(false);
        clock.advance(Duration::from_millis(4));
        c.prepared();
        // Earlier submission carrying no update must not complete probe 2.
        c.submission_ends(c.begin_sealed_submission(earlier_frame), true, false);
        // Posting a new probe while probe 2 is still in flight is rejected.
        assert_eq!(c.trigger_probe(generation, 1), None);
        let target_sub = c.begin_sealed_submission(c.seal_submission(false));
        clock.advance(Duration::from_millis(5));
        c.submission_ends(target_sub, true, true);

        // Slot is now free for a third probe (left pending at window end).
        clock.advance(Duration::from_millis(10));
        assert!(c.trigger_probe(generation, 1).is_some());

        clock.advance(Duration::from_millis(5));
        let report = c.end().unwrap();
        assert!(report.complete);
        let input = report.segments[0].input.as_ref().expect("input stats");
        assert_eq!(input.posted, 3);
        assert_eq!(input.completed, 1);
        assert_eq!(input.pending, 2);
        assert_eq!(input.queue_wait.p50_ms, Some(2.0));
        assert_eq!(input.pump_to_consume.p50_ms, Some(3.0));
        assert_eq!(input.to_consume.p50_ms, Some(5.0));
        assert_eq!(input.consume_to_prepare.p50_ms, Some(4.0));
        assert_eq!(input.prepare_to_submit.p50_ms, Some(5.0));
        assert_eq!(input.total.p50_ms, Some(14.0));
    }
}
