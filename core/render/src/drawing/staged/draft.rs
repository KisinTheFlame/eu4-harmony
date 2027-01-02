use super::*;
// Preparing the controls retires the previous frame. A hit during this
// interval must see the same unit models as the first display of the draft.
pub(super) struct DraftPicking {
    pub(super) idler: usize,
    pub(super) source: FrameSource,
    pub(super) models: Option<Arc<Models>>,
}

thread_local! {
    static PICKING: RefCell<Option<DraftPicking>> = const { RefCell::new(None) };
}

pub(super) struct PickingGuard(Option<DraftPicking>);

impl PickingGuard {
    pub(super) fn enter(picking: DraftPicking) -> Self {
        Self(PICKING.replace(Some(picking)))
    }
}

impl Drop for PickingGuard {
    fn drop(&mut self) {
        PICKING.replace(self.0.take());
    }
}

pub(in crate::drawing) fn has_active_frame(idler: usize) -> bool {
    let Ok(lease) = SceneLease::acquire() else { return false };
    let Ok(Some(source)) = lease.source() else { return false };
    FRAMES.matching(idler, source.root, source.device).is_some()
}
pub(super) fn reconcile_world(
    m: &Memory,
    idler: usize,
    p: &crate::drawing::publication::Publication,
    flags: &flags::Snapshot,
) -> Result<Arc<snapshot::WorldSnapshot>> {
    let dt = f32::from_bits(m.u32(idler + crate::drawing::IDLER_FRAME_LENGTH)?);
    let world = crate::drawing::scene::reconcile_published_scene(m, idler, p, flags, dt)?;
    crate::drawing::meshes::release_reconciled(m, p.mesh_stamp);
    Ok(Arc::new(world))
}

pub(in crate::drawing) fn sync_published_frame(m: &Memory, idler: usize, executor: &crate::drawing::publication::Executor) {
    let Ok(lease) = SceneLease::acquire() else { return };
    let Ok(Some(source)) = lease.source() else { return };
    let Some(p) = lease.published() else { return };
    if p.scene.is_none() || p.flags.is_none() || !p.layers.as_ref().is_some_and(snapshot::PublishedLayers::label_resources_current) {
        return;
    }
    let current = || FRAMES.matching(idler, source.root, source.device).filter(|f| f.data.world.meshes.current() && f.data.icons.active());
    if (current().is_none_or(|f| f.data.source != Some(source))
        || crate::drawing::meshes::needs_mesh_release(p.mesh_stamp)
        || crate::drawing::scene::needs_camera_reconcile(m, idler, p)
        || crate::drawing::gui_queue::needs_gui_pass())
        && prepare_published_frame(m, idler).is_none()
    {
        return;
    }
    if current().is_some() {
        executor.acknowledge_published_scene(source.root);
    }
}

pub(in crate::drawing) fn refresh_interface(m: &Memory, idler: usize) -> Option<()> {
    prepare_published_frame(m, idler)
}

pub(super) fn prepare_published_frame(m: &Memory, idler: usize) -> Option<()> {
    let lease = SceneLease::acquire().ok()?;
    let source = lease.source().ok()??;
    let p = lease.published()?;
    if !p.layers.as_ref().is_some_and(snapshot::PublishedLayers::label_resources_current) {
        return None;
    }
    p.scene.as_ref()?;
    let flags = p.flags.as_ref()?;
    let camera_dirty = crate::drawing::scene::needs_camera_reconcile(m, idler, p);
    let old = FRAMES
        .matching(idler, source.root, source.device)
        .filter(|f| f.data.world.meshes.current() && !crate::drawing::meshes::needs_mesh_release(p.mesh_stamp));
    let mut draft = if let Some(ref frame) = old { FRAMES.refresh(frame)? } else { FRAMES.begin(idler)? };
    draft.source = Some(source);
    let draft_seq = draft.sequence;
    let prepare = || -> Result<()> {
        flags::install_published(idler, flags);
        if old.is_none() || camera_dirty {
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

pub(super) fn prepare_controls(m: &Memory, draft: &mut Draft, p: &crate::drawing::publication::Publication) -> Result<()> {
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
    crate::drawing::cursor::sync_on_main(m, idler);
    if !FRAMES.owns(draft) {
        return Err("reset during hover preparation".into());
    }
    draft.input.alerts = subs.capture_alerts(draft);
    draft.input.hover = draft.input.hover.take().filter(|hit| !hit.is_banner(&draft.input.alerts));
    Ok(())
}

pub(in crate::drawing) fn picking_models(idler: usize, root: crate::drawing::publication::PublicationRoot) -> Option<Arc<Models>> {
    let device = crate::drawing::WORLD_EXECUTOR.device_generation();
    if let Some(frame) = FRAMES.matching(idler, root, device) {
        return frame.data.world.meshes.models();
    }
    PICKING.with_borrow(|draft| {
        let draft = draft.as_ref().filter(|d| d.idler == idler && d.source.accepts(root, device))?;
        draft.models.clone()
    })
}

/// Called at the native draw site. Temporary highlights, requests and the
/// current GUI scene still belong together here. Do not expose the draft.
pub(in crate::drawing) fn stage_or_fallback(m: &Memory, idler: usize, allow_stage: bool) -> bool {
    if panels::uses_ordered_inputs() {
        let mut subs = LiveSubs { m };
        let mut stage = || -> Result<bool> {
            let lease = SceneLease::acquire().ok();
            let p = lease.as_ref().and_then(SceneLease::published).filter(|p| p.scene.is_some() && p.flags.is_some());
            let initial;
            let values = match p {
                Some(p) => p,
                None => {
                    initial = crate::drawing::sim_loop::initial_scene(m)?;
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
            crate::drawing::prepare_scene(m)?;
            let _routes = crate::drawing::routes::activate(m, &world.routes)?;
            let selected = crate::drawing::interaction::gui_selected_units(values);
            let _meshes = crate::drawing::meshes::activate(m, idler, &world.meshes, false, &selected, values.map_units())?;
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
    let can_stage = allow_stage && snapshot::ready_for_native_pass() && !flags::pending() && !crate::drawing::meshes::diagnostics(m);
    stage_or_fallback_with(&FRAMES, &mut LiveSubs { m }, idler, can_stage)
}

/// The safe point can repaint the map or change map mode. Refresh the
/// draft in place if needed, without replaying native preparation or
/// exposing any intermediate combination of layers to the next reader.
pub(in crate::drawing) fn seal(m: &Memory, idler: usize) -> Option<Frame> {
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

pub(super) fn seal_with(frames: &Publication, subs: &mut impl PresentationSubs, idler: usize) -> Option<Frame> {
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
pub(super) fn capture_interface(frames: &Publication, subs: &mut impl PresentationSubs, draft: &mut Draft, previous: Option<&Frame>) -> Result<()> {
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

pub(in crate::drawing) fn retire_unstaged_frame(m: &Memory) {
    retire_unstaged_with(&FRAMES, &mut LiveSubs { m });
}

pub(super) fn retire_unstaged_with(frames: &Publication, subs: &mut impl PresentationSubs) {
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

pub(in crate::drawing) fn reconcile_command_frame(m: &Memory, navigation_changed: bool) {
    reconcile_command_frame_with(&FRAMES, &mut LiveSubs { m }, navigation_changed);
}

/// The absence of a completed session receipt permits a command-only
/// handoff. It does not authorize mixing a new interface with arbitrary
/// map data. Check ownership and resources on both sides of recapture.
pub(super) fn reconcile_command_frame_with(frames: &Publication, subs: &mut impl PresentationSubs, navigation_changed: bool) {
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
