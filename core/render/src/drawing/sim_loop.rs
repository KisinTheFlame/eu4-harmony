//! Simulation dispatch and ordered input execution.
mod capture;
#[cfg(any(test, feature = "testing"))]
pub(super) use capture::populate_build;
use capture::*;

mod commands;
mod controller;
pub(super) mod selection;
pub(super) use selection::with_scoped_native_selection;
mod writeback;
#[cfg(test)]
use super::world::ExplicitAccess;
use commands::*;
pub(super) use writeback::queue_selection;
use writeback::{arm_sink, take_writebacks};
#[cfg(test)]
use writeback::{writeback, Spending};
pub(super) mod confirmation;
use super::publication::*;
use super::{
    drawing_on, game_paused, live_single_player_session, on_main, on_sim, run_session_update, single_player_session, Application, GameSession, Memory, Point,
    QuiesceMode, World, APP, CURRENT_SESSION_NUMBER, MAP_MANAGER, STATS, WORLD, WORLD_EXECUTOR,
};
use eu4_harmony_core_native::{
    mid_hook,
    objects::{campaign::globals::END_DATE, InGameIdler, PauseState},
    points::GameFunction,
};
use eu4_harmony_core_world::{self as game, commands as native_commands, domain, economy, scripted_gui, Country, Tag};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock, Mutex,
    },
    time::{Duration, Instant},
};

static LAST_STEP_AT: Mutex<Option<Instant>> = Mutex::new(None);

fn sync_pause_and_deadline(m: &Memory) {
    if WORLD_EXECUTOR.active_context().is_none() {
        return;
    }
    if let Ok(state) = game::world_context_any(m).and_then(|ctx| game::pause_state_of(m, &ctx)) {
        WORLD_EXECUTOR.sync_native_player_paused(m.u8(state + PauseState::PLAYER_PAUSED) == Ok(1));
    }
    let due = day_deadline(m);
    if due.is_some() {
        LAST_STEP_AT.lock().unwrap().get_or_insert_with(Instant::now);
    } else {
        *LAST_STEP_AT.lock().unwrap() = None;
    }
    WORLD_EXECUTOR.set_next_unpaused_day_due(due);
}

static LAST_WORLD_STATE_SEQ: AtomicU64 = AtomicU64::new(0);
/// Earliest wall-clock instant by which the next unpaused single-player day is
/// due to be posted by `0x757ad0`, or `None` when paused or outside single
/// player. Keeps a low `frame_rate_limit` from sleeping past a faster custom
/// game speed.
pub(super) fn day_deadline(m: &Memory) -> Option<Instant> {
    let now = Instant::now();
    let app = m.ptr(m.at(APP)).ok()?;
    let idler = m.ptr(app + Application::CURRENT_IDLER).ok().filter(|&p| p != 0)?;
    let world = m.ptr(m.at(WORLD)).ok().filter(|&w| w != 0)?;
    if m.u8(world + World::CLEARING).ok()? != 0 {
        return None;
    }
    if m.ptr(world + World::MAP_MANAGER).ok()? != idler || m.ptr(idler).ok()? != m.at(MAP_MANAGER) {
        return None;
    }
    let sp = live_single_player_session(m, idler)?;
    if super::panels::uses_ordered_inputs()
        && (!super::owns_paused_session(m, idler, sp) || !super::can_dispatch_paused(m, sp.session) || WORLD_EXECUTOR.pause_snapshot().is_paused())
    {
        return None;
    }
    if game_paused(m, idler) != Some(false) {
        return None;
    }
    let speed_idx = m.i32(world + World::SPEED).ok()?;
    let speeds = eu4_harmony_core_base::settings::current_game_speeds();
    let speed = speeds.get(speed_idx.clamp(0, 4) as usize).copied()?;
    let threshold = match speed.rate() {
        Some(rate) if rate.is_finite() && rate > 0.0 => 1.0 / rate,
        _ => return Some(now),
    };
    let accum = f32::from_bits(m.u32(world + World::DAY_ACCUMULATOR).ok()?);
    let remaining = if accum.is_finite() { (threshold - accum).clamp(0.0, threshold) } else { threshold };
    // Add 1 ms slack so EU4's f32 frame delta reliably crosses `threshold` on
    // wake; any tiny overshoot carries over via `tweaks::game_speed`.
    // Repeated interface work must not postpone a partially elapsed day.
    let start = if drawing_on() { LAST_STEP_AT.lock().unwrap().unwrap_or(now) } else { now };
    Some(start + Duration::from_secs_f32(remaining) + Duration::from_millis(1))
}

const IDLER_SELECTED_COUNTRY_PAGE: usize = 0x1108;
const IDLER_COUNTRY_PAGE_VEC_BEGIN: usize = 0x1110;
const IDLER_COUNTRY_PAGE_VEC_END: usize = 0x1118;
const COUNTRY_PAGE_OPEN_SLOT: usize = 0x40;
const CMD_TAG: usize = 0x50;
const CMD_PERMILLE: usize = 0x58;
const CMD_NAVAL_PERMILLE: usize = 0x5c;
const COUNTRY_CORRUPTION_SPENDING: usize = 0xed4;

static ACTIVE_SESSION: Mutex<Option<Session>> = Mutex::new(None);
// Only the main thread reads GUI pages. Subsequent ordered previews carry
// the selection used to seed prices on a simulation-side viewer switch.
static SELECTION: Mutex<CountryPageSelection> = Mutex::new(CountryPageSelection::CLOSED);

fn sample_country_page_selection(m: &Memory, idler: usize) -> CountryPageSelection {
    if idler == 0 {
        return CountryPageSelection::CLOSED;
    }
    let begin = m.ptr(idler + IDLER_COUNTRY_PAGE_VEC_BEGIN).unwrap_or(0);
    let end = m.ptr(idler + IDLER_COUNTRY_PAGE_VEC_END).unwrap_or(0);
    let count = (end.saturating_sub(begin) / 8).min(CountryPageIndex::COUNT);
    let open = begin != 0
        && (0..count).any(|index| {
            let Ok(page) = m.ptr(begin + index * 8) else {
                return false;
            };
            page != 0 && m.vslot(page, COUNTRY_PAGE_OPEN_SLOT).and_then(|f| m.call(f, &[page])).is_ok_and(|v| v & 0xff != 0)
        });
    if !open {
        return CountryPageSelection::CLOSED;
    }
    CountryPageSelection {
        any_country_page_open: true,
        selected_page: m.i32(idler + IDLER_SELECTED_COUNTRY_PAGE).ok().and_then(CountryPageIndex::try_from_i32),
    }
}

fn current_sp_session() -> Option<Session> {
    *ACTIVE_SESSION.lock().unwrap()
}

pub(super) fn ready_session(m: &Memory, idler: usize) -> Option<Session> {
    let session = single_player_session(m, idler)?;
    let prices = economy::current_economy_snapshot();
    (current_sp_session() == Some(session) && prices.initialized && prices.authorized).then_some(session)
}

pub(super) fn enter_session(m: &Memory, idler: usize) {
    let Some(session) = single_player_session(m, idler) else {
        if WORLD_EXECUTOR.active_context().is_some() {
            economy::set_economy_simulation_authorized(false);
        }
        WORLD_EXECUTOR.set_active_session(None);
        *LAST_STEP_AT.lock().unwrap() = None;
        WORLD_EXECUTOR.set_next_unpaused_day_due(None);
        return;
    };
    let Ok(ctx) = game::world_context_any(m) else { return };
    let viewer = Viewer::from_player(ctx.player);
    let id = expected_session_id();
    let active = WORLD_EXECUTOR.active_context();
    let revision = match active {
        Some(old) if old.session == id && current_sp_session() == Some(session) => {
            WORLD_EXECUTOR.set_active_session(Some(session));
            if super::panels::uses_ordered_inputs() {
                WORLD_EXECUTOR.enable_safe_points();
            }
            let revision = old.revision.max(Revision::new(1));
            if old.viewer != viewer {
                WORLD_EXECUTOR.switch_viewer(true, viewer);
            } else if economy::current_economy_snapshot().authorized {
                if !WORLD_EXECUTOR.is_active_context_publication_current_or_pending() {
                    WORLD_EXECUTOR.retry_stalled_capture();
                }
                return;
            }
            revision
        }
        _ => {
            selection::reset();
            confirmation::reset();
            clear_tracked_tickets();
            if active.is_some() {
                WORLD_EXECUTOR.load_world(true, id, viewer);
            } else {
                WORLD_EXECUTOR.install_world(true, id, viewer);
            }
            *ACTIVE_SESSION.lock().unwrap() = Some(session);
            super::camera_sync::sync_from_main(m, idler);
            *LAST_STEP_AT.lock().unwrap() = None;
            WORLD_EXECUTOR.set_active_session(Some(session));
            if super::panels::uses_ordered_inputs() {
                WORLD_EXECUTOR.enable_safe_points();
            }
            Revision::new(1)
        }
    };
    seed_and_request_publication(m, idler, &ctx, revision);
}

fn seed_and_request_publication(m: &Memory, idler: usize, ctx: &game::World, revision: Revision) {
    super::alerts::seed(m, idler);
    let selection = sample_country_page_selection(m, idler);
    *SELECTION.lock().unwrap() = selection;
    if economy::initialize_economy_inputs(m, ctx, selection).is_err() {
        return;
    }
    // Initial and viewer changes use the same simulation capture as later writes.
    WORLD_EXECUTOR.note_world_dirty(revision);
    sync_pause_and_deadline(m);
}

pub(super) fn on_sim_session_began(m: &Memory, session: u64) {
    let Some(id) = SessionId::new(session) else { return };
    let Ok(ctx) = game::world_context_any(m) else { return };
    let viewer = Viewer::from_player(ctx.player);
    WORLD_EXECUTOR.transition_session_on_sim(id, viewer);
    let selection = *SELECTION.lock().unwrap();
    let _ = economy::initialize_economy_inputs(m, &ctx, selection);
    sync_pause_and_deadline(m);
    super::wake_main_loop();
}

pub fn on_country_in_view_changed(m: &Memory) {
    if on_sim() {
        if let Ok(idler) = game::world_context_any(m).and_then(|ctx| game::map_manager(m, &ctx)) {
            if idler != 0 && m.ptr(idler) == Ok(m.at(MAP_MANAGER)) {
                let _ = m.write(idler + super::prepare::IDLER_COLORS_AT, &0u64.to_ne_bytes());
            }
        }
        if WORLD_EXECUTOR.in_safe_point() {
            if let Some(active) = WORLD_EXECUTOR.active_context() {
                if game::world_context_any(m).is_ok_and(|ctx| Viewer::from_player(ctx.player) != active.viewer) {
                    on_sim_session_began(m, CURRENT_SESSION_NUMBER.load(Ordering::Acquire).max(1));
                }
            }
        }
        return;
    }
    if !on_main() || !drawing_on() || on_sim() {
        return;
    }
    WORLD_EXECUTOR.with_viewer_access(|| {
        let Some(active) = WORLD_EXECUTOR.active_context() else { return };
        let Ok(ctx) = game::world_context_any(m) else { return };
        let viewer = Viewer::from_player(ctx.player);
        if viewer != active.viewer {
            let idler = m.ptr(m.at(APP)).and_then(|app| m.ptr(app + Application::CURRENT_IDLER)).unwrap_or(0);
            if idler != 0 && single_player_session(m, idler) == current_sp_session() {
                WORLD_EXECUTOR.switch_viewer(true, viewer);
                if super::on_main() {
                    let _ = super::panels::sync_country_view_lock(m, idler, viewer.acting_country().is_none(), &|| true);
                    super::panels::topbar::invalidate();
                }
                seed_and_request_publication(m, idler, &ctx, active.revision.max(Revision::new(1)));
            }
        }
    });
}

#[cfg(feature = "dev")]
#[derive(Default)]
struct CaptureStats {
    captures: std::sync::atomic::AtomicU64,
    capture_us: std::sync::atomic::AtomicU64,
    capture_bytes: std::sync::atomic::AtomicUsize,
}

#[cfg(feature = "dev")]
static CAPTURES: LazyLock<CaptureStats> = LazyLock::new(CaptureStats::default);

#[cfg(feature = "dev")]
impl CaptureStats {
    fn record(&self, elapsed: Duration, bytes: usize) {
        self.captures.fetch_add(1, Ordering::Relaxed);
        self.capture_us.fetch_max(elapsed.as_micros() as u64, Ordering::Relaxed);
        self.capture_bytes.fetch_max(bytes, Ordering::Relaxed);
    }

    fn reset(&self) {
        self.captures.store(0, Ordering::Relaxed);
        self.capture_us.store(0, Ordering::Relaxed);
        self.capture_bytes.store(0, Ordering::Relaxed);
    }
}

#[cfg(feature = "dev")]
fn should_log_summary(cleanup: QuiesceMode, active: bool, counts: economy::ExpenseHookCounts) -> bool {
    cleanup == QuiesceMode::Shutdown || (cleanup == QuiesceMode::DrainSession && (active || counts != economy::ExpenseHookCounts::default()))
}

fn clear_session_tracking(active: bool, cleanup: QuiesceMode) {
    #[cfg(not(feature = "dev"))]
    let _ = (active, cleanup);
    super::MAIN_SAVE.store(false, Ordering::Release);
    super::camera_sync::clear();
    super::actions::clear_world_event_state();
    // A running batch must finish with its prices and ticket associations intact.
    economy::set_economy_simulation_authorized(false);
    confirmation::reset();
    clear_tracked_tickets();
    *LAST_DATE.lock().unwrap() = None;
    *LAST_NATIVE_TIME.lock().unwrap() = None;
    *ACTIVE_SESSION.lock().unwrap() = None;
    *LAST_STEP_AT.lock().unwrap() = None;
    WORLD_EXECUTOR.set_active_session(None);
    *SELECTION.lock().unwrap() = CountryPageSelection::CLOSED;
    #[cfg(feature = "dev")]
    {
        let counts = economy::expense_substitution_counts();
        if should_log_summary(cleanup, active, counts) {
            log!(
                "publication: sim_summary replacements_expenses={} uninitialized_expense_fallbacks={} observations_expenses={} captures={} capture_us={} capture_bytes={}",
                counts.replacements,
                counts.uninitialized_fallbacks,
                counts.observations,
                CAPTURES.captures.load(Ordering::Relaxed),
                CAPTURES.capture_us.load(Ordering::Relaxed),
                CAPTURES.capture_bytes.load(Ordering::Relaxed)
            );
            CAPTURES.reset();
        }
    }
}

pub(super) fn revoke_from_sim(cleanup: QuiesceMode) {
    if cleanup == QuiesceMode::SuspendDevice {
        return;
    }
    #[cfg(feature = "dev")]
    let active = drawing_on() || WORLD_EXECUTOR.active_context().is_some();
    #[cfg(not(feature = "dev"))]
    let active = false;
    WORLD_EXECUTOR.revoke_world_from_sim();
    clear_session_tracking(active, cleanup);
}

pub(super) fn transition(on_main: bool, cleanup: QuiesceMode) {
    #[cfg(feature = "dev")]
    let active = drawing_on() || WORLD_EXECUTOR.active_context().is_some();
    #[cfg(not(feature = "dev"))]
    let active = false;
    match cleanup {
        // The caller holds dispatch through the entire device reset.
        QuiesceMode::SuspendDevice => return,
        QuiesceMode::ReplaceIdler => {
            WORLD_EXECUTOR.replace_idler(on_main);
        }
        QuiesceMode::DrainSession => {
            WORLD_EXECUTOR.reset_world(on_main);
        }
        QuiesceMode::Shutdown => WORLD_EXECUTOR.shutdown(on_main),
    }
    clear_session_tracking(active, cleanup);
}

fn apply_pause(m: &Memory, ctx: &game::World, ticket: Ticket, op: PauseInput) -> bool {
    if matches!(op, PauseInput::ResumeAll | PauseInput::SetPlayerPaused(false)) && can_unpause(m, ctx.world) != Ok(true) {
        return false;
    }
    if WORLD_EXECUTOR.pause_snapshot().is_paused() {
        *LAST_STEP_AT.lock().unwrap() = None;
    }
    let applied = WORLD_EXECUTOR.apply_dispatched_pause(ticket, |input| apply_native_pause(m, ctx, input).is_ok());
    if applied {
        sync_pause_and_deadline(m);
    }
    applied
}

fn apply_native_pause(m: &Memory, ctx: &game::World, op: PauseInput) -> game::GResult<()> {
    match op {
        PauseInput::ReleaseWindowHold(_) => unreachable!("release is local to the mailbox"),
        PauseInput::SetPlayerPaused(false) => {
            let state = game::pause_state_of(m, ctx)?;
            m.write(state + PauseState::PLAYER_PAUSED, &[0])?;
        }
        PauseInput::SetPlayerPaused(true) | PauseInput::ResumeAll => {
            let state = game::pause_state_of(m, ctx)?;
            let target = matches!(op, PauseInput::SetPlayerPaused(true));
            let player = m.u8(state + PauseState::PLAYER_PAUSED)? != 0;
            if player == target && (target || native_window_bytes(m, state)? == 0) {
                return Ok(());
            }
            // Use the native name copy on pause and native vector cleanup on
            // resume. Restore a nested caller's target even on early exit.
            struct RestoreTarget(Option<bool>);
            impl Drop for RestoreTarget {
                fn drop(&mut self) {
                    ORDERED_TARGET.set(self.0);
                }
            }
            let _restore = RestoreTarget(ORDERED_TARGET.replace(Some(target)));
            game::toggle_pause(m, state)?;
        }
    }
    Ok(())
}

thread_local! {
    static ORDERED_TARGET: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

pub(super) const WINDOWS_END: usize = 8;
fn native_window_bytes(m: &Memory, state: usize) -> game::GResult<usize> {
    Ok(m.ptr(state + WINDOWS_END)?.wrapping_sub(m.ptr(state)?))
}

// Both native callers reach this test after the player and window checks.
// The following TEST only asks whether the byte span is nonzero.
fn window_bytes(state: usize) -> usize {
    let m = eu4_harmony_core_native::hooked_memory();
    let native = native_window_bytes(&m, state).unwrap_or_default();
    if native == 0 && super::panels::uses_ordered_inputs() && WORLD_EXECUTOR.pause_snapshot().ordered_window_holds != 0 {
        8
    } else {
        native
    }
}

mid_hook! {
    QUERY_WINDOWS(ctx) -> Test = 0x7e01e1 => {
        ctx.rax = window_bytes(ctx.rbx);
        Exit::Test
    }
}
mid_hook! {
    TOGGLE_WINDOWS(ctx) -> Test = 0x7e0273 => {
        ctx.rax = toggle_window_bytes(ctx.rbx);
        Exit::Test
    }
}

fn toggle_window_bytes(state: usize) -> usize {
    match ORDERED_TARGET.get() {
        Some(true) => 0,
        Some(false) => 8,
        None => window_bytes(state),
    }
}

mid_hook! {
    NATIVE_RESUME(ctx) -> Clear = 0x7e02c2 => {
        let m = eu4_harmony_core_native::hooked_memory();
        let _ = m.write(ctx.rbx + PauseState::PLAYER_PAUSED, &[0]);
        ctx.rax = m.ptr(ctx.rbx).unwrap_or_default();
        super::actions::clear_deferred_native_removals();
        if ORDERED_TARGET.get().is_none() && super::panels::uses_ordered_inputs() {
            *LAST_STEP_AT.lock().unwrap() = None;
            WORLD_EXECUTOR.native_resume();
            sync_pause_and_deadline(&m);
        }
        Exit::Clear
    }
}

fn flush_native_pause_removals(m: &Memory, capturing: bool) -> bool {
    WORLD_EXECUTOR.clear_native_pause_flush();
    let Ok(ctx) = game::world_context_any(m) else { return false };
    let Ok(state) = game::pause_state_of(m, &ctx) else { return false };
    let removed = super::actions::flush_deferred_native_removals(m, state);
    if removed {
        sync_pause_and_deadline(m);
        if !capturing {
            if let Some(active) = WORLD_EXECUTOR.active_context() {
                WORLD_EXECUTOR.note_world_dirty(active.revision.next());
            }
        }
    }
    removed
}

fn capture(m: &Memory, build: Option<CheckedOutBuild>, queries: &[DemandKey], completion: &mut SimulationCompletion) {
    debug_assert!(on_sim());
    let removed_pause = flush_native_pause_removals(m, build.is_some());
    let Ok(ctx) = game::world_context_any(m) else {
        return;
    };
    let viewer = Viewer::from_player(ctx.player);
    if WORLD_EXECUTOR.active_context().is_some_and(|active| active.viewer != viewer) {
        let selection = *SELECTION.lock().unwrap();
        let _ = economy::initialize_economy_inputs(m, &ctx, selection);
        completion.switched_viewer = Some(viewer);
    } else if let Some(mut build) = build {
        if removed_pause && completion.advanced_revision.is_none() && !completion.ran_session {
            let next = WORLD_EXECUTOR.active_context().map_or_else(|| build.root().revision.next(), |c| c.revision.max(build.root().revision).next());
            completion.advanced_revision = Some(next);
        }
        let mut places = super::scene::PlacePass::default();
        if build.root().viewer == viewer
            && populate_build(&mut build, |builder| populate_publication(m, &ctx, current_sp_session(), builder, queries, &mut places)).is_ok()
        {
            if drawing_on() && super::panels::uses_ordered_inputs() {
                if let Err(e) = super::audio::publish(m, build.root(), ctx.date) {
                    log_once!("drawing: could not evaluate music conditions: {e}");
                }
                let layers = super::snapshot::capture_layers(m).and_then(|layers| {
                    build.buffer.scene = Some(super::scene::capture(m, &ctx, &build.buffer, &mut places)?);
                    Ok(layers)
                });
                match layers {
                    Ok(layers) => build.buffer.layers = Some(layers),
                    Err(error) => {
                        log_once!("drawing: could not publish map layers or scene: {error}");
                        return;
                    }
                }
            }
            if places.settling && completion.advanced_revision.is_none() && !completion.ran_session {
                let next = WORLD_EXECUTOR.active_context().map_or_else(|| build.root().revision.next(), |c| c.revision.max(build.root().revision).next());
                completion.advanced_revision = Some(next);
            }
            WORLD_EXECUTOR.pace_place_settling(places.settling);
            completion.build = Some(build);
        }
    }
}

/// The first native frame owns the world before simulation can service its first demand.
pub(super) fn initial_scene(m: &Memory) -> eu4_harmony_core_base::Result<Publication> {
    if WORLD_EXECUTOR.active_normal_lease_id().is_none() {
        return Err("initial scene requires exclusive ownership".into());
    }
    let ctx = game::world_context_any(m).map_err(|e| format!("{e:?}"))?;
    let root = WORLD_EXECUTOR.active_context().ok_or("no session for initial scene")?.root();
    let mut p = Publication::new_placeholder(root, PublicationSeq::new(0));
    let mut places = super::scene::PlacePass::default();
    populate_publication(m, &ctx, current_sp_session(), &mut PublicationBuilder::wrap(&mut p), &[], &mut places).map_err(|e| format!("{e:?}"))?;
    if let Ok(app) = m.ptr(m.at(APP)) {
        if app != 0 {
            if let Ok(map) = m.ptr(app + Application::MAP) {
                super::routes::ensure_constructed(m, map)?;
            }
        }
    }
    p.scene = Some(super::scene::capture(m, &ctx, &p, &mut places)?);
    Ok(p)
}

fn expire_events(m: &Memory, session: Session) {
    if on_sim() && super::panels::uses_ordered_inputs() && WORLD_EXECUTOR.ordered_inputs_drained() {
        if let Some(native) = GameSession::from_addr(session.session) {
            if let Err(error) = super::gui_queue::events::expire(m, session.world, native) {
                log_once!("drawing: cannot answer an expired question: {error}");
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AutosaveStageDecision {
    ArmShowing,
    WaitPendingBatch,
    ReadyToSave,
}

fn autosave_stage_decision(showing: bool, pending_commands: bool, from_session_batch: bool) -> AutosaveStageDecision {
    if !pending_commands {
        return AutosaveStageDecision::ReadyToSave;
    }
    match (showing, from_session_batch) {
        (false, true) => AutosaveStageDecision::ArmShowing,
        (_, false) => AutosaveStageDecision::WaitPendingBatch,
        (true, true) => AutosaveStageDecision::ReadyToSave,
    }
}

fn has_dispatchable_pending_commands(m: &Memory, session: Session, idler: usize) -> bool {
    if idler == 0 || !GameSession::from_addr(session.session).is_some_and(|s| native_commands::session_has_pending_commands(m, s)) {
        return false;
    }
    (game_paused(m, idler) == Some(false) && !WORLD_EXECUTOR.pause_snapshot().is_paused())
        || (super::owns_paused_session(m, idler, session) && super::can_dispatch_paused(m, session.session))
}

fn step_sim_autosave(m: &Memory, session: Session, from_session_batch: bool) {
    let Some(h) = super::HOOKS.get() else { return };
    let idler = m.ptr(session.world + World::MAP_MANAGER).unwrap_or(0);
    if idler == 0 || m.u8(idler + super::IDLER_AUTOSAVE_REQUESTED).unwrap_or(0) == 0 || WORLD_EXECUTOR.has_pending_save() {
        return;
    }
    let showing = m.u8(idler + super::IDLER_AUTOSAVE_SHOWING).unwrap_or(0) != 0;
    let pending = has_dispatchable_pending_commands(m, session, idler);
    match autosave_stage_decision(showing, pending, from_session_batch) {
        AutosaveStageDecision::ArmShowing => {
            // Match `0x826bc0` frame 1 + `0x757ad0` (`0x8024e0`): keep
            // `IDLER_AUTOSAVE_REQUESTED` (`+0x588`) set across one intervening
            // `TIME_STEP` -> `CSession::Update` pass so `0x757ad0` suppresses
            // the next `DailyTick` until the autosave day's AI commands execute
            // and queue their diplomatic replies, exactly as in vanilla.
            let _ = m.write(idler + super::IDLER_AUTOSAVE_SHOWING, &[1]);
        }
        AutosaveStageDecision::WaitPendingBatch => {}
        AutosaveStageDecision::ReadyToSave => {
            let local = super::can_sim_run_local_autosave(m, idler);
            super::MAIN_SAVE.store(!local, Ordering::Release);
            if local {
                let _ = m.write(idler + super::IDLER_AUTOSAVE_REQUESTED, &[0]);
                let _ = m.write(idler + super::IDLER_AUTOSAVE_SHOWING, &[0]);
                let save = eu4_harmony_core_base::guarded("poll save data", || (h.prepare_autosave)(super::native_autosave));
                let _ = WORLD_EXECUTOR.enqueue_autosave(save);
            } else {
                super::wake_main_loop();
            }
        }
    }
}

fn commands_batch(m: &Memory, session: Session, demands: &[DemandKey], build: Option<CheckedOutBuild>) -> SimulationCompletion {
    let _ = flush_native_pause_removals(m, build.is_some());
    #[cfg(feature = "dev")]
    super::display_test::hold();
    expire_events(m, session);
    run_session_update(m, session);
    step_sim_autosave(m, session, true);
    let mut completion =
        SimulationCompletion { ran_session: true, posted_updates: collect_posted_ticket_updates(session_speed(m, session)), ..Default::default() };
    capture(m, build, demands, &mut completion);
    sync_pause_and_deadline(m);
    arm_pending_commands(m, session);
    completion
}

fn deferred_batch(m: &Memory, task: CommandsTask, step: Option<f32>, check_session: bool) -> SimulationCompletion {
    let CommandsTask { session, demands, build, .. } = task;
    let mut completion = SimulationCompletion::default();
    let idler = m.ptr(session.world + World::MAP_MANAGER).unwrap_or(0);
    if idler == 0 || single_player_session(m, idler) != Some(session) {
        WORLD_EXECUTOR.set_next_unpaused_day_due(None);
        *LAST_STEP_AT.lock().unwrap() = None;
        return completion;
    }
    let paused = || game_paused(m, idler) != Some(false) || WORLD_EXECUTOR.pause_snapshot().is_paused();
    if let Some(seconds) = step {
        if paused() {
            *LAST_STEP_AT.lock().unwrap() = None;
        } else {
            let now = Instant::now();
            let previous = LAST_STEP_AT.lock().unwrap().replace(now);
            let wall_dt = previous.map_or(0.0, |prev| now.saturating_duration_since(prev).as_secs_f32());
            super::with_session_execution(|| unsafe {
                let advance: super::TimeStep = std::mem::transmute(m.at(super::TIME_STEP.rva()));
                advance(session.world, seconds + wall_dt);
            });
        }
    }
    expire_events(m, session);
    if check_session
        && GameSession::from_addr(session.session).is_some_and(|s| native_commands::session_has_pending_commands(m, s))
        && (!paused() || (super::owns_paused_session(m, idler, session) && super::can_dispatch_paused(m, session.session)))
    {
        return commands_batch(m, session, &demands, build);
    }
    step_sim_autosave(m, session, true);
    if WORLD_EXECUTOR.needs_capture() {
        capture(m, build, &demands, &mut completion);
    }
    let mut due = day_deadline(m);
    let now = Instant::now();
    if step.is_some() && due.is_some_and(|d| d <= now) {
        // A native hold can suppress the day even at a zero threshold.
        due = Some(now + Duration::from_millis(4));
    }
    WORLD_EXECUTOR.set_next_unpaused_day_due(due);
    completion
}

fn sim_safe_point(m: &Memory) {
    use eu4_harmony_core_native::speed_up::world_state_seq;
    let Some(h) = super::HOOKS.get() else { return };
    let Some(active) = WORLD_EXECUTOR.active_context() else { return };
    let own = || game::world_context_any(m).ok().map(|ctx| ctx.player.own());
    let paused = || current_sp_session().and_then(|s| m.ptr(s.world + World::MAP_MANAGER).ok()).filter(|&i| i != 0).and_then(|i| game_paused(m, i));
    let before_player = own();
    let before_pause = paused();
    let seq = world_state_seq();
    let executed = native_commands::executed_commands_seq();
    if WORLD_EXECUTOR.active_context().is_some_and(|c| c.incarnation == active.incarnation) {
        eu4_harmony_core_base::guarded("simulation safe point", h.sim_safe_point);
    }
    WORLD_EXECUTOR.pace_safe_points((h.needs_sim_safe_point)());
    let Some(ctx) = WORLD_EXECUTOR.active_context() else { return };
    if ctx.incarnation != active.incarnation {
        return;
    }
    if let Some(session) = current_sp_session() {
        step_sim_autosave(m, session, false);
    }
    if own() != before_player {
        WORLD_EXECUTOR.trigger_safe_point();
    }
    on_country_in_view_changed(m);
    let changed =
        paused() != before_pause || seq != world_state_seq() || executed != native_commands::executed_commands_seq() || native_time_changed(m, ctx.root());
    if changed {
        sync_pause_and_deadline(m);
        WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
    }
    if let Some(session) = current_sp_session() {
        arm_pending_commands(m, session);
    }
    super::wake_main_loop();
}

fn arm_pending_commands(m: &Memory, session: Session) {
    if GameSession::from_addr(session.session).is_some_and(|s| native_commands::session_has_pending_commands(m, s)) {
        let idler = m.ptr(session.world + World::MAP_MANAGER).unwrap_or(0);
        if idler != 0 && game_paused(m, idler) == Some(false) && !WORLD_EXECUTOR.pause_snapshot().is_paused() {
            WORLD_EXECUTOR.request_unpaused_session_after_ordered(session);
        } else if idler != 0 && super::owns_paused_session(m, idler, session) && super::can_dispatch_paused(m, session.session) {
            WORLD_EXECUTOR.request_paused_commands_after_ordered(session);
        }
    }
}

pub(super) fn expected_session_id() -> SessionId {
    SessionId::new(CURRENT_SESSION_NUMBER.load(Ordering::Acquire)).unwrap_or(SessionId::FIRST)
}

pub(super) fn sync_session(m: &Memory, idler: usize) -> bool {
    controller::sample(m, idler);
    let id = expected_session_id();
    if WORLD_EXECUTOR.bootstrap_needed(idler, id) {
        super::alerts::seed(m, idler);
        *SELECTION.lock().unwrap() = sample_country_page_selection(m, idler);
        super::camera_sync::sync_from_main(m, idler);
        WORLD_EXECUTOR.request_bootstrap(idler, id);
    }
    if WORLD_EXECUTOR.active_context().is_none_or(|ctx| ctx.session != id) {
        return false;
    }
    WORLD_EXECUTOR.retry_stalled_capture();
    true
}

fn bootstrap(m: &Memory, idler: usize, session_id: SessionId) -> SimulationCompletion {
    let mut completion = SimulationCompletion::default();
    let Some(session) = single_player_session(m, idler) else { return completion };
    let Ok(ctx) = game::world_context_any(m) else { return completion };
    let reopen_pending = super::gui_queue::events::take_pending_reopen(session.world);
    selection::reset();
    confirmation::reset();
    clear_tracked_tickets();
    *LAST_STEP_AT.lock().unwrap() = None;
    let first = WORLD_EXECUTOR.install_on_sim(idler, session_id, Viewer::from_player(ctx.player), session);
    if WORLD_EXECUTOR.active_context().is_none_or(|c| c.session != session_id) {
        return completion;
    }
    *ACTIVE_SESSION.lock().unwrap() = Some(session);
    let paused = game_paused(m, idler) != Some(false) || WORLD_EXECUTOR.pause_snapshot().is_paused();
    let complete_startup = super::owns_paused_session(m, idler, session) && super::needs_startup_session_step(m, session.session);
    let drain_pending = GameSession::from_addr(session.session).is_some_and(|s| native_commands::session_has_pending_commands(m, s))
        && (!paused || (super::owns_paused_session(m, idler, session) && super::can_dispatch_paused(m, session.session)));
    if complete_startup || drain_pending {
        run_session_update(m, session);
        completion.ran_session = true;
        completion.posted_updates = collect_posted_ticket_updates(session_speed(m, session));
    }
    if reopen_pending {
        super::gui_queue::events::reopen_pending_on_sim(m, session.world);
    } else {
        super::gui_queue::events::flush_pending_reopen(m, session.world);
    }
    super::gui_queue::offers::flush_and_poll(m, session.world, session.session);
    let ctx = game::world_context_any(m).unwrap_or(ctx);
    let selection = *SELECTION.lock().unwrap();
    let _ = economy::initialize_economy_inputs(m, &ctx, selection);
    sync_pause_and_deadline(m);
    arm_pending_commands(m, session);
    if let Some(PureDemandTask { build, queries }) = first {
        capture(m, Some(build), &queries, &mut completion);
    }
    completion
}

pub(super) fn execute(m: &Memory, work: SimulationWork) -> SimulationCompletion {
    if let SimulationWork::Bootstrap { idler, session_id } = work {
        return bootstrap(m, idler, session_id);
    }
    if let Some(session) = current_sp_session() {
        if WORLD_EXECUTOR.active_context().is_some() {
            super::gui_queue::events::flush_pending_reopen(m, session.world);
            super::gui_queue::offers::flush_and_poll(m, session.world, session.session);
        }
    }
    super::gui_queue::stored::drain();
    // A day can change the selection before the session processes its commands.
    let collecting = match &work {
        SimulationWork::OrderedInputs(batch) => {
            arm_sink(Some(batch.root), batch.max_writebacks);
            true
        }
        SimulationWork::TimeStep(TimeStepTask { build, max_writebacks, .. }) | SimulationWork::Commands(CommandsTask { build, max_writebacks, .. }) => {
            arm_sink(build.as_ref().map(CheckedOutBuild::root).or_else(|| WORLD_EXECUTOR.active_context().map(|c| c.root())), *max_writebacks);
            true
        }
        _ => false,
    };
    let mut completion = match work {
        SimulationWork::Bootstrap { .. } => unreachable!(),
        SimulationWork::SimSafePoint => {
            sim_safe_point(m);
            SimulationCompletion::default()
        }
        SimulationWork::PureDemand(PureDemandTask { build, queries }) => {
            let mut completion = SimulationCompletion::default();
            capture(m, Some(build), &queries, &mut completion);
            completion
        }
        SimulationWork::OrderedInputs(batch) => ordered(m, batch),
        SimulationWork::TimeStep(TimeStepTask { session, seconds, check_session, demands, build, max_writebacks }) => {
            let task = CommandsTask { session, demands, build, max_writebacks, deferred_from_ordered: true };
            deferred_batch(m, task, Some(seconds), check_session)
        }
        SimulationWork::Commands(task) if task.deferred_from_ordered => deferred_batch(m, task, None, true),
        SimulationWork::Commands(CommandsTask { session, demands, build, .. }) => commands_batch(m, session, &demands, build),
        SimulationWork::Save(save) => {
            #[cfg(feature = "dev")]
            super::display_test::hold_save();
            save();
            STATS.async_saves.fetch_add(1, Ordering::Relaxed);
            SimulationCompletion::default()
        }
    };
    if collecting {
        completion.writebacks = take_writebacks();
    }
    if let Some(session) = current_sp_session() {
        if WORLD_EXECUTOR.active_context().is_some() {
            super::gui_queue::offers::flush_and_poll(m, session.world, session.session);
        }
    }
    completion
}

pub fn ready_for_untracked_session_post(_: &Memory) -> bool {
    !on_main() || !super::panels::uses_ordered_inputs() || ready_for_ordered_session_post()
}

pub(super) fn ready_for_ordered_session_post() -> bool {
    super::in_session_execution() || on_sim() || !WORLD_EXECUTOR.has_pending_ordered_or_deferred_session()
}

pub fn defer_untracked_local_post(cmd: native_commands::OwnedNativeCommand) -> bool {
    WORLD_EXECUTOR.defer_native_post(cmd)
}

pub fn intercept_perform_action(m: &Memory, cmd: usize) -> bool {
    super::panels::uses_ordered_inputs() && is_perform_action(m, cmd)
}

fn is_perform_action(m: &Memory, cmd: usize) -> bool {
    m.ptr(cmd).ok() == Some(m.at(0x1d1c588usize)) && m.u32(cmd + 0x44).ok() == Some(0x3753)
}

#[cfg(test)]
pub(super) fn test_ready_for_post(_: &Memory) -> bool {
    ready_for_ordered_session_post()
}

#[cfg(test)]
pub(super) fn dispatch_test_inputs(m: &Memory, inspect: impl FnOnce(&OrderedBatchTask)) {
    use eu4_harmony_core_base::{set_sim_thread, sim_thread, thread_id};
    struct Restore(u32);
    impl Drop for Restore {
        fn drop(&mut self) {
            set_sim_thread(self.0);
        }
    }
    WORLD_EXECUTOR.test_sync_scene();
    let dispatch = WORLD_EXECUTOR.receive_simulation().unwrap();
    let SimulationWork::OrderedInputs(mut batch) = dispatch.work else { panic!("expected ordered inputs") };
    inspect(&batch);
    // Command fixtures do not supply a complete world for publication.
    batch.build = None;
    let _restore = Restore(sim_thread());
    set_sim_thread(thread_id());
    let completion = execute(m, SimulationWork::OrderedInputs(batch));
    WORLD_EXECUTOR.complete_simulation(dispatch.token, completion);
}

pub(super) fn finish_native_update(m: &Memory, advanced: bool) {
    flush_native_pause_removals(m, false);
    sync_pause_and_deadline(m);
    let Some(ctx) = WORLD_EXECUTOR.active_context() else { return };
    let updates = collect_posted_ticket_updates(current_sp_session().and_then(|session| session_speed(m, session)));
    let state_seq = eu4_harmony_core_native::speed_up::world_state_seq();
    let external_mutation = LAST_WORLD_STATE_SEQ.swap(state_seq, Ordering::AcqRel) != state_seq;
    if advanced || !updates.is_empty() || external_mutation || native_time_changed(m, ctx.root()) {
        WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
    }
    for update in updates {
        match update {
            PostedTicketUpdate::Settled { ticket, outcome, settled_speed } => {
                WORLD_EXECUTOR.settle_posted_ticket(ticket, outcome, settled_speed);
            }
            PostedTicketUpdate::Postponed { ticket, count } => {
                for _ in 0..count {
                    WORLD_EXECUTOR.note_posted_ticket_postponed(ticket);
                }
            }
        }
    }
    on_country_in_view_changed(m);
}

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(
            0x8107c0,
            "48 8b 83 40 14 00 00 48 85 c0 74 23 8b 48 60 85 c9 78 1c 48 8b 40 30 48 8b 0c c8 48 83 b9 f8 00 00 00 00 75 0a 80 3c 25 f0 02 00 00 00 74 0c",
            "tutorial chapter pause check",
        )
        .uses(&[TUTORIAL, CHAPTER, CHAPTERS, CHAPTER_UNLOCK]),
        Point::keep(IS_INTERESTING_COUNTRY, "48 c1 ea 20 44 0f bf c2 48 8b 51 08 48 8b ca", "Test interest in a country"),
        Point::keep(0x1240e87, "4c 8b 48 70", "Country interest list").uses(&[INTEREST]),
        Point::keep(0x1435478, "4c 8b 80 58 1e 00 00 48 b8 ab aa aa aa aa aa aa aa 0f 5b f6 4d 8b 58 28 4d 8b 50 30", "Read great powers list for shield glow")
            .uses(&[WORLD_GREAT_POWERS, GREAT_POWERS_BEGIN, GREAT_POWERS_END]),
        Point::keep(DELAY, "48 89 5c 24 10 48 89 6c 24 18 57 41 56 41 57", "compare other players' dates with the delay limit"),
        Point::keep(0x1432d19, "33 d2 8b 0d 17 cf f0 00 e8 3a 13 40 ff", "speed indicator peer delay check").uses(&[RESUME_LIMIT]),
        Point::keep(0x1432d7c, "33 d2 8b 0d 78 ce f0 00 e8 d7 12 40 ff", "speed increase peer delay check").uses(&[FASTER_LIMIT]),
        Point::keep(0x6ebbad, "0f b6 80 7c 04 00 00", "session uses the world speed policy").uses(&[USE_POLICY]),
        Point::keep(SPEED_POLICY, "40 53 48 83 ec 40 8b 81 d0 22 00 00", "check the world speed policy"),
        Point::keep(ACHIEVEMENTS_CHECK, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "check whether achievements are enabled"),
        Point::keep(0x7e01e1, "48 a9 f8 ff ff ff b8 01", "test window span in pause query"),
        Point::keep(0x7e0273, "48 a9 f8 ff ff ff 75 40", "test window span in pause toggle"),
        Point::keep(0x7e02c2, "48 89 43 08 c6 43 19 00", "clear window vector on native resume"),
        Point::mid_hook(0x7e01da, "48 8b 43 08 48 2b 03", "include sequenced windows in the pause query", &QUERY_WINDOWS).uses(&[WINDOWS_END]),
        Point::mid_hook(0x7e026c, "48 8b 43 08 48 2b 03", "include sequenced windows in the pause toggle", &TOGGLE_WINDOWS).uses(&[WINDOWS_END]),
        Point::mid_hook(0x7e02bb, "c6 43 48 00 48 8b 03", "release sequenced windows on native resume", &NATIVE_RESUME).uses(&[PauseState::PLAYER_PAUSED]),
        Point::keep(0x814e40, "41 8b 8d 08 11 00 00", "read active country page index").uses(&[IDLER_SELECTED_COUNTRY_PAGE]),
        Point::keep(0x5d9927, "48 8b 98 10 11 00 00 48 8b 80 18 11 00 00", "read country page vector bounds")
            .uses(&[IDLER_COUNTRY_PAGE_VEC_BEGIN, IDLER_COUNTRY_PAGE_VEC_END]),
        Point::keep(0x8208e0, "48 8b 01 ff 50 40", "check country page open virtual slot").uses(&[COUNTRY_PAGE_OPEN_SLOT]),
    ];
    points.extend(selection::points());
    points.extend(writeback::points());
    points.extend(confirmation::points());
    points.extend(controller::points());
    points
}

#[cfg(test)]
mod mission_tests;

#[cfg(test)]
mod tests;
