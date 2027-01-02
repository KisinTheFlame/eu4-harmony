use super::*;
pub fn can_access_world_here() -> bool {
    if !on_main() && !on_sim() {
        return false;
    }
    if MANUAL_SAVE_OWNS_WORLD.load(Ordering::Acquire) {
        return on_main() && SAVE_DEPTH.get() > 0;
    }
    WORLD_EXECUTOR.main_holds_exclusive_world() == on_main()
}

pub fn invalidate_extension_windows() {
    staged::bump_gui_reuse_epoch();
}

pub fn request_gui_panel_pass() {
    gui_queue::request_panel_pass();
    wake_main_loop();
}

pub fn with_sim_map_refresh(f: &mut dyn FnMut()) {
    if on_sim() && in_staged_game_session() {
        snapshot::produce(f);
        if let Some(ctx) = WORLD_EXECUTOR.active_context() {
            WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
        }
    } else {
        f()
    }
}

pub fn with_console_execution<R: Send + 'static>(needs_main: bool, f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    if !on_sim() {
        return Ok(f());
    }
    if needs_main {
        return WORLD_EXECUTOR.run_on_main_from_sim(f);
    }
    let mut run = Some(f);
    let mut out = None;
    with_sim_map_refresh(&mut || {
        if let Some(f) = run.take() {
            out = Some(f());
        }
    });
    Ok(out.expect("simulation console closure ran"))
}

pub fn sim_parked_in_main_handoff() -> bool {
    on_main() && WORLD_EXECUTOR.main_active()
}

pub fn run_on_sim_during_main_handoff<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    WORLD_EXECUTOR.run_on_sim_during_main_handoff(f)
}

pub fn wake_sim_for_safe_point() {
    WORLD_EXECUTOR.trigger_safe_point()
}

pub fn in_staged_game_session() -> bool {
    panels::uses_ordered_inputs()
}

/// A display-thread snapshot is ready once the GUI has projected the newest
/// publication and no pending input or hover result can still change it.
#[cfg(feature = "dev")]
pub fn interface_settled() -> bool {
    if !in_staged_game_session() {
        return true;
    }
    !panels::GuiInputs::has_pending()
        && !panels::has_pending_transition()
        && !has_pending_camera_orders()
        && !WORLD_EXECUTOR.has_pending_ordered_or_deferred_session()
        && !WORLD_EXECUTOR.needs_capture()
        && !WORLD_EXECUTOR.sim_active()
        && !gui_queue::needs_gui_pass()
        && !scene::has_pending_floating_text()
        && tooltip::tooltip_demands_settled()
        && cursor::is_settled()
        && WORLD_EXECUTOR.latest_published_sequence().is_some_and(|seq| panels::display_sequence().map(|s| s.get()) == Some(seq))
}

pub(super) static FORCE_MAP_NAMES_REBUILD: AtomicBool = AtomicBool::new(false);

/// A larger font page changes the UVs baked into the map's name meshes.
pub fn request_map_names_rebuild() -> bool {
    if !in_staged_game_session() {
        return false;
    }
    FORCE_MAP_NAMES_REBUILD.store(true, Ordering::Release);
    if let Some(ctx) = WORLD_EXECUTOR.active_context() {
        WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
    }
    true
}

/// Rebuilds native province and sea label banks (`map + 0x4e8`) on the OS main
/// thread once a staged session has exited back to the front-end main menu,
/// where simulation layer capture no longer runs.
pub fn flush_pending_map_names_rebuild_outside_session(m: &Memory) {
    use eu4_harmony_core_native::objects::{campaign, gui, Application, GraphicalMap, InGameIdler};
    if !on_main() || in_staged_game_session() || !FORCE_MAP_NAMES_REBUILD.load(Ordering::Acquire) {
        return;
    }
    let Ok(Some(app)) = Application::current(m) else { return };
    let Ok(idler_addr) = app.current_idler(m) else { return };
    let Some(idler) = InGameIdler::from_addr(idler_addr) else { return };
    let Ok(vtable) = idler.vtable(m) else { return };
    if vtable != m.at(campaign::classes::MAP_MANAGER) && vtable != m.at(gui::classes::MAIN_MENU) {
        return;
    }
    let Ok(Some(map)) = app.map(m) else { return };
    if !matches!(map.names_font(m), Ok(Some(_))) {
        return;
    }
    if FORCE_MAP_NAMES_REBUILD.swap(false, Ordering::AcqRel) {
        let rebuilt = glyphs::prepare(|| GraphicalMap::REBUILD_NAMES.call(m, [map.addr()]));
        glyphs::flush_inline(m);
        if let Err(e) = rebuilt {
            FORCE_MAP_NAMES_REBUILD.store(true, Ordering::Release);
            eu4_harmony_core_base::log_once!("drawing: post-session map name rebuild failed: {e}");
        }
    }
}
