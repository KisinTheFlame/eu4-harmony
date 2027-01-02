//! Domain-scoped instrumentation probe ports called by runtime hook sites.
//!
//! In a player build (`not(feature = "dev")`), every entry point compiles to an
//! inlined no-op. In a developer build (`feature = "dev"`), `dev` installs
//! concrete adapters for each domain once at bootstrap so lower nodes never
//! depend on `dev`.
use super::memory::Memory;

#[derive(Clone, Copy)]
pub enum Boundary {
    MainSessionPost,
    MainNativeIngameFrame,
    SimRendererScene,
    SimCameraUpdate,
    SimDialogConstruct,
    SimWindowGui,
}

#[cfg(feature = "dev")]
pub struct ThreadBoundaryProbes {
    pub arm_main: fn(&Memory, usize),
    pub disarm_main: fn(),
    pub poll: fn(),
    pub check: fn(Boundary),
    pub unbound: fn(&[u8]),
}

#[cfg(feature = "dev")]
static BOUNDARY: std::sync::OnceLock<ThreadBoundaryProbes> = std::sync::OnceLock::new();

#[cfg(feature = "dev")]
pub fn install_thread_boundary(probes: ThreadBoundaryProbes) {
    let _ = BOUNDARY.set(probes);
}

#[cfg(feature = "dev")]
pub fn thread_boundary_enabled() -> bool {
    BOUNDARY.get().is_some()
}

#[cfg(feature = "dev")]
pub fn thread_boundary_arm_main(m: &Memory, world: usize) {
    if let Some(h) = BOUNDARY.get() {
        (h.arm_main)(m, world);
    }
}

#[inline]
pub fn thread_boundary_unbound(_name: impl FnOnce() -> Option<Vec<u8>>) {
    #[cfg(feature = "dev")]
    if let Some(h) = BOUNDARY.get() {
        if let Some(name) = _name() {
            (h.unbound)(&name);
        }
    }
}

#[inline]
pub fn thread_boundary_disarm_main() {
    #[cfg(feature = "dev")]
    if let Some(h) = BOUNDARY.get() {
        (h.disarm_main)();
    }
}

#[inline]
pub fn thread_boundary_poll() {
    #[cfg(feature = "dev")]
    if let Some(h) = BOUNDARY.get() {
        (h.poll)();
    }
}

#[inline]
pub fn thread_boundary(_site: Boundary) {
    #[cfg(feature = "dev")]
    if let Some(h) = BOUNDARY.get() {
        (h.check)(_site);
    }
}

/// Bound diagnostic volume even on a continuous stream of touchpad input.
/// Reasons are fixed labels at the rejection sites, never names or text
/// from controls. A rejected wheel remains in the game's own input queue.
#[cfg(feature = "dev")]
pub fn wheel_deferred(reason: &'static str) {
    use std::{cell::RefCell, collections::BTreeMap};
    thread_local! {
        static COUNTS: RefCell<BTreeMap<&'static str, u64>> = const { RefCell::new(BTreeMap::new()) };
    }
    let count = COUNTS.with_borrow_mut(|counts| {
        let n = counts.entry(reason).or_default();
        *n += 1;
        *n
    });
    if count.is_power_of_two() {
        eu4_harmony_core_base::log!("drawing: wheel deferred to native input ({reason}, count={count})");
    }
}

#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn wheel_deferred(_: &'static str) {}

/// A native input pass can process more than one wheel event. A list at
/// its limit can consume the wheel without changing the displayed rows.
#[cfg(feature = "dev")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Interaction {
    pub wheel: u32,
    pub scrolled: bool,
    pub dragged: bool,
    pub pointer: bool,
    pub caret: bool,
    /// New visible text. Position and fade updates alone are redraws.
    pub tooltip: bool,
    /// Revoke a previous visible result before the next submission.
    pub tooltip_hidden: bool,
}

/// A command batch can cover several days, a day several loans, and a
/// prepared interface several display refreshes. Check all three identities.
#[cfg(feature = "dev")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct InteractionStart {
    pub generation: u64,
    pub day: u64,
    pub batch: Option<u64>,
    pub update: Option<u64>,
    pub gui_tid: u32,
    pub sim_tid: u32,
}

#[cfg(feature = "dev")]
pub struct LocalFrame {
    pub start: InteractionStart,
    pub changes: Interaction,
}

/// The attribution of a finished frame travels with it to the device thread.
/// Generation zero means the producer was outside a collection window.
#[cfg(feature = "dev")]
#[derive(Default)]
pub struct SealedSubmission {
    pub generation: u64,
    pub update: Option<u64>,
    pub local: Option<LocalFrame>,
}

#[cfg(not(feature = "dev"))]
pub struct SealedSubmission;

/// Only the device call is timed. Queueing and replay precede this token.
#[cfg(feature = "dev")]
#[derive(Default)]
pub struct Submission {
    pub sealed: SealedSubmission,
    pub began: Option<std::time::Instant>,
}

#[cfg(not(feature = "dev"))]
pub struct Submission;

#[cfg(feature = "dev")]
pub struct DayProbes {
    pub frame_check_before: fn(),
    pub frame_check_after: fn(),
}

#[cfg(feature = "dev")]
pub struct DrawingProbes {
    pub day_begins: fn(&Memory),
    pub frame_begins: fn(&Memory) -> bool,
    pub frame_ends: fn(bool),
}

#[cfg(feature = "dev")]
pub struct PerformanceProbes {
    pub frame_prepared: fn(),
    pub frame_invalidated: fn(),
    pub begin_interaction: fn() -> InteractionStart,
    pub end_interaction: fn(InteractionStart, Interaction),
    pub seal_submission: fn(bool) -> SealedSubmission,
    pub replay_begins: fn(),
    pub begin_sealed_submission: fn(SealedSubmission) -> Submission,
    pub submission_ends: fn(Submission, bool, bool),
    pub input_pumped: fn(u32, usize),
    pub device_reset: fn(),
}

#[cfg(feature = "dev")]
pub struct QuarantineProbes {
    pub begin: fn(&'static str),
    pub end: fn(),
}

#[cfg(feature = "dev")]
static DAY: std::sync::OnceLock<DayProbes> = std::sync::OnceLock::new();
#[cfg(feature = "dev")]
static DRAWING: std::sync::OnceLock<DrawingProbes> = std::sync::OnceLock::new();
#[cfg(feature = "dev")]
static PERFORMANCE: std::sync::OnceLock<PerformanceProbes> = std::sync::OnceLock::new();
#[cfg(feature = "dev")]
static QUARANTINE: std::sync::OnceLock<QuarantineProbes> = std::sync::OnceLock::new();

#[cfg(feature = "dev")]
pub fn install_day(probes: DayProbes) {
    let _ = DAY.set(probes);
}

#[cfg(feature = "dev")]
pub fn install_drawing(probes: DrawingProbes) {
    let _ = DRAWING.set(probes);
}

#[cfg(feature = "dev")]
pub fn install_performance(probes: PerformanceProbes) {
    let _ = PERFORMANCE.set(probes);
}

#[cfg(feature = "dev")]
pub fn install_quarantine(probes: QuarantineProbes) {
    let _ = QUARANTINE.set(probes);
}

#[cfg(feature = "dev")]
pub fn drawing_day_begins(m: &Memory) {
    if let Some(h) = DRAWING.get() {
        (h.day_begins)(m);
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn drawing_day_begins(_m: &Memory) {}

#[cfg(feature = "dev")]
pub fn frame_check_before() {
    if let Some(h) = DAY.get() {
        (h.frame_check_before)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn frame_check_before() {}

#[cfg(feature = "dev")]
pub fn frame_check_after() {
    if let Some(h) = DAY.get() {
        (h.frame_check_after)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn frame_check_after() {}

#[cfg(feature = "dev")]
pub fn frame_prepared() {
    if let Some(h) = PERFORMANCE.get() {
        (h.frame_prepared)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn frame_prepared() {}

#[cfg(feature = "dev")]
pub fn frame_invalidated() {
    if let Some(h) = PERFORMANCE.get() {
        (h.frame_invalidated)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn frame_invalidated() {}

#[cfg(feature = "dev")]
pub fn drawing_frame_begins(m: &Memory) -> bool {
    DRAWING.get().is_some_and(|h| (h.frame_begins)(m))
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn drawing_frame_begins(_m: &Memory) -> bool {
    false
}

#[cfg(feature = "dev")]
pub fn drawing_frame_ends(watched: bool) {
    if let Some(h) = DRAWING.get() {
        (h.frame_ends)(watched);
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn drawing_frame_ends(_watched: bool) {}

#[cfg(feature = "dev")]
pub fn begin_interaction() -> InteractionStart {
    PERFORMANCE.get().map_or_else(InteractionStart::default, |h| (h.begin_interaction)())
}

#[cfg(feature = "dev")]
pub fn end_interaction(start: InteractionStart, changes: Interaction) {
    if let Some(h) = PERFORMANCE.get() {
        (h.end_interaction)(start, changes);
    }
}

#[cfg(feature = "dev")]
pub fn seal_submission(prepared_main: bool) -> SealedSubmission {
    PERFORMANCE.get().map_or_else(SealedSubmission::default, |h| (h.seal_submission)(prepared_main))
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn seal_submission(_prepared_main: bool) -> SealedSubmission {
    SealedSubmission
}

#[cfg(feature = "dev")]
pub fn replay_begins() {
    if let Some(h) = PERFORMANCE.get() {
        (h.replay_begins)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn replay_begins() {}

#[cfg(feature = "dev")]
pub fn begin_sealed_submission(sealed: SealedSubmission) -> Submission {
    PERFORMANCE.get().map_or_else(Submission::default, |h| (h.begin_sealed_submission)(sealed))
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn begin_sealed_submission(_sealed: SealedSubmission) -> Submission {
    Submission
}

#[inline]
pub fn submission_begins() -> Submission {
    begin_sealed_submission(seal_submission(false))
}

#[cfg(feature = "dev")]
pub fn submission_ends(submission: Submission, success: bool, main_thread: bool) {
    if let Some(h) = PERFORMANCE.get() {
        (h.submission_ends)(submission, success, main_thread);
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn submission_ends(_submission: Submission, _success: bool, _main_thread: bool) {}

#[cfg(feature = "dev")]
pub fn input_pumped(message: u32, wparam: usize) {
    if let Some(h) = PERFORMANCE.get() {
        (h.input_pumped)(message, wparam);
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn input_pumped(_message: u32, _wparam: usize) {}

#[cfg(feature = "dev")]
pub fn device_reset() {
    if let Some(h) = PERFORMANCE.get() {
        (h.device_reset)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn device_reset() {}

#[cfg(feature = "dev")]
pub fn quarantine_begin(repair: &'static str) {
    if let Some(h) = QUARANTINE.get() {
        (h.begin)(repair);
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn quarantine_begin(_repair: &'static str) {}

#[cfg(feature = "dev")]
pub fn quarantine_end() {
    if let Some(h) = QUARANTINE.get() {
        (h.end)();
    }
}
#[cfg(not(feature = "dev"))]
#[inline(always)]
pub fn quarantine_end() {}
