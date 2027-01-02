use super::flagship::OrderExt;
use super::*;
use crate::{
    domain::{dialogs::hover::topbar::with_tooltip_aggregate, internal::missionaries},
    economy::{localized, Value},
};
use eu4_harmony_core_native::objects::{campaign::classes, Culture, RebelFaction};
use std::ffi::CString;

use crate::domain::provinces::DEVELOP;
static CORE: CheckedCall<6> = CheckedCall::direct(0x11c84d7, "e8 54 a4 1b ff", "Coring eligibility");
static RAISE: CheckedCall<3> = CheckedCall::direct(0x11c8952, "e8 69 38 21 ff", "Raise autonomy");
static LOWER: CheckedCall<3> = CheckedCall::direct(0x11c89a6, "e8 55 40 21 ff", "Lower autonomy");
static EXPLOIT: CheckedCall<4> = CheckedCall::direct(0x11e6795, "e8 b6 0b 22 ff", "Exploit development");
static CONVERT: CheckedCall<3> = CheckedCall::direct(0x11c8ac1, "e8 7a 2f 1c ff", "Culture conversion eligibility");
static TARGETS: CheckedCall<3> = CheckedCall::direct(0x11fb8a9, "e8 02 92 81 ff", "Province conversion targets");
static PRICE: CheckedCall<5> = CheckedCall::direct(0x11c8af7, "e8 64 c3 84 ff", "Culture conversion cost");
static RECRUIT: CheckedCall<10> = CheckedCall::direct(0x11c1e28, "e8 43 47 18 ff", "Regular unit recruitment");
static RECRUIT_PLACE: CheckedCall<2> = CheckedCall::direct(0x122c0b2, "e8 99 3d 7f ff", "Province place eligibility for regular recruitment");
static QUEUED_RECRUITMENT: CheckedCall<1> = CheckedCall::direct(0x833878, "e8 d3 7f 1e 00", "Province already has queued land or naval recruitment");
static UNREST: CheckedCall<3> = CheckedCall::direct(0x6de680, "e8 9b 8c 32 00", "Displayed unrest");
static TAX: CheckedCall<7> = CheckedCall::direct(0x40620e, "e8 6d a2 60 00", "Province tax for exploitation");
static SAILORS: CheckedCall<6> = CheckedCall::direct(0x4065b7, "e8 14 61 60 00", "Province sailors for exploitation");
static MANPOWER: CheckedCall<7> = CheckedCall::direct(0x40690e, "e8 2d 4e 60 00", "Province manpower for exploitation");
static CULTURE_HELP: CheckedCall<3> = CheckedCall::direct(0x11fc785, "e8 c6 1a 7e ff", "Province culture acceptance tooltip");
static COLORED_UNREST: CheckedCall<2> = CheckedCall::direct(0x121b2e6, "e8 a5 36 81 ff", "Colored province unrest text");
static ACCEPTS_CULTURE: CheckedCall<2> = CheckedCall::direct(0x11fcb6a, "e8 71 f8 0f ff", "Country accepts culture");
static EFFECTIVE_CULTURE_GROUP: CheckedCall<1> = CheckedCall::direct(0x11fcbc5, "e8 46 fc 0f ff", "Country effective culture group");
static CULTURE_STATUS: CheckedCall<3> = CheckedCall::direct(0x11fce83, "e8 08 35 08 ff", "Province culture acceptance status");
static CULTURE_STATUS_FRAME: CheckedCall<1> = CheckedCall::direct(0x11fceb3, "e8 68 35 08 ff", "Culture acceptance icon frame");
static LOOKUP_REBEL_FACTION: CheckedCall<1> = CheckedCall::direct(0x121b092, "e8 99 46 2b 00", "Lookup rebel faction by identifier");
static REBEL_TYPE_NAME: CheckedCall<2> = CheckedCall::direct(0x121b0e1, "e8 6a 60 87 ff", "Localized rebel faction type name");
static CULTURE_CONSTRUCTION: CheckedCall<1> = CheckedCall::direct(0x11fc93d, "e8 2e f0 81 ff", "Active culture conversion on province");
const CULTURE_PROGRESS: usize = 0xb8;
const CULTURE_DISPLAY_NAME: usize = 0x68;
const PROVINCE_REBEL_ID: usize = 0x81c;
const TAX_MONTHS: usize = 0x406213;
const SAILOR_MONTHS: usize = 0x4065bc;
const MANPOWER_MONTHS: usize = 0x406917;
pub(super) fn points() -> Vec<Point> {
    vec![
        CORE.point(),
        RAISE.point(),
        LOWER.point(),
        EXPLOIT.point(),
        TAX.point(),
        SAILORS.point(),
        MANPOWER.point(),
        Point::keep(TAX_MONTHS, "48 63 0d 0a 7a f3 01", "Exploit tax months"),
        Point::keep(SAILOR_MONTHS, "48 63 1d 59 76 f3 01", "Exploit sailor months"),
        Point::keep(MANPOWER_MONTHS, "48 63 05 02 73 f3 01", "Exploit manpower months"),
        CONVERT.point(),
        PRICE.point(),
        TARGETS.point(),
        RECRUIT.point(),
        RECRUIT_PLACE.point(),
        QUEUED_RECRUITMENT.point(),
        UNREST.point(),
        CULTURE_HELP.point(),
        COLORED_UNREST.point(),
        ACCEPTS_CULTURE.point(),
        EFFECTIVE_CULTURE_GROUP.point(),
        CULTURE_STATUS.point(),
        CULTURE_STATUS_FRAME.point(),
        LOOKUP_REBEL_FACTION.point(),
        REBEL_TYPE_NAME.point(),
        CULTURE_CONSTRUCTION.point(),
        Point::keep(0x11fd0e5, "4c 8b 81 b8 00 00 00", "Culture conversion progress").uses(&[CULTURE_PROGRESS]),
        Point::keep(0x121ac64, "48 83 ef 80", "Rebel faction display name on autonomy tooltip"),
        Point::keep(0x11fb594, "48 8d 78 68", "Culture localized display name").uses(&[CULTURE_DISPLAY_NAME]),
        Point::keep(0x9de29c, "49 8b 95 40 04 00 00 48 3b 91 28 12 00 00", "Province culture and country primary culture")
            .uses(&[Province::CULTURE, Country::PRIMARY_CULTURE]),
        Point::keep(0x11fcba4, "4c 8b b9 88 00 00 00", "Culture group pointer").uses(&[Culture::GROUP]),
        Point::keep(0x121b07a, "49 8b 9b 38 01 00 00", "Province active rebel faction").uses(&[Province::REBEL_FACTION]),
        Point::keep(0x121b08b, "49 8d 8b 1c 08 00 00", "Province fallback rebel faction identifier").uses(&[PROVINCE_REBEL_ID]),
        Point::keep(0x121b0dd, "48 8b 49 20", "Rebel faction type definition").uses(&[RebelFaction::TYPE]),
        Point::keep(0x1214ff7, "8b 99 48 0e 00 00", "Country overextension on core builder").uses(&[Country::OVEREXTENSION]),
        Point::keep(0x6de66a, "41 8b 80 e4 2d 00 00", "Province unrest before modifiers").uses(&[Province::BASE_UNREST]),
        Point::keep(0x9d7ffc, "41 8b 9f 28 04 00 00", "Province local autonomy").uses(&[Province::LOCAL_AUTONOMY]),
        Point::keep(0x6de959, "41 8b 88 f0 2d 00 00", "Province autonomy floor").uses(&[Province::AUTONOMY_FLOOR]),
        Point::keep(0x6de967, "41 8b 80 f4 2d 00 00", "Province autonomy ceiling").uses(&[Province::AUTONOMY_CEILING]),
    ]
}
pub(super) fn selected(m: &Memory, c: Country, kind: u8) -> GResult<Option<eu4_harmony_core_native::objects::UnitType>> {
    if kind >= 7 {
        return Ok(None);
    }
    let Some(unit) = c.unit_types().get(m, kind as usize)? else { return Ok(None) };
    Ok((m.ptr(unit.addr())? == m.at(classes::UNIT_TYPE) && unit.kind(m)? == i32::from(kind)).then_some(unit))
}
pub(super) fn selection(m: &Memory, query: Query, key: String) -> GResult<Selection> {
    let lookup = CString::new(key.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Selection { query, key: text(key)?, name: text(game_string::localized(m, lookup.as_ptr() as usize)?)? })
}

fn culture(m: &Memory, target: Culture) -> GResult<GameText> {
    text(commands::culture_bytes(m, crate::domain::CultureId(target.token(m)?)).ok_or_else(|| "missing culture name".to_string())?)
}
fn culture_display_name(m: &Memory, target: Culture) -> GResult<Vec<u8>> {
    let display = game_string::read(m, target.addr() + CULTURE_DISPLAY_NAME)?;
    if !display.is_empty() {
        return Ok(display);
    }
    let key = culture(m, target)?;
    let lookup = CString::new(key.as_bytes()).map_err(|e| e.to_string())?;
    Ok(game_string::localized(m, lookup.as_ptr() as usize)?)
}
fn colored_culture_name(m: &Memory, c: Country, current: Culture) -> GResult<GameText> {
    let primary = c.primary_culture(m)?;
    let current_group = current.group(m)?;
    let accepted = ACCEPTS_CULTURE.target().call(m, [c.addr(), current.addr()])? as u8 != 0
        || EFFECTIVE_CULTURE_GROUP.target().call(m, [c.addr()])? == current_group
        || primary == Some(current);
    let color: &[u8] = if accepted {
        b"\xa7G"
    } else if primary.map(|p| p.group(m)).transpose()? == Some(current_group) {
        b"\xa7Y"
    } else {
        b"\xa7R"
    };
    let display = culture_display_name(m, current)?;
    text([color, display.as_slice(), b"\xa7!"].concat())
}
fn culture_row_info(m: &Memory, c: Country, actor: Tag, p: Province, current: Culture) -> GResult<(Option<i32>, GameText, GameText)> {
    let status = CULTURE_STATUS.target().call(m, [current.addr(), c.addr(), 0])? as i32;
    let frame = (status != 1).then(|| CULTURE_STATUS_FRAME.target().call(m, [status as usize]).map(|f| f as i32)).transpose()?;
    let (main, delayed) = with_tooltip_aggregate(m, |out| CULTURE_HELP.target().call(m, [p.addr(), actor.0 as usize, out]).map(|_| ()))?;
    Ok((frame, text(main)?, text(delayed)?))
}
fn rebel_faction(m: &Memory, p: Province) -> GResult<Option<RebelFaction>> {
    let mut ptr = m.ptr(p.addr() + Province::REBEL_FACTION)?;
    if ptr == 0 {
        ptr = LOOKUP_REBEL_FACTION.target().call(m, [p.addr() + PROVINCE_REBEL_ID])?;
    }
    Ok(RebelFaction::from_addr(ptr))
}
fn rebel_type_name(m: &Memory, faction: RebelFaction) -> GResult<GameText> {
    let Some(kind) = faction.r#type(m)? else { return Ok(GameText::empty()) };
    text(game_string::written(m, |out| REBEL_TYPE_NAME.target().call(m, [kind.addr(), out]))?.1)
}
fn culture_progress(m: &Memory, p: Province) -> GResult<Option<i32>> {
    let at = CULTURE_CONSTRUCTION.target().call(m, [p.addr()])?;
    if at == 0 {
        return Ok(None);
    }
    let mut raw = 0i32;
    let returned = m.call(m.vslot(at, CULTURE_PROGRESS)?, &[at, output(&mut raw)])?;
    let thousandths = if returned == 0 { 0 } else { m.i32(returned)? };
    Ok(Some(((i64::from(thousandths) * 100_000 / 1000) / 1000) as i32))
}
fn core_progress(m: &Memory, p: Province, actor: Tag) -> GResult<Option<(bool, i32)>> {
    for job in p.constructions().read(m, 4096)? {
        if job.kind(m)? == 0x2dfd {
            let ours = job.country(m)? == actor;
            let pct = (job.progress(m)? / 10).clamp(0, 100);
            return Ok(Some((ours, pct)));
        }
    }
    Ok(None)
}
fn page_title(m: &Memory, ctx: &World, c: Country, actor: Tag, q: Query) -> GResult<GameText> {
    let key = match q {
        Query::Tab(Tab::Cores) => c"CV_BUILD_CORE",
        Query::Tab(Tab::Missionaries) | Query::MissionariesWithSubjects => c"CONFIRMMISSIONTITLE",
        Query::Tab(Tab::Autonomy) => c"local_autonomy",
        Query::Tab(Tab::Development) | Query::DevelopmentWithSubjects => c"DEVELOP_PROVINCE",
        Query::Tab(Tab::Exploit) => c"EXPLOIT_PROVINCE",
        Query::Tab(Tab::Culture) => {
            if let Some(primary) = c.primary_culture(m)? {
                let display = culture_display_name(m, primary)?;
                return localized(m, c"CHANGE_CULTURE_TO", [(c"CULTURE", Value::Text(&display))]);
            }
            c"CHANGE_CULTURE"
        }
        Query::Culture(token) => {
            let mut found = c.primary_culture(m)?.filter(|p| p.token(m).ok() == Some(token));
            if found.is_none() {
                'search: for p in crate::provinces_owned_by(m, ctx.world, actor)? {
                    for candidate in targets(m, actor, p)? {
                        if candidate.token(m)? == token {
                            found = Some(candidate);
                            break 'search;
                        }
                    }
                }
            }
            if let Some(target) = found {
                let display = culture_display_name(m, target)?;
                return localized(m, c"CHANGE_CULTURE_TO", [(c"CULTURE", Value::Text(&display))]);
            }
            c"CHANGE_CULTURE"
        }
        _ => return Ok(GameText::empty()),
    };
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
// The native list excludes the current culture and includes alternatives
// specific to this province. Do not infer them from a country-wide list.
fn targets(m: &Memory, actor: Tag, p: Province) -> GResult<Vec<Culture>> {
    use eu4_harmony_core_native::{containers, game_heap};
    let mut vector = [0usize; 3];
    let result = (|| -> GResult<_> {
        TARGETS.target().call(m, [p.addr(), actor.0 as usize, vector.as_mut_ptr() as usize])?;
        let n = containers::span(vector[0], vector[1], 8, 4096)?;
        let mut cultures = Vec::new();
        for i in 0..n {
            if let Some(t) = Culture::from_addr(m.ptr(vector[0] + i * 8)?) {
                if m.call(m.vslot(t.addr(), Province::VALID)?, &[t.addr()])? as u8 != 0 {
                    cultures.push(t)
                }
            }
        }
        Ok(cultures)
    })();
    game_heap::free_vector(m, vector)?;
    result
}
fn culture_menu(m: &Memory, ctx: &World, actor: Tag) -> GResult<Snapshot> {
    let mut choices = std::collections::BTreeMap::new();
    for p in crate::provinces_owned_by(m, ctx.world, actor)? {
        for target in targets(m, actor, p)? {
            let id = target.token(m)?;
            if let std::collections::btree_map::Entry::Vacant(e) = choices.entry(id) {
                let key = culture(m, target)?;
                let name = String::from_utf8(key.as_bytes().to_vec()).map_err(|e| e.to_string())?;
                e.insert(selection(m, Query::Culture(id), name)?);
            }
        }
    }
    Ok(Snapshot::Menu(choices.into_values().collect()))
}
fn output(value: &mut i32) -> usize {
    std::ptr::from_mut(value) as usize
}

// The three descriptions use annual output times a configured number
// of months. Preserve both truncations in the game's calculation.
fn exploit_gain(m: &Memory, p: usize, skill: u8) -> GResult<i32> {
    let mut annual = 0;
    let mut first = 0;
    let mut second = 0;
    let mut third = 0;
    let site = match skill {
        0 => {
            first = m.i32(p + Province::LOCAL_AUTONOMY)?.max(m.i32(p + Province::AUTONOMY_FLOOR)?).min(m.i32(p + Province::AUTONOMY_CEILING)?);
            TAX.target().call(m, [p, output(&mut annual), output(&mut first), 0, 0, output(&mut second), output(&mut third)])?;
            TAX_MONTHS
        }
        1 => {
            SAILORS.target().call(m, [p, output(&mut annual), 0, 0, output(&mut first), output(&mut second)])?;
            SAILOR_MONTHS
        }
        2 => {
            MANPOWER.target().call(m, [p, output(&mut annual), 0, output(&mut first), output(&mut second), output(&mut third), 0])?;
            MANPOWER_MONTHS
        }
        _ => return Err("invalid exploit selection".to_string().into()),
    };
    let end = m.at(site) + 7;
    let months = m.i32(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    Ok(((i64::from(months) * i64::from(annual) / 1000) as i32) / 12)
}

pub(super) fn choice(m: &Memory, c: Country, p: Province, cmd: Command) -> GResult<Choice> {
    let actor = cmd.actor;
    let mut cost = 0;
    let mut gain = 0;
    let (allowed, why) = game_string::written::<_, crate::Fail>(m, |out| {
        let country = c.addr();
        let province = p.addr();
        Ok(match &cmd.action {
            Action::Automate(_) | Action::Area(_) | Action::Estate(_) | Action::Save(_) | Action::DeleteTemplate(_) => false,
            Action::Train(plan) => templates::allowed(m, *plan, actor, p, out)?,
            Action::Develop(skill) => {
                let kind = *skill as usize;
                cost = crate::power::Spending::about_province(m, 7, province, kind)?.cost(m, actor)?;
                DEVELOP.target().call(m, [country, province, kind, out, 1])? as u8 != 0
            }
            Action::Core => {
                cost = crate::power::Spending::about_province(m, 17, province, 0)?.cost(m, actor)?;
                CORE.target().call(m, [country, province, out, 0, 0, 1])? as u8 != 0
            }
            Action::CancelCore => cmd.owner == actor && core_progress(m, p, actor)?.is_some_and(|(ours, _)| ours),
            Action::Exploit(skill) => {
                gain = exploit_gain(m, province, *skill)?;
                EXPLOIT.target().call(m, [country, *skill as usize, province, out])? as u8 != 0
            }
            Action::Autonomy(up) => (if *up { &RAISE } else { &LOWER }).target().call(m, [country, province, out])? as u8 != 0,
            Action::Culture(target) => {
                let mut found = None;
                for candidate in targets(m, actor, p)? {
                    if culture(m, candidate)? == *target {
                        found = Some(candidate);
                        break;
                    }
                }
                let Some(destination) = found else { return Ok(false) };
                cost = PRICE.target().call(m, [province, actor.0 as usize, destination.addr(), 0, 0])? as i32;
                CONVERT.target().call(m, [country, province, out])? as u8 != 0 && cost <= c.power_dip(m)?
            }
            Action::CancelCulture => cmd.owner == actor && CULTURE_CONSTRUCTION.target().call(m, [province])? != 0,
            Action::Missionary(recall) => {
                let active = missionaries::CONSTRUCTION.call(m, [province])?;
                let mut yearly = 0;
                missionaries::UPKEEP.call(m, [country, output(&mut yearly), province])?;
                cost = (i64::from(yearly) * i64::from(m.i32(country + missionaries::UPKEEP_FACTOR)?) / 12000) as i32;
                if *recall {
                    active != 0 && m.u64(active + missionaries::SENDER)? == actor.0
                } else {
                    missionaries::WHY_NOT.call(m, [country, out, province])?;
                    active == 0 && missionaries::MAY_SEND.call(m, [country, province])? as u8 != 0
                }
            }
            Action::Hire(id) => companies::may_hire(m, c, p, *id, out)?,
            Action::Invest(index) => investments::allowed(m, actor, p, *index, &mut cost, out)?,
            Action::FlagshipPort => flagship::allowed(m, c, p, 3, out)?,
            Action::Flagship(order) => order.allowed(m, c, p, out)?,
            Action::Recruit { kind, unit } => {
                let Some(u) = selected(m, c, *kind)? else { return Ok(false) };
                u.name().read(m)? == unit.as_bytes()
                    && RECRUIT_PLACE.target().call(m, [province, u.addr()])? as u8 != 0
                    && RECRUIT.target().call(m, [country, province, u.addr(), 0, 0, 1, out, 0, 0, 0])? as u8 != 0
            }
            Action::SpecialLand { kind, category, unit } | Action::SpecialNavy { kind, category, unit } => {
                let Some(u) = selected(m, c, *kind)? else { return Ok(false) };
                u.name().read(m)? == unit.as_bytes()
                    && land::map_allowed(m, c, p, u, *category)?
                    && land::can_recruit_special_any(m, c, p, *kind, *category, 1, out)?
            }
            Action::Build(_) | Action::Manufactory(_) => false,
        })
    })?;
    let button_caption = if matches!(cmd.action, Action::Missionary(false)) {
        localized(m, c"PW_SEND_MISSIONARY_COST", [(c"COST", Value::Fixed(cost))])?
    } else {
        GameText::empty()
    };
    Ok(Choice {
        confirm: None,
        improvement_value: 0,
        cost,
        gain,
        tooltip: text(why)?,
        order: allowed.then_some(cmd),
        label: GameText::empty(),
        button_caption,
        delayed: GameText::empty(),
        modifier: GameText::empty(),
        modifier_delayed: GameText::empty(),
    })
}

fn confirmation(m: &Memory, request: Confirmation<'_>, territory: bool, province: &GameText, choice: &Choice) -> GResult<ConfirmPrompt> {
    let mut culture = Vec::new();
    let (title, description, price) = match request {
        Confirmation::Core => (
            c"CONFIRMAKECORE",
            if territory { c"CONFIRMAKETERRITORIALCORETEXT" } else { c"CONFIRMAKECORETEXT" },
            Some((c"CONFIRMAKECORECOST", c"MON_ADM_LONG")),
        ),
        Confirmation::CancelCore => (c"CONFIRMCANCELMAKECORE", c"CONFIRMCANCELMAKECOREDESC", None),
        Confirmation::Missionary { recall: false } => (c"CONFIRMMISSIONTITLE", c"CONFIRMMISSIONTEXT", None),
        Confirmation::Missionary { recall: true } => (c"CONFIRMCANCELMISSIONTITLE", c"CONFIRMCANCELMISSIONTEXT", None),
        Confirmation::Culture(key) => {
            let name = CString::new(key.as_bytes()).map_err(|_| "invalid culture key".to_string())?;
            culture = game_string::localized(m, name.as_ptr() as usize)?;
            (c"CONFIRMCHANGECULTURE", c"CONFIRMCHANGECULTURETEXT", Some((c"CONFIRMCHANGECULTURECOST", c"MON_DIP_LONG")))
        }
        Confirmation::CancelCulture => (c"CONFIRMCANCELCHANGECULTURE", c"CONFIRMCANCELCHANGECULTUREDESC", None),
    };
    let title = game_string::localized(m, title.as_ptr() as usize)?;
    let mut body = game_string::localized_with(m, description.as_ptr() as usize, &[(c"PROV", province.as_bytes()), (c"CULTURE", &culture)])?;
    if let Some((key, power)) = price {
        let kind = game_string::localized(m, power.as_ptr() as usize)?;
        body.push(b'\n');
        body.extend(game_string::localized_with(m, key.as_ptr() as usize, &[(c"COST", choice.cost.to_string().as_bytes()), (c"TYPE", &kind)])?);
    }
    if !choice.delayed.is_empty() && !matches!(request, Confirmation::Missionary { recall: true }) {
        body.push(b'\n');
        body.extend_from_slice(choice.delayed.as_bytes());
    }
    Ok(ConfirmPrompt::new(text(title)?, text(body)?))
}

pub(super) fn capture(m: &Memory, ctx: &World, actor: Tag, q: Query) -> GResult<Snapshot> {
    let c = crate::country(m, ctx, actor)?;
    if q == Query::Investments {
        return investments::menu(m, actor);
    }
    if q == Query::Cultures {
        return culture_menu(m, ctx, actor);
    }
    if q == Query::Companies {
        let (title, limit, production, _) = land::header_limits(m, c)?;
        return Ok(Snapshot::Companies(Box::new(CompanyMenu { title, limit, production, items: companies::list(m, ctx, c)?, destinations: Box::default() })));
    }
    let title = page_title(m, ctx, c, actor, q)?;
    let overextension =
        if q == Query::Tab(Tab::Cores) { localized(m, c"over_extension_val", [(c"VAL", Value::Fixed(c.overextension(m)?))])? } else { GameText::empty() };
    let mut rows = Vec::new();
    let mut areas = std::collections::BTreeSet::new();
    let mut owners = std::collections::BTreeMap::from([(actor.0, c)]);
    let q = match q {
        Query::DevelopmentWithSubjects | Query::MissionariesWithSubjects => {
            for tag in c.subjects().read(m, 4096)? {
                if tag.normal() {
                    owners.insert(tag.0, crate::country(m, ctx, tag)?);
                }
            }
            match q {
                Query::DevelopmentWithSubjects => Query::Tab(Tab::Development),
                _ => Query::Tab(Tab::Missionaries),
            }
        }
        other => other,
    };
    // Scan the map once even when many countries contribute rows.
    let provinces = crate::province_array(m, ctx.world)?;
    for index in 1..provinces.count {
        let Some(p) = provinces.get(index) else { continue };
        let owner = p.owner(m)?;
        let Some(&local) = owners.get(&owner.0) else { continue };
        let Some(province) = ProvinceId::new(p.id(m)? as u32) else { continue };
        let mut detail = GameText::empty();
        let mut culture_status_frame = None;
        let mut culture_tooltip = GameText::empty();
        let mut culture_delayed = GameText::empty();
        let mut coring_progress = None;
        let mut converting_progress = None;
        let mut active_missionary = false;
        let actions = match q {
            Query::Tab(Tab::Development) => (0..3).map(Action::Develop).collect(),
            Query::Tab(Tab::Exploit) => (0..3).map(Action::Exploit).collect(),
            Query::Tab(Tab::Autonomy) => vec![Action::Autonomy(true), Action::Autonomy(false)],
            Query::Tab(Tab::Cores) => {
                if p.cores().read(m, 32768)?.contains(&actor) {
                    continue;
                }
                let mut list = vec![Action::Core];
                if let Some((ours, pct)) = core_progress(m, p, actor)? {
                    coring_progress = Some(pct);
                    if ours {
                        list.push(Action::CancelCore);
                    }
                }
                list
            }
            Query::Tab(Tab::Culture) | Query::Culture(_) => {
                let mut destination = None;
                for candidate in targets(m, actor, p)? {
                    if match q {
                        Query::Culture(token) => candidate.token(m)? == token,
                        _ => Some(candidate) == c.primary_culture(m)?,
                    } {
                        destination = Some(candidate);
                        break;
                    }
                }
                let Some(target) = destination else { continue };
                let Some(current) = p.culture(m)? else { continue };
                detail = colored_culture_name(m, c, current)?;
                (culture_status_frame, culture_tooltip, culture_delayed) = culture_row_info(m, c, actor, p, current)?;
                converting_progress = culture_progress(m, p)?;
                let mut list = vec![Action::Culture(culture(m, target)?)];
                if converting_progress.is_some() {
                    list.push(Action::CancelCulture);
                }
                list
            }
            Query::Tab(Tab::Missionaries) => {
                let active = missionaries::CONSTRUCTION.call(m, [p.addr()])?;
                let recall = active != 0 && m.u64(active + missionaries::SENDER)? == actor.0;
                if active == 0 && p.religion(m)? == local.state_religion(m)? {
                    continue;
                }
                active_missionary = active != 0;
                if let Some(religion) = p.religion(m)? {
                    detail = text(game_string::read(m, religion.addr() + 0xb0)?)?;
                }
                vec![Action::Missionary(recall)]
            }
            Query::Train(plan) => vec![Action::Train(plan)],
            Query::Invest(index) => {
                let Some(area) = investments::area(m, p)? else { continue };
                if !areas.insert(area) {
                    continue;
                }
                detail = investments::name(m, area)?;
                vec![Action::Invest(index)]
            }
            Query::Hire(id) => vec![Action::Hire(id)],
            Query::Flagship => vec![Action::FlagshipPort],
            Query::Recruit(kind) => {
                let Some(u) = selected(m, c, kind)? else { continue };
                vec![Action::Recruit { kind, unit: text(u.name().read(m)?)? }]
            }
            Query::SpecialLand { kind, category } => {
                let Some(u) = selected(m, c, kind)? else { continue };
                vec![Action::SpecialLand { kind, category, unit: text(u.name().read(m)?)? }]
            }
            Query::SpecialNavy { kind, category } => {
                let Some(u) = selected(m, c, kind)? else { continue };
                vec![Action::SpecialNavy { kind, category, unit: text(u.name().read(m)?)? }]
            }
            _ => return Ok(Snapshot::Empty),
        };
        let mut choices = actions
            .into_iter()
            .map(|action| {
                let mut info = choice(m, c, p, Command { actor, owner, province: Some(province), action: action.clone() })?;
                metrics::province(m, c, local, p, &action, &mut info)?;
                Ok(info)
            })
            .collect::<GResult<Box<[_]>>>()?;
        let name = name(m, p)?;
        if let Query::Recruit(kind) = q {
            let Some(choice) = choices.first_mut().filter(|choice| choice.order.is_some()) else { continue };
            detail = land::marker(m, c, p, kind, 0, &name, choice)?;
        }
        if let Query::SpecialLand { kind, category } | Query::SpecialNavy { kind, category } = q {
            let Some(choice) = choices.first_mut().filter(|choice| choice.order.is_some()) else { continue };
            detail = land::marker(m, c, p, kind, category, &name, choice)?;
        }
        if let Query::Train(plan) = q {
            let Some(choice) = choices.first_mut().filter(|choice| choice.order.is_some()) else { continue };
            detail = templates::marker(m, c, actor, p, plan, &name, choice)?;
        }
        if q == Query::Flagship {
            let Some(duration) = flagship::marker(m, c, p, &mut choices[0])? else { continue };
            detail = duration;
        }
        let autonomy_floor = m.i32(p.addr() + Province::AUTONOMY_FLOOR)?;
        let autonomy = m.i32(p.addr() + Province::LOCAL_AUTONOMY)?.max(autonomy_floor).min(m.i32(p.addr() + Province::AUTONOMY_CEILING)?);
        let mut unrest = 0;
        let mut unrest_text = GameText::empty();
        let mut rebel_name = GameText::empty();
        let mut autonomy_tooltip = GameText::empty();
        if q == Query::Tab(Tab::Autonomy) {
            let mut base = p.base_unrest(m)?;
            UNREST.target().call(m, [p.addr(), output(&mut unrest), output(&mut base)])?;
            unrest_text = text(game_string::written(m, |out| COLORED_UNREST.target().call(m, [out, &raw const unrest as usize]))?.1)?;
            if let Some(faction) = rebel_faction(m, p)? {
                rebel_name = rebel_type_name(m, faction)?;
                let faction_display = faction.display().read(m)?;
                autonomy_tooltip = localized(
                    m,
                    c"MACRO_LOCAL_AUTONOMY_PROVINCE",
                    [
                        (c"PROVINCE", Value::Text(name.as_bytes())),
                        (c"REBELS", Value::Text(&faction_display)),
                        (c"AUTONOMY", Value::Fixed(autonomy)),
                        (c"UNREST", Value::Text(unrest_text.as_bytes())),
                    ],
                )?;
            }
        }
        let icon = match q {
            Query::Tab(Tab::Development) => p.trade_good(m)?.map(|g| m.i32(g.addr() + 0x78)).transpose()?.unwrap_or_default(),
            Query::Tab(Tab::Missionaries) => p.religion(m)?.map(|r| r.icon(m)).transpose()?.unwrap_or_default(),
            _ => 0,
        };
        let progress = match q {
            Query::Tab(Tab::Cores) => coring_progress,
            Query::Tab(Tab::Missionaries) if active_missionary => Some(p.missionary_progress(m)?),
            Query::Tab(Tab::Culture) | Query::Culture(_) => converting_progress,
            _ => None,
        };
        let territory = match q {
            Query::Tab(Tab::Cores) => p.state(m)?.is_none(),
            Query::Tab(Tab::Development | Tab::Exploit) => match p.state(m)? {
                Some(state) => m.u64(state.addr() + 0x1c)? != owner.0,
                None => true,
            },
            _ => false,
        };
        for choice in &mut choices {
            if let Some(request) = choice.order.as_ref().and_then(Command::confirmation) {
                choice.confirm = Some(Box::new(confirmation(m, request, territory, &name, choice)?));
            }
        }
        rows.push(Row {
            territory,
            queued_recruitment: matches!(q, Query::Recruit(_)) && QUEUED_RECRUITMENT.target().call(m, [p.addr()])? as u8 != 0,
            map_icon: true,
            province,
            icon,
            progress,
            name,
            development: crate::domain::development(m, p)?,
            choices,
            autonomy,
            autonomy_floor,
            unrest,
            unrest_text,
            rebel_name,
            autonomy_tooltip,
            culture_tooltip,
            culture_delayed,
            culture_status_frame,
            detail,
            free_slots: 0,
        });
    }
    Ok(Snapshot::Provinces(ProvincePage { title, overextension, rows: rows.into_boxed_slice() }))
}
