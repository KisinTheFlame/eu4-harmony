//! The original rendering and simulation code still share native objects.
//! Serialize only those crossings. The world executor never needs a ticket
//! to return a completion or to offer exclusive access to main.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// Fair ticket lock backing the presentation lock.
struct Tickets {
    tickets: Mutex<(u64, u64)>,
    turn: Condvar,
}

impl Tickets {
    const fn new() -> Self {
        Self { tickets: Mutex::new((0, 0)), turn: Condvar::new() }
    }

    fn take(&self) -> Duration {
        let began = Instant::now();
        let mut t = self.tickets.lock().unwrap_or_else(|e| e.into_inner());
        let mine = t.0;
        t.0 += 1;
        while t.1 != mine {
            t = self.turn.wait(t).unwrap_or_else(|e| e.into_inner());
        }
        began.elapsed()
    }

    fn try_take(&self) -> bool {
        let mut t = self.tickets.lock().unwrap_or_else(|e| e.into_inner());
        if t.0 != t.1 {
            return false;
        }
        t.0 += 1;
        true
    }

    fn give(&self) {
        let mut t = self.tickets.lock().unwrap_or_else(|e| e.into_inner());
        t.1 += 1;
        self.turn.notify_all();
    }
}

/// Simulation thread's presentation-lock ownership state.
struct SimPresentation {
    holds: bool,
    in_job: bool,
    crossing: bool,
}

impl SimPresentation {
    const fn new() -> Self {
        Self { holds: false, in_job: false, crossing: false }
    }
}

/// OS main thread's re-entrant presentation-lock ownership state.
struct MainPresentation {
    depth: u32,
    held: bool,
}

impl MainPresentation {
    const fn new() -> Self {
        Self { depth: 0, held: false }
    }
}

/// RAII guard holding the presentation lock on the OS main thread with
/// re-entrant depth tracking so inner drains/quiesces never release an outer
/// turn's lock.
pub(super) struct PresentationGuard<'a> {
    gate: &'a Presentation,
}

impl Drop for PresentationGuard<'_> {
    fn drop(&mut self) {
        self.gate.end_main_presentation_turn();
    }
}

/// Outcome of a simulation-side presentation crossing attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SimCrossing {
    /// Presentation lock was newly acquired for this simulation stretch.
    Acquired,
    /// Simulation side already held the presentation lock.
    AlreadyHeld,
    /// Simulation is not actively executing a job (`Idle`, `Yielded`, or `Stopped`).
    NotInJob,
}

pub(super) struct Presentation {
    sim_pres: Mutex<SimPresentation>,
    main_pres: Mutex<MainPresentation>,
    sim_holds: AtomicBool,
    sim_running: AtomicBool,
    tickets: Tickets,
    main_holds: AtomicBool,
    sim_waited_us: AtomicU64,
    draw_waited_us: AtomicU64,
}

impl Presentation {
    pub(super) const fn new() -> Self {
        Self {
            tickets: Tickets::new(),
            sim_pres: Mutex::new(SimPresentation::new()),
            main_pres: Mutex::new(MainPresentation::new()),
            sim_holds: AtomicBool::new(false),
            sim_running: AtomicBool::new(false),
            main_holds: AtomicBool::new(false),
            sim_waited_us: AtomicU64::new(0),
            draw_waited_us: AtomicU64::new(0),
        }
    }

    pub(super) fn enter_simulation(&self) {
        let mut sp = self.sim_pres.lock().unwrap_or_else(|e| e.into_inner());
        sp.in_job = true;
        self.sim_running.store(true, Ordering::Release);
    }

    pub(super) fn leave_simulation(&self) {
        let mut sp = self.sim_pres.lock().unwrap_or_else(|e| e.into_inner());
        self.sim_running.store(false, Ordering::Release);
        sp.in_job = false;
        sp.crossing = false;
        if sp.holds {
            sp.holds = false;
            self.give_sim_ticket();
        }
    }

    fn take_sim_ticket(&self) {
        let waited = self.tickets.take();
        self.sim_waited_us.fetch_add(waited.as_micros() as u64, Ordering::Relaxed);
        self.sim_holds.store(true, Ordering::Release);
    }

    fn give_sim_ticket(&self) {
        self.sim_holds.store(false, Ordering::Release);
        self.tickets.give();
    }

    fn take_draw_ticket(&self) {
        let waited = self.tickets.take();
        self.draw_waited_us.fetch_add(waited.as_micros() as u64, Ordering::Relaxed);
        self.main_holds.store(true, Ordering::Release);
    }

    fn give_draw_ticket(&self) {
        self.main_holds.store(false, Ordering::Release);
        self.tickets.give();
    }

    /// Simulation side (the simulation thread or an active fork-join parallel
    /// worker): takes the presentation lock for a crossing or ordered game lock
    /// until the next checkpoint, explicit release or `leave_simulation`.
    pub(super) fn sim_cross_presentation(&self) -> SimCrossing {
        let mut sp = self.sim_pres.lock().unwrap_or_else(|e| e.into_inner());
        if !sp.in_job {
            return SimCrossing::NotInJob;
        }
        if sp.holds {
            return SimCrossing::AlreadyHeld;
        }
        self.take_sim_ticket();
        sp.holds = true;
        sp.crossing = true;
        SimCrossing::Acquired
    }

    /// Simulation thread: releases any held crossing presentation lock without
    /// checking for a cooperative yield (used at `day_ends` and after an
    /// offloaded autosave).
    pub(super) fn sim_release_crossing(&self) {
        if !self.sim_holds.load(Ordering::Acquire) {
            return;
        }
        let mut sp = self.sim_pres.lock().unwrap_or_else(|e| e.into_inner());
        if sp.crossing {
            sp.crossing = false;
            if sp.holds {
                sp.holds = false;
                self.give_sim_ticket();
            }
        }
    }

    /// Lock-free check of whether the simulation thread is actively executing
    /// a world request (not `Idle`, `Yielded`, or `Stopped`), covering both the
    /// simulation thread itself and any game worker threads running a
    /// fork-join parallel stage (`0x179e90`) dispatched from it.
    pub(super) fn is_sim_running(&self) -> bool {
        self.sim_running.load(Ordering::Acquire)
    }

    /// Lock-free check of whether the simulation thread holds the presentation
    /// lock.
    pub(super) fn sim_holds_presentation(&self) -> bool {
        self.sim_holds.load(Ordering::Acquire)
    }

    /// Lock-free check of whether the OS main thread holds the presentation
    /// lock.
    pub(super) fn main_holds_presentation(&self) -> bool {
        self.main_holds.load(Ordering::Acquire)
    }

    /// OS main thread: acquires the presentation lock for a turn with
    /// re-entrant nesting depth tracking.
    pub(super) fn acquire_presentation(&self) -> PresentationGuard<'_> {
        let need_take = {
            let mut mp = self.main_pres.lock().unwrap_or_else(|e| e.into_inner());
            mp.depth += 1;
            !mp.held
        };
        if need_take {
            self.take_draw_ticket();
            self.main_pres.lock().unwrap_or_else(|e| e.into_inner()).held = true;
        }
        PresentationGuard { gate: self }
    }

    /// Repainting is optional. Never join the queue behind a long native
    /// upload on the simulation thread while Win32 is waiting for a pump.
    pub(super) fn try_present(&self) -> Option<PresentationGuard<'_>> {
        let mut mp = self.main_pres.lock().unwrap_or_else(|e| e.into_inner());
        if !mp.held {
            if !self.tickets.try_take() {
                return None;
            }
            self.main_holds.store(true, Ordering::Release);
            mp.held = true;
        }
        mp.depth += 1;
        Some(PresentationGuard { gate: self })
    }

    fn end_main_presentation_turn(&self) {
        let should_give = {
            let mut mp = self.main_pres.lock().unwrap_or_else(|e| e.into_inner());
            mp.depth = mp.depth.saturating_sub(1);
            if mp.depth == 0 {
                if mp.held {
                    mp.held = false;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        if should_give {
            self.give_draw_ticket();
        }
    }

    pub(super) fn with_main_presentation_suspended<T>(&self, on_main: bool, f: impl FnOnce() -> T) -> T {
        if !on_main {
            return f();
        }
        let was_held = {
            let mut mp = self.main_pres.lock().unwrap_or_else(|e| e.into_inner());
            if mp.held {
                mp.held = false;
                true
            } else {
                false
            }
        };
        if was_held {
            self.give_draw_ticket();
        }
        struct ResumeGuard<'a> {
            gate: &'a Presentation,
            was_held: bool,
        }
        impl Drop for ResumeGuard<'_> {
            fn drop(&mut self) {
                if !self.was_held {
                    return;
                }
                let should_take = {
                    let mp = self.gate.main_pres.lock().unwrap_or_else(|e| e.into_inner());
                    mp.depth > 0 && !mp.held
                };
                if should_take {
                    self.gate.take_draw_ticket();
                    self.gate.main_pres.lock().unwrap_or_else(|e| e.into_inner()).held = true;
                }
            }
        }
        let _resume = ResumeGuard { gate: self, was_held };
        f()
    }

    // -------------------------------------------------------------------------

    /// Drains periodic presentation lock waits `(sim_wait_us, main_wait_us)`.
    pub(super) fn swap_presentation_waits(&self) -> (u64, u64) {
        (self.sim_waited_us.swap(0, Ordering::Relaxed), self.draw_waited_us.swap(0, Ordering::Relaxed))
    }
}
