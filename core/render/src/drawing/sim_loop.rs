//! Simulation dispatch and ordered input execution.
use super::publication::*;
use super::{
    drawing_on, game_paused, live_single_player_session, on_main, on_sim, run_session_update, single_player_session, Application, DeferredCleanup, GameSession,
    Memory, Point, World, APP, CURRENT_SESSION_NUMBER, MAP_MANAGER, STATS, WORLD, WORLD_EXECUTOR,
};
use eu4_harmony_core_native::{
    mid_hook,
    objects::{campaign::globals::END_DATE, InGameIdler, PauseState},
    points::GameFunction,
};
use eu4_harmony_core_world::{self as game, commands, domain, economy, scripted_gui, Country, Tag};
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        LazyLock, Mutex,
    },
    time::{Duration, Instant},
};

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
    let _ = live_single_player_session(m, idler)?;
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
    Some(now + Duration::from_secs_f32(remaining) + Duration::from_millis(1))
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
    super::IN_MULTIPLAYER_SESSION.store(m.u8(idler + InGameIdler::MULTIPLAYER) != Ok(0), Ordering::Release);
    let Some(session) = single_player_session(m, idler) else {
        if WORLD_EXECUTOR.active_context().is_some() {
            economy::set_economy_simulation_authorized(false);
        }
        WORLD_EXECUTOR.set_next_unpaused_day_due(None);
        return;
    };
    let Ok(ctx) = game::world_context_any(m) else { return };
    let viewer = Viewer::from_player(ctx.player);
    let id = SessionId::new(CURRENT_SESSION_NUMBER.load(Ordering::Acquire)).unwrap_or(SessionId::FIRST);
    let active = WORLD_EXECUTOR.active_context();
    let revision = match active {
        Some(old) if old.session == id && current_sp_session() == Some(session) => {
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
            confirmation::reset();
            clear_tracked_tickets();
            if active.is_some() {
                WORLD_EXECUTOR.load_world(true, id, viewer);
            } else {
                WORLD_EXECUTOR.install_world(true, id, viewer);
            }
            *ACTIVE_SESSION.lock().unwrap() = Some(session);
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
    WORLD_EXECUTOR.set_next_unpaused_day_due(day_deadline(m));
}

pub fn on_country_in_view_changed(m: &Memory) {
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
fn should_log_summary(cleanup: DeferredCleanup, active: bool, counts: economy::ExpenseHookCounts) -> bool {
    cleanup == DeferredCleanup::Discard || (cleanup == DeferredCleanup::Drain && (active || counts != economy::ExpenseHookCounts::default()))
}

pub(super) fn transition(on_main: bool, cleanup: DeferredCleanup) {
    #[cfg(feature = "dev")]
    let active = drawing_on() || WORLD_EXECUTOR.active_context().is_some();
    match cleanup {
        DeferredCleanup::Keep => {
            WORLD_EXECUTOR.device_reset(on_main);
            return;
        }
        DeferredCleanup::ReplaceIdler => {
            WORLD_EXECUTOR.replace_idler(on_main);
        }
        DeferredCleanup::Drain => {
            WORLD_EXECUTOR.reset_world(on_main);
        }
        DeferredCleanup::Discard => WORLD_EXECUTOR.shutdown(on_main),
    }
    super::actions::clear_world_event_state();
    // A running batch must finish with its prices and ticket associations intact.
    economy::set_economy_simulation_authorized(false);
    confirmation::reset();
    clear_tracked_tickets();
    *LAST_DATE.lock().unwrap() = None;
    super::IN_MULTIPLAYER_SESSION.store(false, Ordering::Release);
    *LAST_NATIVE_TIME.lock().unwrap() = None;
    *ACTIVE_SESSION.lock().unwrap() = None;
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

fn hover_result(value: scripted_gui::ScriptedHoverResult) -> Option<HoverRouteOutcome> {
    value.handled.then(|| HoverRouteOutcome::Resolved(HoverContent::with_flags(value.main, value.delayed, value.flags)))
}

fn evaluate_hover_route(m: &Memory, ctx: &game::World, scope: &DemandScope, route: HoverRoute, hit: &HoverHitTarget) -> HoverRouteOutcome {
    use HoverRouteOutcome::{TerminatedClaimedEmpty, Unhandled};
    let player = ScriptedHostScope::player(ctx.player.seen_as());
    let host = match *scope {
        DemandScope::HostWindow { scope, .. } => scope,
        DemandScope::Country { root, from } => ScriptedHostScope::target_country(from, root),
        DemandScope::Province { province, from } => ScriptedHostScope::province(from, ScriptedProvince::some(province.get())),
        DemandScope::Viewer => player,
    };
    let control = match hit {
        HoverHitTarget::ScriptedControl(control) | HoverHitTarget::MissionEntry { scripted_fallback: Some(control), .. } => control,
        HoverHitTarget::MissionEntry { scripted_fallback: None, .. } => return TerminatedClaimedEmpty,
    };
    let name = control.name.as_bytes();
    let window = |scope| {
        let kind = match control.kind {
            CustomControlKind::Button | CustomControlKind::Shield => ScriptedControlKind::Button,
            CustomControlKind::TextBox => ScriptedControlKind::TextBox,
            CustomControlKind::Icon => ScriptedControlKind::Icon,
            CustomControlKind::Window => return None,
        };
        scripted_gui::evaluate_scripted_hover(m, scope, kind, name).ok().and_then(hover_result)
    };
    let fallback = || {
        if name.is_empty() {
            return None;
        }
        scripted_gui::evaluate_scripted_hover_by_name(m, player, name).ok().and_then(hover_result)
    };
    match route {
        HoverRoute::MissionsCountryView | HoverRoute::CountryView | HoverRoute::ClaimedHostWindow => window(host).unwrap_or(TerminatedClaimedEmpty),
        HoverRoute::StateWindow => {
            if host.has_province() {
                if let Some(content) = window(host) {
                    return content;
                }
            }
            window(ScriptedHostScope::player(host.from)).unwrap_or(TerminatedClaimedEmpty)
        }
        HoverRoute::WindowWithPlayerFallback => window(host).or_else(|| if host.has_province() { None } else { fallback() }).unwrap_or(Unhandled),
        HoverRoute::PlayerFallbackOnly => fallback().unwrap_or(Unhandled),
    }
}

fn sliders(m: &Memory, ctx: &game::World) -> Option<EconomySliders> {
    let c = game::country(m, ctx, ctx.player.seen_as()).ok()?;
    let maint = MaintenanceSettings::of_country(m, c).ok()?;
    Some(EconomySliders {
        colonies: maint.colonies,
        missionaries: maint.missionaries,
        armies: maint.armies,
        fleets: maint.fleets,
        corruption: Permille::new(m.i32(c.addr() + COUNTRY_CORRUPTION_SPENDING).ok()?),
    })
}

pub(super) fn populate_build(
    build: &mut CheckedOutBuild,
    populate: impl FnOnce(&mut PublicationBuilder<'_>) -> Result<(), DemandWriteError>,
) -> Result<(), DemandWriteError> {
    #[cfg(feature = "dev")]
    let started = Instant::now();
    populate(&mut build.builder())?;
    #[cfg(feature = "dev")]
    CAPTURES.record(started.elapsed(), build.buffer.variable_bytes());
    Ok(())
}

#[derive(Default)]
struct Cultures {
    keys: HashMap<Option<domain::CultureId>, ContentKey>,
}

impl Cultures {
    fn key(&mut self, m: &Memory, p: game::Province) -> game::GResult<ContentKey> {
        use std::collections::hash_map::Entry;
        let token = domain::culture_token(m, p)?;
        let key = match self.keys.entry(token) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(match token {
                Some(id) => ContentKey::from_bytes(commands::culture_bytes(m, id).ok_or_else(|| "unknown culture".to_string())?)?,
                None => ContentKey::default(),
            }),
        };
        Ok(key.clone())
    }
}

fn province_summary(
    cultures: &mut Cultures,
    m: &Memory,
    ctx: &game::World,
    actor: Option<Tag>,
    p: game::Province,
    id: ProvinceId,
) -> game::GResult<ProvinceSummary> {
    let owner = Some(p.owner(m)?).filter(|t| t.valid());
    let controller = Some(p.controller(m)?).filter(|t| t.valid());
    let capital = match owner {
        Some(t) => game::country(m, ctx, t)?.capital(m)? == Some(p),
        None => false,
    };
    let occupied = owner.is_some() && controller.is_some() && owner != controller;
    let dev = domain::development(m, p)?;
    Ok(ProvinceSummary {
        id,
        owner,
        controller,
        base_tax_milli: dev.tax,
        base_production_milli: dev.production,
        base_manpower_milli: dev.manpower,
        culture: cultures.key(m, p)?,
        state_flags: ProvinceStateFlags::read(m, p, actor, capital, occupied)?,
        visibility: domain::visibility(m, p, actor)?,
    })
}

fn relations(m: &Memory, ctx: &game::World, active: &[Tag], provinces: game::ProvinceArray, target: Tag) -> game::GResult<TargetRelationsSnapshot> {
    let c = game::country(m, ctx, target)?;
    let relations = domain::Relations::read(m, c)?;
    let viewer = Viewer::from_player(ctx.player).acting_country();
    let mut entries = Vec::new();
    for &other in active {
        if other == target || !other.normal() {
            continue;
        }
        let country = game::country(m, ctx, other)?;
        let count = country.owned_count(m)? as usize;
        if count > provinces.count {
            return Err("owned province bound".to_string().into());
        }
        if count == 0 {
            continue;
        }
        if let Some(viewer) = viewer {
            let owned = country.owned(m)?;
            let mut known = false;
            for i in 0..count {
                let id = m.i32(owned + 4 * i)? as usize;
                if let Some(p) = provinces.get(id) {
                    if domain::discovered(m, p, viewer)? {
                        known = true;
                        break;
                    }
                }
            }
            if !known {
                continue;
            }
        }
        entries.push(CountryRelationEntry {
            other,
            opinion_of_other: domain::opinion(m, c, other)?,
            other_opinion_of_target: domain::opinion(m, country, target)?,
            relation_flags: relations.flags(other, country.overlord(m)?),
        });
    }
    entries.shrink_to_fit();
    Ok(TargetRelationsSnapshot { target, entries })
}

fn country_summary(m: &Memory, ctx: &game::World, tag: Tag) -> game::GResult<CountrySummary> {
    let c = game::country(m, ctx, tag)?;
    Ok(CountrySummary {
        tag,
        overlord: Some(c.overlord(m)?).filter(|t| t.valid()),
        capital: c.capital(m)?.map(|p| p.id(m)).transpose()?.and_then(|id| u32::try_from(id).ok()).and_then(ProvinceId::new),
        owned_provinces: c.owned_count(m)?.max(0) as u32,
        prestige_milli: c.prestige(m)?,
        treasury_milli: i64::from(c.treasury(m)?),
        adm_power: c.power(m)?,
        dip_power: c.power_dip(m)?,
        mil_power: c.power_mil(m)?,
        war_taxes_raised: c.war_taxes(m)?,
    })
}

fn active_countries(m: &Memory, world: World) -> game::GResult<Vec<Tag>> {
    let base = world.countries(m)?;
    let count = world.countries_count(m)? as usize;
    if count > game::MAX_COUNTRY_TAG_SLOTS || (count != 0 && base == 0) {
        return Err("invalid active country array".to_string().into());
    }
    let mut active = Vec::with_capacity(count);
    for i in 0..count {
        if let Some(c) = Country::from_addr(m.ptr(base + i * 8)?) {
            let tag = c.tag(m)?;
            if tag.valid() {
                active.push(tag);
            }
        }
    }
    Ok(active)
}

fn province_slots(provinces: game::ProvinceArray) -> impl DoubleEndedIterator<Item = (ProvinceId, game::Province)> {
    (1..provinces.count).filter_map(move |index| Some((ProvinceId::new(index as u32)?, provinces.get(index)?)))
}

struct FormattedDate {
    root: PublicationRoot,
    date: SessionDate,
    text: GameText,
}
static LAST_DATE: Mutex<Option<FormattedDate>> = Mutex::new(None);

fn formatted_date(root: PublicationRoot, date: SessionDate, format: impl FnOnce() -> game::GResult<GameText>) -> game::GResult<GameText> {
    if let Some(previous) = LAST_DATE.lock().unwrap().as_ref().filter(|v| v.root.same_context(&root) && v.date == date) {
        return Ok(previous.text.clone());
    }
    let text = format()?;
    *LAST_DATE.lock().unwrap() = Some(FormattedDate { root, date, text: text.clone() });
    Ok(text)
}

const DELAY: GameFunction<2> = GameFunction::at(0x834060);
const RESUME_LIMIT: usize = 0x233fc38;
const FASTER_LIMIT: usize = 0x233fbfc;
const SPEED_POLICY: GameFunction<1> = GameFunction::at(0x76ecd0);
const USE_POLICY: usize = 0x47c;

const TUTORIAL: usize = 0x1440;
const CHAPTER: usize = 0x60;
const CHAPTERS: usize = 0x30;
const CHAPTER_UNLOCK: usize = 0xf8;

fn can_unpause(m: &Memory, world: World) -> eu4_harmony_core_base::Result<bool> {
    if world.date(m)? > m.i32(m.at(END_DATE))? && !world.play_on(m)? {
        return Ok(false);
    }
    let observing = m.u8(world.addr() + World::PLAYER_KIND)? == World::OBSERVE && m.u8(world.addr() + World::IN_VIEW_VALID)? != 0;
    if !observing && m.u8(world.addr() + World::PLAYER + 7)? == 0 && !world.observer_runs_time(m)? {
        return Ok(false);
    }
    let Some(idler) = world.map_manager(m)? else { return Ok(false) };
    let tutorial = m.ptr(idler.addr() + TUTORIAL)?;
    if tutorial == 0 {
        return Ok(true);
    }
    let Ok(index) = usize::try_from(m.i32(tutorial + CHAPTER)?) else { return Ok(true) };
    let chapters = m.ptr(tutorial + CHAPTERS)?;
    if chapters == 0 {
        return Ok(false);
    }
    let chapter = m.ptr(chapters.checked_add(index * 8).ok_or("invalid tutorial chapter")?)?;
    // 0x8107e5 encodes an absolute low address. The tutorial manager
    // allocated at 0x82ae13 is only 0xe8 bytes. Keep a locked chapter paused.
    Ok(chapter != 0 && m.ptr(chapter + CHAPTER_UNLOCK)? != 0)
}

fn can_change_speed(m: &Memory, world: World, session: Session) -> eu4_harmony_core_base::Result<bool> {
    Ok(session.world == world.addr() && (m.u8(session.session + USE_POLICY)? == 0 || SPEED_POLICY.call(m, [world.addr()])? as u8 != 0))
}

// Single-player sessions request the world policy through virtual slot +0x400.
// Both peer delay checks use the same world revision as the speed frame.
fn speed_permissions(m: &Memory, world: World, session: Option<Session>) -> eu4_harmony_core_base::Result<SpeedPermissions> {
    let delayed = |limit: usize| -> eu4_harmony_core_base::Result<bool> { Ok(DELAY.call(m, [m.u32(m.at(limit))? as usize, 0])? as u8 != 0) };
    let unpause_allowed = can_unpause(m, world).unwrap_or(false);
    let Some(session) = session else {
        return Ok(SpeedPermissions { unpause_allowed, ..Default::default() });
    };
    Ok(SpeedPermissions {
        unpause_allowed,
        can_change: can_change_speed(m, world, session)?,
        resume_blocked: delayed(RESUME_LIMIT)?,
        faster_blocked: delayed(FASTER_LIMIT)?,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct NativeTime {
    speed: GameSpeedStep,
    pause: PauseSnapshot,
    permissions: SpeedPermissions,
}

static LAST_NATIVE_TIME: Mutex<Option<(PublicationRoot, NativeTime)>> = Mutex::new(None);

fn native_time(m: &Memory, ctx: &game::World, session: Option<Session>) -> game::GResult<NativeTime> {
    let state = game::pause_state_of(m, ctx)?;
    // The executor adds its own holds only when publishing the result.
    Ok(NativeTime {
        speed: GameSpeedStep::new(ctx.world.speed(m).unwrap_or(0).clamp(0, 4) as u8),
        pause: PauseSnapshot {
            player_paused: m.u8(state + PauseState::PLAYER_PAUSED)? != 0,
            native_window_holds: (native_window_bytes(m, state)? / 8) as u32,
            ordered_window_holds: 0,
        },
        permissions: speed_permissions(m, ctx.world, session)?,
    })
}

fn native_time_changed(m: &Memory, root: PublicationRoot) -> bool {
    let previous = *LAST_NATIVE_TIME.lock().unwrap();
    let Some((_, time)) = previous.filter(|(old, _)| old.same_context(&root)) else { return false };
    game::world_context_any(m).and_then(|ctx| native_time(m, &ctx, current_sp_session())).is_ok_and(|current| current != time)
}

fn populate_publication(
    m: &Memory,
    ctx: &game::World,
    session: Option<Session>,
    builder: &mut PublicationBuilder<'_>,
    queries: &[DemandQuery],
) -> Result<(), DemandWriteError> {
    LAST_WORLD_STATE_SEQ.store(eu4_harmony_core_native::speed_up::world_state_seq(), Ordering::Release);
    let time = native_time(m, ctx, session).map_err(|_| DemandWriteError::WorldRead)?;
    let date = SessionDate::new(ctx.date);
    builder.set_time(PublishedTime {
        pause_settled_through: None,
        speed_settled_through: None,
        permissions: time.permissions,
        date_text: formatted_date(builder.root(), date, || domain::date_text(m, ctx.date)).map_err(|_| DemandWriteError::WorldRead)?,
        date,
        speed: time.speed,
        pause: time.pause,
    })?;
    let viewer = Viewer::from_player(ctx.player);
    let session = session.and_then(|s| GameSession::from_addr(s.session));
    let war_taxes = economy::evaluate_war_taxes(m, ctx, session).ok().map(|ev| WarTaxesSnapshot {
        actor: ev.state.actor,
        raised: ev.state.raised,
        frame: ev.state.frame,
        eligible: ev.state.eligible,
        main_tooltip: ev.tooltip.main,
        delayed_tooltip: ev.tooltip.delayed,
    });
    let tags = game::countries(m, ctx).map_err(|_| DemandWriteError::WorldRead)?;
    let outliner = viewer.acting_country().and_then(|actor| {
        domain::outliner::evaluate(m, ctx, actor, &super::alerts::disabled())
            .map(Box::new)
            .map_err(|e| log_once!("drawing: outliner publication unavailable: {e:?}"))
            .ok()
    });
    builder.set_panels(super::alerts::evaluate(m, ctx.world, viewer.acting_country().is_some()), outliner)?;
    builder.set_player(PublishedPlayerState {
        map_units: units::capture(m, ctx, builder.root()).map_err(|_| DemandWriteError::WorldRead)?,
        session_sender: viewer.sender_tag(),
        actor_country: viewer.acting_country(),
        topbar: viewer
            .acting_country()
            .map(|actor| domain::topbar(m, ctx, game::country(m, ctx, actor)?, &tags))
            .transpose()
            .map_err(|_| DemandWriteError::WorldRead)?,
        war_taxes: war_taxes.clone(),
        economy_sliders: sliders(m, ctx).unwrap_or_default(),
    })?;
    let active_order = active_countries(m, ctx.world).map_err(|_| DemandWriteError::WorldRead)?;
    let mut failed = false;
    let summaries = tags.into_iter().map_while(|tag| country_summary(m, ctx, tag).map_err(|_| failed = true).ok());
    builder.fill_countries(summaries, active_order.iter().copied())?;
    if failed {
        return Err(DemandWriteError::WorldRead);
    }
    let mut cultures = Cultures::default();
    let provinces = game::province_array(m, ctx.world).map_err(|_| DemandWriteError::WorldRead)?;
    // Do not expose a partial domain if one native read fails.
    let mut read_error = false;
    builder.fill_provinces(province_slots(provinces).filter_map(|(id, p)| match p.id(m) {
        Ok(raw) if raw as u32 == id.get() => match province_summary(&mut cultures, m, ctx, viewer.acting_country(), p, id) {
            Ok(summary) => Some(summary),
            Err(_) => {
                read_error = true;
                None
            }
        },
        Ok(_) => None,
        Err(_) => {
            read_error = true;
            None
        }
    }))?;
    if read_error {
        return Err(DemandWriteError::WorldRead);
    }
    for DemandQuery { key, intent, binding } in queries {
        use ResolvedDemand::Unavailable;
        let failed = Unavailable(DemandUnavailable::EvaluationFailed);
        let resolved = match &key.operation {
            PureOperation::WarTaxes => {
                if war_taxes.is_some() {
                    ResolvedDemand::WarTaxes(war_taxes.clone())
                } else {
                    failed
                }
            }
            PureOperation::CustomGuiWindow { spec } => match key.scope {
                DemandScope::HostWindow { scope, .. } => {
                    scripted_gui::evaluate_window_tree(m, scope, spec).map(ResolvedDemand::CustomGuiWindow).unwrap_or(failed)
                }
                _ => Unavailable(DemandUnavailable::MissingTarget),
            },
            PureOperation::PureHover { route, hit, .. } => ResolvedDemand::PureHover(evaluate_hover_route(m, ctx, &key.scope, *route, hit)),
            PureOperation::Relations { target } if target.normal() && active_order.contains(target) => {
                relations(m, ctx, &active_order, provinces, *target).map(ResolvedDemand::Relations).unwrap_or(failed)
            }
            PureOperation::Relations { .. } => Unavailable(DemandUnavailable::MissingTarget),
            PureOperation::Rule { .. } => Unavailable(DemandUnavailable::MissingDefinition),
        };
        match builder.insert_demand(key.clone(), *intent, *binding, resolved) {
            Err(DemandWriteError::Capacity(_)) => builder.insert_demand(key.clone(), *intent, *binding, Unavailable(DemandUnavailable::BudgetExceeded))?,
            other => other?,
        }
    }
    *LAST_NATIVE_TIME.lock().unwrap() = Some((builder.root(), time));
    Ok(())
}

struct TrackedBusTicket {
    bus_ticket: Ticket,
    reported_postponements: u32,
    event_claim: Option<commands::EventClaim>,
    group: Option<std::sync::Arc<Mutex<TicketOutcome>>>,
    mission_cancel: Option<(Tag, MapUnitId, ArmyMissionKind)>,
}
static TRACKED_TICKETS: LazyLock<Mutex<HashMap<commands::CommandTicket, TrackedBusTicket>>> = LazyLock::new(Mutex::default);

fn clear_tracked_tickets() {
    let mut tracked = TRACKED_TICKETS.lock().unwrap();
    #[cfg(feature = "dev")]
    for (&ticket, entry) in tracked.iter() {
        log_order(entry.bus_ticket, "revoked", entry.reported_postponements, commands::ticket_object_trace(ticket).unwrap_or_default());
    }
    *tracked = HashMap::new();
}

#[cfg(feature = "dev")]
fn log_order(ticket: Ticket, status: &str, postponements: u32, trace: commands::CommandObjectTrace) {
    log!(
        "publication: order={} status={} postponements={} orig={:#x} incoming={:#x} exec={:#x} orig_destroyed={} incoming_destroyed={} exec_destroyed={}",
        ticket.get(),
        status,
        postponements,
        trace.orig_cmd,
        trace.incoming_cmd,
        trace.exec_cmd,
        trace.orig_destroyed,
        trace.incoming_destroyed,
        trace.exec_destroyed
    );
}

impl TrackedBusTicket {
    fn new(bus_ticket: Ticket) -> Self {
        Self { bus_ticket, group: None, reported_postponements: 0, event_claim: None, mission_cancel: None }
    }

    // Dropping a ticket also releases an unanswered question on revocation,
    // including a missing native ticket or clearing the whole table.
    // A native confirmation has one input receipt and multiple native tickets.
    // Report the first failure once the last native ticket has settled.
    fn finish_group(&self, outcome: TicketOutcome) -> Option<TicketOutcome> {
        let Some(group) = &self.group else { return Some(outcome) };
        let mut result = group.lock().unwrap();
        if *result == TicketOutcome::Executed {
            *result = outcome;
        }
        (std::sync::Arc::strong_count(group) == 1).then_some(*result)
    }

    fn settle(self, outcome: TicketOutcome, settled_speed: Option<GameSpeedStep>) -> PostedTicketUpdate {
        if outcome == TicketOutcome::Executed {
            if let Some(claim) = self.event_claim {
                claim.posted();
            }
        }
        PostedTicketUpdate::Settled { ticket: self.bus_ticket, outcome, settled_speed }
    }

    fn update(&mut self, updates: &mut Vec<PostedTicketUpdate>, postponements: u32) {
        if postponements > self.reported_postponements {
            updates.push(PostedTicketUpdate::Postponed { ticket: self.bus_ticket, count: postponements - self.reported_postponements });
            self.reported_postponements = postponements;
        }
    }
}

fn session_speed(m: &Memory, session: Session) -> Option<GameSpeedStep> {
    let speed = World::from_addr(session.world)?.speed(m).ok()?;
    Some(GameSpeedStep::new(speed.clamp(0, 4) as u8))
}

fn collect_posted_ticket_updates(settled_speed: Option<GameSpeedStep>) -> Vec<PostedTicketUpdate> {
    use commands::{CommandOutcome, TicketStatus as NativeStatus};
    let mut tracked = TRACKED_TICKETS.lock().unwrap();
    let mut updates = Vec::new();
    let receipts = if tracked.is_empty() { Vec::new() } else { commands::take_settled_traced_receipts() };
    for settled in receipts {
        let receipt = settled.receipt;
        let Some(mut entry) = tracked.remove(&receipt.ticket) else { continue };
        entry.update(&mut updates, receipt.postponements);
        let (outcome, _status) = match receipt.outcome {
            CommandOutcome::Executed => (TicketOutcome::Executed, "executed"),
            CommandOutcome::Rejected => (TicketOutcome::Rejected, "rejected"),
            CommandOutcome::Discarded => (TicketOutcome::Discarded, "discarded"),
            CommandOutcome::Revoked => (TicketOutcome::Revoked, "revoked"),
        };
        #[cfg(feature = "dev")]
        log_order(entry.bus_ticket, _status, receipt.postponements, settled.trace);
        if let Some(result) = entry.finish_group(outcome) {
            updates.push(entry.settle(result, settled_speed));
        }
    }
    tracked.retain(|&ticket, entry| {
        match commands::ticket_status(ticket) {
            Some(NativeStatus::Transferred { postponements }) => entry.update(&mut updates, postponements),
            None => {
                #[cfg(feature = "dev")]
                log_order(entry.bus_ticket, "revoked", entry.reported_postponements, Default::default());
                if let Some(outcome) = entry.finish_group(TicketOutcome::Revoked) {
                    updates.push(PostedTicketUpdate::Settled { ticket: entry.bus_ticket, outcome, settled_speed: None });
                }
                return false;
            }
            _ => {}
        }
        true
    });
    if tracked.is_empty() && tracked.capacity() > MAX_TASK_WRITEBACKS {
        tracked.shrink_to_fit();
    }
    updates
}

use commands::movement::TransportGroup;

enum CommandResult {
    Transport(TransportGroup, MapUnitId),
    Posted(commands::CommandTicket),
    Prompt(WritebackKind),
}

fn movement_prompt(root: PublicationRoot, ticket: Ticket, kind: WritebackKind) -> OrderedInputReport {
    OrderedInputReport::MovementPrompt { ticket, posted: false, writeback: SimulationWriteback { root: Some(root), kind } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct UnloadGroup {
    actor: Tag,
    fleet: MapUnitId,
    destination: ProvinceId,
    shift: bool,
}

struct PendingTransport {
    group: TransportGroup,
    ticket: Ticket,
    report_index: usize,
    armies: Vec<MapUnitId>,
}

#[derive(Default)]
struct MovementBatch {
    transports: Vec<PendingTransport>,
    cargo: HashMap<UnloadGroup, Vec<MapUnitId>>,
    posted_cancellations: Vec<(Tag, MapUnitId, ArmyMissionKind)>,
    prompted_fleets: Vec<UnloadGroup>,
}

impl MovementBatch {
    // Mission commands can toggle. The world still shows the old task until
    // the session runs, even across separate submissions while paused.
    fn cancellation_posted(&self, actor: Tag, army: MapUnitId, kind: ArmyMissionKind) -> bool {
        use commands::TicketStatus::{Queued, Transferred};
        let key = (actor, army, kind);
        self.posted_cancellations.contains(&key)
            || TRACKED_TICKETS
                .lock()
                .unwrap()
                .iter()
                .any(|(&ticket, entry)| entry.mission_cancel == Some(key) && matches!(commands::ticket_status(ticket), Some(Queued | Transferred { .. })))
    }

    fn from_commands<'a>(commands: impl Iterator<Item = &'a OrderedCommand>) -> Self {
        let mut batch = Self::default();
        for command in commands {
            let OrderedCommand::MoveUnits { actor, destination, order } = command else { continue };
            match *order {
                UnitMove::Unload { fleet, army, shift } => {
                    batch.cargo.entry(UnloadGroup { actor: *actor, fleet, destination: *destination, shift }).or_default().push(army);
                }
                UnitMove::Direct { .. } | UnitMove::AutoTransport(_) => {}
            }
        }
        batch
    }
}

fn post_command(m: &Memory, ctx: &game::World, command: OrderedCommand, tracked: &mut TrackedBusTicket, batch: &mut MovementBatch) -> Option<CommandResult> {
    use commands::NativeCommand;
    let session = GameSession::from_addr(game::command_session(m, ctx).ok()?)?;
    let player = ctx.player.seen_as();
    let valid = |actor: Tag| actor == player && actor.normal();
    let mut cancellation = None;
    let native = match command {
        OrderedCommand::ChangeSpeed(direction) => {
            let pair = current_sp_session()?;
            if pair.session != session.addr() || can_change_speed(m, ctx.world, pair) != Ok(true) {
                return None;
            }
            NativeCommand::from_written(
                m,
                match direction {
                    SpeedStepDirection::Faster => "increase_game_speed={ }",
                    SpeedStepDirection::Slower => "decrease_game_speed={ }",
                },
            )
            .ok()?
        }
        OrderedCommand::MoveUnits { actor, destination, order } if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&super::SPEED_UP) => {
            let fleet = match order {
                UnitMove::Direct { unit: fleet, shift, .. } if fleet.kind == MapUnitKind::Navy => Some(UnloadGroup { actor, fleet, destination, shift }),
                UnitMove::Unload { fleet, shift, .. } => Some(UnloadGroup { actor, fleet, destination, shift }),
                _ => None,
            };
            if fleet.is_some_and(|group| batch.prompted_fleets.contains(&group)) {
                return None;
            }
            let armies = fleet.and_then(|group| batch.cargo.get(&group)).map_or(&[][..], Vec::as_slice);
            match NativeCommand::move_units(m, ctx, actor, destination, &order, |army, kind| batch.cancellation_posted(actor, army, kind), armies) {
                Ok(commands::movement::MoveOutcome::Command(cmd)) => cmd,
                Ok(commands::movement::MoveOutcome::Transport(group, army)) => return Some(CommandResult::Transport(group, army)),
                Ok(commands::movement::MoveOutcome::MissionCancel(prompt)) => {
                    if let Some(fleet) = fleet {
                        batch.prompted_fleets.push(fleet);
                    }
                    return Some(CommandResult::Prompt(WritebackKind::MissionCancelPrompt(prompt)));
                }
                Err(_) => return None,
            }
        }
        OrderedCommand::CancelUnitMission { actor, army, kind } if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&super::SPEED_UP) => {
            if batch.cancellation_posted(actor, army, kind) {
                return None;
            }
            cancellation = Some((actor, army, kind));
            NativeCommand::cancel_unit_mission(m, ctx, actor, army, kind).ok()?
        }
        OrderedCommand::SelectEventOption { actor, pending_id, event_id, seed, option }
            if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&super::SPEED_UP) =>
        {
            let answer = commands::EventAnswer { actor, pending_id, event_id, seed, option };
            let posted = answer.post(m, ctx, session).ok()?;
            tracked.event_claim = Some(posted.claim);
            return Some(CommandResult::Posted(posted.ticket));
        }
        OrderedCommand::ExecuteDecision { actor, decision_name, seed } if valid(actor) && !eu4_harmony_core_native::speed_up::game_path(&super::SPEED_UP) => {
            NativeCommand::execute_decision(m, ctx, actor, &decision_name, seed).ok()?
        }
        OrderedCommand::WarTaxes { actor, expected_raised, target_raised } if valid(actor) && expected_raised != target_raised => {
            if game::country(m, ctx, actor).ok()?.war_taxes(m).ok()? != expected_raised {
                return None;
            }
            NativeCommand::from_written(m, &economy::written_war_taxes(actor, target_raised)).ok()?
        }
        OrderedCommand::ColonialMaintenance { actor, permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_colonial_maintenance(actor, permille.raw())).ok()?
        }
        OrderedCommand::RootOutCorruption { actor, permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_root_out_corruption(actor, permille.raw())).ok()?
        }
        OrderedCommand::MissionaryMaintenance { actor, permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_missionary_maintenance(actor, permille.raw())).ok()?
        }
        OrderedCommand::LandNavalMaintenance { actor, land_permille, naval_permille } if valid(actor) => {
            NativeCommand::from_written(m, &economy::written_army_fleet_maintenance(actor, land_permille.raw(), naval_permille.raw())).ok()?
        }
        OrderedCommand::Outliner { actor, key, order } if valid(actor) => {
            let written = domain::outliner::written(m, ctx, actor, key, order).ok()??;
            NativeCommand::from_written(m, &written).ok()?
        }
        OrderedCommand::CustomButton(click) if click.from == player => NativeCommand::click_custom_button(m, &click).ok()?,
        OrderedCommand::Written { actor, written } if actor.is_none_or(|a| a == player) => {
            NativeCommand::from_written(m, std::str::from_utf8(written.as_bytes()).ok()?).ok()?
        }
        _ => return None,
    };
    match commands::post_session_command(m, session, native).ok()? {
        commands::CommandSubmission::Posted(ticket) => {
            if let Some((_, _, kind)) = cancellation {
                confirmation::queue_hide(kind);
            }
            tracked.mission_cancel = cancellation;
            batch.posted_cancellations.extend(cancellation);
            Some(CommandResult::Posted(ticket))
        }
        _ => None,
    }
}

fn apply_preview(m: &Memory, ctx: &game::World, preview: EconomyPreviewInput) -> bool {
    use economy::EconomyPreviewAction as Action;
    let from = ctx.player.seen_as();
    let selection = CountryPageSelection { any_country_page_open: preview.any_country_page_open, selected_page: preview.selected_page };
    let action = match preview.action {
        EconomyPricingAction::SeedFromCountrySettings { actor } if actor == from => Action::OpenSeed,
        EconomyPricingAction::RowRefresh { actor, sliders } if actor == from => Action::RowRefresh(sliders),
        EconomyPricingAction::BalanceUpdate { actor, controls, sliders } if actor == from => Action::BalanceUpdate { sliders, controls },
        EconomyPricingAction::PageRecreated => Action::PageRecreated,
        EconomyPricingAction::VisibilityOnly => Action::SelectionOnly,
        _ => return false,
    };
    if economy::apply_economy_preview(m, ctx, selection, action).is_err() {
        return false;
    }
    *SELECTION.lock().unwrap() = selection;
    true
}

fn apply_pause(m: &Memory, ctx: &game::World, ticket: Ticket, op: PauseInput) -> bool {
    use super::{presentation::SimCrossing, PRESENTATION};
    struct PauseCrossing;
    impl Drop for PauseCrossing {
        fn drop(&mut self) {
            PRESENTATION.sim_release_crossing();
        }
    }
    // The native toggle writes the player name read by concurrent L1 drawing.
    let _crossing = if matches!(op, PauseInput::SetPlayerPaused(_) | PauseInput::ResumeAll)
        && on_sim()
        && drawing_on()
        && !super::sim_holds()
        && PRESENTATION.sim_cross_presentation() == SimCrossing::Acquired
    {
        Some(PauseCrossing)
    } else {
        None
    };
    if matches!(op, PauseInput::ResumeAll | PauseInput::SetPlayerPaused(false)) && can_unpause(m, ctx.world) != Ok(true) {
        return false;
    }
    WORLD_EXECUTOR.apply_dispatched_pause(ticket, |input| apply_native_pause(m, ctx, input).is_ok())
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

// Both callers have already checked the player flag and the multiplayer
// exclusion. The following TEST only asks whether the byte span is nonzero.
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
            WORLD_EXECUTOR.native_resume();
        }
        Exit::Clear
    }
}

fn execute_dispatched_input(m: &Memory, root: PublicationRoot, item: DispatchedInput, report_index: usize, batch: &mut MovementBatch) -> OrderedInputReport {
    use OrderedInputReport::*;
    let ticket = item.ticket;
    if matches!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(_))) {
        let ok = WORLD_EXECUTOR.active_context().is_some_and(|active| active.root().same_context(&root))
            && WORLD_EXECUTOR.apply_dispatched_pause(ticket, |_| unreachable!("release is local to the mailbox"));
        return Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } };
    }
    let ctx = game::world_context_any(m).ok().filter(|c| Viewer::from_player(c.player) == root.viewer);
    match item.payload {
        InputPayload::Command { command, .. } => {
            // Only the exclusive world owner posts ordered commands. Refuse
            // before handing one to the game if its receipt cannot be tracked.
            if TRACKED_TICKETS.lock().unwrap().len() >= commands::MAX_TRACKED_TICKETS {
                #[cfg(feature = "dev")]
                log_order(ticket, "revoked", 0, Default::default());
                return RefusedBeforePost { ticket, outcome: TicketOutcome::Revoked };
            }
            if let OrderedCommand::ConfirmMissionCancelMove(request) = command {
                return confirmation::execute_confirmation(m, ctx.as_ref(), request, ticket, batch, root);
            }
            let mut tracked = TrackedBusTicket::new(ticket);
            match ctx.and_then(|ctx| post_command(m, &ctx, command, &mut tracked, batch)) {
                Some(CommandResult::Transport(group, army)) => {
                    if let Some(pending) = batch.transports.iter_mut().find(|p| p.group == group) {
                        if pending.armies.len() < commands::movement::MAX_GROUP && !pending.armies.contains(&army) {
                            pending.armies.push(army);
                        }
                    } else {
                        batch.transports.push(PendingTransport { group, ticket, report_index, armies: vec![army] });
                    }
                    // Only the first report can become a prompt at group end.
                    RefusedBeforePost { ticket, outcome: TicketOutcome::Rejected }
                }
                Some(CommandResult::Prompt(prompt)) => movement_prompt(root, ticket, prompt),
                Some(CommandResult::Posted(cmd)) => {
                    TRACKED_TICKETS.lock().unwrap().insert(cmd, tracked);
                    #[cfg(feature = "dev")]
                    log_order(ticket, "posted", 0, commands::ticket_object_trace(cmd).unwrap_or_default());
                    CommandPosted { ticket, postponements: 0, settled: None }
                }
                None => {
                    #[cfg(feature = "dev")]
                    log_order(ticket, "rejected", 0, Default::default());
                    RefusedBeforePost { ticket, outcome: TicketOutcome::Rejected }
                }
            }
        }
        InputPayload::EconomyPreview(preview) => {
            let ok = ctx.is_some_and(|ctx| apply_preview(m, &ctx, preview));
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::Pause(op) => {
            let ok = ctx.is_some_and(|ctx| apply_pause(m, &ctx, ticket, op));
            Settled { ticket, outcome: if ok { TicketOutcome::Executed } else { TicketOutcome::Rejected } }
        }
        InputPayload::HoverScript(hover) => {
            let Some(ctx) = ctx else { return Settled { ticket, outcome: TicketOutcome::Rejected } };
            let outcome = evaluate_hover_route(m, &ctx, &hover.scope, hover.route, &hover.hit);
            HoverEvaluated { ticket, target: hover.target, intent: hover.intent, binding: hover.binding, outcome }
        }
    }
}

struct WritebackSink {
    root: Option<PublicationRoot>,
    limit: usize,
    entries: Vec<SimulationWriteback>,
}
thread_local! {
    static SIM_WRITEBACK_SINK: RefCell<Option<WritebackSink>> = const { RefCell::new(None) };
}

fn arm_sink(root: Option<PublicationRoot>, limit: usize) {
    SIM_WRITEBACK_SINK.replace(Some(WritebackSink { root, limit, entries: Vec::new() }));
}
fn take_writebacks() -> Vec<SimulationWriteback> {
    SIM_WRITEBACK_SINK.take().map(|sink| sink.entries).unwrap_or_default()
}

fn flush_native_pause_removals(m: &Memory, capturing: bool) {
    let Ok(ctx) = game::world_context_any(m) else { return };
    let Ok(state) = game::pause_state_of(m, &ctx) else { return };
    if super::actions::flush_deferred_native_removals(m, state) && !capturing {
        if let Some(active) = WORLD_EXECUTOR.active_context() {
            WORLD_EXECUTOR.note_world_dirty(active.revision.next());
        }
    }
}

fn capture(m: &Memory, build: Option<CheckedOutBuild>, queries: &[DemandQuery], completion: &mut SimulationCompletion) {
    debug_assert!(on_sim());
    flush_native_pause_removals(m, build.is_some());
    let Ok(ctx) = game::world_context_any(m) else {
        return;
    };
    let viewer = Viewer::from_player(ctx.player);
    if WORLD_EXECUTOR.active_context().is_some_and(|active| active.viewer != viewer) {
        let selection = *SELECTION.lock().unwrap();
        let _ = economy::initialize_economy_inputs(m, &ctx, selection);
        completion.switched_viewer = Some(viewer);
    } else if let Some(mut build) = build {
        if build.root().viewer == viewer && populate_build(&mut build, |builder| populate_publication(m, &ctx, current_sp_session(), builder, queries)).is_ok()
        {
            completion.build = Some(build);
        }
    }
}

fn ordered(m: &Memory, task: OrderedBatchTask) -> SimulationCompletion {
    debug_assert!(on_sim());
    let OrderedBatchTask { root, inputs, demands, build, max_writebacks, mut deferred_native_posts } = task;
    let releases_only = build.is_none()
        && deferred_native_posts.is_empty()
        && inputs.iter().all(|item| matches!(item.payload, InputPayload::Pause(PauseInput::ReleaseWindowHold(_))));
    if !releases_only {
        flush_native_pause_removals(m, build.is_some());
    }
    arm_sink(Some(root), max_writebacks);
    let mut replay_before = |next: Option<u64>| {
        while deferred_native_posts.front().is_some_and(|post| next.is_none_or(|order| post.admission_order < order)) {
            let post = deferred_native_posts.pop_front().unwrap();
            if current_sp_session().and_then(|session| m.ptr(session.session + super::SESSION_HANDLER).ok()) == Some(post.cmd.handler.addr()) {
                // The same handler now takes sole ownership through its normal entry.
                unsafe { commands::replay_deferred_local_post(m, post.cmd.handler.addr(), post.cmd.take()) };
            }
        }
    };
    let mut input_reports = Vec::with_capacity(inputs.len());
    let mut inputs = inputs.into_iter();
    while let Some(first) = inputs.as_slice().first() {
        let count = inputs.as_slice().iter().take_while(|item| item.submission_group == first.submission_group).count();
        let mut batch = MovementBatch::from_commands(inputs.as_slice()[..count].iter().filter_map(|item| match &item.payload {
            InputPayload::Command { command, .. } => Some(command),
            _ => None,
        }));
        for item in inputs.by_ref().take(count) {
            replay_before(Some(item.admission_order));
            input_reports.push(execute_dispatched_input(m, root, item, input_reports.len(), &mut batch));
        }
        for PendingTransport { group, ticket, report_index, armies } in batch.transports {
            let Some(ctx) = game::world_context_any(m).ok().filter(|c| Viewer::from_player(c.player) == root.viewer) else { continue };
            if let Ok(prompt) = group.prompt(m, &ctx, armies) {
                input_reports[report_index] = movement_prompt(root, ticket, WritebackKind::AutoTransportPrompt { ticket, prompt });
            }
        }
    }
    replay_before(None);
    let mut completion = SimulationCompletion { input_reports, ..Default::default() };
    if let Some(build) = build {
        capture(m, Some(build), &demands, &mut completion);
    }
    completion.writebacks = take_writebacks();
    if !releases_only {
        WORLD_EXECUTOR.set_next_unpaused_day_due(day_deadline(m));
    }
    completion
}

fn commands_batch(m: &Memory, session: Session, demands: &[DemandQuery], build: Option<CheckedOutBuild>, max_writebacks: usize) -> SimulationCompletion {
    flush_native_pause_removals(m, build.is_some());
    #[cfg(feature = "dev")]
    super::display_test::hold();
    arm_sink(build.as_ref().map(CheckedOutBuild::root), max_writebacks);
    run_session_update(m, session);
    let mut completion =
        SimulationCompletion { ran_session: true, posted_updates: collect_posted_ticket_updates(session_speed(m, session)), ..Default::default() };
    capture(m, build, demands, &mut completion);
    completion.writebacks = take_writebacks();
    WORLD_EXECUTOR.set_next_unpaused_day_due(day_deadline(m));
    completion
}

fn deferred_batch(m: &Memory, task: CommandsTask, step: Option<f32>, check_session: bool) -> SimulationCompletion {
    let CommandsTask { session, demands, build, max_writebacks, .. } = task;
    let mut completion = SimulationCompletion::default();
    let Ok(idler) = m.ptr(session.world + World::MAP_MANAGER) else { return completion };
    if single_player_session(m, idler) != Some(session) {
        return completion;
    }
    let paused = || game_paused(m, idler) != Some(false) || WORLD_EXECUTOR.pause_snapshot().is_paused();
    if let Some(seconds) = step.filter(|&seconds| seconds > 0.0 && !paused()) {
        super::with_session_execution(|| unsafe {
            let advance: super::TimeStep = std::mem::transmute(m.at(super::TIME_STEP.rva()));
            advance(session.world, seconds);
        });
    }
    if check_session
        && GameSession::from_addr(session.session).is_some_and(|s| commands::session_has_pending_commands(m, s))
        && (!paused() || (super::owns_paused_session(m, idler, session) && super::can_dispatch_paused(m, session.session)))
    {
        return commands_batch(m, session, &demands, build, max_writebacks);
    }
    if WORLD_EXECUTOR.needs_capture() {
        capture(m, build, &demands, &mut completion);
    }
    WORLD_EXECUTOR.set_next_unpaused_day_due(day_deadline(m));
    completion
}

pub(super) fn execute(m: &Memory, work: SimulationWork) -> SimulationCompletion {
    match work {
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
        SimulationWork::Commands(CommandsTask { session, demands, build, max_writebacks, .. }) => commands_batch(m, session, &demands, build, max_writebacks),
        SimulationWork::Save(save) => {
            #[cfg(feature = "dev")]
            super::display_test::hold_save();
            save();
            STATS.async_saves.fetch_add(1, Ordering::Relaxed);
            SimulationCompletion::default()
        }
    }
}

pub fn ready_for_untracked_session_post(_: &Memory) -> bool {
    !on_main() || !super::panels::uses_ordered_inputs() || ready_for_ordered_session_post()
}

pub(super) fn ready_for_ordered_session_post() -> bool {
    super::in_session_execution() || on_sim() || !WORLD_EXECUTOR.has_pending_ordered_or_deferred_session()
}

pub fn defer_untracked_local_post(cmd: commands::OwnedNativeCommand) -> bool {
    WORLD_EXECUTOR.defer_native_post(cmd)
}

pub(super) mod confirmation;
pub(super) use confirmation::hide_mission_window;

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
    WORLD_EXECUTOR.set_next_unpaused_day_due(day_deadline(m));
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
        Point::keep(0x80ff80, "0f b6 81 f1 19 00 00 c3", "map manager multiplayer flag").uses(&[InGameIdler::MULTIPLAYER]),
        Point::keep(
            0x8107c0,
            "48 8b 83 40 14 00 00 48 85 c0 74 23 8b 48 60 85 c9 78 1c 48 8b 40 30 48 8b 0c c8 48 83 b9 f8 00 00 00 00 75 0a 80 3c 25 f0 02 00 00 00 74 0c",
            "tutorial chapter pause check",
        )
        .uses(&[TUTORIAL, CHAPTER, CHAPTERS, CHAPTER_UNLOCK]),
        Point::keep(DELAY, "48 89 5c 24 10 48 89 6c 24 18 57 41 56 41 57", "compare other players' dates with the delay limit"),
        Point::keep(0x1432d19, "33 d2 8b 0d 17 cf f0 00 e8 3a 13 40 ff", "speed indicator peer delay check").uses(&[RESUME_LIMIT]),
        Point::keep(0x1432d7c, "33 d2 8b 0d 78 ce f0 00 e8 d7 12 40 ff", "speed increase peer delay check").uses(&[FASTER_LIMIT]),
        Point::keep(0x6ebbad, "0f b6 80 7c 04 00 00", "session uses the world speed policy").uses(&[USE_POLICY]),
        Point::keep(SPEED_POLICY, "40 53 48 83 ec 40 8b 81 d0 22 00 00", "check the world speed policy"),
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
        Point::keep(0x5d988a, "48 8b 41 50", "read spending command country tag").uses(&[CMD_TAG]),
        Point::keep(0x5d98a7, "8b 47 58 4a 8b 0c c2 8b 57 5c", "read army and fleet maintenance command permilles").uses(&[CMD_PERMILLE, CMD_NAVAL_PERMILLE]),
        Point::keep(0x5dc007, "89 91 d4 0e 00 00", "store root-out-corruption spending setting").uses(&[COUNTRY_CORRUPTION_SPENDING]),
        Point::mid_hook(0x5d9920, "48 8b 81 00 1e 00 00", "intercept army and fleet maintenance scrollbar writeback", &WRITEBACK_LAND_NAVAL_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5d99e1, "48 8b 5c 24 30 48 83 c4 20 5f c3", "army and fleet maintenance command epilogue"),
        Point::mid_hook(0x5d9d94, "48 8b 81 00 1e 00 00", "intercept colonial maintenance scrollbar writeback", &WRITEBACK_COLONIAL_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5d9e20, "c3", "colonial maintenance command epilogue"),
        Point::mid_hook(0x5da164, "48 8b 81 00 1e 00 00", "intercept missionary maintenance scrollbar writeback", &WRITEBACK_MISSIONARY_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5da1f0, "c3", "missionary maintenance command epilogue"),
        Point::mid_hook(0x5dc014, "48 8b 81 00 1e 00 00", "intercept root-out-corruption scrollbar writeback", &WRITEBACK_CORRUPTION_HOOK)
            .uses(&[World::MAP_MANAGER]),
        Point::keep(0x5dc0a0, "c3", "root-out-corruption command epilogue"),
    ];
    points.extend(confirmation::points());
    points.extend(units::unit_points());
    points
}

enum Spending {
    LandNaval,
    Colonial,
    Missionary,
    RootOutCorruption,
}

fn writeback(m: &Memory, world: usize, cmd: usize, kind: Spending) -> Option<()> {
    let actor = game::player::read(m, World::from_addr(world)?).ok()?.seen_as();
    let tag = Tag(m.u64(cmd + CMD_TAG).ok()?);
    if tag.index() != actor.index() {
        return None;
    }
    let permille = Permille::new(m.i32(cmd + CMD_PERMILLE).ok()?);
    let value = match kind {
        Spending::LandNaval => EconomySliderWriteback::LandNaval { actor, land: permille, naval: Permille::new(m.i32(cmd + CMD_NAVAL_PERMILLE).ok()?) },
        Spending::Colonial => EconomySliderWriteback::Colonial { actor, permille },
        Spending::Missionary => EconomySliderWriteback::Missionary { actor, permille },
        Spending::RootOutCorruption => EconomySliderWriteback::RootOutCorruption { actor, permille },
    };
    SIM_WRITEBACK_SINK.with_borrow_mut(|slot| {
        let sink = slot.as_mut()?;
        sink.entries.retain(|entry| {
            !matches!(entry.kind, WritebackKind::EconomySliders(old)
            if std::mem::discriminant(&old) == std::mem::discriminant(&value))
        });
        if sink.entries.len() >= sink.limit {
            return None;
        }
        sink.entries.push(SimulationWriteback { root: sink.root, kind: WritebackKind::EconomySliders(value) });
        Some(())
    })
}

mid_hook! {
    WRITEBACK_LAND_NAVAL_HOOK(ctx) -> Native = 0x5d9927, Skip = 0x5d99e1 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.rdi, Spending::LandNaval);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

mid_hook! {
    WRITEBACK_COLONIAL_HOOK(ctx) -> Native = 0x5d9d9b, Skip = 0x5d9e20 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.r9, Spending::Colonial);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

mid_hook! {
    WRITEBACK_MISSIONARY_HOOK(ctx) -> Native = 0x5da16b, Skip = 0x5da1f0 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.r9, Spending::Missionary);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

mid_hook! {
    WRITEBACK_CORRUPTION_HOOK(ctx) -> Native = 0x5dc01b, Skip = 0x5dc0a0 => {
        let m = eu4_harmony_core_native::hooked_memory();
        if on_sim() {
            let _ = writeback(&m, ctx.rcx, ctx.r9, Spending::RootOutCorruption);
            Exit::Skip
        } else {
            ctx.rax = m.ptr(ctx.rcx + World::MAP_MANAGER).unwrap_or(0);
            Exit::Native
        }
    }
}

#[cfg(test)]
mod mission_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn unpause_checks_the_live_end_date_player_and_tutorial_chapter() {
        let image = Image::new();
        image.i32(END_DATE, 100);
        let m = image.memory();
        let chapter = Object::new(CHAPTER_UNLOCK + 8);
        let tutorial = Object::new(0xe8).vector(CHAPTERS, &[0, chapter.at() as u64]).i32(CHAPTER, -1);
        let manager = Object::new(TUTORIAL + 8);
        let object = Object::new(World::OBSERVER_RUNS_TIME + 1).u64(World::MAP_MANAGER, manager.at() as u64).i32(World::DATE, 100);
        let world = World::from_addr(object.at()).unwrap();
        let allowed = || speed_permissions(m, world, None).unwrap().unpause_allowed;
        assert!(!allowed());
        object.set(World::OBSERVER_RUNS_TIME, &[1]);
        assert!(allowed());
        object.set(World::OBSERVER_RUNS_TIME, &[0]);
        object.set(World::PLAYER_KIND, &[World::OBSERVE]);
        object.set(World::IN_VIEW_VALID, &[1]);
        assert!(allowed());
        object.set(World::IN_VIEW_VALID, &[0]);
        assert!(!allowed());
        object.set(World::PLAYER + 7, &[1]);
        assert!(allowed());
        object.set(World::DATE, &101i32.to_le_bytes());
        assert!(!allowed());
        object.set(World::PLAY_ON, &[1]);
        manager.set(TUTORIAL, &tutorial.at().to_le_bytes());
        assert!(allowed());
        tutorial.set(CHAPTER, &1i32.to_le_bytes());
        assert!(!allowed());
        chapter.set(CHAPTER_UNLOCK, &1usize.to_le_bytes());
        assert!(allowed());
    }

    #[test]
    fn the_session_policy_and_the_two_delay_limits_are_independent() {
        extern "C" fn denied(_: usize) -> usize {
            0
        }
        extern "C" fn delayed(limit: usize, out: usize) -> usize {
            usize::from(limit == 7 && out == 0)
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(SPEED_POLICY.rva(), denied as *const ()).function(DELAY.rva(), delayed as *const ());
        let session = Object::new(USE_POLICY + 1);
        let object = Object::new(World::OBSERVER_RUNS_TIME + 1);
        let world = World::from_addr(object.at()).unwrap();
        let read = || speed_permissions(image.memory(), world, Some(Session { world: object.at(), session: session.at() })).unwrap();
        image.i32(RESUME_LIMIT, 7).i32(FASTER_LIMIT, 12);
        assert!(read().can_change);
        assert_eq!(read(), SpeedPermissions { unpause_allowed: false, can_change: true, resume_blocked: true, faster_blocked: false });
        session.set(USE_POLICY, &[1]);
        image.i32(RESUME_LIMIT, 12).i32(FASTER_LIMIT, 7);
        assert!(!read().can_change);
        assert_eq!(read(), SpeedPermissions { unpause_allowed: false, can_change: false, resume_blocked: false, faster_blocked: true });
    }

    fn with_time_world(test: impl FnOnce(&Image, &Object, WorldContext)) {
        use eu4_harmony_core_native::objects::{campaign::globals, CountryManager, InGameIdler};
        let _guard = crate::drawing::panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let actor = Tag(0x0100_0001_0041_5246);
        let image = Image::new();
        let manager = Object::new(TUTORIAL + 8).u64(0, image.memory().at(MAP_MANAGER) as u64);
        let state = Object::new(PauseState::MANAGER + 8).u64(PauseState::MANAGER, manager.at() as u64);
        manager.set(InGameIdler::PAUSE, &state.at().to_le_bytes());
        let world = Object::new(World::CLEARING + 1).u64(World::MAP_MANAGER, manager.at() as u64).u64(World::PLAYER, actor.0).i32(World::DATE, 101);
        let countries = Object::new(CountryManager::LIST + 8).points_to(CountryManager::LIST, Object::new(16));
        image.u64(WORLD, world.at() as u64).u64(globals::COUNTRY_MANAGER, countries.at() as u64).u64(APP, 0).i32(END_DATE, 100);
        let context = WORLD_EXECUTOR.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
        test(&image, &world, context);
    }

    #[test]
    fn continuing_past_the_end_date_requests_a_new_time_publication() {
        with_time_world(|image, world, context| {
            let m = image.memory();
            let ctx = game::world_context_any(m).unwrap();
            let previous = native_time(m, &ctx, None).unwrap();
            assert!(!previous.permissions.unpause_allowed);
            *LAST_NATIVE_TIME.lock().unwrap() = Some((context.root(), previous));
            let ExplicitAccess::Normal { lease: _lease, .. } = WORLD_EXECUTOR.acquire_normal() else { panic!() };
            LAST_WORLD_STATE_SEQ.store(eu4_harmony_core_native::speed_up::world_state_seq(), Ordering::Release);
            assert!(!native_time_changed(m, context.root()));
            world.set(World::PLAY_ON, &[1]);
            assert!(native_time_changed(m, context.root()));
            finish_native_update(m, false);
            *LAST_NATIVE_TIME.lock().unwrap() = None;
            assert_eq!(WORLD_EXECUTOR.active_context().unwrap().revision, context.revision.next());
        });
    }

    #[test]
    fn dispatched_speed_change_rechecks_the_session_policy() {
        extern "C" fn denied(_: usize) -> usize {
            0
        }
        with_time_world(|image, world, context| {
            image.function(SPEED_POLICY.rva(), denied as *const ());
            extern "C" fn resolve_session(_: usize) -> usize {
                current_sp_session().unwrap().session
            }
            image.function(GameSession::OF_MAP_MANAGER.rva(), resolve_session as *const ());
            let session = Object::new(USE_POLICY + 1).u64(0, image.memory().at(GameSession::CLASS) as u64);
            let active = Session { world: world.at(), session: session.at() };
            *ACTIVE_SESSION.lock().unwrap() = Some(active);
            let m = image.memory();
            let native = World::from_addr(world.at()).unwrap();
            assert!(can_change_speed(m, native, active).unwrap());
            let payload = InputPayload::Command { binding: BindingLifetime::NONE, command: OrderedCommand::ChangeSpeed(SpeedStepDirection::Faster) };
            let ticket =
                WORLD_EXECUTOR.submit(OrderedInput::new(InputSerial::new(1), context.session, context.incarnation, context.viewer_serial, payload)).unwrap();
            let dispatch = WORLD_EXECUTOR.receive_simulation().unwrap();
            let SimulationWork::OrderedInputs(mut task) = dispatch.work else { panic!() };
            session.set(USE_POLICY, &[1]);
            let report = execute_dispatched_input(m, context.root(), task.inputs.pop().unwrap(), 0, &mut MovementBatch::default());
            WORLD_EXECUTOR.complete_simulation(dispatch.token, SimulationCompletion { input_reports: vec![report], build: task.build, ..Default::default() });
            *ACTIVE_SESSION.lock().unwrap() = None;
            assert_eq!(WORLD_EXECUTOR.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Rejected));
            assert_eq!(native.speed(m).unwrap(), 0);
        });
    }

    fn submit_hover(world: &Executor, ctx: WorldContext) -> Ticket {
        let hover = OrderedHoverInput {
            target: HoverTargetId::new(1),
            binding: world.next_binding_lifetime(),
            intent: IntentSerial::new(1),
            route: HoverRoute::PlayerFallbackOnly,
            hit: HoverHitTarget::MissionEntry { mission: ContentKey::new("test_hover").unwrap(), scripted_fallback: None },
            scope: DemandScope::Viewer,
            modifiers: HeldModifiers::default(),
        };
        world.submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::HoverScript(hover))).unwrap()
    }

    #[test]
    fn oversized_army_and_selectable_lists_preserve_the_live_hover_and_its_publication() {
        use eu4_harmony_core_base::{set_sim_thread, sim_thread, thread_id};
        use eu4_harmony_core_native::objects::{
            campaign::{classes, globals, tag},
            CountryManager, InGameIdler, Map, Province, Regiment, Unit,
        };
        extern "C" fn unlocked(_: usize) -> usize {
            0
        }

        let _guard = crate::drawing::panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let observer = Tag(u64::from(World::OBSERVE) << tag::KIND);
        let manager = Object::new(InGameIdler::PAUSE + 8).u64(0, m.at(MAP_MANAGER) as u64);
        let pause = Object::new(PauseState::MANAGER + 8).u64(PauseState::MANAGER, manager.at() as u64);
        manager.set(InGameIdler::PAUSE, &pause.at().to_le_bytes());
        let countries = Object::new(CountryManager::COUNT + 4).points_to(CountryManager::LIST, Object::new(8));
        let province = Object::new(Province::SIZE).i32(Province::ID, 1);
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, province.at() as u64).u64(Map::PROVINCES + 8, (province.at() + Province::SIZE) as u64);
        let regiment = Object::new(Regiment::STRENGTH + 4).i32(Regiment::STRENGTH, 1);
        let army = |id, count| {
            Object::new(0x300)
                .u64(0, m.at(classes::ARMY) as u64)
                .u64(Unit::ID, id)
                .u64(Unit::LOCATION, province.at() as u64)
                .vector(Unit::REGIMENTS, &vec![regiment.at() as u64; count])
        };
        let native = Object::new(World::CLEARING + 1)
            .u64(World::PLAYER, observer.0)
            .u64(World::MAP_MANAGER, manager.at() as u64)
            .u64(World::PROVINCES, province.at() as u64)
            .list(units::SELECTABLES, vec![(army(1, commands::movement::MAX_UNITS + 1), false), (army(2, 16_385), false)]);
        use eu4_harmony_core_native::{containers, objects::list};
        let tail = m.ptr(native.at() + units::SELECTABLES + list::TAIL).unwrap();
        let extra = Object::new(containers::MOST * list::NODE_SIZE);
        for i in 1..containers::MOST {
            extra.set((i - 1) * list::NODE_SIZE + list::NEXT, &(extra.at() + i * list::NODE_SIZE).to_le_bytes());
        }
        m.write(tail + list::NEXT, &extra.at().to_le_bytes()).unwrap();
        image
            .u64(WORLD, native.at() as u64)
            .u64(globals::MAP, map.at() as u64)
            .u64(globals::COUNTRY_MANAGER, countries.at() as u64)
            .u64(classes::ARMY + Unit::LOCKED_IN_MOVE_SLOT, unlocked as *const () as usize as u64)
            .u64(APP, 0);

        let world = &WORLD_EXECUTOR;
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Observe { session_sender: observer, country_in_view: None }).unwrap();
        let ticket = submit_hover(world, ctx);
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        let root = batch.root;
        let previous =
            LAST_DATE.lock().unwrap().replace(FormattedDate { root, date: SessionDate::new(0), text: GameText::from_vec(b"1444".to_vec()).unwrap() });
        let sim = sim_thread();
        set_sim_thread(thread_id());
        let completion = execute(m, SimulationWork::OrderedInputs(batch));
        set_sim_thread(sim);
        *LAST_DATE.lock().unwrap() = previous;
        world.complete_simulation(dispatch.token, completion);
        assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
        let lease = world.acquire().unwrap();
        let [unit] = lease.publication().map_units() else { panic!() };
        assert_eq!(unit.id.id, 2);
        assert_eq!(unit.sort_key.regiment_count, 16_385);
        let events = world.take_events();
        assert!(events.events().iter().any(|event| matches!(event, PublicationEvent::HoverResolved(h) if h.ticket == ticket && h.root == lease.root())));
        assert!(events.acknowledge());
    }

    #[test]
    fn synchronous_session_replies_pass_a_live_hover_on_the_main_thread() {
        use crate::drawing::{PACING, RANDOM_FORBIDDEN, SESSION_CALLBACK_FN, SESSION_UPDATE};
        use eu4_harmony_core_base::{set_sim_thread, sim_thread, thread_id, MAIN_THREAD};
        use std::cell::Cell;
        thread_local! {
            static ALLOWED: Cell<bool> = const { Cell::new(false) };
        }
        extern "C" fn update(_: usize) -> u8 {
            let m = Memory { base: 0 };
            ALLOWED.set(ready_for_untracked_session_post(&m));
            1
        }
        struct RestoreThreads {
            main: u32,
            sim: u32,
        }
        impl Drop for RestoreThreads {
            fn drop(&mut self) {
                PACING.set_on(false);
                set_sim_thread(self.sim);
                MAIN_THREAD.store(self.main, Ordering::Relaxed);
            }
        }
        let _guard = crate::drawing::panels::test_publication_lock();
        let world = &WORLD_EXECUTOR;
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let ExplicitAccess::Normal { lease: _lease, .. } = world.acquire_normal() else { panic!() };
        let ticket = submit_hover(world, ctx);
        let image = Image::new();
        image.u64(WORLD, 0).i32(RANDOM_FORBIDDEN, 1).function(SESSION_UPDATE.rva(), update as *const ());
        let session = Object::new(SESSION_CALLBACK_FN + 8);
        let _restore = RestoreThreads { main: MAIN_THREAD.swap(thread_id(), Ordering::Relaxed), sim: sim_thread() };
        set_sim_thread(u32::MAX);
        PACING.set_on(true);
        assert!(on_main() && drawing_on() && !on_sim());
        assert!(!ready_for_untracked_session_post(image.memory()));
        run_session_update(image.memory(), Session { session: session.at(), world: 0 });
        assert!(ALLOWED.get());
        assert!(!ready_for_untracked_session_post(image.memory()));
        assert_eq!(world.ticket_status(ticket).unwrap().delivery, TicketDelivery::Queued);
    }

    #[test]
    fn releasing_a_window_hold_does_not_require_a_readable_native_world() {
        let _guard = crate::drawing::panels::test_publication_lock();
        let world = &WORLD_EXECUTOR;
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let id = world.reserve_window_hold().unwrap();
        let payload = InputPayload::Pause(PauseInput::ReleaseWindowHold(id));
        let ticket = world.submit(OrderedInput::new(InputSerial::new(1), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap();
        dispatch_test_inputs(Image::new().memory(), |_| {});
        assert!(!world.has_window_hold(id));
        assert_eq!(world.ticket_status(ticket).unwrap().outcome, Some(TicketOutcome::Executed));
    }

    #[test]
    fn simulation_replies_precede_inputs_admitted_during_execution() {
        let _guard = crate::drawing::panels::test_publication_lock();
        let world = &WORLD_EXECUTOR;
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
        let submit = |serial| {
            let payload = InputPayload::Pause(PauseInput::SetPlayerPaused(true));
            world.submit(OrderedInput::new(InputSerial::new(serial), ctx.session, ctx.incarnation, ctx.viewer_serial, payload)).unwrap()
        };
        submit(1);
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        let next = submit(2);
        let allowed = ready_for_untracked_session_post(&Memory { base: 0 });
        world.complete_simulation(dispatch.token, SimulationCompletion { build: batch.build, ..Default::default() });
        assert!(!on_main());
        assert!(allowed);
        assert_eq!(world.ticket_status(next).unwrap().delivery, TicketDelivery::Queued);
    }

    #[test]
    fn transport_prompts_use_each_commands_reserved_slot_and_settle_once_without_posting() {
        let actor = Tag(0x0100_0001_0041_5246);
        let army = MapUnitId { kind: MapUnitKind::Army, id: 1 };
        let fleet = MapUnitId { kind: MapUnitKind::Navy, id: 2 };
        let destination = ProvinceId::new(183).unwrap();
        let world = Executor::new();
        let ctx = world.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
        let binding = world.next_binding_lifetime();
        let inputs = (1..=MAX_INPUT_BATCH_PREFIX)
            .map(|i| {
                let order = UnitMove::Direct { unit: army, shift: true, force_transport: true };
                let command = OrderedCommand::MoveUnits { actor, destination, order };
                OrderedInput::new(InputSerial::new(i as u64), ctx.session, ctx.incarnation, ctx.viewer_serial, InputPayload::Command { binding, command })
            })
            .collect();
        let tickets = world.submit_batch(inputs).unwrap();
        let dispatch = world.receive_simulation().unwrap();
        let SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
        let root = batch.root;
        let input_reports = batch
            .inputs
            .iter()
            .map(|item| {
                movement_prompt(
                    root,
                    item.ticket,
                    WritebackKind::AutoTransportPrompt {
                        ticket: item.ticket,
                        prompt: commands::movement::AutoTransportPrompt {
                            actor,
                            destination,
                            shift: true,
                            force: true,
                            armies: Box::new([army]),
                            candidate_fleets: Box::new([fleet]),
                        },
                    },
                )
            })
            .collect();
        world.complete_simulation(dispatch.token, SimulationCompletion { input_reports, build: batch.build, ..Default::default() });
        let events = world.take_events();
        assert_eq!(events.len(), tickets.len() * 2);
        for (pair, ticket) in events.events().chunks_exact(2).zip(tickets) {
            let PublicationEvent::Writeback(wb) = &pair[0] else { panic!() };
            assert_eq!(wb.root, Some(root));
            assert_eq!(wb.variable_bytes(), 2 * std::mem::size_of::<MapUnitId>());
            assert_eq!(
                wb.kind,
                WritebackKind::AutoTransportPrompt {
                    ticket,
                    prompt: AutoTransportPrompt { actor, destination, shift: true, force: true, armies: Box::new([army]), candidate_fleets: Box::new([fleet]) }
                }
            );
            let PublicationEvent::Receipt(receipt) = &pair[1] else { panic!() };
            assert_eq!(receipt.ticket, ticket);
            assert_eq!(
                receipt.transition,
                ReceiptTransition::Settled { outcome: TicketOutcome::Executed, postponed_count: 0, applied_revision: None, settled_speed: None }
            );
            assert!(!world.settle_posted_ticket(ticket, TicketOutcome::Executed, None));
        }
    }

    #[test]
    fn native_province_slots_include_the_last_one_based_id() {
        use eu4_harmony_core_native::objects::{campaign::globals, Map};
        use game::Province;
        let image = Image::new();
        let m = image.memory();
        // Only the last slot needs backing memory. Walk the real stride
        // without allocating a half-gigabyte map for this test.
        let last = Object::new(Province::SIZE).i32(Province::ID, 50_000);
        let first = last.at() - 50_000 * Province::SIZE;
        let end = last.at() + Province::SIZE;
        let map = Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, first as u64).u64(Map::PROVINCES + 8, end as u64);
        image.u64(globals::MAP, map.at() as u64);
        let world = Object::new(World::PROVINCES + 8).u64(World::PROVINCES, first as u64);
        let read = || game::province_array(m, World::from_addr(world.at()).unwrap());
        let mut slots = province_slots(read().unwrap());
        assert_eq!(slots.next().unwrap().0.get(), 1);
        let (id, p) = slots.next_back().unwrap();
        assert_eq!(id.get(), 50_000);
        assert_eq!(p.addr(), last.at());
        assert_eq!(p.id(m).unwrap(), 50_000);
        assert_eq!(slots.count(), 49_998);
        map.set(Map::PROVINCES + 8, &((end + Province::SIZE) as u64).to_le_bytes());
        assert!(read().is_err());
    }

    #[test]
    fn active_order_walks_late_slots_and_rejects_unreadable_entries() {
        let image = Image::new();
        let tag = Tag(0x0100_7ffe_0041_5246);
        let c = Object::new(Country::TAG + 8).u64(Country::TAG, tag.0);
        let count = game::MAX_COUNTRY_TAG_SLOTS;
        let list = Object::new(count * 8).u64((count - 1) * 8, c.at() as u64);
        let w = Object::new(World::COUNTRIES_COUNT + 8).u64(World::COUNTRIES, list.at() as u64).i32(World::COUNTRIES_COUNT, count as i32);
        let read = || active_countries(image.memory(), World::from_addr(w.at()).unwrap());
        assert_eq!(read().unwrap(), [tag]);
        list.set(8, &1u64.to_le_bytes());
        assert!(read().is_err());
    }

    #[test]
    fn relations_follow_the_viewer_even_for_subjects_and_in_observe_mode() {
        use game::Province;
        let image = Image::new();
        let m = image.memory();
        let fra = Tag(0x0100_0001_0041_5246);
        let hab = Tag(0x0100_0002_0042_4148);
        let france = Object::new(Country::OPINION_CACHE_END + 8).u64(Country::TAG, fra.0).vector(Country::OPINION_CACHE, &[45 << 32]);
        let austria = Object::new(Country::OPINION_CACHE_END + 8)
            .u64(Country::TAG, hab.0)
            .vector(Country::OPINION_CACHE, &[u64::from(-76i16 as u16) << 16])
            .points_to(Country::OWNED, Object::new(4).i32(0, 1))
            .i32(Country::OWNED_COUNT, 1);
        let countries = Object::new(24).u64(8, france.at() as u64).u64(16, austria.at() as u64);
        let world = Object::new(8);
        let ctx = game::World {
            world: World::from_addr(world.at()).unwrap(),
            date: 0,
            countries: game::CountryTable::from_addr(countries.at()).unwrap(),
            player: game::player::Player::Plays(hab),
        };
        let discovered = Object::new(4).u32(0, 1 << fra.index());
        let provinces = Object::new(2 * Province::SIZE)
            .u8(Province::SIZE + Province::FOGGED, Province::UNDISCOVERED_BIT)
            .i32(Province::SIZE + domain::DISCOVERY + domain::WORD_CAPACITY, 1)
            .i32(Province::SIZE + domain::DISCOVERY + domain::WORD_COUNT, 1)
            .i32(Province::SIZE + domain::DISCOVERY + domain::BIT_COUNT, 3)
            .u64(Province::SIZE + Province::DISCOVERED_BY, discovered.at() as u64);
        let array = game::ProvinceArray { first: provinces.at(), count: 2 };
        let entries = || relations(m, &ctx, &[fra, hab], array, fra).unwrap().entries;
        assert!(entries().is_empty());
        austria.set(Country::OVERLORD, &fra.0.to_le_bytes());
        assert!(entries().is_empty());
        let observe = |in_view| {
            let observe_mode = game::World { player: game::player::Player::Observes { own: Tag(0), in_view }, ..ctx };
            relations(m, &observe_mode, &[fra, hab], array, fra).unwrap().entries
        };
        assert!(observe(Some(hab)).is_empty());
        assert_eq!(observe(None)[0].relation_flags.bits(), RelationFlags::SUBJECT);
        assert_eq!(observe(Some(fra)).len(), 1);
        austria.set(Country::OWNED_COUNT, &0i32.to_le_bytes());
        assert!(observe(None).is_empty());
        austria.set(Country::OWNED_COUNT, &1i32.to_le_bytes());
        austria.set(Country::OVERLORD, &0u64.to_le_bytes());
        discovered.set(0, &(1u32 << hab.index()).to_le_bytes());
        assert_eq!(
            entries(),
            [CountryRelationEntry { other: hab, opinion_of_other: 45, other_opinion_of_target: -76, relation_flags: RelationFlags::default() }]
        );
    }

    #[test]
    fn time_step_and_spending_points_bind_the_fields_they_read() {
        use eu4_harmony_core_native::points::Place;
        let declared = super::super::tests::declared();
        let check = |rva, fields: &[usize]| {
            let point = declared.iter().find(|p| matches!(p.place, Place::Rva(at) if at == rva)).unwrap();
            assert_eq!(point.uses, fields, "missing field at {rva:#x}");
        };
        check(0x815306, &[super::super::IDLER_FRAME_INTERVAL]);
        check(0x814e40, &[IDLER_SELECTED_COUNTRY_PAGE]);
        check(0x5d9927, &[IDLER_COUNTRY_PAGE_VEC_BEGIN, IDLER_COUNTRY_PAGE_VEC_END]);
        check(0x8208e0, &[COUNTRY_PAGE_OPEN_SLOT]);
        check(0x5d988a, &[CMD_TAG]);
        check(0x5d98a7, &[CMD_PERMILLE, CMD_NAVAL_PERMILLE]);
    }

    #[test]
    fn clearing_player_pause_preserves_native_window_holds_until_resume_all() {
        use eu4_harmony_core_native::objects::InGameIdler;
        use std::sync::atomic::AtomicUsize;
        static TOGGLES: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn toggle(state: usize) -> usize {
            TOGGLES.fetch_add(1, Ordering::Relaxed);
            let flag = (state + PauseState::PLAYER_PAUSED) as *mut u8;
            unsafe {
                if *flag != 0 || toggle_window_bytes(state) != 0 {
                    *flag = 0;
                    *((state + WINDOWS_END) as *mut usize) = *(state as *const usize);
                } else {
                    *flag = 1;
                }
            }
            0
        }

        let image = Image::new();
        image.function(game::TOGGLE_PAUSE.rva(), toggle as *const ());
        let m = image.memory();
        let manager = Object::new(InGameIdler::PAUSE + 8).u64(0, m.at(MAP_MANAGER) as u64);
        let state =
            Object::new(PauseState::MANAGER + 8).vector(0, &[0x1234, 0x5678]).u8(PauseState::PLAYER_PAUSED, 1).u64(PauseState::MANAGER, manager.at() as u64);
        manager.set(InGameIdler::PAUSE, &state.at().to_le_bytes());
        let world = Object::new(World::MAP_MANAGER + 8).u64(World::MAP_MANAGER, manager.at() as u64);
        let countries = Object::new(8);
        let ctx = game::World {
            world: World::from_addr(world.at()).unwrap(),
            date: 0,
            countries: game::CountryTable::from_addr(countries.at()).unwrap(),
            player: game::player::Player::Plays(Tag(0x0100_0001_0041_5246)),
        };
        let holds = || [0, 8, 16].map(|offset| m.ptr(state.at() + offset).unwrap());
        let before = holds();
        assert!(before[0] < before[1]);
        apply_native_pause(m, &ctx, PauseInput::SetPlayerPaused(false)).unwrap();
        assert_eq!(m.u8(state.at() + PauseState::PLAYER_PAUSED).unwrap(), 0);
        assert_eq!(holds(), before);
        assert_eq!(TOGGLES.load(Ordering::Relaxed), 0);
        apply_native_pause(m, &ctx, PauseInput::SetPlayerPaused(true)).unwrap();
        assert_eq!(m.u8(state.at() + PauseState::PLAYER_PAUSED).unwrap(), 1);
        assert_eq!(holds(), before);
        apply_native_pause(m, &ctx, PauseInput::SetPlayerPaused(false)).unwrap();
        apply_native_pause(m, &ctx, PauseInput::ResumeAll).unwrap();
        assert_eq!(m.u8(state.at() + PauseState::PLAYER_PAUSED).unwrap(), 0);
        assert_eq!(holds()[0], holds()[1]);
        assert_eq!(TOGGLES.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn only_an_executed_answer_keeps_its_claim_until_removal() {
        use commands::{retire_event, EventClaim};
        let storage = Object::new(8);
        let world = World::from_addr(storage.at()).unwrap();
        let pending = QuestionId::new(83);
        let reserve = || EventClaim::reserve(world, pending);
        let track = || TrackedBusTicket { event_claim: Some(reserve().unwrap()), ..TrackedBusTicket::new(Ticket::new(1)) };
        for outcome in [TicketOutcome::Rejected, TicketOutcome::Discarded, TicketOutcome::Revoked] {
            let mut entry = track();
            entry.update(&mut Vec::new(), 1);
            assert!(reserve().is_none());
            entry.settle(outcome, None);
            assert!(reserve().is_some());
        }
        drop(track());
        let old = track();
        retire_event(world, pending);
        let current = track();
        old.settle(TicketOutcome::Revoked, None);
        assert!(reserve().is_none());
        current.settle(TicketOutcome::Executed, None);
        assert!(reserve().is_none());
        retire_event(world, pending);
        assert!(reserve().is_some());
    }

    #[test]
    fn clearing_tracked_tickets_releases_all_buckets() {
        let _guard = crate::drawing::panels::test_publication_lock();
        TRACKED_TICKETS.lock().unwrap().reserve(commands::MAX_TRACKED_TICKETS);
        assert!(TRACKED_TICKETS.lock().unwrap().capacity() > MAX_TASK_WRITEBACKS);
        assert!(collect_posted_ticket_updates(None).is_empty());
        assert_eq!(TRACKED_TICKETS.lock().unwrap().capacity(), 0);
        TRACKED_TICKETS.lock().unwrap().reserve(1);
        assert!(TRACKED_TICKETS.lock().unwrap().capacity() > 0);
        clear_tracked_tickets();
        assert_eq!(TRACKED_TICKETS.lock().unwrap().capacity(), 0);
    }

    #[cfg(feature = "dev")]
    #[test]
    fn reference_drain_reports_expense_observations_and_capture_peaks_reset_together() {
        let counts = economy::ExpenseHookCounts { observations: 1, ..Default::default() };
        assert!(should_log_summary(DeferredCleanup::Drain, false, counts));
        assert!(!should_log_summary(DeferredCleanup::Drain, false, Default::default()));
        assert!(should_log_summary(DeferredCleanup::Drain, true, Default::default()));
        assert!(should_log_summary(DeferredCleanup::Discard, false, Default::default()));
        assert!(!should_log_summary(DeferredCleanup::Keep, true, counts));
        let stats = CaptureStats::default();
        stats.record(Duration::from_micros(17), 80);
        stats.record(Duration::from_micros(3), 99);
        assert_eq!(stats.captures.load(Ordering::Relaxed), 2);
        assert_eq!(stats.capture_us.load(Ordering::Relaxed), 17);
        assert_eq!(stats.capture_bytes.load(Ordering::Relaxed), 99);
        stats.reset();
        assert_eq!(stats.captures.load(Ordering::Relaxed), 0);
        assert_eq!(stats.capture_us.load(Ordering::Relaxed), 0);
        assert_eq!(stats.capture_bytes.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn spending_uses_the_country_in_view_and_keeps_original_values_in_sequence() {
        let image = Image::new();
        let m = image.memory();
        let actor = Tag(0x0100_0001_0041_5246);
        let world = Object::new(World::IN_VIEW + 8).u64(World::PLAYER, 0x0107_0384_0030_304f).u64(World::IN_VIEW, actor.0);
        let cmd = Object::new(0x60).u64(CMD_TAG, 0x0100_0002_0042_4148).i32(CMD_PERMILLE, -5).i32(CMD_NAVAL_PERMILLE, 1042);
        arm_sink(None, 4);
        assert!(writeback(m, world.at(), cmd.at(), Spending::Colonial).is_none());
        cmd.set(CMD_TAG, &actor.0.to_le_bytes());
        for kind in [Spending::Colonial, Spending::RootOutCorruption, Spending::Missionary, Spending::LandNaval] {
            writeback(m, world.at(), cmd.at(), kind).unwrap();
        }
        for value in 0i32..32 {
            cmd.set(CMD_PERMILLE, &value.to_le_bytes());
            writeback(m, world.at(), cmd.at(), Spending::Colonial).unwrap();
        }
        let permille = Permille::new(-5);
        let expected = [
            EconomySliderWriteback::RootOutCorruption { actor, permille },
            EconomySliderWriteback::Missionary { actor, permille },
            EconomySliderWriteback::LandNaval { actor, land: permille, naval: Permille::new(1042) },
            EconomySliderWriteback::Colonial { actor, permille: Permille::new(31) },
        ];
        assert!(take_writebacks().into_iter().map(|w| w.kind).eq(expected.map(WritebackKind::EconomySliders)));
        assert!(take_writebacks().is_empty());
    }

    #[test]
    fn country_page_selection_checks_visibility_and_bounds_the_page_vector() {
        extern "C" fn open(_: usize) -> usize {
            1
        }
        let image = Image::new();
        let m = image.memory();
        let page = Object::new(8).points_to(0, Object::new(0x48).u64(COUNTRY_PAGE_OPEN_SLOT, open as *const () as usize as u64));
        let mut pages = vec![0; CountryPageIndex::COUNT + 1];
        pages[CountryPageIndex::COUNT] = page.at() as u64;
        let idler = Object::new(IDLER_COUNTRY_PAGE_VEC_END + 8).vector(IDLER_COUNTRY_PAGE_VEC_BEGIN, &pages);
        assert_eq!(sample_country_page_selection(m, 0), CountryPageSelection::CLOSED);
        assert_eq!(sample_country_page_selection(m, idler.at()), CountryPageSelection::CLOSED);
        pages[2] = page.at() as u64;
        let idler = Object::new(IDLER_COUNTRY_PAGE_VEC_END + 8).vector(IDLER_COUNTRY_PAGE_VEC_BEGIN, &pages);
        assert_eq!(sample_country_page_selection(m, idler.at()), CountryPageSelection::OPEN_ECONOMY);
        idler.set(IDLER_SELECTED_COUNTRY_PAGE, &(-1i32).to_le_bytes());
        assert_eq!(sample_country_page_selection(m, idler.at()), CountryPageSelection { any_country_page_open: true, selected_page: None });
    }
}
