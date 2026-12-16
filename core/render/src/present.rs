//! The producer closes the native frame at `0x16d4db0`. Only owned device
//! work follows it onto the drawing thread. Native status bytes, input,
//! frame maintenance and tooltip state stay on the producing side.
//!
//! A prepared draw has already run the world-facing hooks before simulation
//! resumed. Loading screens never run the main thread's maintenance.
mod submission;
use super::{d3d9, drawing};
use d3d9::stream::{self, Origin};
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::objects::Renderer;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::probes;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

const PRESENT: usize = 0x16d4db0;
const PRESENT_OCCLUDED: usize = 0x16d4ddb;
const RENDERER_PRESENTED: usize = 0x132;
/// `CGraphics::OnLostDevice` (`0x14ddc70`), which releases default-pool buffers
/// and tail-calls `BEFORE_RESET` (`0x16d4bb0`). Observing it quiesces the
/// simulation thread and releases framework resources before native buffers are
/// torn down.
const ON_LOST_DEVICE: usize = 0x14ddc70;
const BEFORE_RESET: usize = 0x16d4bb0;
/// `CApplication::Frame(app, normal)` (`0x14c25a0`), observed on return for
/// simulation-thread shutdown on quit and main-thread frame-rate pacing across
/// the main menu, paused sessions, and idle full frames.
const APP_FRAME: usize = 0x14c25a0;

type Present = unsafe extern "C" fn(usize) -> u8;

const SHADOW_RETURN: usize = 0x15a73a6;

/// Overlay callback invoked right before `Present` with the renderer, D3D9
/// device, and the viewport `FrameSize` already queried for this frame.
pub type OverlayBeforePresent = unsafe fn(usize, Option<*mut c_void>, Option<super::input::FrameSize>);

/// External callbacks wired once by `app` into the `render` frame lifecycle.
pub struct FrameHooks {
    /// Main-thread-only font page growth (ADR font-pages-grow).
    pub grow_font_pages: fn(),
    /// Main-thread frame-boundary maintenance (safe point and text costs).
    pub main_frame_done: fn(),
    /// Framework UI overlay and late native tooltips prepared on the main thread.
    /// Receives the viewport dimensions already queried for this frame so the
    /// overlay does not issue a duplicate `IDirect3DDevice9::GetViewport`.
    pub overlay_before_present: OverlayBeforePresent,
    /// Discards late native tooltips when a held main-thread frame is skipped.
    pub discard_late: fn(),
    /// Clears tooltips and framework UI resources before D3D9 device reset.
    pub before_reset: fn(),
}

static HOOKS: OnceLock<FrameHooks> = OnceLock::new();

#[cfg(feature = "dev")]
static SIMULATE_OVERLAY: AtomicBool = AtomicBool::new(false);
#[cfg(feature = "dev")]
static OVERLAY_FRAMES: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "dev")]
static OVERLAY_PASSES: AtomicU64 = AtomicU64::new(0);

/// Enables the developer-build `Present` overlay probe (`[crossings]
/// simulate-present-overlay = true`), executing `BeginScene..EndScene` during
/// prepared-frame `Present` on the device owner.
#[cfg(feature = "dev")]
pub fn set_simulate_overlay(enabled: bool) {
    SIMULATE_OVERLAY.store(enabled, Ordering::Release);
}

#[cfg(feature = "dev")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OverlayProbeAction {
    Skip,
    LockReleased,
    Run,
}

#[cfg(feature = "dev")]
fn overlay_probe_action(prepared: bool, enabled: bool, lock_held: bool, frame_index: u64) -> OverlayProbeAction {
    if !prepared || !enabled {
        return OverlayProbeAction::Skip;
    }
    if !lock_held {
        return OverlayProbeAction::LockReleased;
    }
    if frame_index.is_multiple_of(4) {
        OverlayProbeAction::Run
    } else {
        OverlayProbeAction::Skip
    }
}

#[cfg(feature = "dev")]
fn maybe_run_overlay_probe(prepared: bool, device: Option<*mut c_void>) {
    let enabled = SIMULATE_OVERLAY.load(Ordering::Acquire);
    let exclusive = stream::on_worker() || drawing::main_holds();
    let action = overlay_probe_action(prepared, enabled, exclusive, OVERLAY_FRAMES.load(Ordering::Relaxed));
    match action {
        OverlayProbeAction::Skip => {
            if prepared && enabled {
                OVERLAY_FRAMES.fetch_add(1, Ordering::Relaxed);
            }
        }
        OverlayProbeAction::LockReleased => {
            log_once!("error: drawing: present overlay probe observed released presentation lock");
        }
        OverlayProbeAction::Run => {
            let Some(device) = device.filter(|p| !p.is_null()) else {
                return;
            };
            OVERLAY_FRAMES.fetch_add(1, Ordering::Relaxed);
            match unsafe { d3d9::overlay_scene_probe(device) } {
                Ok(()) => {
                    let pass = OVERLAY_PASSES.fetch_add(1, Ordering::Relaxed) + 1;
                    if pass == 1 {
                        log!("drawing: present overlay probe active");
                    } else if pass == 10 {
                        log!("drawing: present overlay probe completed 10 passes");
                    }
                }
                Err(e) => {
                    log_once!("error: drawing: present overlay probe BeginScene/EndScene failed: {e}");
                }
            }
        }
    }
}

pub(crate) fn set_hooks(hooks: FrameHooks) {
    let _ = HOOKS.set(hooks);
}

pub(crate) fn is_wired() -> bool {
    HOOKS.get().is_some()
}

/// Frame-hold state shared between `hold` / `let_go` / `holding` and main-thread
/// presentation.
struct HoldState {
    holding: AtomicBool,
    held: AtomicU64,
}

impl HoldState {
    const fn new() -> Self {
        Self { holding: AtomicBool::new(false), held: AtomicU64::new(0) }
    }

    fn hold(&self) {
        self.held.store(0, Ordering::Relaxed);
        self.holding.store(true, Ordering::Relaxed);
    }

    fn let_go(&self) -> u64 {
        self.holding.store(false, Ordering::Relaxed);
        self.held.swap(0, Ordering::Relaxed)
    }

    fn holding(&self) -> bool {
        self.holding.load(Ordering::Relaxed)
    }

    fn take_held(&self) -> bool {
        let holding = self.holding.load(Ordering::Relaxed);
        if holding {
            self.held.fetch_add(1, Ordering::Relaxed);
        }
        holding
    }
}

static HOLD: HoldState = HoldState::new();

/// Holds back the frames the main thread presents from now on.
pub fn hold() {
    drain();
    HOLD.hold();
}

/// Lets the frames the main thread presents through again; answers how many
/// were held back.
pub fn let_go() -> u64 {
    HOLD.let_go()
}

/// Whether frames are held back now, without counting one.
pub fn holding() -> bool {
    HOLD.holding()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PresentThread {
    Main,
    Other,
}

/// Narrow native/Direct3D adapter underneath the frame-lifecycle coordinator.
trait PresentBackend {
    type Token;
    fn generation(&self) -> u64;
    fn is_prepared_draw(&self) -> bool;
    fn device_of(&mut self, renderer: usize) -> Option<*mut c_void>;
    fn record_device(&mut self, device: *mut c_void);
    fn screen_size(&mut self, device: *mut c_void) -> super::input::FrameSize;
    fn screenshot(&mut self, device: *mut c_void);
    fn input(&mut self, frame: super::input::FrameSize);
    fn submission_begins(&mut self) -> Self::Token;
    fn submission_ends(&mut self, token: Self::Token, success: bool, main_thread: bool);
    fn record_present_timing(&mut self, _elapsed: std::time::Duration, _done_at: std::time::Instant) {}
    fn unattended(&self) -> bool;
    fn d3d9_present(&mut self, device: *mut c_void) -> bool;
    fn write_presented_flag(&mut self, renderer: usize, ok: u8);
    fn original_present(&mut self, renderer: usize) -> u8;
    fn enqueue(&mut self, _device: *mut c_void, _prepared: bool, _thread: PresentThread) -> Option<u8> {
        None
    }
    fn held(&mut self) {}
    #[cfg(feature = "dev")]
    fn overlay_probe(&mut self, _prepared: bool, _device: Option<*mut c_void>) {}
}

fn frame_size_from_d3d9(device: *mut c_void) -> super::input::FrameSize {
    let (w, h) = eu4_harmony_core_base::guarded("screen size", || unsafe { d3d9::screen(device) });
    super::input::FrameSize::new(w as u32, h as u32)
}

fn call_present<B: PresentBackend>(backend: &mut B, renderer: usize, device: Option<*mut c_void>) -> u8 {
    if !backend.unattended() {
        return backend.original_present(renderer);
    }
    let Some(device) = device.filter(|p| !p.is_null()) else {
        log_once!("render: unattended present missing D3D9 device; falling back to game Present");
        return backend.original_present(renderer);
    };
    let ok = u8::from(backend.d3d9_present(device));
    backend.write_presented_flag(renderer, ok);
    ok
}

fn complete_main_frame(hooks: Option<&FrameHooks>, frame: Option<super::input::FrameSize>, on_input: impl FnOnce(super::input::FrameSize)) {
    if let Some(h) = hooks {
        (h.main_frame_done)();
    }
    if let Some(frame) = frame.filter(|f| !f.is_empty()) {
        on_input(frame);
    }
}

fn run_present<B: PresentBackend>(thread: PresentThread, hold: &HoldState, hooks: Option<&FrameHooks>, backend: &mut B, renderer: usize) -> u8 {
    match thread {
        PresentThread::Main => {
            let prepared = backend.is_prepared_draw();
            if !prepared && hold.take_held() {
                if let Some(h) = hooks {
                    (h.discard_late)();
                }
                backend.held();
                return 1;
            }
            // The view and renderer are borrowed across callbacks. Any
            // ordered operation may pump a sent window message and retire
            // both, even if the replacement has the same address.
            let generation = backend.generation();
            let device = backend.device_of(renderer);
            if let Some(d) = device {
                backend.record_device(d);
            }
            if !prepared {
                if let Some(h) = hooks {
                    (h.grow_font_pages)();
                }
            }
            if generation != backend.generation() {
                return 0;
            }
            let frame = device.map(|d| backend.screen_size(d));
            if generation != backend.generation() {
                return 0;
            }
            if let Some(h) = hooks {
                unsafe { (h.overlay_before_present)(renderer, device, frame) };
            }
            if generation != backend.generation() {
                return 0;
            }
            if let Some(d) = device {
                backend.screenshot(d);
            }
            if !prepared {
                complete_main_frame(hooks, frame, |size| backend.input(size));
            }
            if generation != backend.generation() {
                return 0;
            }
            if let Some(accepted) = device.and_then(|d| backend.enqueue(d, prepared, thread)) {
                return accepted;
            }
            #[cfg(feature = "dev")]
            backend.overlay_probe(prepared, device);
            let submission = backend.submission_begins();
            let present_started = std::time::Instant::now();
            let presented = call_present(backend, renderer, device);
            let present_done = std::time::Instant::now();
            backend.record_present_timing(present_done.saturating_duration_since(present_started), present_done);
            backend.submission_ends(submission, presented != 0, true);
            presented
        }
        PresentThread::Other => {
            let device = backend.device_of(renderer);
            if let Some(accepted) = device.and_then(|d| backend.enqueue(d, false, thread)) {
                return accepted;
            }
            call_present(backend, renderer, device)
        }
    }
}

/// Grows font pages on the OS main thread before staging a GUI scene.
pub(super) fn grow_font_pages() {
    if let Some(h) = HOOKS.get() {
        (h.grow_font_pages)();
    }
}

/// Runs main-frame completion (`safe_point::presented`, text costs, and queued
/// remote input playback) for a prepared full frame before the OS thread
/// publishes it and hands the world to the simulation thread.
pub(super) fn complete_prepared_full_frame() {
    // Keep device identity stable across the cache. Borrow the recording
    // view only for the current frame's logical viewport.
    let device = d3d9::producer(d3d9::last_device());
    let frame = (!device.is_null()).then(|| frame_size_from_d3d9(device));
    complete_main_frame(HOOKS.get(), frame, |size| eu4_harmony_core_base::guarded("input", || super::input::presenting(size)));
}

fn current_thread() -> PresentThread {
    if eu4_harmony_core_base::thread_id() == eu4_harmony_core_base::main_thread() {
        PresentThread::Main
    } else {
        PresentThread::Other
    }
}

struct LiveBackend {
    shadow: bool,
}

thread_local! {
    static SUBMITTED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Main-thread scheduling counts frames handed off or presented inline.
/// Actual presentation success is measured at the device.
pub(super) fn submitted() -> u64 {
    SUBMITTED.get()
}

impl PresentBackend for LiveBackend {
    fn generation(&self) -> u64 {
        stream::generation()
    }

    fn held(&mut self) {
        // The next frame may reuse buffers and textures produced by this one.
        stream::flush();
    }

    fn enqueue(&mut self, device: *mut c_void, prepared: bool, thread: PresentThread) -> Option<u8> {
        if !stream::recording(d3d9::real(device)) {
            return None;
        }
        let origin = match thread {
            PresentThread::Other => Origin::Loading,
            PresentThread::Main if self.shadow => Origin::Shadow,
            PresentThread::Main => Origin::Main,
        };
        let accepted = submission::publish(origin, prepared);
        if accepted && thread == PresentThread::Main {
            SUBMITTED.set(submitted().wrapping_add(1));
        }
        Some(u8::from(accepted))
    }

    type Token = probes::Submission;

    fn is_prepared_draw(&self) -> bool {
        drawing::is_prepared_draw()
    }

    fn device_of(&mut self, renderer: usize) -> Option<*mut c_void> {
        eu4_harmony_core_base::guarded("frame present", || {
            let m = eu4_harmony_core_native::memory()?;
            match m.ptr(renderer + Renderer::DEVICE) {
                Ok(device) => Some(device as *mut c_void),
                Err(e) => {
                    log_once!("render: cannot read D3D9 device from renderer {renderer:#x}: {e}");
                    None
                }
            }
        })
    }

    fn record_device(&mut self, device: *mut c_void) {
        unsafe { d3d9::record_device(d3d9::real(device)) };
        eu4_harmony_core_base::guarded("attach window input", || {
            super::window_input::attach();
        });
    }

    fn screen_size(&mut self, device: *mut c_void) -> super::input::FrameSize {
        frame_size_from_d3d9(device)
    }

    fn record_present_timing(&mut self, elapsed: std::time::Duration, done_at: std::time::Instant) {
        drawing::record_present_duration(elapsed);
        drawing::note_main_present(done_at);
    }

    fn screenshot(&mut self, device: *mut c_void) {
        eu4_harmony_core_base::guarded("screenshot", || super::screenshot::presenting(device));
    }

    fn input(&mut self, frame: super::input::FrameSize) {
        eu4_harmony_core_base::guarded("input", || super::input::presenting(frame));
    }

    fn submission_begins(&mut self) -> Self::Token {
        probes::submission_begins()
    }

    fn submission_ends(&mut self, token: Self::Token, success: bool, main_thread: bool) {
        if main_thread && success {
            SUBMITTED.set(submitted().wrapping_add(1));
        }
        probes::submission_ends(token, success, main_thread);
    }

    fn unattended(&self) -> bool {
        eu4_harmony_core_base::unattended()
    }

    fn d3d9_present(&mut self, device: *mut c_void) -> bool {
        unsafe { submission::present_unattended(d3d9::real(device)) }
    }

    fn write_presented_flag(&mut self, renderer: usize, ok: u8) {
        if let Some(m) = eu4_harmony_core_native::memory() {
            if let Err(e) = m.write(renderer + RENDERER_PRESENTED, &[ok]) {
                log_once!("render: cannot write renderer presented flag at {renderer:#x}: {e}");
            }
        }
    }

    fn original_present(&mut self, renderer: usize) -> u8 {
        unsafe { FRAME_PRESENT.original::<Present>()(renderer) }
    }

    #[cfg(feature = "dev")]
    fn overlay_probe(&mut self, prepared: bool, device: Option<*mut c_void>) {
        eu4_harmony_core_base::guarded("present overlay probe", || maybe_run_overlay_probe(prepared, device));
    }
}

replace_hook! {
    FRAME_PRESENT(ctx) => {
        let caller = unsafe { *(ctx.stack_addr(0) as *const usize) };
        let shadow = caller == eu4_harmony_core_native::hooked_memory().at(SHADOW_RETURN);
        ctx.rax = usize::from(run_present(current_thread(), &HOLD, HOOKS.get(), &mut LiveBackend { shadow }, ctx.rcx));
        Replace::Return
    }
}

fn before_app_frame(_: &mut Call) {
    if stream::active() && current_thread() == PresentThread::Main {
        drawing::try_with_presentation(submission::receive);
    }
}

/// A transition excludes other producers. Retire all submitted work and
/// its results before changing device or world generation.
pub(super) fn drain() -> bool {
    if !stream::drain() {
        return false;
    }
    if stream::active() && current_thread() == PresentThread::Main {
        submission::receive();
    }
    true
}

fn before_reset(_: &mut Call) {
    probes::device_reset();
    drawing::device_reset();
    d3d9::extras::before_reset();
    if !drain() {
        return;
    }
    d3d9::clear_device();
    super::screenshot::device_reset();
    if let Some(h) = HOOKS.get() {
        (h.before_reset)();
    }
    // The overlay can enqueue a final release of default-pool resources.
    if stream::drain() {
        d3d9::front::invalidate();
    }
}

pub fn points() -> Vec<Point> {
    let mut out = vec![
        Point::replace_hook(PRESENT, "40 53 48 83 ec 30 48 8b d9 48 c7 44 24 20 00 00", "frame present", &FRAME_PRESENT),
        Point::keep(0x15a73a0, "ff 15 5a 9f a2 00", "shadow pass presentation without a graphics status update"),
        Point::keep(0x16d4dd7, "85 c0 78 16", "test the signed Present result"),
        Point::keep(PRESENT_OCCLUDED, "3d 78 08 76 08 74 0f c6 83 32 01 00 00 01", "present occlusion check and presented flag").uses(&[RENDERER_PRESENTED]),
        Point::observe(
            ON_LOST_DEVICE,
            "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 33 ff 48 8b f1",
            "invalidate resources before device reset",
            1,
            Some(before_reset),
            None,
        ),
        Point::observe(BEFORE_RESET, "40 53 48 83 ec 20 48 8b d9 48 8b 49 10 48 85 c9", "before device reset", 1, Some(before_reset), None),
        Point::observe(
            APP_FRAME,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18",
            "the application's frame",
            2,
            Some(before_app_frame),
            Some(drawing::on_app_frame_after),
        ),
    ];
    out.extend(drawing::frame_pacing_points());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        static EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    }

    fn record(tag: &'static str) {
        EVENTS.with(|e| e.borrow_mut().push(tag));
    }

    fn take_events() -> Vec<&'static str> {
        EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
    }

    fn test_hooks() -> FrameHooks {
        FrameHooks {
            grow_font_pages: || record("grow_font_pages"),
            main_frame_done: || record("main_frame_done"),
            overlay_before_present: |_, _, _| record("overlay"),
            discard_late: || record("discard_late"),
            before_reset: || record("before_reset"),
        }
    }

    struct FakeBackend {
        generation: u64,
        retire_during_viewport: bool,
        prepared: bool,
        hidden: bool,
        device: Option<*mut c_void>,
        screen: crate::input::FrameSize,
        d3d9_ok: bool,
        orig_ret: u8,
        presented_flag: Option<u8>,
        input_size: Option<crate::input::FrameSize>,
        submissions: Vec<(bool, bool)>,
        queue_result: Option<u8>,
    }

    impl FakeBackend {
        fn new() -> Self {
            Self {
                prepared: false,
                hidden: false,
                generation: 0,
                retire_during_viewport: false,
                device: Some(0x1000 as *mut c_void),
                screen: crate::input::FrameSize::new(1920, 1080),
                d3d9_ok: true,
                orig_ret: 1,
                presented_flag: None,
                input_size: None,
                submissions: Vec::new(),
                queue_result: None,
            }
        }
    }

    impl PresentBackend for FakeBackend {
        type Token = u32;
        fn generation(&self) -> u64 {
            self.generation
        }
        fn is_prepared_draw(&self) -> bool {
            self.prepared
        }
        fn device_of(&mut self, _renderer: usize) -> Option<*mut c_void> {
            self.device
        }
        fn record_device(&mut self, _device: *mut c_void) {
            record("record_device");
        }
        fn screen_size(&mut self, _device: *mut c_void) -> crate::input::FrameSize {
            if self.retire_during_viewport {
                self.generation += 1;
            }
            self.screen
        }
        fn screenshot(&mut self, _device: *mut c_void) {
            record("screenshot");
        }
        fn input(&mut self, frame: crate::input::FrameSize) {
            self.input_size = Some(frame);
            record("input");
        }
        fn submission_begins(&mut self) -> u32 {
            1
        }
        fn submission_ends(&mut self, _token: u32, success: bool, main_thread: bool) {
            self.submissions.push((success, main_thread));
        }
        fn unattended(&self) -> bool {
            self.hidden
        }
        fn d3d9_present(&mut self, _device: *mut c_void) -> bool {
            record("d3d9_present");
            self.d3d9_ok
        }
        fn write_presented_flag(&mut self, _renderer: usize, ok: u8) {
            self.presented_flag = Some(ok);
        }
        fn original_present(&mut self, _renderer: usize) -> u8 {
            record("original_present");
            self.orig_ret
        }
        fn enqueue(&mut self, _device: *mut c_void, prepared: bool, thread: PresentThread) -> Option<u8> {
            let accepted = self.queue_result?;
            record(match (thread, prepared) {
                (PresentThread::Main, false) => "enqueue",
                (PresentThread::Main, true) => "enqueue prepared",
                (PresentThread::Other, false) => "enqueue loading",
                (PresentThread::Other, true) => panic!("loading screen cannot be a prepared draw"),
            });
            Some(accepted)
        }
        fn held(&mut self) {
            record("flush updates");
        }
    }

    #[test]
    fn retirement_during_viewport_query_cancels_the_old_present() {
        let _ = take_events();
        let mut backend = FakeBackend::new();
        backend.retire_during_viewport = true;
        assert_eq!(run_present(PresentThread::Main, &HoldState::new(), Some(&test_hooks()), &mut backend, 0x2000), 0);
        assert_eq!(take_events(), ["record_device", "grow_font_pages"]);
        assert!(backend.submissions.is_empty());
    }

    #[test]
    fn held_main_frame_discards_late_tooltips_counts_held_and_skips_present() {
        let _ = take_events();
        let hold = HoldState::new();
        let hooks = test_hooks();
        let mut backend = FakeBackend::new();
        hold.hold();
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut backend, 0x2000), 1);
        assert_eq!(take_events(), ["discard_late", "flush updates"]);
        assert!(backend.submissions.is_empty());
        assert_eq!(hold.let_go(), 1);
    }

    #[test]
    fn queued_frames_leave_completion_to_the_consumer_and_keep_native_work_on_the_producer() {
        let _ = take_events();
        let hold = HoldState::new();
        let hooks = test_hooks();
        let mut backend = FakeBackend::new();
        backend.queue_result = Some(1);
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut backend, 0x2000), 1);
        assert_eq!(take_events(), ["record_device", "grow_font_pages", "overlay", "screenshot", "main_frame_done", "input", "enqueue"]);
        backend.prepared = true;
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut backend, 0x2000), 1);
        assert_eq!(take_events(), ["record_device", "overlay", "screenshot", "enqueue prepared"]);
        assert_eq!(run_present(PresentThread::Other, &hold, Some(&hooks), &mut backend, 0x2000), 1);
        assert_eq!(take_events(), ["enqueue loading"]);
        backend.queue_result = Some(0);
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut backend, 0x2000), 0);
        assert_eq!(take_events(), ["record_device", "overlay", "screenshot", "enqueue prepared"]);
        assert!(backend.submissions.is_empty());
        assert_eq!(backend.presented_flag, None);
    }

    #[test]
    fn inline_prepared_and_l1_main_thread_paths_follow_frame_lifecycle() {
        let _ = take_events();
        let hold = HoldState::new();
        let hooks = test_hooks();

        // Inline main-thread present runs font growth, overlay, screenshot, main maintenance, input, Present.
        let mut inline = FakeBackend::new();
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut inline, 0x2000), 1);
        assert_eq!(take_events(), ["record_device", "grow_font_pages", "overlay", "screenshot", "main_frame_done", "input", "original_present"]);
        assert_eq!(inline.input_size, Some(crate::input::FrameSize::new(1920, 1080)));
        assert_eq!(inline.submissions, [(true, true)]);

        // Prepared draws have already run the world-facing hooks.
        let mut prepared = FakeBackend::new();
        prepared.prepared = true;
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut prepared, 0x2000), 1);
        assert_eq!(take_events(), ["record_device", "overlay", "screenshot", "original_present"]);
        assert_eq!(prepared.input_size, None);
        assert_eq!(prepared.submissions, [(true, true)]);
    }

    #[test]
    fn hidden_start_calls_d3d9_present_directly_and_records_flag() {
        let _ = take_events();
        let hold = HoldState::new();
        let hooks = test_hooks();
        let mut backend = FakeBackend::new();
        backend.hidden = true;
        backend.d3d9_ok = true;
        assert_eq!(run_present(PresentThread::Main, &hold, Some(&hooks), &mut backend, 0x2000), 1);
        let events = take_events();
        assert_eq!(backend.presented_flag, Some(1));
        assert!(events.contains(&"d3d9_present"));
        assert!(!events.contains(&"original_present"));
    }

    #[cfg(feature = "dev")]
    #[test]
    fn overlay_probe_action_checks_prepared_lock_and_throttling() {
        assert_eq!(overlay_probe_action(false, true, true, 0), OverlayProbeAction::Skip);
        assert_eq!(overlay_probe_action(true, false, true, 0), OverlayProbeAction::Skip);
        assert_eq!(overlay_probe_action(true, true, false, 0), OverlayProbeAction::LockReleased);
        assert_eq!(overlay_probe_action(true, true, false, 1), OverlayProbeAction::LockReleased);
        assert_eq!(overlay_probe_action(true, true, true, 0), OverlayProbeAction::Run);
        assert_eq!(overlay_probe_action(true, true, true, 1), OverlayProbeAction::Skip);
        assert_eq!(overlay_probe_action(true, true, true, 2), OverlayProbeAction::Skip);
        assert_eq!(overlay_probe_action(true, true, true, 3), OverlayProbeAction::Skip);
        assert_eq!(overlay_probe_action(true, true, true, 4), OverlayProbeAction::Run);
    }
}
