//! The drawing thread's watch (dev.toml's `[write-watch]` `drawing`): which
//! writes land in what the drawing thread reads, and whose
//! (docs/plans/README.md#drawing; docs/dev-tools.md, "Write watch").
//!
//! 1. **What the drawing reads.** Once `after-days` game days have passed, the
//!    drawing thread's next `drawing-frames` frames are watched as a function
//!    is: every other thread held but `let-run`'s (the graphics driver's,
//!    whose own threads the drawing waits on), the heap's pages and
//!    `eu4.exe`'s data inaccessible. What `eu4.exe`'s own code reads is kept
//!    (the blocks by their start, the data by its eight bytes); what the
//!    graphics runtime and the driver read of their own is not, so that the
//!    second part does not make their memory read-only under the kernel.
//! 2. **Who writes it.** From the next day on, for `drawing-days` days, the
//!    pages of what was read are read-only while every thread runs, and each
//!    write to a block or bytes read is recorded by who wrote it: the main
//!    thread without the presentation lock (a race with the drawing thread,
//!    unless the drawing does not read it while the main thread may write
//!    it), another thread (the AI's workers and the rest: a race as well), the
//!    main thread with the lock, or the drawing thread itself. The report
//!    lists the first two first.
//!
//! The game runs many times slower while watched: the watch is for finding
//! out, not for play. A block freed and made again at the same start between
//! the two parts passes for the one read.
use super::{report, start_on, stop, Watch, ACTIVE_WATCH, STARTED};
use eu4_harmony_core_native::memory::Memory;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DrawingConfig {
    after_days: usize,
    drawing_frames: usize,
    drawing_days: usize,
}

impl DrawingConfig {
    fn from_options() -> Self {
        let options = &super::super::options::options().write_watch;
        Self { after_days: options.after_days, drawing_frames: options.drawing_frames, drawing_days: options.drawing_days }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DrawingPhase {
    Off,
    Waiting { days_passed: usize },
    Reading { frames_read: usize },
    Read,
    Watching { days_watched: usize },
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DayOutcome {
    Noop,
    EnteredReading { frames: usize },
    StartedWatching,
    WatchStartFailed(String),
    Finished { days: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FrameBeginOutcome {
    Skipped,
    Watching,
    StartFailed(String),
}

/// Private host seam for [`DrawingWatch`] so its 6-phase lifecycle and error
/// rollbacks can be unit-tested without starting VEH page watches.
trait DrawingWatchHost {
    fn start_reading(&mut self, first_read: bool) -> Result<(), String>;
    fn finish_reading_frame(&mut self, frame_number: usize);
    fn start_watching_writes(&mut self) -> Result<(), String>;
    fn finish_watching_writes(&mut self);
}

struct DrawingWatch {
    phase: DrawingPhase,
}

impl DrawingWatch {
    const fn new() -> Self {
        Self { phase: DrawingPhase::Off }
    }

    fn enable(&mut self) {
        self.phase = DrawingPhase::Waiting { days_passed: 0 };
    }

    fn is_reading(&self) -> bool {
        matches!(self.phase, DrawingPhase::Reading { .. })
    }

    fn on_day_begins(&mut self, cfg: DrawingConfig, host: &mut impl DrawingWatchHost) -> DayOutcome {
        match self.phase {
            DrawingPhase::Waiting { days_passed } => {
                let next = days_passed + 1;
                if next >= cfg.after_days {
                    self.phase = DrawingPhase::Reading { frames_read: 0 };
                    DayOutcome::EnteredReading { frames: cfg.drawing_frames }
                } else {
                    self.phase = DrawingPhase::Waiting { days_passed: next };
                    DayOutcome::Noop
                }
            }
            DrawingPhase::Read => match host.start_watching_writes() {
                Ok(()) => {
                    self.phase = DrawingPhase::Watching { days_watched: 0 };
                    DayOutcome::StartedWatching
                }
                Err(e) => {
                    self.phase = DrawingPhase::Done;
                    DayOutcome::WatchStartFailed(e)
                }
            },
            DrawingPhase::Watching { days_watched } => {
                let next = days_watched + 1;
                if next >= cfg.drawing_days {
                    host.finish_watching_writes();
                    self.phase = DrawingPhase::Done;
                    DayOutcome::Finished { days: cfg.drawing_days }
                } else {
                    self.phase = DrawingPhase::Watching { days_watched: next };
                    DayOutcome::Noop
                }
            }
            DrawingPhase::Off | DrawingPhase::Reading { .. } | DrawingPhase::Done => DayOutcome::Noop,
        }
    }

    fn on_frame_begins(&mut self, host: &mut impl DrawingWatchHost) -> FrameBeginOutcome {
        let DrawingPhase::Reading { frames_read } = self.phase else {
            return FrameBeginOutcome::Skipped;
        };
        match host.start_reading(frames_read == 0) {
            Ok(()) => FrameBeginOutcome::Watching,
            Err(e) => {
                self.phase = DrawingPhase::Done;
                FrameBeginOutcome::StartFailed(e)
            }
        }
    }

    fn on_frame_ends(&mut self, watched: bool, cfg: DrawingConfig, host: &mut impl DrawingWatchHost) {
        if !watched {
            return;
        }
        let next = match self.phase {
            DrawingPhase::Reading { frames_read } => frames_read + 1,
            _ => 1,
        };
        host.finish_reading_frame(next);
        if matches!(self.phase, DrawingPhase::Reading { .. }) {
            self.phase = if next >= cfg.drawing_frames { DrawingPhase::Read } else { DrawingPhase::Reading { frames_read: next } };
        }
    }
}

static WATCH: Mutex<DrawingWatch> = Mutex::new(DrawingWatch::new());
/// Fast-path gate so `frame_begins` avoids locking outside the `Reading` phase.
static IS_READING: AtomicBool = AtomicBool::new(false);

struct LiveHost<'a>(Option<&'a Memory>);

impl DrawingWatchHost for LiveHost<'_> {
    fn start_reading(&mut self, first_read: bool) -> Result<(), String> {
        let m = self.0.expect("memory required when starting reading watch");
        ACTIVE_WATCH.set_game_reads_only(true);
        let watch = Watch { reads: true, first_read, thread: eu4_harmony_core_base::thread_id(), hold: true, only_seen: false };
        match start_on(m, watch) {
            Ok(what) => {
                *STARTED.lock().unwrap_or_else(|e| e.into_inner()) = what;
                Ok(())
            }
            Err(e) => {
                stop();
                ACTIVE_WATCH.set_game_reads_only(false);
                Err(e)
            }
        }
    }

    fn finish_reading_frame(&mut self, frame_number: usize) {
        stop();
        ACTIVE_WATCH.set_game_reads_only(false);
        report(eu4_harmony_core_render::drawing::drawing_rva(), frame_number, true);
    }

    fn start_watching_writes(&mut self) -> Result<(), String> {
        let m = self.0.expect("memory required when starting write watch");
        let watch = Watch { reads: false, first_read: false, thread: eu4_harmony_core_base::thread_id(), hold: false, only_seen: true };
        ACTIVE_WATCH.set_who_wrote(true);
        match start_on(m, watch) {
            Ok(what) => {
                *STARTED.lock().unwrap_or_else(|e| e.into_inner()) = what;
                Ok(())
            }
            Err(e) => {
                stop();
                ACTIVE_WATCH.set_who_wrote(false);
                Err(e)
            }
        }
    }

    fn finish_watching_writes(&mut self) {
        stop();
        report(eu4_harmony_core_render::drawing::drawing_rva(), 0, false);
        ACTIVE_WATCH.set_who_wrote(false);
    }
}

/// The watch is asked for: it waits for its days.
pub(super) fn on() {
    let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    watch.enable();
    IS_READING.store(watch.is_reading(), Ordering::Release);
}

/// A day begins, on the main thread, holding the presentation lock.
pub fn day_begins(m: &Memory) {
    let cfg = DrawingConfig::from_options();
    let mut host = LiveHost(Some(m));
    let outcome = {
        let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
        let outcome = watch.on_day_begins(cfg, &mut host);
        IS_READING.store(watch.is_reading(), Ordering::Release);
        outcome
    };
    match outcome {
        DayOutcome::EnteredReading { frames } => log!("write watch: the drawing thread's next {frames} frame(s) watched for what they read"),
        DayOutcome::WatchStartFailed(e) => log!("write watch: what the drawing read not watched: {e}"),
        DayOutcome::Finished { days } => log!("write watch: done, {days} day(s) watched"),
        DayOutcome::Noop | DayOutcome::StartedWatching => {}
    }
}

/// The drawing thread is about to draw a frame: watched for what it reads,
/// while the first part wants frames.
pub fn frame_begins(m: &Memory) -> bool {
    if !IS_READING.load(Ordering::Acquire) {
        return false;
    }
    let mut host = LiveHost(Some(m));
    let outcome = {
        let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
        let outcome = watch.on_frame_begins(&mut host);
        IS_READING.store(watch.is_reading(), Ordering::Release);
        outcome
    };
    match outcome {
        FrameBeginOutcome::Watching => true,
        FrameBeginOutcome::StartFailed(e) => {
            log!("write watch: the drawing thread's frame not watched: {e}");
            false
        }
        FrameBeginOutcome::Skipped => false,
    }
}

/// The frame [`frame_begins`] watched is drawn.
pub fn frame_ends(watched: bool) {
    if !watched {
        return;
    }
    let cfg = DrawingConfig::from_options();
    let mut host = LiveHost(None);
    let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    watch.on_frame_ends(true, cfg, &mut host);
    IS_READING.store(watch.is_reading(), Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum HostEvent {
        StartReading(bool),
        FinishReading(usize),
        StartWatching,
        FinishWatching,
    }

    #[derive(Default)]
    struct MockHost {
        fail_reading: Option<String>,
        fail_watching: Option<String>,
        events: Vec<HostEvent>,
    }

    impl DrawingWatchHost for MockHost {
        fn start_reading(&mut self, first_read: bool) -> Result<(), String> {
            self.events.push(HostEvent::StartReading(first_read));
            match &self.fail_reading {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        }

        fn finish_reading_frame(&mut self, frame_number: usize) {
            self.events.push(HostEvent::FinishReading(frame_number));
        }

        fn start_watching_writes(&mut self) -> Result<(), String> {
            self.events.push(HostEvent::StartWatching);
            match &self.fail_watching {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        }

        fn finish_watching_writes(&mut self) {
            self.events.push(HostEvent::FinishWatching);
        }
    }

    #[test]
    fn progresses_through_all_six_phases() {
        let cfg = DrawingConfig { after_days: 2, drawing_frames: 2, drawing_days: 2 };
        let mut watch = DrawingWatch::new();
        let mut host = MockHost::default();

        // Off ignores days and frames.
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::Noop);
        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::Skipped);

        // Waiting counts `after_days` before entering Reading.
        watch.enable();
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::Noop);
        assert!(!watch.is_reading());
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::EnteredReading { frames: 2 });
        assert!(watch.is_reading());

        // Reading watches `drawing_frames` frames, marking only frame 1 as `first_read`.
        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::Watching);
        watch.on_frame_ends(true, cfg, &mut host);
        assert!(watch.is_reading());

        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::Watching);
        watch.on_frame_ends(true, cfg, &mut host);
        assert!(!watch.is_reading());
        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::Skipped);

        // Next day starts Watching; after `drawing_days` days, Watching finishes into Done.
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::StartedWatching);
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::Noop);
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::Finished { days: 2 });
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::Noop);

        assert_eq!(
            host.events,
            vec![
                HostEvent::StartReading(true),
                HostEvent::FinishReading(1),
                HostEvent::StartReading(false),
                HostEvent::FinishReading(2),
                HostEvent::StartWatching,
                HostEvent::FinishWatching,
            ]
        );
    }

    #[test]
    fn start_failures_transition_cleanly_to_done() {
        let cfg = DrawingConfig { after_days: 1, drawing_frames: 1, drawing_days: 1 };

        // Reading start failure moves Reading -> Done.
        let mut watch = DrawingWatch::new();
        watch.enable();
        let mut host = MockHost { fail_reading: Some("no arena".into()), ..Default::default() };
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::EnteredReading { frames: 1 });
        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::StartFailed("no arena".into()));
        assert!(!watch.is_reading());
        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::Skipped);

        // Write-watch start failure moves Read -> Done.
        let mut watch = DrawingWatch::new();
        watch.enable();
        let mut host = MockHost { fail_watching: Some("veh failed".into()), ..Default::default() };
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::EnteredReading { frames: 1 });
        assert_eq!(watch.on_frame_begins(&mut host), FrameBeginOutcome::Watching);
        watch.on_frame_ends(true, cfg, &mut host);
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::WatchStartFailed("veh failed".into()));
        assert_eq!(watch.on_day_begins(cfg, &mut host), DayOutcome::Noop);
    }
}
