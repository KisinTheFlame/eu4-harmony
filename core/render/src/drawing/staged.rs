//! The GUI reconciles a publication into a draft and prepares its controls.
//! A committed frame can be drawn repeatedly while the simulation advances.
mod publication;
use super::meshes::picking::Models;
use super::prepare::Completed;
use super::{
    animations, borders, direct1, flags, icons, interaction::Progress, map, panels, prepare, resources, slides, snapshot, straits, tooltip, vegetation,
    AlertTooltips, DRAWING, DRAWING_LENGTH, PREPARED_DRAW_THREAD,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, objects::GuiManager, points::Point};
pub(super) use publication::Frame;
use publication::{Draft, FrameSource, Publication, SceneLease};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Instant;

const GUI_UPDATE: usize = 0x14e9fa0;
pub(super) fn points() -> [Point; 4] {
    [
        Point::keep(0x14c5b2e, "48 8b 0d bb 39 e8 00 0f 57 c9 f2 0f 5a cf e8 5f 44 02 00", "Update the GUI for the current frame").uses(&[super::GUI_MANAGER]),
        Point::keep(GUI_UPDATE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Advance GUI widgets"),
        Point::keep(0x14ea001, "48 8b be 78 01 00 00 48 2b be 70 01 00 00", "Active GUI widgets")
            .uses(&[GuiManager::ACTIVE_WIDGETS, GuiManager::ACTIVE_WIDGETS + 8]),
        Point::keep(0x14ea07a, "48 8b ae 18 01 00 00 48 8b be 10 01 00 00", "Registered GUI widgets")
            .uses(&[GuiManager::REGISTERED_WIDGETS, GuiManager::REGISTERED_WIDGETS + 8]),
    ]
}

fn update_gui(m: &Memory, idler: usize) -> Result<bool> {
    let dt = f32::from_bits(m.u32(idler + super::IDLER_FRAME_INTERVAL)?);
    if let Err(e) = super::audio::step_on_main(m, dt) {
        log_once!("drawing: audio update failed: {e}");
    }
    let Some(gui) = GuiManager::current(m)? else { return Ok(true) };
    let bytes = |field| -> Result<usize> { Ok(m.ptr(gui.addr() + field + 8)?.wrapping_sub(m.ptr(gui.addr() + field)?)) };
    let active = bytes(GuiManager::ACTIVE_WIDGETS)? != 0;
    let before = bytes(GuiManager::REGISTERED_WIDGETS)?;
    let update: unsafe extern "C" fn(usize, f32) = unsafe { std::mem::transmute(m.at(GUI_UPDATE)) };
    unsafe { update(gui.addr(), dt) };
    let after = bytes(GuiManager::REGISTERED_WIDGETS)?;
    // Updating a widget can free an embedded scene node even when the count stays constant.
    Ok(active || after != before)
}

/// Wall-clock steps for updates of a window slide or tooltip fade.
pub(super) struct WallClockDt {
    last_step: Option<Instant>,
    min_dt: f32,
    max_dt: f32,
}

impl WallClockDt {
    pub(super) const fn new(min_dt: f32, max_dt: f32) -> Self {
        Self { last_step: None, min_dt, max_dt }
    }

    /// Apply only the upper bound so a repeated timestamp contributes no time.
    pub(super) fn take_unclamped(&mut self, now: Instant) -> Option<f32> {
        let dt = self.last_step.map(|prev| now.saturating_duration_since(prev).as_secs_f32().min(self.max_dt));
        self.last_step = Some(now);
        dt
    }

    pub(super) fn take_clamped(&mut self, now: Instant) -> Option<f32> {
        let dt = self.last_step.map(|prev| now.saturating_duration_since(prev).as_secs_f32().clamp(self.min_dt, self.max_dt));
        self.last_step = Some(now);
        dt
    }

    pub(super) fn reset(&mut self) {
        self.last_step = None;
    }
}

/// Number of recent raw frame intervals kept in [`CameraClockDt`]'s rolling-mean
/// smoothing window.
const CAMERA_DT_WINDOW: usize = 8;
/// Lower bound on every camera `dt` fed to `0x109bee0` (1 ms), preventing
/// division by zero or extreme velocity spikes in middle-mouse drag (`0x109f240`).
const MIN_CAMERA_DT: f32 = 1e-3;
/// Upper bound on every camera `dt` recorded into [`CameraClockDt`] (100 ms).
const MAX_CAMERA_DT: f32 = 0.1;
/// Wall-clock gap above which [`CameraClockDt`] treats the step as a
/// discontinuity (alt-tab, minimize, modal dialog, or long hold-back), clearing
/// stale history rather than polluting the smoothing window with `MAX_CAMERA_DT`.
const DISCONTINUITY_CAMERA_DT: f32 = 0.25;
/// Safe positive fallback `dt` for a GUI camera turn when no prior timestamp
/// exists yet (for example immediately after a focus-loss or camera-block reset),
/// so `0x109bee0` still consumes pending input without passing `0.0` into
/// `0x109f240`'s `delta / dt`.
pub(super) const DEFAULT_FIRST_CAMERA_DT: f32 = 1.0 / 60.0;

/// Smooth camera steps over eight samples to absorb uneven frame spacing.
/// Gaps above 250 ms reset the window. Back-to-back updates use the
/// minimum step to avoid counting the same frame interval twice.
pub(super) struct CameraClockDt {
    last_step: Option<Instant>,
    samples: [f32; CAMERA_DT_WINDOW],
    len: usize,
    next: usize,
}

impl CameraClockDt {
    pub(super) const fn new() -> Self {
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

    pub(super) fn take_step(&mut self, now: Instant) -> Option<f32> {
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

    pub(super) fn reset(&mut self) {
        self.last_step = None;
        self.len = 0;
        self.next = 0;
    }
}

/// RAII scope driving a pair of static override atomics (`active`, `value`)
/// read by a naked jump stub (`camera_length_stub` / `slide_length_stub`).
pub(super) struct DtOverrideGuard {
    active: &'static AtomicU32,
}

impl DtOverrideGuard {
    pub(super) fn enter(active: &'static AtomicU32, value: &'static AtomicU32, dt: Option<f32>) -> Self {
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
pub(super) struct FrameDtGuards {
    _camera: DtOverrideGuard,
    _slide: DtOverrideGuard,
    _animations: animations::AnimDtGuard,
}

static FRAMES: LazyLock<Publication> = LazyLock::new(Publication::default);

// Preparing the controls retires the previous frame. A hit during this
// interval must see the same unit models as the first display of the draft.
struct DraftPicking {
    idler: usize,
    source: FrameSource,
    models: Option<Arc<Models>>,
}

thread_local! {
    static PICKING: RefCell<Option<DraftPicking>> = const { RefCell::new(None) };
}

struct PickingGuard(Option<DraftPicking>);

impl PickingGuard {
    fn enter(picking: DraftPicking) -> Self {
        Self(PICKING.replace(Some(picking)))
    }
}

impl Drop for PickingGuard {
    fn drop(&mut self) {
        PICKING.replace(self.0.take());
    }
}

pub(super) fn has_matching_frame(idler: usize, root: super::publication::PublicationRoot, device: super::publication::DeviceGeneration) -> bool {
    FRAMES.matching(idler, root, device).is_some()
}
fn reconcile_world(m: &Memory, idler: usize, p: &super::publication::Publication, flags: &flags::Snapshot) -> Result<Arc<snapshot::WorldSnapshot>> {
    let dt = f32::from_bits(m.u32(idler + super::IDLER_FRAME_LENGTH)?);
    let world = super::scene::reconcile_published_scene(m, idler, p, flags, dt)?;
    super::meshes::release_reconciled(m, p.mesh_stamp);
    Ok(Arc::new(world))
}

pub(super) fn sync_published_frame(m: &Memory, idler: usize, executor: &super::publication::Executor) {
    let Ok(lease) = SceneLease::acquire() else { return };
    let Ok(Some(source)) = lease.source() else { return };
    let Some(p) = lease.published() else { return };
    if p.scene.is_none() || p.flags.is_none() || p.layers.is_none() {
        return;
    }
    let current = || FRAMES.matching(idler, source.root, source.device).filter(|f| f.data.world.meshes.current() && f.data.icons.active());
    if (current().is_none_or(|f| f.data.source != Some(source))
        || super::meshes::needs_mesh_release(p.mesh_stamp)
        || super::scene::has_pending_floating_text()
        || super::gui_queue::needs_gui_pass())
        && prepare_published_frame(m, idler).is_none()
    {
        return;
    }
    if current().is_some() {
        executor.acknowledge_published_scene(source.root);
    }
}

pub(super) fn refresh_interface(m: &Memory, idler: usize) -> Option<()> {
    prepare_published_frame(m, idler)
}

fn prepare_published_frame(m: &Memory, idler: usize) -> Option<()> {
    let lease = SceneLease::acquire().ok()?;
    let source = lease.source().ok()??;
    let p = lease.published()?;
    p.layers.as_ref()?;
    p.scene.as_ref()?;
    let flags = p.flags.as_ref()?;
    let old = FRAMES
        .matching(idler, source.root, source.device)
        .filter(|f| f.data.world.meshes.current() && !super::scene::has_pending_floating_text() && !super::meshes::needs_mesh_release(p.mesh_stamp));
    let mut draft = if let Some(ref frame) = old { FRAMES.refresh(frame)? } else { FRAMES.begin(idler)? };
    draft.source = Some(source);
    let draft_seq = draft.sequence;
    let prepare = || -> Result<()> {
        flags::install_published(idler, flags);
        if old.is_none() {
            draft.world = reconcile_world(m, idler, p, flags)?;
        }
        if !FRAMES.owns(&draft) {
            return Err("retired during scene placement".into());
        }
        {
            let _picking = PickingGuard::enter(DraftPicking { idler: draft.idler, source, models: draft.world.meshes.models() });
            prepare_controls(m, &mut draft, p)?;
        }
        lease.check(&draft)?;
        if !FRAMES.owns(&draft) {
            return Err("retired during GUI preparation".into());
        }
        FRAMES.commit(draft).ok_or("retired before frame publication")?;
        eu4_harmony_core_native::probes::frame_prepared();
        Ok(())
    };
    match prepare() {
        Ok(()) => Some(()),
        Err(e) => {
            // Concurrent world/device retirement mid-preparation is an expected
            // handoff cancellation; never consume an error log slot on it.
            let still_current = FRAMES.current_generation(draft_seq) && lease.source().ok().flatten() == Some(source);
            if still_current {
                thread_local! {
                    static LAST_LOGGED: Cell<Option<(u64, u64)>> = const { Cell::new(None) };
                }
                let key = (source.root.session.get(), source.root.incarnation.get());
                if LAST_LOGGED.replace(Some(key)) != Some(key) {
                    log!("drawing: cannot prepare published frame: {e}");
                }
            }
            None
        }
    }
}

fn prepare_controls(m: &Memory, draft: &mut Draft, p: &super::publication::Publication) -> Result<()> {
    let idler = draft.idler;
    let mut subs = LiveSubs { m };
    draft.input.panels = subs.prepare_panels(draft)?;
    if !FRAMES.owns(draft) {
        return Err("reset during panel preparation".into());
    }
    draft.icons = icons::reconcile_published(m, idler, p)?;
    if !FRAMES.owns(draft) {
        return Err("reset during icon placement".into());
    }
    subs.prepare_scene()?;
    draft.flags = p.flags.clone().ok_or("missing country flags")?;
    if !FRAMES.owns(draft) {
        return Err("reset during GUI list preparation".into());
    }
    draft.input.hover = subs.update_tooltips(idler).hover;
    if !FRAMES.owns(draft) {
        return Err("reset during hover preparation".into());
    }
    draft.input.alerts = subs.capture_alerts(draft);
    draft.input.hover = draft.input.hover.take().filter(|hit| !hit.is_banner(&draft.input.alerts));
    Ok(())
}

static GUI_EPOCH: AtomicU64 = AtomicU64::new(1);

/// Only an exclusive owner can establish or compare this witness. A
/// simulation batch may change the live world during an ordinary display.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Origin {
    player: super::Session,
    state: u64,
}

impl Origin {
    fn read(m: &Memory, idler: usize) -> Option<Self> {
        let player = super::single_player_session(m, idler)?;
        super::owns_paused_session(m, idler, player).then(|| Self { player, state: eu4_harmony_core_native::speed_up::world_state_seq() })
    }
}

/// The world-derived input values for one committed scene. Alerts can
/// answer a first hit. A native provider's result can only extend its hit.
#[derive(Default)]
pub struct SceneInput {
    pub panels: panels::Panels,
    pub alerts: AlertTooltips,
    pub hover: Option<tooltip::Retained>,
}

/// Tracks whether the current prepared draw may reuse the GUI draw list built
/// on an earlier frame. Uses `Cell` (never `RefCell`) because the game's
/// `0x8183b0` draw hook re-enters [`can_reuse_gui_lists`] synchronously from
/// inside [`draw_prepared`].
#[derive(Default)]
struct GuiReuseState {
    current: Cell<Option<(u64, u64, bool)>>,
    walked: Cell<Option<(usize, u64, u64, bool)>>,
}

impl GuiReuseState {
    const fn new() -> Self {
        Self { current: Cell::new(None), walked: Cell::new(None) }
    }

    fn begin_frame(&self, seq: u64, epoch: u64, dirty: bool) {
        if dirty {
            self.walked.set(None);
        }
        self.current.set(Some((seq, epoch, dirty)));
    }

    fn end_frame(&self) {
        self.current.set(None);
    }

    fn can_reuse(&self, graphics: usize, other_camera: bool) -> bool {
        let Some((seq, epoch, dirty)) = self.current.get() else {
            return false;
        };
        if !dirty && self.walked.get() == Some((graphics, seq, epoch, other_camera)) {
            return true;
        }
        self.walked.set(Some((graphics, seq, epoch, other_camera)));
        false
    }
}

thread_local! {
    static PRESENTING: Cell<bool> = const { Cell::new(false) };
    static COMPLETED: Cell<Completed> = const { Cell::new(Completed::None) };
    static PREPARED_EPOCH: Cell<u64> = const { Cell::new(0) };
    static GUI_REUSE: GuiReuseState = const { GuiReuseState::new() };
    static CAMERA_CLOCK: RefCell<CameraClockDt> = const { RefCell::new(CameraClockDt::new()) };
}

/// Private internal seam wrapping the native presentation subsystems so
/// staging, inline fallback, GUI draw orchestration, and full reset can be
/// tested deterministically without live game memory.
trait PresentationSubs {
    fn prepare_scene(&mut self) -> Result<()>;
    fn update_tooltips(&mut self, idler: usize) -> SceneInput;
    fn prepare_frame(&mut self, idler: usize, done: &mut Completed) -> Result<()>;
    fn capture_scene(&mut self, draft: &mut Draft, repaint: bool) -> Result<()>;
    fn prepare_panels(&mut self, draft: &Draft) -> Result<panels::Panels>;
    fn refresh_icons(&mut self, _draft: &mut Draft) -> Result<()> {
        Ok(())
    }
    fn same_panels(&mut self, frame: &Frame) -> bool;
    fn capture_flags(&mut self, draft: &mut Draft) -> Result<()>;
    fn same_flags(&mut self, frame: &Frame) -> Result<bool>;
    fn capture_alerts(&mut self, draft: &Draft) -> AlertTooltips;
    fn same_alerts(&mut self, frame: &Frame) -> bool;
    fn same_world(&self, draft: &Draft) -> bool;
    fn discard_interface(&mut self);
    fn superseded(&self) -> Option<&'static str>;
    fn submit(&mut self, frame: &Frame) -> Result<()>;
    fn flush_unpublished(&mut self);
    fn take_icons(&mut self, idler: usize) -> icons::Snapshot;
    fn notify_frame_prepared(&mut self);
    fn mark_tooltip_before_draw(&mut self, updated: bool);
    fn clear_tooltip(&mut self);
    fn reset_tooltip(&mut self);
    fn clear_snapshot(&mut self);
    fn invalidate_device_snapshot(&mut self);
    fn discard_placing_icons(&mut self);
    fn clear_all_icons(&mut self);
    fn draw_inline_native(&mut self, idler: usize);
    fn follow_camera(&mut self, frame: &Frame) -> bool;
    fn step_display_followers(&mut self, frame: &Frame) -> bool;
    fn draw_prepared_native(&mut self, lease: &Frame, length: f32, is_display: bool) -> Result<()>;
    fn reset_slides(&mut self);
    fn reset_animations(&mut self);
}

struct LiveSubs<'a> {
    m: &'a Memory,
}

impl PresentationSubs for LiveSubs<'_> {
    fn prepare_scene(&mut self) -> Result<()> {
        super::prepare_scene(self.m)
    }

    fn update_tooltips(&mut self, idler: usize) -> SceneInput {
        let hover = tooltip::update(self.m, idler).unwrap_or_else(|e| {
            log!("drawing: the tooltips could not be updated: {e}");
            None
        });
        SceneInput { hover, ..Default::default() }
    }

    fn prepare_frame(&mut self, idler: usize, done: &mut Completed) -> Result<()> {
        if panels::uses_ordered_inputs() {
            *done = Completed::Names;
            return Ok(());
        }
        prepare::frame(self.m, idler, done)
    }

    fn capture_scene(&mut self, draft: &mut Draft, repaint: bool) -> Result<()> {
        if !repaint {
            draft.origin = if draft.source.is_some() { None } else { Origin::read(self.m, draft.idler) };
        }
        Arc::get_mut(&mut draft.world).ok_or("borrowed scene draft")?.capture(self.m, draft.idler, repaint)
    }

    fn prepare_panels(&mut self, draft: &Draft) -> Result<panels::Panels> {
        panels::prepare(self.m, draft.idler, draft.sequence)
    }

    fn refresh_icons(&mut self, draft: &mut Draft) -> Result<()> {
        if draft.source.is_some() {
            let scene = SceneLease::acquire()?;
            scene.check(draft)?;
            draft.icons = icons::reconcile_published(self.m, draft.idler, scene.published().ok_or("missing icon publication")?)?;
            scene.check(draft)?;
        }
        Ok(())
    }

    fn same_panels(&mut self, frame: &Frame) -> bool {
        panels::unchanged(self.m, frame.idler(), &frame.data.input.panels)
    }

    fn capture_flags(&mut self, draft: &mut Draft) -> Result<()> {
        let scene = SceneLease::acquire()?;
        if let Some(p) = scene.published() {
            scene.check(draft)?;
            draft.flags = p.flags.clone().ok_or("missing country flags")?;
            flags::install_published(draft.idler, &draft.flags);
            Ok(())
        } else {
            draft.flags.capture(self.m, draft.idler)
        }
    }

    fn same_flags(&mut self, frame: &Frame) -> Result<bool> {
        let scene = SceneLease::acquire()?;
        if let Some(p) = scene.published() {
            scene.check(&frame.data)?;
            Ok(p.flags.as_ref() == Some(&frame.data.flags))
        } else {
            frame.data.flags.unchanged(self.m, frame.idler())
        }
    }

    fn capture_alerts(&mut self, draft: &Draft) -> AlertTooltips {
        let alerts = AlertTooltips::capture(self.m, draft.idler);
        resources::publish(self.m, draft.sequence, &draft.flags, alerts.titles(draft.sequence), || tooltip::font(self.m, draft.idler));
        alerts
    }

    fn same_alerts(&mut self, frame: &Frame) -> bool {
        frame.data.input.alerts.unchanged(self.m, frame.idler())
    }

    fn same_world(&self, draft: &Draft) -> bool {
        let current = if draft.source.is_some() {
            SceneLease::acquire().and_then(|scene| scene.check(draft)).is_ok()
        } else {
            draft.origin.is_some() && draft.origin == Origin::read(self.m, draft.idler)
        };
        current && draft.world.meshes.current() && draft.icons.active()
    }

    /// Discard staged navigation and tooltips while keeping the GUI projection.
    fn discard_interface(&mut self) {
        panels::reset();
        tooltip::reset();
    }

    fn superseded(&self) -> Option<&'static str> {
        if panels::uses_ordered_inputs() {
            return None;
        }
        snapshot::superseded_layer()
    }

    fn submit(&mut self, frame: &Frame) -> Result<()> {
        frame.data.world.submit(self.m, frame.idler())
    }

    fn flush_unpublished(&mut self) {
        if !panels::uses_ordered_inputs() {
            snapshot::flush_unpublished(self.m);
        }
    }

    fn take_icons(&mut self, idler: usize) -> icons::Snapshot {
        icons::capture(idler)
    }

    fn notify_frame_prepared(&mut self) {
        eu4_harmony_core_native::probes::frame_prepared();
    }

    fn mark_tooltip_before_draw(&mut self, updated: bool) {
        tooltip::mark_updated_before_draw(updated);
    }

    fn clear_tooltip(&mut self) {
        tooltip::clear();
    }

    fn reset_tooltip(&mut self) {
        tooltip::reset();
    }

    /// Discard staged navigation and the frame snapshot while keeping the GUI projection.
    fn clear_snapshot(&mut self) {
        panels::reset();
        snapshot::reset();
    }

    /// Clear the frame snapshot and force reprojection after device resources are released.
    fn invalidate_device_snapshot(&mut self) {
        panels::invalidate_device();
        snapshot::reset();
    }

    fn discard_placing_icons(&mut self) {
        icons::discard_placing();
    }

    fn clear_all_icons(&mut self) {
        icons::clear();
    }

    fn draw_inline_native(&mut self, idler: usize) {
        // Preparation may have consumed the refresh flags and the
        // province rectangles. Finish the transfers without replaying it.
        let ordered = panels::uses_ordered_inputs();
        let _pass = ordered.then(|| panels::GuiPassGuard::enter(self.m, Some(idler)));
        if ordered {
            // An inline scene still uses the simulation's map. A transient
            // failure may leave virtual pages, so finish any outstanding
            // device work before letting the game walk its own draw lists.
            if let Ok(layers) = snapshot::WorldSnapshot::published_layers(idler) {
                if let Err(error) = layers.submit(self.m) {
                    log_once!("drawing: retrying map uploads inline: {error}");
                    snapshot::flush_inline(self.m);
                }
            } else {
                snapshot::flush_inline(self.m);
            }
            if let Err(error) = prepare::ambient(self.m, idler) {
                log_once!("drawing: ambient sound unavailable: {error}");
            }
            COMPLETED.set(Completed::Names);
        } else {
            snapshot::flush_inline(self.m);
        }
        let arrows = ordered
            .then(|| {
                panels::with_active_lease(|lease| {
                    let p = lease.publication();
                    let selected = super::interaction::gui_selected_units(p);
                    super::arrows::reconcile_published(self.m, idler, p, &selected, 0.0)
                })
            })
            .flatten()
            .and_then(|result| result.map_err(|e| log_once!("drawing: movement arrows unavailable: {e}")).ok());
        let _arrows = arrows.as_ref().and_then(|v| super::arrows::activate(v, false));
        let _flags = super::flags::inline(self.m, idler);
        unsafe { direct1(self.m, DRAWING)(idler) };
    }

    fn follow_camera(&mut self, frame: &Frame) -> bool {
        let idler = frame.idler();
        if let Err(e) = super::minimap::follow_camera(self.m, idler) {
            log_once!("drawing: minimap viewport could not follow the camera: {e}");
        }
        if !FRAMES.valid(frame) {
            return true;
        }
        let moved = match icons::follow_camera(self.m, idler, &frame.data.icons) {
            Ok(moved) => moved,
            Err(e) => {
                log!("drawing: map icons could not follow camera: {e}");
                true
            }
        };
        if moved && FRAMES.valid(frame) {
            if let Err(e) = tooltip::dismiss_map(self.m, idler) {
                log_once!("drawing: could not dismiss the previous map tooltip: {e}");
            }
        }
        moved
    }

    fn step_display_followers(&mut self, frame: &Frame) -> bool {
        let idler = frame.idler();
        let tooltip_moved = match tooltip::follow_cursor(self.m, idler) {
            Ok(moved) => moved,
            Err(e) => {
                log!("drawing: tooltip could not follow cursor: {e}");
                true
            }
        };
        if !FRAMES.valid(frame) {
            return true;
        }
        let Some(idler) = super::InGameIdler::from_addr(idler) else { return true };
        let slides_moved = match slides::advance_gui(self.m, idler) {
            Ok(moved) => moved,
            Err(e) => {
                log!("drawing: window slides could not advance: {e}");
                true
            }
        };
        let mut changed = false;
        if panels::uses_ordered_inputs() && super::drawing_on() {
            if let Ok(manager) = self.m.ptr(idler.addr() + super::InGameIdler::MESSAGE_ICON_HOLDER) {
                if manager != 0 && self.m.ptr(idler.addr() + 0x12e0).is_ok_and(|p| p == 0 || self.m.u8(p + 0xbd) == Ok(0)) {
                    if let Err(e) = super::alerts::STEP.call(self.m, [manager]) {
                        log_once!("drawing: offer animation failed: {e}");
                    }
                }
            }
            changed = panels::dialogs::reap_done_popups(self.m, idler).unwrap_or_else(|e| {
                log_once!("drawing: popup removal failed: {e}");
                true
            });
            changed |= update_gui(self.m, idler.addr()).unwrap_or_else(|e| {
                log_once!("drawing: GUI update failed: {e}");
                true
            });
            if changed {
                bump_gui_reuse_epoch();
            }
        }
        changed || tooltip_moved || slides_moved
    }

    fn draw_prepared_native(&mut self, lease: &Frame, length: f32, is_display: bool) -> Result<()> {
        let idler = lease.idler();
        let frame = &lease.data.world;
        let _routes = super::routes::activate(self.m, &frame.routes)?;
        let scene = SceneLease::acquire()?;
        scene.check(&lease.data)?;
        let selected = scene.published().map(super::interaction::gui_selected_units).unwrap_or_default();
        let units = scene.published().map(|p| p.map_units()).unwrap_or_default();
        let _meshes = super::meshes::activate(self.m, idler, &frame.meshes, is_display, &selected, units)?;
        let layers = frame.layers(idler)?;
        let _names = super::names::activate(&layers.names)?;
        let published;
        let arrows = if let Some(p) = scene.published() {
            published = super::arrows::reconcile_published(self.m, idler, p, &selected, length)?;
            &published
        } else {
            &frame.arrows
        };
        let _arrows = super::arrows::activate(arrows, is_display).ok_or("retired arrow meshes")?;
        let _map = map::activate(&layers);
        let _straits = straits::activate(&layers.straits);
        let _trees = vegetation::activate(&layers.vegetation);
        let _borders = borders::enter(layers.clone(), lease.data.sequence, is_display, idler);
        DRAWING_LENGTH.store(length.to_bits(), Ordering::Relaxed);
        struct DrawGuard;
        impl Drop for DrawGuard {
            fn drop(&mut self) {
                PREPARED_DRAW_THREAD.store(0, Ordering::Release);
            }
        }
        PREPARED_DRAW_THREAD.store(eu4_harmony_core_base::thread_id(), Ordering::Release);
        let _guard = DrawGuard;

        let _panels = panels::enter(self.m, idler, &lease.data.input.panels)?;
        if is_display && panels::uses_ordered_inputs() {
            SceneLease::acquire()?.check(&lease.data)?;
            let moved = GUI_REUSE.with(|r| r.current.get().is_some_and(|(_, _, dirty)| dirty));
            refresh_scene(self.m, moved)?;
        }
        if !FRAMES.valid(lease) || SceneLease::acquire()?.check(&lease.data).is_err() {
            return Err("retired while applying panel visibility".into());
        }
        if panels::uses_ordered_inputs() {
            prepare::ambient(self.m, idler)?;
        }
        let watched = eu4_harmony_core_native::probes::drawing_frame_begins(self.m);
        let _gui = super::gui::enter(is_display, &FRAMES.generation, lease.data.sequence);
        unsafe { direct1(self.m, DRAWING)(idler) };
        drop(_gui);
        eu4_harmony_core_native::probes::drawing_frame_ends(watched);
        Ok(())
    }

    fn reset_slides(&mut self) {
        slides::reset();
    }

    fn reset_animations(&mut self) {
        animations::reset();
    }
}

/// Recovery runs with exclusive world access. Never repeat work that consumed a
/// native request before a later part of preparation failed.
pub(super) fn completed(step: Completed) -> bool {
    super::is_prepared_draw() || COMPLETED.get() >= step
}

fn stage_or_fallback_with(frames: &Publication, subs: &mut impl PresentationSubs, idler: usize, allow_stage: bool) -> bool {
    let Some(mut draft) = allow_stage.then(|| frames.begin(idler)).flatten() else {
        fallback_inline_with(frames, subs, idler, Completed::None);
        return false;
    };
    let Ok(scene_lease) = SceneLease::acquire() else {
        fallback_inline_with(frames, subs, idler, Completed::None);
        return false;
    };
    let scene = scene_lease.source().and_then(|source| {
        draft.source = source;
        if let Some(flags) = scene_lease.published().and_then(|p| p.flags.as_ref()) {
            flags::install_published(idler, flags);
        }
        subs.prepare_scene()
    });
    if !frames.owns(&draft) {
        return false;
    }
    if let Err(e) = scene {
        log!("drawing: GUI scene could not be prepared: {e}");
        fallback_inline_with(frames, subs, idler, Completed::None);
        return false;
    }
    draft.input = subs.update_tooltips(idler);
    if !frames.owns(&draft) {
        return false;
    }
    let mut done = Completed::Tooltips;
    let prepared = subs.prepare_frame(idler, &mut done);
    if !frames.owns(&draft) {
        return false;
    }
    let captured = prepared.and_then(|_| subs.capture_scene(&mut draft, false)).and_then(|_| scene_lease.check(&draft));
    if !frames.owns(&draft) {
        return false;
    }
    if let Err(e) = captured {
        log!("drawing: frame could not be prepared: {e}");
        fallback_inline_with(frames, subs, idler, done);
        return false;
    }
    draft.icons = subs.take_icons(idler);
    if !frames.stage(draft) {
        // Reentered a reset or a different native frame during capture.
        // The previous idler is no longer safe even for an inline draw.
        return false;
    }
    subs.mark_tooltip_before_draw(true);
    true
}

fn fallback_inline_with(frames: &Publication, subs: &mut impl PresentationSubs, idler: usize, done: Completed) {
    // Let `0x815946` run `0x6eb6e0` AFTER `0x815928` (`0xe1ac80`) clears
    // temporary map highlights, matching vanilla order on paused/inline frames.
    subs.mark_tooltip_before_draw(done >= Completed::Tooltips);
    // Keep the elapsed time already spent on a local fade. The next
    // inline native tooltip update still belongs to this idler.
    subs.clear_tooltip();
    subs.clear_snapshot();
    frames.clear();
    subs.discard_placing_icons();
    struct PrefixGuard(Completed);
    impl Drop for PrefixGuard {
        fn drop(&mut self) {
            COMPLETED.set(self.0);
        }
    }
    let _guard = PrefixGuard(COMPLETED.replace(done));
    subs.draw_inline_native(idler);
}

fn upload_with(frames: &Publication, subs: &mut impl PresentationSubs, frame: &Frame) -> Result<()> {
    if !frames.valid(frame) {
        return Err("retired before upload".into());
    }
    subs.submit(frame)?;
    if !frames.valid(frame) {
        return Err("retired during upload".into());
    }
    Ok(())
}

fn draw_prepared_with(
    frames: &Publication,
    reuse: &GuiReuseState,
    subs: &mut impl PresentationSubs,
    frame: &Frame,
    length: f32,
    is_display: bool,
) -> Result<()> {
    let scene = SceneLease::acquire()?;
    scene.check(&frame.data)?;
    upload_with(frames, subs, frame)?;
    // A frame callback can move the camera after marker placement but
    // before the first draw. Check the same camera as meshes and routes
    // on every draw. Only display turns need an extra tooltip/slide step.
    let camera_changed = subs.follow_camera(frame);
    if !frames.valid(frame) {
        return Err("retired during camera placement".into());
    }
    let dirty = !is_display || subs.step_display_followers(frame) || camera_changed;
    // Uploads and native setters can invoke callbacks, revoke resources
    // or tear down the entire scene. Bind the native lists only now.
    if !frames.valid(frame) || subs.superseded().is_some() {
        return Err("retired during presentation".into());
    }
    reuse.begin_frame(frame.data.sequence, GUI_EPOCH.load(Ordering::Acquire), dirty);
    struct EndReuse<'a>(&'a GuiReuseState);
    impl Drop for EndReuse<'_> {
        fn drop(&mut self) {
            self.0.end_frame();
        }
    }
    let _end_reuse = EndReuse(reuse);
    subs.draw_prepared_native(frame, length, is_display)
}

/// Release staged resources and invalidate the GUI projection even when the world survives a device reset.
fn reset_all_with(frames: &Publication, subs: &mut impl PresentationSubs, on_main: bool, reset_camera: impl FnOnce()) {
    frames.clear();
    super::scene::reset();
    resources::reset();
    subs.clear_all_icons();
    subs.reset_tooltip();
    subs.invalidate_device_snapshot();
    if on_main {
        reset_camera();
        subs.reset_slides();
        subs.reset_animations();
    }
}

// -----------------------------------------------------------------------------
// Module interface used by `drawing`
// -----------------------------------------------------------------------------

/// Drop rejected frame resources and force the next GUI pass to reproject.
pub(super) fn invalidate() {
    FRAMES.clear();
    panels::invalidate_device();
    resources::reset();
    snapshot::reset();
}

pub(super) fn resource_frame_current(sequence: u64) -> bool {
    FRAMES.current_generation(sequence)
}

pub(super) fn is_active() -> bool {
    FRAMES.active()
}

#[cfg(feature = "dev")]
pub(super) fn published_sequence() -> Option<u64> {
    FRAMES.published_sequence()
}

#[cfg(feature = "dev")]
pub(super) fn current_publication_sequence(idler: usize) -> Option<u64> {
    FRAMES.current().filter(|frame| frame.idler() == idler).map(|frame| frame.publication_sequence())
}

pub(super) fn current_sequence(idler: usize) -> Option<u64> {
    FRAMES.current().filter(|frame| frame.idler() == idler).map(|frame| frame.data.sequence)
}

pub(super) fn bump_gui_reuse_epoch() {
    GUI_EPOCH.fetch_add(1, Ordering::Release);
}

pub(super) fn acquire(current_idler: usize, must_draw_here: bool) -> Option<Frame> {
    FRAMES.acquire(current_idler, must_draw_here)
}

pub(super) fn picking_models(idler: usize, root: super::publication::PublicationRoot) -> Option<Arc<Models>> {
    let device = super::WORLD_EXECUTOR.device_generation();
    if let Some(frame) = FRAMES.matching(idler, root, device) {
        return frame.data.world.meshes.models();
    }
    PICKING.with_borrow(|draft| {
        let draft = draft.as_ref().filter(|d| d.idler == idler && d.source.accepts(root, device))?;
        draft.models.clone()
    })
}

/// Wheel ownership is also tested outside the main input walk. Use
/// the visibility of the scene that supplied the native hit lists.
pub(super) fn with_panels<T>(m: &Memory, idler: usize, read: impl FnOnce() -> Result<T>) -> Result<T> {
    with_panels_checked(m, idler, SceneLease::check, read)
}

/// Reserve input against the displayed panels even if the simulation has
/// published a newer revision in the same context since the last GUI pass.
pub(super) fn with_handoff_panels<T>(m: &Memory, idler: usize, read: impl FnOnce() -> Result<T>) -> Result<T> {
    with_panels_checked(m, idler, SceneLease::check_handoff, read)
}

fn with_panels_checked<T>(m: &Memory, idler: usize, check: fn(&SceneLease, &Draft) -> Result<()>, read: impl FnOnce() -> Result<T>) -> Result<T> {
    let frame = FRAMES.current().filter(|f| f.idler() == idler).ok_or("missing GUI frame")?;
    let scene = SceneLease::acquire()?;
    check(&scene, &frame.data)?;
    let _panels = panels::enter(m, idler, &frame.data.input.panels)?;
    check(&scene, &frame.data)?;
    if !FRAMES.valid(&frame) {
        return Err("retired before GUI wheel dispatch".into());
    }
    read()
}

/// The GUI thread owns live controls. Their captions and
/// tooltips must see the same values as the draw that populated them.
pub(super) fn interact(m: &Memory, frame: &Frame, input: impl FnOnce(&SceneInput) -> Progress) -> Option<Progress> {
    if !FRAMES.valid(frame) {
        return None;
    }
    let scene = SceneLease::acquire().ok()?;
    scene.check(&frame.data).ok()?;
    let _dispatch = panels::dialogs::input::manager_pass();
    let _flags = flags::activate_for_input(&frame.data.flags);
    let _panels = panels::enter(m, frame.idler(), &frame.data.input.panels).ok()?;
    if panels::uses_ordered_inputs() {
        scene.check(&frame.data).ok()?;
        refresh_scene(m, false).ok()?;
    }
    scene.check(&frame.data).ok()?;
    interact_with(&FRAMES, frame, input)
}

fn refresh_scene(m: &Memory, moved: bool) -> Result<()> {
    let epoch = GUI_EPOCH.load(Ordering::Acquire);
    if panels::take_rebuild() || moved || panels::projected() || PREPARED_EPOCH.get() != epoch {
        PREPARED_EPOCH.set(0);
        GUI_REUSE.with(|r| r.walked.set(None));
        super::gui::release_projection(m);
        super::prepare_scene(m)?;
        PREPARED_EPOCH.set(epoch);
    }
    Ok(())
}

/// A control setter may pump a nested reset. Recheck the exact borrowed
/// publication before resolving another native owner, even at a reused idler.
pub fn input_active(idler: usize, input: &SceneInput) -> bool {
    input_active_with(&FRAMES, idler, input)
}

fn input_active_with(frames: &Publication, idler: usize, input: &SceneInput) -> bool {
    flags::input_active() && frames.current().is_some_and(|f| f.idler() == idler && std::ptr::eq(&f.data.input, input))
}

fn interact_with(frames: &Publication, frame: &Frame, input: impl FnOnce(&SceneInput) -> Progress) -> Option<Progress> {
    if !frames.valid(frame) {
        return None;
    }
    let progress = {
        let _flags = flags::activate_for_input(&frame.data.flags);
        resources::interact(frame.data.sequence, || input(&frame.data.input))
    };
    // A native setter may have pumped a reset. A surviving Arc keeps the
    // bytes alive but cannot authorize camera dispatch on a replaced scene.
    frames.valid(frame).then_some(progress)
}

pub(super) fn can_reuse_gui_lists(graphics: usize, other_camera: bool) -> bool {
    GUI_REUSE.with(|reuse| {
        if panels::projected() {
            // A local slide changes the walk even at a fixed camera.
            reuse.walked.set(None);
            return false;
        }
        reuse.can_reuse(graphics, other_camera)
    })
}

pub(super) fn take_camera_dt(now: Instant) -> f32 {
    CAMERA_CLOCK.with(|c| c.borrow_mut().take_step(now)).unwrap_or(DEFAULT_FIRST_CAMERA_DT)
}

pub(super) fn reset_camera_dt() {
    CAMERA_CLOCK.with(|c| c.borrow_mut().reset());
}

/// Enters paired wall-clock `dt` overrides for camera updates, UI window
/// slides, and 3D skeletal/particle animations around `CInGameIdler::Update`
/// (`0x8137c0`).
pub(super) fn enter_frame_dt_guards(cam_active: &'static AtomicU32, cam_value: &'static AtomicU32, capture_for_display: bool) -> FrameDtGuards {
    let now = Instant::now();
    let cam_dt = CAMERA_CLOCK.with(|c| c.borrow_mut().take_step(now));
    FrameDtGuards {
        _camera: DtOverrideGuard::enter(cam_active, cam_value, cam_dt),
        _slide: slides::enter_dt_guard(now),
        _animations: animations::enter_dt_guard(now, capture_for_display),
    }
}

/// Called at the native draw site. Temporary highlights, requests and the
/// current GUI scene still belong together here. Do not expose the draft.
pub(super) fn stage_or_fallback(m: &Memory, idler: usize, allow_stage: bool) -> bool {
    if panels::uses_ordered_inputs() {
        let mut subs = LiveSubs { m };
        let mut stage = || -> Result<bool> {
            let lease = SceneLease::acquire().ok();
            let p = lease.as_ref().and_then(SceneLease::published).filter(|p| p.scene.is_some() && p.flags.is_some());
            let initial;
            let values = match p {
                Some(p) => p,
                None => {
                    initial = super::sim_loop::initial_scene(m)?;
                    &initial
                }
            };
            let flags = values.flags.as_ref().ok_or("missing country flags")?;
            flags::install_published(idler, flags);
            let world = reconcile_world(m, idler, values, flags)?;
            if allow_stage && p.is_some() && values.layers.is_some() {
                if let Some(mut draft) = FRAMES.begin(idler) {
                    draft.source = lease.as_ref().ok_or("missing scene")?.source()?;
                    draft.world = world;
                    if FRAMES.stage(draft) {
                        tooltip::mark_updated_before_draw(true);
                        return Ok(true);
                    }
                    tooltip::mark_updated_before_draw(true);
                    return Ok(false);
                }
            }
            FRAMES.clear();
            let _icons = icons::reconcile_published(m, idler, values)?;
            super::prepare_scene(m)?;
            let _routes = super::routes::activate(m, &world.routes)?;
            let selected = super::interaction::gui_selected_units(values);
            let _meshes = super::meshes::activate(m, idler, &world.meshes, false, &selected, values.map_units())?;
            tooltip::mark_updated_before_draw(false);
            subs.draw_inline_native(idler);
            Ok(false)
        };
        return stage().unwrap_or_else(|e| {
            log_once!("drawing: cannot stage published scene: {e}");
            tooltip::mark_updated_before_draw(true);
            FRAMES.clear();
            false
        });
    }
    let can_stage = allow_stage && snapshot::ready_for_native_pass() && !flags::pending() && !super::meshes::diagnostics(m);
    stage_or_fallback_with(&FRAMES, &mut LiveSubs { m }, idler, can_stage)
}

/// The safe point can repaint the map or change map mode. Refresh the
/// draft in place if needed, without replaying native preparation or
/// exposing any intermediate combination of layers to the next reader.
pub(super) fn seal(m: &Memory, idler: usize) -> Option<Frame> {
    if panels::uses_ordered_inputs() {
        let mut draft = FRAMES.take()?;
        let scene = SceneLease::acquire().ok()?;
        scene.check(&draft).ok()?;
        if draft.idler != idler {
            return None;
        }
        prepare_controls(m, &mut draft, scene.published()?).map_err(|e| log_once!("drawing: cannot seal published frame: {e}")).ok()?;
        scene.check(&draft).ok()?;
        let frame = FRAMES.commit(draft)?;
        eu4_harmony_core_native::probes::frame_prepared();
        return Some(frame);
    }
    seal_with(&FRAMES, &mut LiveSubs { m }, idler)
}

fn seal_with(frames: &Publication, subs: &mut impl PresentationSubs, idler: usize) -> Option<Frame> {
    let Some(mut draft) = frames.take() else {
        if !frames.active() {
            subs.flush_unpublished();
        }
        return None;
    };
    let mut finish = || -> Result<()> {
        if draft.idler != idler {
            return Err("idler replaced before publication".into());
        }
        let scene = SceneLease::acquire()?;
        scene.check(&draft)?;
        if subs.superseded().is_some() {
            draft.input.hover = None;
            subs.capture_scene(&mut draft, true)?;
            if !frames.owns(&draft) {
                return Err("reset while refreshing the map".into());
            }
        }
        capture_interface(frames, subs, &mut draft, None)?;
        scene.check(&draft)
    };
    if let Err(e) = finish() {
        if frames.retire(draft.sequence, true) {
            subs.clear_snapshot();
            subs.flush_unpublished();
            log!("drawing: frame could not be sealed: {e}");
        }
        return None;
    }
    let frame = frames.commit(draft)?;
    subs.notify_frame_prepared();
    Some(frame)
}

/// Finish a complete interface under the same ownership as the world.
fn capture_interface(frames: &Publication, subs: &mut impl PresentationSubs, draft: &mut Draft, previous: Option<&Frame>) -> Result<()> {
    draft.input.panels = subs.prepare_panels(draft)?;
    if !frames.owns(draft) {
        return Err("reset while preparing GUI panels".into());
    }
    if previous.is_some() {
        subs.refresh_icons(draft)?;
        if !frames.owns(draft) {
            return Err("reset while rebuilding map windows".into());
        }
        // Reconciliation can replace the windows that supplied both the
        // native draw and hit lists. Build them after the last page setter.
        subs.prepare_scene()?;
        if !frames.owns(draft) {
            return Err("reset while rebuilding GUI lists".into());
        }
    }
    subs.capture_flags(draft)?;
    if !frames.owns(draft) {
        return Err("reset while capturing GUI flags".into());
    }
    if previous.is_some_and(|frame| frame.data.flags != draft.flags) {
        return Err("country flags changed".into());
    }
    draft.input.alerts = subs.capture_alerts(draft);
    if !frames.owns(draft) {
        return Err("reset while capturing alerts".into());
    }
    // A visible banner already has an independently validated source
    // for first hover, even after another button has been visited.
    draft.input.hover = draft.input.hover.take().filter(|hit| !hit.is_banner(&draft.input.alerts));
    if let Some(layer) = subs.superseded() {
        return Err(format!("{layer} changed during final capture"));
    }
    if previous.is_some() && !subs.same_world(draft) {
        return Err("world changed while rebuilding GUI".into());
    }
    Ok(())
}

pub(super) fn retire_unstaged_frame(m: &Memory) {
    retire_unstaged_with(&FRAMES, &mut LiveSubs { m });
}

fn retire_unstaged_with(frames: &Publication, subs: &mut impl PresentationSubs) {
    #[cfg(feature = "dev")]
    HANDOFF.set(None);
    if let Some(frame) = frames.current() {
        if !frames.retire(frame.data.sequence, false) {
            return;
        }
        subs.clear_snapshot();
    }
    subs.flush_unpublished();
}

pub(super) fn reconcile_command_frame(m: &Memory, navigation_changed: bool) {
    reconcile_command_frame_with(&FRAMES, &mut LiveSubs { m }, navigation_changed);
}

/// The absence of a completed session receipt permits a command-only
/// handoff. It does not authorize mixing a new interface with arbitrary
/// map data. Check ownership and resources on both sides of recapture.
fn reconcile_command_frame_with(frames: &Publication, subs: &mut impl PresentationSubs, navigation_changed: bool) {
    let Some(frame) = frames.current() else {
        subs.flush_unpublished();
        return;
    };
    let mut sequence = frame.data.sequence;
    let mut reconcile = || -> Result<u64> {
        let scene = SceneLease::acquire()?;
        scene.check(&frame.data)?;
        if !subs.same_world(&frame.data) {
            return Err("world or resources invalidated".into());
        }
        if let Some(layer) = subs.superseded() {
            return Err(layer.into());
        }
        if let Some(hover) = &frame.data.input.hover {
            hover.revoke();
        }
        if !subs.same_flags(&frame)? {
            return Err("country flags changed".into());
        }
        if !frames.valid(&frame) {
            return Err("reset during validation".into());
        }
        // A displaced control may already have been destroyed. Never
        // validate its address or inherit its binding in the replacement.
        if !navigation_changed && subs.same_alerts(&frame) && frames.valid(&frame) && subs.same_panels(&frame) {
            if frames.valid(&frame) && subs.same_world(&frame.data) && subs.superseded().is_none() {
                return Ok(sequence);
            }
            return Err("world changed during validation".into());
        }
        let mut draft = frames.refresh(&frame).ok_or("retired before GUI refresh")?;
        sequence = draft.sequence;
        subs.discard_interface();
        capture_interface(frames, subs, &mut draft, Some(&frame))?;
        scene.check(&draft)?;
        frames.commit(draft).ok_or("retired before GUI publication")?;
        Ok(sequence)
    };
    let result = reconcile();
    #[cfg(feature = "dev")]
    {
        let before = frame.data.sequence;
        let world = frame.data.world_sequence;
        let (outcome, after, reason) = match &result {
            Ok(after) if *after == before => ("kept", *after, "unchanged"),
            Ok(after) => ("refreshed", *after, "interface"),
            Err(error) => ("retired", 0, error.as_str()),
        };
        log!("drawing: GUI handoff outcome={outcome} before={before} after={after} world={world} reason={reason}");
        HANDOFF.set(result.as_ref().ok().copied());
    }
    if result.is_err() && frames.retire(sequence, false) {
        subs.clear_snapshot();
        subs.flush_unpublished();
    }
}

#[cfg(feature = "dev")]
thread_local! {
    static HANDOFF: Cell<Option<u64>> = const { Cell::new(None) };
}

#[cfg(feature = "dev")]
pub(super) fn note_displayed(frame: &Frame) {
    if HANDOFF.get() == Some(frame.sequence()) {
        if let Some(batch) = super::running_batch() {
            HANDOFF.set(None);
            let sequence = frame.sequence();
            let world = frame.data.world_sequence;
            log!("drawing: GUI handoff displayed sequence={sequence} world={world} batch={batch}");
        }
    }
}

/// Both consumers hold the exact same map, flag and window values. The
/// simulation may now advance, but no draw reads another publication.
pub(super) fn draw_prepared(m: &Memory, frame: &Frame, length: f32, is_display: bool) -> bool {
    with_frame(&FRAMES, &mut LiveSubs { m }, frame, is_display, |subs| {
        GUI_REUSE.with(|reuse| draw_prepared_with(&FRAMES, reuse, subs, frame, length, is_display))
    })
}

pub(super) fn finish_uploads(m: &Memory, frame: &Frame) {
    snapshot::finish_skipped(|| {
        finish_uploads_with(&FRAMES, &mut LiveSubs { m }, frame);
    });
}

fn finish_uploads_with(frames: &Publication, subs: &mut impl PresentationSubs, frame: &Frame) {
    with_frame(frames, subs, frame, false, |subs| upload_with(frames, subs, frame));
}

fn with_frame<S: PresentationSubs>(frames: &Publication, subs: &mut S, frame: &Frame, is_display: bool, action: impl FnOnce(&mut S) -> Result<()>) -> bool {
    if PRESENTING.replace(true) {
        return false;
    }
    struct PresentGuard;
    impl Drop for PresentGuard {
        fn drop(&mut self) {
            PRESENTING.set(false);
        }
    }
    let _guard = PresentGuard;
    let _flags = flags::activate(&frame.data.flags, is_display);
    let result = action(subs);
    if let Err(e) = result {
        if frames.retire(frame.data.sequence, !is_display) {
            subs.clear_snapshot();
            log!("drawing: invalidated map frame: {e}");
        }
        return false;
    }
    frames.valid(frame)
}

/// Clears every staged presentation artifact and resets camera/slide clocks.
pub(super) fn reset_all(m: &Memory, on_main: bool) {
    super::flags::reset();
    let mut subs = LiveSubs { m };
    reset_all_with(&FRAMES, &mut subs, on_main, reset_camera_dt);
    if on_main {
        borders::reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[derive(Default)]
    struct MockSubs {
        fail_scene: bool,
        fail_frame: bool,
        fail_snapshot: bool,
        stale: bool,
        world_changed: bool,
        flag_error: bool,
        flag_change: bool,
        panel_change: bool,
        alert_change: bool,
        submissions: usize,
        fail_submit: bool,
        retire_on_capture: Option<Arc<Publication>>,
        retire_on_panels: Option<Arc<Publication>>,
        retire_on_flags: Option<Arc<Publication>>,
        retire_on_submit: Option<Arc<Publication>>,
        retire_on_follow: Option<Arc<Publication>>,
        camera_changed: bool,
        display_dirty: bool,
        reentrant_reuse_probe: Option<(usize, bool)>,
        reentrant_reuse_results: Vec<bool>,
        events: Vec<&'static str>,
    }

    impl PresentationSubs for MockSubs {
        fn prepare_scene(&mut self) -> Result<()> {
            self.events.push("prepare_scene");
            if self.fail_scene {
                Err("scene error".into())
            } else {
                Ok(())
            }
        }
        fn update_tooltips(&mut self, _: usize) -> SceneInput {
            self.events.push("update_tooltips");
            SceneInput::default()
        }
        fn prepare_frame(&mut self, _: usize, done: &mut Completed) -> Result<()> {
            self.events.push("prepare_frame");
            if self.fail_frame {
                *done = Completed::Colors;
                Err("frame error".into())
            } else {
                *done = Completed::Names;
                Ok(())
            }
        }
        fn capture_scene(&mut self, _: &mut Draft, repaint: bool) -> Result<()> {
            self.events.push(if repaint { "repaint" } else { "capture_scene" });
            self.stale = false;
            if let Some(frames) = self.retire_on_capture.take() {
                frames.clear();
                frames.commit(frames.begin(0x101).unwrap()).unwrap();
            }
            if self.fail_snapshot {
                Err("snapshot error".into())
            } else {
                Ok(())
            }
        }
        fn prepare_panels(&mut self, draft: &Draft) -> Result<panels::Panels> {
            self.events.push("prepare_panels");
            if let Some(frames) = self.retire_on_panels.take() {
                frames.clear();
                frames.commit(frames.begin(draft.idler).unwrap()).unwrap();
            }
            Ok(Default::default())
        }
        fn same_panels(&mut self, _: &Frame) -> bool {
            !self.panel_change
        }
        fn capture_flags(&mut self, _: &mut Draft) -> Result<()> {
            self.events.push("capture_flags");
            if let Some(frames) = self.retire_on_flags.take() {
                frames.clear();
                frames.commit(frames.begin(0x100).unwrap()).unwrap();
            }
            if self.flag_error {
                Err("bad country table".into())
            } else {
                Ok(())
            }
        }
        fn same_flags(&mut self, _: &Frame) -> Result<bool> {
            Ok(!self.flag_change)
        }
        fn capture_alerts(&mut self, _: &Draft) -> AlertTooltips {
            self.events.push("capture_alerts");
            AlertTooltips::default()
        }
        fn same_alerts(&mut self, _: &Frame) -> bool {
            !self.alert_change
        }
        fn same_world(&self, draft: &Draft) -> bool {
            !self.world_changed && draft.origin.is_none_or(|origin| origin.state == eu4_harmony_core_native::speed_up::world_state_seq())
        }
        fn discard_interface(&mut self) {
            self.events.push("discard_interface");
        }
        fn superseded(&self) -> Option<&'static str> {
            self.stale.then_some("map labels")
        }
        fn submit(&mut self, _: &Frame) -> Result<()> {
            self.submissions += 1;
            if self.fail_submit {
                return Err("device unavailable".into());
            }
            if let Some(frames) = self.retire_on_submit.take() {
                frames.clear();
            }
            Ok(())
        }
        fn flush_unpublished(&mut self) {
            self.events.push("flush_unpublished");
        }
        fn take_icons(&mut self, _: usize) -> icons::Snapshot {
            self.events.push("icons_prepared");
            icons::Snapshot::default()
        }
        fn notify_frame_prepared(&mut self) {
            self.events.push("notify_prepared");
        }
        fn mark_tooltip_before_draw(&mut self, updated: bool) {
            self.events.push(if updated { "tooltip_before_draw:true" } else { "tooltip_before_draw:false" });
        }
        fn clear_tooltip(&mut self) {
            self.events.push("clear_tooltip");
        }
        fn reset_tooltip(&mut self) {
            self.events.push("reset_tooltip");
        }
        fn clear_snapshot(&mut self) {
            self.events.push("clear_snapshot");
        }
        fn invalidate_device_snapshot(&mut self) {
            self.events.push("invalidate_device_snapshot");
        }
        fn discard_placing_icons(&mut self) {
            self.events.push("discard_placing_icons");
        }
        fn clear_all_icons(&mut self) {
            self.events.push("clear_all_icons");
        }
        fn draw_inline_native(&mut self, _: usize) {
            self.events.push(if completed(Completed::Names) {
                "draw_after_prefix"
            } else if completed(Completed::Colors) {
                assert!(!completed(Completed::Passes));
                "draw_after_colors"
            } else {
                "draw_inline"
            });
        }
        fn follow_camera(&mut self, _: &Frame) -> bool {
            if let Some(frames) = self.retire_on_follow.take() {
                frames.clear();
            }
            self.events.push("follow_camera");
            self.camera_changed
        }
        fn step_display_followers(&mut self, _: &Frame) -> bool {
            self.events.push("step_display");
            self.display_dirty
        }
        fn draw_prepared_native(&mut self, _: &Frame, _: f32, _: bool) -> Result<()> {
            self.events.push("draw_prepared");
            if let Some((graphics, other_camera)) = self.reentrant_reuse_probe {
                self.reentrant_reuse_results.push(can_reuse_gui_lists(graphics, other_camera));
            }
            Ok(())
        }
        fn reset_slides(&mut self) {
            self.events.push("reset_slides");
        }
        fn reset_animations(&mut self) {
            self.events.push("reset_animations");
        }
    }

    #[test]
    fn wall_clock_dt_tracks_unclamped_and_clamped_deltas_with_floor_and_cap() {
        let t0 = Instant::now();
        let mut plain = WallClockDt::new(0.0, 0.1);
        assert_eq!(plain.take_unclamped(t0), None);
        let mut total = 0.0_f32;
        for step in [7u64, 14, 21, 28, 35, 41, 48] {
            total += plain.take_unclamped(t0 + Duration::from_millis(step)).expect("delta after seed");
        }
        assert!((total - 0.048).abs() < 1e-5, "expected 0.048 s wall time, got {total}");
        assert_eq!(plain.take_clamped(t0 + Duration::from_millis(400)), Some(0.1));
        plain.reset();
        assert_eq!(plain.take_unclamped(t0 + Duration::from_millis(407)), None);

        // Slide clock floors immediate native updates to min_dt so clamped slides finish.
        let mut slide = WallClockDt::new(1e-4, 0.1);
        assert_eq!(slide.take_unclamped(t0), None);
        let t1 = t0 + Duration::from_millis(7);
        assert!((slide.take_unclamped(t1).unwrap() - 0.007).abs() < 0.001);
        assert_eq!(slide.take_clamped(t1), Some(1e-4));
        assert_eq!(slide.take_clamped(t1 + Duration::from_millis(500)), Some(0.1));
    }

    #[test]
    fn staging_success_failure_fallback_and_full_reset_preserve_order_and_clear_snapshot() {
        let frames = Publication::default();
        let mut subs = MockSubs::default();

        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        assert!(frames.acquire(0x100, false).is_none());
        assert_eq!(subs.events, ["prepare_scene", "update_tooltips", "prepare_frame", "capture_scene", "icons_prepared", "tooltip_before_draw:true"]);
        subs.events.clear();
        let initial = seal_with(&frames, &mut subs, 0x100).unwrap();
        assert_eq!(subs.events, ["prepare_panels", "capture_flags", "capture_alerts", "notify_prepared"]);
        let repeated = frames.acquire(0x100, false).unwrap();
        assert!(Arc::ptr_eq(&initial.data, &repeated.data));
        assert!(frames.acquire(0x101, false).is_none());
        assert!(frames.acquire(0x100, false).is_some());
        assert!(frames.acquire(0x100, true).is_none());

        // Failure in prepare_frame triggers inline fallback, including `clear_snapshot`.
        subs.events.clear();
        subs.fail_frame = true;
        assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        assert!(!frames.active());
        assert_eq!(
            subs.events,
            [
                "prepare_scene",
                "update_tooltips",
                "prepare_frame",
                "tooltip_before_draw:true",
                "clear_tooltip",
                "clear_snapshot",
                "discard_placing_icons",
                "draw_after_colors"
            ]
        );

        subs.fail_frame = false;
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        subs.fail_snapshot = true;
        subs.events.clear();
        assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        assert!(!frames.active());
        assert!(subs.events.contains(&"clear_snapshot"));
        assert!(!subs.events.contains(&"notify_prepared"));
        assert_eq!(subs.events.last(), Some(&"draw_after_prefix"));
        assert!(subs.events.contains(&"tooltip_before_draw:true"));
        assert!(!completed(Completed::Colors));
        subs.events.clear();
        assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, false));
        assert_eq!(subs.events, ["tooltip_before_draw:false", "clear_tooltip", "clear_snapshot", "discard_placing_icons", "draw_inline"]);

        // Full reset clears every staged artifact and resets both clocks on main.
        subs.events.clear();
        let mut cam_reset = false;
        reset_all_with(&frames, &mut subs, true, || cam_reset = true);
        assert!(cam_reset);
        assert_eq!(subs.events, ["clear_all_icons", "reset_tooltip", "invalidate_device_snapshot", "reset_slides", "reset_animations"]);
    }

    #[test]
    fn another_handoff_revokes_a_native_hover() {
        let frames = Publication::default();
        let mut subs = MockSubs::default();
        let (hit, usable) = tooltip::Retained::test_presentation();
        let mut draft = frames.begin(0x100).unwrap();
        draft.input.hover = Some(hit);
        let scene = frames.commit(draft).unwrap();
        let hover = scene.data.input.hover.as_ref().unwrap();
        reconcile_command_frame_with(&frames, &mut subs, false);
        assert!(frames.valid(&scene));
        assert!(!usable(hover));
    }

    #[test]
    fn a_real_input_revision_survives_both_handoffs_but_the_next_world_write_revokes_them() {
        use crate::drawing::{Application, InGameIdler, World, APP, APP_SESSION, LOCAL_HANDLER_VTABLE, MAP_MANAGER, SESSION_HANDLER, WORLD};
        use eu4_harmony_core_native::{
            speed_up,
            test_image::{Image, Object},
        };
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let handler = Object::new(0x130).u64(0, m.at(LOCAL_HANDLER_VTABLE) as u64);
        let session = Object::new(SESSION_HANDLER + 8).u64(SESSION_HANDLER, handler.at() as u64);
        let app = Object::new(APP_SESSION + 8).u64(APP_SESSION, session.at() as u64);
        let idler = Object::new(InGameIdler::RETURN + 8).u64(0, m.at(MAP_MANAGER) as u64).u64(InGameIdler::APPLICATION, app.at() as u64);
        app.set(Application::CURRENT_IDLER, &idler.at().to_le_bytes());
        let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, idler.at() as u64);
        image.u64(APP, app.at() as u64).u64(WORLD, world.at() as u64);
        let frames = Publication::default();
        let mut draft = frames.begin(idler.at()).unwrap();
        draft.origin = Some(Origin::read(m, idler.at()).unwrap());
        let initial = frames.commit(draft).unwrap();
        let mut subs = MockSubs::default();
        for navigation_changed in [false, true] {
            let ui = speed_up::ui_state_seq();
            speed_up::note_discrete_input();
            assert_ne!(ui, speed_up::ui_state_seq());
            assert!(initial.data.origin == Origin::read(m, idler.at()));
            reconcile_command_frame_with(&frames, &mut subs, navigation_changed);
            assert!(Arc::ptr_eq(&initial.data.world, &frames.current().unwrap().data.world));
        }
        speed_up::note_world_state_changed();
        assert!(initial.data.origin != Origin::read(m, idler.at()));
        reconcile_command_frame_with(&frames, &mut subs, true);
        assert!(!frames.active());
    }

    #[test]
    fn a_rejection_or_interface_refresh_allows_long_batches_on_the_same_world() {
        // Each draw acquires a scene lease against the shared executor.
        let _guard = panels::test_publication_lock();
        for layer in ["rejected", "input", "alerts", "panels"] {
            let frames = Publication::default();
            let mut subs = MockSubs::default();
            assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
            let initial = seal_with(&frames, &mut subs, 0x100).unwrap();
            subs.events.clear();
            subs.alert_change = layer == "alerts";
            subs.panel_change = layer == "panels";
            let navigation_changed = layer == "input";
            reconcile_command_frame_with(&frames, &mut subs, navigation_changed);
            let next = frames.acquire(0x100, false).unwrap();
            assert!(Arc::ptr_eq(&initial.data.world, &next.data.world));
            if layer == "rejected" {
                assert!(frames.valid(&initial));
                assert!(subs.events.is_empty());
            } else {
                assert!(!frames.valid(&initial));
                assert_ne!(initial.data.sequence, next.data.sequence);
                assert!(Arc::ptr_eq(&initial.data.world, &next.data.world));
                assert!(interact_with(&frames, &initial, |_| panic!("old input")).is_none());
            }
            subs.camera_changed = true;
            let reuse = GuiReuseState::new();
            for _ in 0..128 {
                let display = frames.acquire(0x100, false).unwrap();
                assert!(Arc::ptr_eq(&next.data, &display.data));
                draw_prepared_with(&frames, &reuse, &mut subs, &display, 0.016, true).unwrap();
            }
            assert_eq!(subs.submissions, 128);
            assert_eq!(subs.events.iter().filter(|&&event| event == "follow_camera").count(), 128);
            assert!(!subs.events.contains(&"capture_scene"));
        }
    }

    #[test]
    fn gui_refresh_cannot_commit_or_revoke_a_replacement_at_the_same_address() {
        for step in ["panels", "flags"] {
            let frames = Arc::new(Publication::default());
            let mut subs = MockSubs::default();
            let initial = frames.commit(frames.begin(0x100).unwrap()).unwrap();
            if step == "panels" {
                subs.retire_on_panels = Some(frames.clone());
            } else {
                subs.retire_on_flags = Some(frames.clone());
            }
            reconcile_command_frame_with(&frames, &mut subs, true);
            assert!(!frames.valid(&initial));
            let replacement = frames.acquire(0x100, false).unwrap();
            assert!(!Arc::ptr_eq(&initial.data.world, &replacement.data.world));
            assert!(!subs.events.contains(&"capture_alerts"));
            assert!(!subs.events.contains(&"clear_snapshot"));
            assert!(!subs.events.contains(&"flush_unpublished"));
        }
    }

    #[test]
    fn command_only_turns_keep_the_previous_publication_or_retire_it_before_flushing() {
        let frames = Publication::default();
        let mut subs = MockSubs::default();
        reconcile_command_frame_with(&frames, &mut subs, false);
        assert_eq!(subs.events, ["flush_unpublished"]);
        for layer in ["flags", "unstaged", "world", "map", "lists"] {
            subs = MockSubs::default();
            assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
            let initial = seal_with(&frames, &mut subs, 0x100).unwrap();
            subs.events.clear();
            reconcile_command_frame_with(&frames, &mut subs, false);
            assert!(subs.events.is_empty());
            assert!(frames.valid(&initial));
            subs.flag_change = layer == "flags";
            subs.world_changed = layer == "world";
            subs.fail_scene = layer == "lists";
            subs.stale = layer == "map";
            if layer == "unstaged" {
                retire_unstaged_with(&frames, &mut subs);
            } else {
                reconcile_command_frame_with(&frames, &mut subs, true);
            }
            assert!(subs.events.ends_with(&["clear_snapshot", "flush_unpublished"]));
            assert!(!subs.events.contains(&"capture_alerts"));
            assert!(draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &initial, 0., true).is_err());
            assert_eq!(subs.submissions, 0);
            assert!(!frames.active());
        }
    }

    #[test]
    fn a_draft_cannot_be_retagged_at_seal_and_a_pure_refresh_keeps_the_map() {
        use crate::drawing::publication::{world_executor, Revision, SessionId, Viewer};
        use eu4_harmony_core_world::Tag;
        let _guard = panels::test_publication_lock();
        let bus = world_executor();
        let viewer = Viewer::Player(Tag(0x0100_0001_0041_5246));
        bus.install_world(true, SessionId::FIRST, viewer).unwrap();
        let publish = |revision| bus.publish_initial(Revision::new(revision), |_| Ok(())).unwrap();
        let frames = Publication::default();
        let mut subs = MockSubs::default();
        let root = publish(1);
        assert!(stage_or_fallback_with(&frames, &mut subs, 6, true));
        let first = seal_with(&frames, &mut subs, 6).unwrap();
        let source = first.data.source.unwrap();
        assert_eq!(publish(1), root);
        assert_ne!(bus.acquire().unwrap().sequence(), source.publication);
        draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &first, 0., true).unwrap();
        assert!(frames.matching(6, root, source.device).is_some());
        let next = publish(2);
        assert!(frames.matching(6, next, source.device).is_none());
        assert!(draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &first, 0., true).is_err());
        assert!(stage_or_fallback_with(&frames, &mut subs, 6, true));
        bus.switch_viewer(true, Viewer::Player(Tag(0x0100_0002_0042_4148))).unwrap();
        bus.switch_viewer(true, viewer).unwrap();
        assert_ne!(publish(2).viewer_serial, next.viewer_serial);
        assert!(seal_with(&frames, &mut subs, 6).is_none());
        assert!(!frames.active());
    }

    #[test]
    fn callback_repaint_never_replays_native_requests_and_failed_seal_yields_one_inline_draw() {
        let frames = Publication::default();
        let mut subs = MockSubs::default();
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        subs.events.clear();
        subs.stale = true;
        let first = seal_with(&frames, &mut subs, 0x100).unwrap();
        assert!(subs.events.contains(&"repaint"));
        assert!(!subs.events.contains(&"prepare_frame"));
        assert!(seal_with(&frames, &mut subs, 0x100).is_none());
        assert!(frames.valid(&first));
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        subs.flag_error = true;
        assert!(seal_with(&frames, &mut subs, 0x100).is_none());
        assert!(!frames.active());
        assert_eq!(subs.events.last(), Some(&"flush_unpublished"));
        assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        assert_eq!(subs.events.last(), Some(&"draw_inline"));
        subs.flag_error = false;
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        assert!(seal_with(&frames, &mut subs, 0x100).is_some());
    }

    #[test]
    fn a_reset_while_preparing_panels_stops_capture_even_at_the_same_address() {
        let frames = Arc::new(Publication::default());
        let mut subs = MockSubs { retire_on_panels: Some(frames.clone()), ..MockSubs::default() };
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        subs.events.clear();
        assert!(seal_with(&frames, &mut subs, 0x100).is_none());
        assert_eq!(subs.events, ["prepare_panels"]);
        assert_eq!(frames.current().unwrap().idler(), 0x100);
    }

    #[test]
    fn a_reset_while_capturing_flags_cannot_read_alerts_or_revoke_a_new_frame_at_the_same_address() {
        let frames = Arc::new(Publication::default());
        let mut subs = MockSubs { retire_on_flags: Some(frames.clone()), ..MockSubs::default() };
        assert!(stage_or_fallback_with(&frames, &mut subs, 0x100, true));
        subs.events.clear();
        assert!(seal_with(&frames, &mut subs, 0x100).is_none());
        assert_eq!(subs.events, ["prepare_panels", "capture_flags"]);
        assert_eq!(frames.current().unwrap().idler(), 0x100);
    }

    #[test]
    fn local_input_borrows_one_publication_and_cannot_authorize_a_replaced_scene() {
        let frames = Publication::default();
        let frame = frames.commit(frames.begin(3).unwrap()).unwrap();
        let progress = Progress { wheel: 1, ..Progress::default() };
        assert!(!flags::input_active());
        let result = interact_with(&frames, &frame, |input| {
            assert!(flags::input_active());
            assert!(std::ptr::eq(input, &frame.data.input));
            assert!(input_active_with(&frames, 3, input));
            assert!(!input_active_with(&frames, 4, input));
            progress
        });
        assert_eq!(result, Some(progress));
        assert!(!flags::input_active());
        assert!(!input_active_with(&frames, 3, &frame.data.input));
        let replaced = interact_with(&frames, &frame, |input| {
            frames.clear();
            frames.commit(frames.begin(3).unwrap()).unwrap();
            assert!(!input_active_with(&frames, 3, input));
            progress
        });
        assert_eq!(replaced, None);
        assert!(!flags::input_active());
        assert!(interact_with(&frames, &frame, |_| panic!("stale input")).is_none());
        let current = frames.current().unwrap();
        assert_eq!(interact_with(&frames, &current, |_| progress), Some(progress));
    }

    #[test]
    fn a_capture_interrupted_by_a_new_idler_cannot_reclaim_icons_or_draw_the_retired_idler_inline() {
        let frames = Arc::new(Publication::default());
        for fail_snapshot in [true, false] {
            let mut subs = MockSubs { fail_snapshot, retire_on_capture: Some(frames.clone()), ..MockSubs::default() };
            assert!(!stage_or_fallback_with(&frames, &mut subs, 0x100, true));
            assert_eq!(subs.events.last(), Some(&"capture_scene"));
            assert_eq!(frames.current().unwrap().idler(), 0x101);
        }
    }

    #[test]
    fn a_capped_frame_never_draws_and_a_failed_upload_requires_one_inline_recovery() {
        let frames = Publication::default();
        let mut subs = MockSubs::default();
        let frame = frames.commit(frames.begin(3).unwrap()).unwrap();
        finish_uploads_with(&frames, &mut subs, &frame);
        assert!(frames.valid(&frame));
        assert_eq!(subs.submissions, 1);
        assert!(subs.events.is_empty());

        subs.fail_submit = true;
        let next = frames.commit(frames.begin(3).unwrap()).unwrap();
        finish_uploads_with(&frames, &mut subs, &next);
        assert!(!frames.active());
        assert_eq!(subs.submissions, 2);
        assert_eq!(subs.events, ["clear_snapshot"]);
        subs.fail_submit = false;
        assert!(!stage_or_fallback_with(&frames, &mut subs, 3, true));
        assert_eq!(subs.events.last(), Some(&"draw_inline"));
        assert!(stage_or_fallback_with(&frames, &mut subs, 3, true));
        assert!(seal_with(&frames, &mut subs, 3).is_some());
    }

    #[test]
    fn native_resource_revocation_during_upload_or_positioning_prevents_draw() {
        let frames = Arc::new(Publication::default());
        let mut subs = MockSubs::default();
        for (upload, is_display) in [(true, true), (false, false), (false, true)] {
            let frame = frames.commit(frames.begin(3).unwrap()).unwrap();
            if upload {
                subs.retire_on_submit = Some(frames.clone());
            } else {
                subs.retire_on_follow = Some(frames.clone());
            }
            assert!(draw_prepared_with(&frames, &GuiReuseState::new(), &mut subs, &frame, 0.1, is_display).is_err());
            assert!(!subs.events.contains(&"draw_prepared"));
        }
        assert_eq!(subs.events, ["follow_camera", "follow_camera"]);
    }

    #[test]
    fn draw_prepared_manages_gui_reuse_and_display_dirty_invalidation() {
        let _lock = panels::test_publication_lock();
        let frames = Publication::default();
        let mut subs = MockSubs { reentrant_reuse_probe: Some((0x10, false)), ..MockSubs::default() };
        let frame = frames.commit(frames.begin(0x200).unwrap()).unwrap();

        // Native frame (`is_display = false`) does not step GUI followers, invalidates
        // GUI reuse, and allows `0x8183b0` to re-enter `can_reuse_gui_lists`
        // on the thread-local `GUI_REUSE` without borrowing conflicts.
        GUI_REUSE.with(|reuse| {
            draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.016, false).unwrap();
        });
        assert_eq!(subs.events, ["follow_camera", "draw_prepared"]);
        assert_eq!(subs.reentrant_reuse_results, [false]);
        // Outside a prepared draw, `can_reuse_gui_lists` reports false.
        assert!(!can_reuse_gui_lists(0x10, false));

        // Clean GUI frame steps followers; re-entrant `can_reuse_gui_lists`
        // matches the walked `(graphics, seq, epoch, other_camera)` tuple.
        subs.events.clear();
        subs.display_dirty = false;
        GUI_REUSE.with(|reuse| {
            draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
        });
        assert_eq!(subs.events, ["follow_camera", "step_display", "draw_prepared"]);
        assert_eq!(subs.reentrant_reuse_results, [false, true]);

        // Reprojecting windows invalidates reuse but must not skip the
        // display turn's visual clocks, even on the same publication.
        subs.events.clear();
        subs.camera_changed = true;
        GUI_REUSE.with(|reuse| {
            draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
        });
        assert_eq!(subs.events, ["follow_camera", "step_display", "draw_prepared"]);
        assert_eq!(subs.reentrant_reuse_results, [false, true, false]);
        subs.camera_changed = false;

        // Switching camera invalidates reuse for that draw; dirty GUI resets it.
        subs.reentrant_reuse_probe = Some((0x10, true));
        GUI_REUSE.with(|reuse| {
            draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
        });
        assert_eq!(subs.reentrant_reuse_results, [false, true, false, false]);

        subs.display_dirty = true;
        GUI_REUSE.with(|reuse| {
            draw_prepared_with(&frames, reuse, &mut subs, &frame, 0.007, true).unwrap();
        });
        assert_eq!(subs.reentrant_reuse_results, [false, true, false, false, false]);
    }

    #[test]
    fn camera_clock_smooths_alternating_frame_intervals_conserves_wall_time_and_handles_edges() {
        let mut clock = CameraClockDt::new();
        let mut t = Instant::now();
        // First step seeds timestamp; callers use native dt or DEFAULT_FIRST_CAMERA_DT (GUI).
        assert_eq!(clock.take_step(t), None);
        // Zero / sub-millisecond elapsed time returns MIN_CAMERA_DT without recording into samples.
        assert_eq!(clock.take_step(t), Some(MIN_CAMERA_DT));

        // Feed alternating 7 ms / 13 ms frames: once filled, the
        // 8-frame rolling mean holds steady at ~10 ms instead of oscillating 2x.
        let mut steady = Vec::new();
        for i in 0..16 {
            t += Duration::from_millis(if i % 2 == 0 { 13 } else { 7 });
            let dt = clock.take_step(t).unwrap();
            if i >= CAMERA_DT_WINDOW {
                steady.push(dt);
            }
        }
        for dt in steady {
            assert!((dt - 0.010).abs() < 0.0005, "expected ~10 ms steady dt, got {dt}");
        }

        // Back-to-back sub-millisecond step after a full window returns MIN_CAMERA_DT
        // instead of double-stepping a full 10 ms period.
        t += Duration::from_micros(200);
        assert_eq!(clock.take_step(t), Some(MIN_CAMERA_DT));

        // A single 80 ms hitch is spread smoothly over the 8-frame window (~18.8 ms)
        // rather than jerking 80 ms or distorting drag velocity to 11x.
        t += Duration::from_millis(80);
        let after_hitch = clock.take_step(t).unwrap();
        assert!(after_hitch > 0.015 && after_hitch < 0.025, "expected smoothed hitch dt, got {after_hitch}");

        // Long discontinuity (> 250 ms, e.g. alt-tab / crossing hold-back) resets
        // history and returns None instead of pushing 0.1 s into the window.
        t += Duration::from_millis(500);
        assert_eq!(clock.take_step(t), None);
        t += Duration::from_millis(7);
        let resumed = clock.take_step(t).unwrap();
        assert!((resumed - 0.007).abs() < 0.0005, "post-discontinuity sample must start fresh, got {resumed}");

        // Periodic longer interval every eight frames (20 ms + seven 7 ms intervals = 69 ms).
        // rolling mean conserves exact 1.0x wall time without downward bias.
        clock.reset();
        assert_eq!(clock.take_step(t), None);
        let mut cycle_sum = 0.0f32;
        for cycle in 0..2 {
            for frame in 0..CAMERA_DT_WINDOW {
                t += Duration::from_millis(if frame == 0 { 20 } else { 7 });
                let dt = clock.take_step(t).unwrap();
                if cycle == 1 {
                    cycle_sum += dt;
                }
            }
        }
        assert!((cycle_sum - 0.069).abs() < 0.001, "expected exact 69 ms wall time conservation, got {cycle_sum}");
    }

    #[test]
    fn retiring_a_stale_display_draw_allows_the_next_native_frame_to_stage_instead_of_forcing_inline() {
        let frames = Publication::default();
        let frame = frames.commit(frames.begin(0x100).unwrap()).unwrap();
        let mut subs = MockSubs { fail_submit: true, ..Default::default() };
        assert!(!with_frame(&frames, &mut subs, &frame, true, |s| s.submit(&frame)));
        assert!(!frames.active());
        assert!(frames.begin(0x100).is_some(), "GUI retirement must not set retry_inline");

        let native_frame = frames.commit(frames.begin(0x100).unwrap()).unwrap();
        assert!(!with_frame(&frames, &mut subs, &native_frame, false, |s| s.submit(&native_frame)));
        assert!(frames.begin(0x100).is_none(), "native prepared draw failure still triggers one inline recovery");
    }
}
