//! Build owned domain values and evaluate each requested key once.
use super::*;
use eu4_harmony_core_world::economy::ReadMaintenance;
fn hover_result(value: scripted_gui::ScriptedHoverResult) -> Option<HoverRouteOutcome> {
    value.handled.then(|| HoverRouteOutcome::Resolved(HoverContent::with_flags(value.main, value.delayed, value.flags)))
}

pub(super) fn evaluate_hover_route(m: &Memory, ctx: &game::World, scope: &DemandScope, route: HoverRoute, hit: &HoverHitTarget) -> HoverRouteOutcome {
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

pub(super) fn sliders(m: &Memory, ctx: &game::World) -> Option<EconomySliders> {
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

pub(in crate::drawing) fn populate_build(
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
                Some(id) => ContentKey::from_bytes(native_commands::culture_bytes(m, id).ok_or_else(|| "unknown culture".to_string())?)?,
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
    let visibility = domain::visibility(m, p, actor)?;
    let displayable_siege = if visibility == ProvinceVisibility::Visible {
        let siege = p.active_siege(m)?;
        SiegeIdentity::from_native(siege).filter(|_| domain::units::CAN_DISPLAY.call(m, [siege]).is_ok_and(|v| v as u8 != 0))
    } else {
        None
    };
    Ok(ProvinceSummary {
        id,
        owner,
        controller,
        base_tax_milli: dev.tax,
        base_production_milli: dev.production,
        base_manpower_milli: dev.manpower,
        culture: cultures.key(m, p)?,
        state_flags: game::domain::province_state_flags(m, p, actor, capital, occupied)?,
        visibility,
        displayable_siege,
    })
}

pub(super) fn relations(m: &Memory, ctx: &game::World, active: &[Tag], provinces: game::ProvinceArray, target: Tag) -> game::GResult<TargetRelationsSnapshot> {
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

const HAS_PLAYER: usize = 0x7484;
fn known_to_viewer(m: &Memory, viewer: Option<Country>, tag: Tag, capital: Option<game::Province>) -> game::GResult<bool> {
    let Some(viewer) = viewer.filter(|_| tag.normal()) else { return Ok(false) };
    if let Some(record) = viewer.relations().get(m, tag.index() as usize, 32768)? {
        if let Some(d) = record.diplomacy(m)? {
            let other = record.other(m)?.index();
            let base = m.ptr(d.addr() + 0x38)?;
            if other >= 0 && base != 0 && m.i32(base + other as usize * 24 + 0x14)? > 0 {
                return Ok(true);
            }
        }
    }
    match capital {
        Some(p) => domain::discovered(m, p, viewer.tag(m)?),
        None => Ok(false),
    }
}
pub(super) const IS_INTERESTING_COUNTRY: GameFunction<2> = GameFunction::at(0x84c080);
pub(super) const INTEREST: usize = 0x70;
pub(super) const WORLD_GREAT_POWERS: usize = 0x1e58;
pub(super) const GREAT_POWERS_BEGIN: usize = 0x28;
pub(super) const GREAT_POWERS_END: usize = 0x30;
const GREAT_POWER_ENTRY_SIZE: usize = 0x0c;

fn great_power_indices(m: &Memory, world: World) -> game::GResult<Vec<i16>> {
    let table = m.ptr(world.addr() + WORLD_GREAT_POWERS)?;
    if table == 0 {
        return Ok(Vec::new());
    }
    let begin = m.ptr(table + GREAT_POWERS_BEGIN)?;
    let end = m.ptr(table + GREAT_POWERS_END)?;
    if begin == 0 || end <= begin {
        return Ok(Vec::new());
    }
    let count = ((end - begin) / GREAT_POWER_ENTRY_SIZE).min(256);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        out.push((m.u64(begin + i * GREAT_POWER_ENTRY_SIZE)? >> 32) as i16);
    }
    Ok(out)
}

fn country_summary(m: &Memory, ctx: &game::World, tag: Tag, has_player: bool, viewer: Option<Country>, great_powers: &[i16]) -> game::GResult<CountrySummary> {
    let c = game::country(m, ctx, tag)?;
    let capital = c.capital(m)?;
    let interesting_to_viewer = if let Some(viewer) = viewer {
        let interest = m.ptr(viewer.addr() + INTEREST)?;
        interest != 0 && IS_INTERESTING_COUNTRY.call(m, [interest, tag.0 as usize])? as u8 != 0
    } else {
        false
    };
    Ok(CountrySummary {
        interesting_to_viewer,
        known_to_viewer: !has_player || known_to_viewer(m, viewer, tag, capital)?,
        great_power: great_powers.contains(&tag.index()),
        capital_position: if has_player { None } else { capital.map(|p| domain::dialogs::finder::position(m, ctx, p)).transpose()?.flatten() },
        tag,
        overlord: Some(c.overlord(m)?).filter(|t| t.valid()),
        capital: capital.map(|p| p.id(m)).transpose()?.and_then(|id| u32::try_from(id).ok()).and_then(ProvinceId::new),
        owned_provinces: c.owned_count(m)?.max(0) as u32,
        prestige_milli: c.prestige(m)?,
        treasury_milli: i64::from(c.treasury(m)?),
        adm_power: c.power(m)?,
        dip_power: c.power_dip(m)?,
        mil_power: c.power_mil(m)?,
        war_taxes_raised: c.war_taxes(m)?,
    })
}

pub(super) fn active_countries(m: &Memory, world: World) -> game::GResult<Vec<Tag>> {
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

pub(super) fn province_slots(provinces: game::ProvinceArray) -> impl DoubleEndedIterator<Item = (ProvinceId, game::Province)> {
    (1..provinces.count).filter_map(move |index| Some((ProvinceId::new(index as u32)?, provinces.get(index)?)))
}

pub(super) struct FormattedDate {
    pub(super) root: PublicationRoot,
    pub(super) date: SessionDate,
    pub(super) text: GameText,
}
pub(super) static LAST_DATE: Mutex<Option<FormattedDate>> = Mutex::new(None);

fn formatted_date(root: PublicationRoot, date: SessionDate, format: impl FnOnce() -> game::GResult<GameText>) -> game::GResult<GameText> {
    if let Some(previous) = LAST_DATE.lock().unwrap().as_ref().filter(|v| v.root.same_context(&root) && v.date == date) {
        return Ok(previous.text.clone());
    }
    let text = format()?;
    *LAST_DATE.lock().unwrap() = Some(FormattedDate { root, date, text: text.clone() });
    Ok(text)
}

pub(super) const DELAY: GameFunction<2> = GameFunction::at(0x834060);
pub(super) const RESUME_LIMIT: usize = 0x233fc38;
pub(super) const FASTER_LIMIT: usize = 0x233fbfc;
pub(super) const SPEED_POLICY: GameFunction<1> = GameFunction::at(0x76ecd0);
pub(super) const ACHIEVEMENTS_CHECK: GameFunction<1> = GameFunction::at(0x1435160);
pub(super) const USE_POLICY: usize = 0x47c;

pub(super) const TUTORIAL: usize = 0x1440;
pub(super) const CHAPTER: usize = 0x60;
pub(super) const CHAPTERS: usize = 0x30;
pub(super) const CHAPTER_UNLOCK: usize = 0xf8;

pub(super) fn can_unpause(m: &Memory, world: World) -> eu4_harmony_core_base::Result<bool> {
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

pub(super) fn can_change_speed(m: &Memory, world: World, session: Session) -> eu4_harmony_core_base::Result<bool> {
    Ok(session.world == world.addr() && (m.u8(session.session + USE_POLICY)? == 0 || SPEED_POLICY.call(m, [world.addr()])? as u8 != 0))
}

// Single-player sessions request the world policy through virtual slot +0x400.
// Both peer delay checks use the same world revision as the speed frame.
pub(super) fn speed_permissions(m: &Memory, world: World, session: Option<Session>) -> eu4_harmony_core_base::Result<SpeedPermissions> {
    let delayed = |limit: usize| -> eu4_harmony_core_base::Result<bool> { Ok(DELAY.call(m, [m.u32(m.at(limit))? as usize, 0])? as u8 != 0) };
    let unpause_allowed = can_unpause(m, world).unwrap_or(false);
    let achievements_enabled = m.u8(m.at(ACHIEVEMENTS_CHECK.rva())).is_ok_and(|b| b != 0) && ACHIEVEMENTS_CHECK.call(m, [0]).is_ok_and(|v| v as u8 != 0);
    let Some(session) = session else {
        return Ok(SpeedPermissions { unpause_allowed, achievements_enabled, ..Default::default() });
    };
    Ok(SpeedPermissions {
        unpause_allowed,
        can_change: can_change_speed(m, world, session)?,
        resume_blocked: delayed(RESUME_LIMIT)?,
        faster_blocked: delayed(FASTER_LIMIT)?,
        achievements_enabled,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct NativeTime {
    pub(super) speed: GameSpeedStep,
    pub(super) pause: PauseSnapshot,
    pub(super) permissions: SpeedPermissions,
}

pub(super) static LAST_NATIVE_TIME: Mutex<Option<(PublicationRoot, NativeTime)>> = Mutex::new(None);

pub(super) fn native_time(m: &Memory, ctx: &game::World, session: Option<Session>) -> game::GResult<NativeTime> {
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

pub(super) fn native_time_changed(m: &Memory, root: PublicationRoot) -> bool {
    let previous = *LAST_NATIVE_TIME.lock().unwrap();
    let Some((_, time)) = previous.filter(|(old, _)| old.same_context(&root)) else { return false };
    game::world_context_any(m).and_then(|ctx| native_time(m, &ctx, current_sp_session())).is_ok_and(|current| current != time)
}

const DEFAULT_FIRST_PLACE_DT: f32 = 1.0 / 60.0;

#[derive(Default)]
struct PlaceClock(Option<(PublicationRoot, Instant)>);

impl PlaceClock {
    fn step(&mut self, root: PublicationRoot, now: Instant) -> f32 {
        let previous = self.0.replace((root, now));
        previous
            .filter(|(old, _)| old.session == root.session && old.incarnation == root.incarnation)
            .map_or(DEFAULT_FIRST_PLACE_DT, |(_, last)| now.saturating_duration_since(last).as_secs_f32().clamp(0.001, 0.1))
    }
}

static PLACE_CLOCK: Mutex<PlaceClock> = Mutex::new(PlaceClock(None));

#[test]
fn places_advance_across_captures_of_the_same_world_incarnation() {
    let mut clock = PlaceClock::default();
    let start = Instant::now();
    let mut root = PublicationRoot {
        session: SessionId::FIRST,
        incarnation: WorldIncarnation::new(1),
        viewer: Viewer::Player(Tag(1)),
        viewer_serial: ViewerSerial::new(1),
        revision: Revision::new(1),
    };
    assert_eq!(clock.step(root, start), DEFAULT_FIRST_PLACE_DT);
    root.revision = root.revision.next();
    let time = |ms| start + Duration::from_millis(ms);
    assert_eq!(clock.step(root, time(25)), 0.025);
    assert_eq!(clock.step(root, time(525)), 0.1);
    assert_eq!(clock.step(root, time(525)), 0.001);
    root.viewer_serial = ViewerSerial::new(2);
    assert_eq!(clock.step(root, time(550)), 0.025);
    root.incarnation = WorldIncarnation::new(2);
    assert_eq!(clock.step(root, time(575)), DEFAULT_FIRST_PLACE_DT);
}

pub(super) fn populate_publication(
    m: &Memory,
    ctx: &game::World,
    session: Option<Session>,
    builder: &mut PublicationBuilder<'_>,
    queries: &[DemandKey],
    places: &mut crate::drawing::scene::PlacePass,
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
    let tags = game::countries(m, ctx).map_err(|_| DemandWriteError::WorldRead)?;
    let outliner = viewer.acting_country().and_then(|actor| {
        domain::outliner::evaluate(m, ctx, actor, &crate::drawing::alerts::disabled())
            .map(Box::new)
            .map_err(|e| log_once!("drawing: outliner publication unavailable: {e:?}"))
            .ok()
    });
    builder.set_panels(crate::drawing::alerts::evaluate(m, ctx.world, viewer.acting_country().is_some()), outliner)?;
    // In observe mode the sender still supplies the top bar when no country is in view.
    let displayed = match viewer.acting_country() {
        Some(_) => game::viewer_country(m, ctx).map_err(|_| DemandWriteError::WorldRead)?,
        None => game::viewer_country(m, ctx).ok().flatten(),
    };
    let ai_preferences = if let Some(actor) = displayed.filter(|_| viewer.acting_country().is_some()) {
        let prefs = m.ptr(actor.addr() + 0x2458).map_err(|_| DemandWriteError::WorldRead)?;
        (prefs != 0).then(|| m.bytes(prefs + 0x10, 0x44).ok()?.try_into().ok()).flatten()
    } else {
        None
    };
    let idler = game::map_manager(m, ctx).map_err(|_| DemandWriteError::WorldRead)?;
    let flags = crate::drawing::flags::Snapshot::publish(m, idler).map_err(|e| {
        log_once!("drawing: could not publish country flags: {e}");
        DemandWriteError::WorldRead
    })?;
    let dt = session.filter(|_| units::simulating()).map(|_| PLACE_CLOCK.lock().unwrap().step(builder.root(), Instant::now()));
    let map = units::capture_map(m, ctx, builder.root(), dt).map_err(|e| {
        log_once!("drawing: could not publish map units: {e:?}");
        DemandWriteError::WorldRead
    })?;
    places.dt = dt;
    places.stepped = map.stepped;
    places.settling |= map.settling;
    builder.set_visuals(flags, map.arrows)?;
    let has_player = m.u8(ctx.world.addr() + HAS_PLAYER).map_err(|_| DemandWriteError::WorldRead)? != 0;
    builder.set_player(PublishedPlayerState {
        has_player,
        ironman: ctx.world.ironman(m).map_err(|_| DemandWriteError::WorldRead)?,
        observer_runs_time: ctx.world.observer_runs_time(m).map_err(|_| DemandWriteError::WorldRead)?,
        ai_preferences,
        map_units: map.units,
        session_sender: viewer.sender_tag(),
        actor_country: viewer.acting_country(),
        topbar: displayed.map(|country| domain::topbar(m, ctx, country, &tags)).transpose().map_err(|_| DemandWriteError::WorldRead)?,
        country_tabs: displayed
            .filter(|_| viewer.acting_country().is_some())
            .map(|c| domain::foreign::tabs(m, c))
            .transpose()
            .map_err(|_| DemandWriteError::WorldRead)?,
        economy_sliders: sliders(m, ctx).unwrap_or_default(),
    })?;
    let active_order = active_countries(m, ctx.world).map_err(|_| DemandWriteError::WorldRead)?;
    let great_powers = great_power_indices(m, ctx.world).map_err(|_| DemandWriteError::WorldRead)?;
    let mut failed = false;
    let summaries = tags.iter().copied().map_while(|tag| {
        country_summary(m, ctx, tag, has_player, displayed.filter(|_| viewer.seen_as().normal()), &great_powers).map_err(|_| failed = true).ok()
    });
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
    builder.bind_provinces(provinces.first, provinces.count);
    // Resolve ownership once from the same publication as the border colors.
    let mut cores = Vec::new();
    for tag in tags {
        let country = game::country(m, ctx, tag).map_err(|_| DemandWriteError::WorldRead)?;
        domain::dialogs::country_cores(m, country, &mut cores).map_err(|_| DemandWriteError::WorldRead)?;
        builder.shield_cores(tag, cores.iter().copied())?;
    }
    use eu4_harmony_core_native::{
        containers,
        objects::world::trade_nodes::{NODES, NODE_COUNT},
    };
    let nodes = m.ptr(ctx.world.addr() + NODES).map_err(|_| DemandWriteError::WorldRead)?;
    let count = m.i32(ctx.world.addr() + NODE_COUNT).and_then(|n| containers::bounded(n, 16384)).map_err(|_| DemandWriteError::WorldRead)?;
    builder.bind_trade_nodes(nodes, count);
    for key in queries {
        use ResolvedDemand::Unavailable;
        let failed = |e| {
            log_once!("publication: demand {:?} failed: {e:?}", key.operation);
            Unavailable(DemandUnavailable::EvaluationFailed)
        };
        let resolved = match &key.operation {
            PureOperation::Development(q) => domain::development::evaluate(m, ctx, q).map(|s| ResolvedDemand::Development(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Governance(q) => domain::governance::evaluate(m, ctx, q).map(|s| ResolvedDemand::Governance(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Foreign(q) => domain::foreign::evaluate(m, ctx, q).map(|s| ResolvedDemand::Foreign(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Internal(q) => domain::internal::evaluate(m, ctx, q).map(|s| ResolvedDemand::Internal(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Mechanic(q) => domain::mechanics::evaluate(m, ctx, q).map(|s| ResolvedDemand::Mechanic(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Provinces(q) => domain::provinces::evaluate(m, ctx, q).map(|s| ResolvedDemand::Provinces(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Units(q) => domain::units::evaluate(m, ctx, q).map(|s| ResolvedDemand::Units(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Builders(q) => domain::builders::evaluate(m, ctx, q).map(|s| ResolvedDemand::Builders(Box::new(s))).unwrap_or_else(failed),
            PureOperation::Dialogs(q) => domain::dialogs::evaluate(m, ctx, q).map(|s| ResolvedDemand::Dialogs(Box::new(s))).unwrap_or_else(failed),
            PureOperation::CustomGuiWindow { spec } => match key.scope {
                DemandScope::HostWindow { scope, .. } => {
                    scripted_gui::evaluate_window_tree(m, scope, spec).map(ResolvedDemand::CustomGuiWindow).unwrap_or_else(failed)
                }
                _ => Unavailable(DemandUnavailable::MissingTarget),
            },
            PureOperation::PureHover { route, hit, .. } => ResolvedDemand::PureHover(evaluate_hover_route(m, ctx, &key.scope, *route, hit)),
            PureOperation::Relations { target } if target.normal() && active_order.contains(target) => {
                relations(m, ctx, &active_order, provinces, *target).map(ResolvedDemand::Relations).unwrap_or_else(failed)
            }
            PureOperation::Relations { .. } => Unavailable(DemandUnavailable::MissingTarget),
            PureOperation::Rule { .. } => Unavailable(DemandUnavailable::MissingDefinition),
        };
        builder.capture_demand(key, resolved)?;
    }
    if on_sim() {
        crate::drawing::gui_queue::events::capture_destinations(m, ctx, builder);
    }
    *LAST_NATIVE_TIME.lock().unwrap() = Some((builder.root(), time));
    Ok(())
}
