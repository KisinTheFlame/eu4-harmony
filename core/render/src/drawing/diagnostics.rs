use super::*;
pub(super) struct DrawingStats {
    pub(super) gui_drawn: AtomicU64,
    pub(super) frames_skipped: AtomicU64,
    pub(super) native_drawn: AtomicU64,
    pub(super) inline_drawn: AtomicU64,
    pub(super) async_saves: AtomicU64,
}

impl DrawingStats {
    const fn new() -> Self {
        Self {
            gui_drawn: AtomicU64::new(0),
            frames_skipped: AtomicU64::new(0),
            native_drawn: AtomicU64::new(0),
            inline_drawn: AtomicU64::new(0),
            async_saves: AtomicU64::new(0),
        }
    }
}

pub(super) static STATS: DrawingStats = DrawingStats::new();
pub(super) static PRESENT_TIMING: stats::PresentTiming = stats::PresentTiming::new();

/// Records the wall-clock duration of one Direct3D 9 `Present`
/// call for the periodic `drawing:` log summary.
pub(crate) fn record_present_duration(elapsed: Duration) {
    PRESENT_TIMING.record(elapsed);
}

/// Records the completion timestamp of one `Present` call into the
/// zero-allocation frame-interval histogram.
pub(crate) fn note_main_present(now: Instant) {
    MAIN_LOOP.with(|s| {
        if let Ok(mut state) = s.try_borrow_mut() {
            state.frame_times.note_present(now);
        }
    });
}

pub(super) fn maybe_log_stats() {
    MAIN_LOOP.with(|s| {
        let mut s = s.borrow_mut();
        let elapsed = s.logged.elapsed();
        if elapsed < Duration::from_secs(10) {
            return;
        }
        let gui = STATS.gui_drawn.load(Ordering::Relaxed);
        let skipped = STATS.frames_skipped.swap(0, Ordering::Relaxed);
        let native = STATS.native_drawn.load(Ordering::Relaxed);
        let inline = STATS.inline_drawn.swap(0, Ordering::Relaxed);
        let async_saves = STATS.async_saves.swap(0, Ordering::Relaxed);
        let secs = elapsed.as_secs_f64();
        let gui_fps = (gui - s.last_gui_drawn) as f64 / secs;
        let native_fps = (native - s.last_native_drawn) as f64 / secs;
        let inline_fps = inline as f64 / secs;
        let frame_dt = match s.frame_times.take_summary() {
            Some(ft) => format!(
                "; frame dt p50 {:.1} / p95 {:.1} / max {:.1} ms ({} >16.7ms, {} >33.3ms)",
                ft.p50_ms, ft.p95_ms, ft.max_ms, ft.over_16_7ms, ft.over_33_3ms
            ),
            None => String::new(),
        };
        let present = match PRESENT_TIMING.take_summary() {
            Some(pt) => format!("; present avg {:.1} / max {:.1} ms", pt.avg_ms, pt.max_ms),
            None => String::new(),
        };
        let display_hz = crate::d3d9::display_refresh_rate();
        let vsync = match crate::d3d9::vsync_enabled() {
            Some(true) => "on",
            Some(false) => "off",
            None => "?",
        };
        let cap = match PACING.chosen_limit() {
            0 => format!("display({display_hz})"),
            pacing::UNLIMITED => "unlimited".to_string(),
            rate => format!("{rate}"),
        };
        let metrics = WORLD_EXECUTOR.metrics();
        // The scenario tools parse these two frame rate labels literally.
        log!(
            "drawing: {:.1} GUI fps + {:.1} native fps + {:.1} inline fps ({inline} inline, {skipped} skipped){frame_dt}{present}; display {display_hz}Hz vsync={vsync} cap={cap}; bus {metrics:?}; async saves {async_saves}",
            gui_fps,
            native_fps,
            inline_fps,
        );
        s.last_gui_drawn = gui;
        s.last_native_drawn = native;
        s.logged = Instant::now();
    });
}
