//! The GUI reconciles a publication into a draft and prepares its controls.
//! A committed frame can be drawn repeatedly while the simulation advances.
mod clock;
pub(super) use clock::*;
mod draft;
pub(super) use draft::*;
mod reuse;
pub(super) use reuse::*;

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

const APP_ANIMATED_SPRITES_ENABLED: usize = 0x329;
const STEP_ANIMATED_SPRITES: usize = 0x14bfb00;
const GUI_UPDATE: usize = 0x14e9fa0;
pub(super) fn points() -> [Point; 6] {
    [
        Point::keep(0x14c5b1d, "80 bb 29 03 00 00 00 74 08 0f 28 c6 e8 d2 9f ff ff", "Advance animated GUI sprites when enabled")
            .uses(&[APP_ANIMATED_SPRITES_ENABLED]),
        Point::keep(STEP_ANIMATED_SPRITES, "40 56 48 83 ec 40 48 8b 05 43 8f e9 00", "Advance active animated GUI sprites"),
        Point::keep(0x14c5b2e, "48 8b 0d bb 39 e8 00 0f 57 c9 f2 0f 5a cf e8 5f 44 02 00", "Update the GUI for the current frame").uses(&[super::GUI_MANAGER]),
        Point::keep(GUI_UPDATE, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "Advance GUI widgets"),
        Point::keep(0x14ea001, "48 8b be 78 01 00 00 48 2b be 70 01 00 00", "Active GUI widgets")
            .uses(&[GuiManager::ACTIVE_WIDGETS, GuiManager::ACTIVE_WIDGETS + 8]),
        Point::keep(0x14ea07a, "48 8b ae 18 01 00 00 48 8b be 10 01 00 00", "Registered GUI widgets")
            .uses(&[GuiManager::REGISTERED_WIDGETS, GuiManager::REGISTERED_WIDGETS + 8]),
    ]
}

fn step_animated_sprites(m: &Memory, idler: usize) -> Result<()> {
    if m.base == 0 {
        return Ok(());
    }
    let dt = f32::from_bits(m.u32(idler + super::IDLER_FRAME_INTERVAL)?);
    if dt.is_finite() && dt > 0.0 {
        let app = m.ptr(m.at(super::APP))?;
        if app != 0 && m.u8(app + APP_ANIMATED_SPRITES_ENABLED)? != 0 {
            let step: unsafe extern "C" fn(f32) = unsafe { std::mem::transmute(m.at(STEP_ANIMATED_SPRITES)) };
            unsafe { step(dt.min(0.1)) };
        }
    }
    Ok(())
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

static FRAMES: LazyLock<Publication> = LazyLock::new(Publication::default);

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

thread_local! {
    static PRESENTING: Cell<bool> = const { Cell::new(false) };
    static COMPLETED: Cell<Completed> = const { Cell::new(Completed::None) };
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
        snapshot::clear_frame();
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
            super::cursor::sync_on_main(self.m, idler);
            if let Err(e) = super::idler_gui::step_on_main(self.m, idler) {
                log_once!("drawing: idler GUI update failed: {e}");
            }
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
        let dt = super::take_main_draw_dt(Instant::now());
        if ordered {
            if let Ok(scene) = SceneLease::acquire() {
                if let Some(p) = scene.published() {
                    if let Err(e) = super::scene::step_floating_texts_on_draw(self.m, idler, p, dt) {
                        log_once!("drawing: floating map text unavailable: {e}");
                    }
                }
            }
        }
        let arrows = ordered
            .then(|| {
                panels::with_active_lease(|lease| {
                    let p = lease.publication();
                    let selected = super::interaction::gui_selected_units(p);
                    super::arrows::reconcile_published(self.m, idler, p, &selected, dt)
                })
            })
            .flatten()
            .and_then(|result| result.map_err(|e| log_once!("drawing: movement arrows unavailable: {e}")).ok());
        let _arrows = arrows.as_ref().and_then(|v| super::arrows::activate(v, false));
        let _flags = super::flags::inline(self.m, idler);
        if ordered {
            tooltip::sync_before_draw(self.m, idler);
        }
        unsafe { direct1(self.m, DRAWING)(idler) };
        if ordered {
            let _ = borders::clear_temporary_marks(self.m, idler);
        }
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
            if let Ok(Some(holder)) = idler.message_icon_holder(self.m) {
                if !idler.alerts_blocked(self.m).unwrap_or(false) {
                    let before = holder.visual_motion_fingerprint(self.m).ok();
                    if let Err(e) = super::alerts::STEP.call(self.m, [holder.addr()]) {
                        log_once!("drawing: offer animation failed: {e}");
                    }
                    let after = holder.visual_motion_fingerprint(self.m).ok();
                    if before != after || !holder.animations_settled(self.m).unwrap_or(true) {
                        changed = true;
                    }
                }
            }
            if let Err(e) = step_animated_sprites(self.m, idler.addr()) {
                log_once!("drawing: animated GUI sprite update failed: {e}");
            }
            changed |= panels::dialogs::reap_done_popups(self.m, idler).unwrap_or_else(|e| {
                log_once!("drawing: popup removal failed: {e}");
                true
            });
            changed |= super::idler_gui::step_on_main(self.m, idler.addr()).unwrap_or_else(|e| {
                log_once!("drawing: idler GUI update failed: {e}");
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
        let selected = scene.published().map(|p| super::interaction::gui_selected_units(p)).unwrap_or_default();
        let units = scene.published().map(|p| p.map_units()).unwrap_or_default();
        let _meshes = super::meshes::activate(self.m, idler, &frame.meshes, is_display, &selected, units)?;
        let layers = frame.layers(idler)?;
        let _names = super::names::activate(&layers.names)?;
        let published;
        let arrows = if let Some(p) = scene.published() {
            super::scene::step_floating_texts_on_draw(self.m, idler, p, length)?;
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
        if panels::uses_ordered_inputs() {
            if !is_display {
                if let Err(e) = step_animated_sprites(self.m, idler) {
                    log_once!("drawing: animated GUI sprite update failed: {e}");
                }
                if let Err(e) = super::idler_gui::step_on_main(self.m, idler) {
                    log_once!("drawing: idler GUI update failed: {e}");
                }
            }
            super::cursor::sync_on_main(self.m, idler);
        }
        if !FRAMES.valid(lease) || SceneLease::acquire()?.check(&lease.data).is_err() {
            return Err("retired while applying panel visibility".into());
        }
        if panels::uses_ordered_inputs() {
            prepare::ambient(self.m, idler)?;
            tooltip::sync_before_draw(self.m, idler);
        }
        struct ClearTemporaryMarks<'a> {
            m: &'a Memory,
            idler: usize,
            active: bool,
        }
        impl Drop for ClearTemporaryMarks<'_> {
            fn drop(&mut self) {
                if self.active {
                    let _ = borders::clear_temporary_marks(self.m, self.idler);
                }
            }
        }
        let _clear_marks = ClearTemporaryMarks { m: self.m, idler, active: panels::uses_ordered_inputs() };
        let watched = eu4_harmony_core_native::probes::drawing_frame_begins(self.m);
        let _gui = super::gui::enter(is_display, &FRAMES.generation, lease.data.sequence);
        unsafe { direct1(self.m, DRAWING)(idler) };
        drop(_gui);
        drop(_clear_marks);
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
    subs.clear_all_icons();
    subs.reset_tooltip();
    if on_main {
        resources::reset();
        subs.invalidate_device_snapshot();
        reset_camera();
        subs.reset_slides();
        subs.reset_animations();
    } else {
        snapshot::reset();
    }
}

// -----------------------------------------------------------------------------
// Module interface used by `drawing`
// -----------------------------------------------------------------------------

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

pub(super) fn acquire(current_idler: usize, must_draw_here: bool) -> Option<Frame> {
    FRAMES.acquire(current_idler, must_draw_here)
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
        let retry_inline = !is_display && !panels::uses_ordered_inputs();
        if frames.retire(frame.data.sequence, retry_inline) {
            subs.clear_snapshot();
            log!("drawing: invalidated map frame: {e}");
        }
        return false;
    }
    frames.valid(frame)
}

/// Revokes shared staged frames, icons, tooltip generations, and map-layer
/// snapshots from a non-main thread without mutating main-thread TLS or calling
/// native GUI/device destructors off the OS main thread.
pub(super) fn revoke_shared() {
    super::flags::reset();
    FRAMES.clear();
    super::scene::reset();
    icons::clear();
    tooltip::revoke_shared();
    snapshot::reset();
    snapshot::release_resources();
}

/// Clears every staged presentation artifact and resets camera/slide clocks.
pub(super) fn reset_all(m: &Memory, on_main: bool) {
    super::flags::reset();
    let mut subs = LiveSubs { m };
    reset_all_with(&FRAMES, &mut subs, on_main, reset_camera_dt);
    if on_main {
        icons::drain_retired(m);
        COMPLETED.set(Completed::None);
        super::cursor::reset();
        borders::reset();
    }
}

#[cfg(test)]
mod tests;
