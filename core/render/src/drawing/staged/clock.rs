use super::*;
/// Wall-clock steps for updates of a window slide or tooltip fade.
pub(in crate::drawing) struct WallClockDt {
    last_step: Option<Instant>,
    min_dt: f32,
    max_dt: f32,
}

impl WallClockDt {
    pub(in crate::drawing) const fn new(min_dt: f32, max_dt: f32) -> Self {
        Self { last_step: None, min_dt, max_dt }
    }

    /// Apply only the upper bound so a repeated timestamp contributes no time.
    pub(in crate::drawing) fn take_unclamped(&mut self, now: Instant) -> Option<f32> {
        let dt = self.last_step.map(|prev| now.saturating_duration_since(prev).as_secs_f32().min(self.max_dt));
        self.last_step = Some(now);
        dt
    }

    pub(in crate::drawing) fn take_clamped(&mut self, now: Instant) -> Option<f32> {
        let dt = self.last_step.map(|prev| now.saturating_duration_since(prev).as_secs_f32().clamp(self.min_dt, self.max_dt));
        self.last_step = Some(now);
        dt
    }

    pub(in crate::drawing) fn reset(&mut self) {
        self.last_step = None;
    }
}

/// Number of recent raw frame intervals kept in [`CameraClockDt`]'s rolling-mean
/// smoothing window.
pub(super) const CAMERA_DT_WINDOW: usize = 8;
/// Lower bound on every camera `dt` fed to `0x109bee0` (1 ms), preventing
/// division by zero or extreme velocity spikes in middle-mouse drag (`0x109f240`).
pub(super) const MIN_CAMERA_DT: f32 = 1e-3;
/// Upper bound on every camera `dt` recorded into [`CameraClockDt`] (100 ms).
pub(super) const MAX_CAMERA_DT: f32 = 0.1;
/// Wall-clock gap above which [`CameraClockDt`] treats the step as a
/// discontinuity (alt-tab, minimize, modal dialog, or long hold-back), clearing
/// stale history rather than polluting the smoothing window with `MAX_CAMERA_DT`.
pub(super) const DISCONTINUITY_CAMERA_DT: f32 = 0.25;
/// Safe positive fallback `dt` for a GUI camera turn when no prior timestamp
/// exists yet (for example immediately after a focus-loss or camera-block reset),
/// so `0x109bee0` still consumes pending input without passing `0.0` into
/// `0x109f240`'s `delta / dt`.
pub(in crate::drawing) const DEFAULT_FIRST_CAMERA_DT: f32 = 1.0 / 60.0;

/// Smooth camera steps over eight samples to absorb uneven frame spacing.
/// Gaps above 250 ms reset the window. Back-to-back updates use the
/// minimum step to avoid counting the same frame interval twice.
pub(in crate::drawing) struct CameraClockDt {
    last_step: Option<Instant>,
    samples: [f32; CAMERA_DT_WINDOW],
    len: usize,
    next: usize,
}

impl CameraClockDt {
    pub(in crate::drawing) const fn new() -> Self {
        Self { last_step: None, samples: [0.0; CAMERA_DT_WINDOW], len: 0, next: 0 }
    }

    fn record(&mut self, raw_dt: f32) -> f32 {
        let clamped = raw_dt.clamp(MIN_CAMERA_DT, MAX_CAMERA_DT);
        self.samples[self.next] = clamped;
        self.next = (self.next + 1) % CAMERA_DT_WINDOW;
        if self.len < CAMERA_DT_WINDOW {
            self.len += 1;
        }
        let sum: f32 = self.samples[..self.len].iter().sum();
        (sum / self.len as f32).clamp(MIN_CAMERA_DT, MAX_CAMERA_DT)
    }

    pub(in crate::drawing) fn take_step(&mut self, now: Instant) -> Option<f32> {
        let Some(prev) = self.last_step else {
            self.last_step = Some(now);
            return None;
        };
        let raw_dt = now.saturating_duration_since(prev).as_secs_f32();
        self.last_step = Some(now);
        if raw_dt > DISCONTINUITY_CAMERA_DT {
            self.len = 0;
            self.next = 0;
            return None;
        }
        if raw_dt < MIN_CAMERA_DT {
            return Some(MIN_CAMERA_DT);
        }
        Some(self.record(raw_dt))
    }

    pub(in crate::drawing) fn reset(&mut self) {
        self.last_step = None;
        self.len = 0;
        self.next = 0;
    }
}

/// RAII scope driving a pair of static override atomics (`active`, `value`)
/// read by a naked jump stub (`camera_length_stub` / `slide_length_stub`).
pub(in crate::drawing) struct DtOverrideGuard {
    active: &'static AtomicU32,
}

impl DtOverrideGuard {
    pub(in crate::drawing) fn enter(active: &'static AtomicU32, value: &'static AtomicU32, dt: Option<f32>) -> Self {
        if let Some(dt) = dt {
            value.store(dt.to_bits(), Ordering::Relaxed);
            active.store(1, Ordering::Release);
        } else {
            active.store(0, Ordering::Release);
        }
        Self { active }
    }
}

impl Drop for DtOverrideGuard {
    fn drop(&mut self) {
        self.active.store(0, Ordering::Release);
    }
}

/// Combined RAII guard overriding camera, window-slide, and 3D animation/particle
/// `dt` around `CInGameIdler::Update` (`0x8137c0`).
pub(in crate::drawing) struct FrameDtGuards {
    _camera: DtOverrideGuard,
    _slide: DtOverrideGuard,
    _animations: animations::AnimDtGuard,
}

thread_local! {
    static CAMERA_CLOCK: RefCell<CameraClockDt> = const { RefCell::new(CameraClockDt::new()) };
}

pub(in crate::drawing) fn take_camera_dt(now: Instant) -> f32 {
    CAMERA_CLOCK.with(|c| c.borrow_mut().take_step(now)).unwrap_or(DEFAULT_FIRST_CAMERA_DT)
}

pub(in crate::drawing) fn reset_camera_dt() {
    CAMERA_CLOCK.with(|c| c.borrow_mut().reset());
}

/// Enters paired wall-clock `dt` overrides for camera updates, UI window
/// slides, and 3D skeletal/particle animations around `CInGameIdler::Update`
/// (`0x8137c0`).
pub(in crate::drawing) fn enter_frame_dt_guards(cam_active: &'static AtomicU32, cam_value: &'static AtomicU32, capture_for_display: bool) -> FrameDtGuards {
    let now = Instant::now();
    let cam_dt = CAMERA_CLOCK.with(|c| c.borrow_mut().take_step(now));
    FrameDtGuards {
        _camera: DtOverrideGuard::enter(cam_active, cam_value, cam_dt),
        _slide: slides::enter_dt_guard(now),
        _animations: animations::enter_dt_guard(now, capture_for_display),
    }
}
