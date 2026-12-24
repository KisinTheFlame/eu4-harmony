use super::*;
use crate::domain::internal::missionaries;
use eu4_harmony_core_native::objects::{campaign::classes, Building, Culture, PtrVec};
use std::ffi::CString;

use crate::domain::provinces::DEVELOP;
static CORE: CheckedCall<6> = CheckedCall::direct(0x11c84d7, "e8 54 a4 1b ff", "Coring eligibility");
static RAISE: CheckedCall<3> = CheckedCall::direct(0x11c8952, "e8 69 38 21 ff", "Raise autonomy");
static LOWER: CheckedCall<3> = CheckedCall::direct(0x11c89a6, "e8 55 40 21 ff", "Lower autonomy");
static EXPLOIT: CheckedCall<4> = CheckedCall::direct(0x11e6795, "e8 b6 0b 22 ff", "Exploit development");
static CONVERT: CheckedCall<3> = CheckedCall::direct(0x11c8ac1, "e8 7a 2f 1c ff", "Culture conversion eligibility");
static TARGETS: CheckedCall<3> = CheckedCall::direct(0x11fb8a9, "e8 02 92 81 ff", "Province conversion targets");
static PRICE: CheckedCall<5> = CheckedCall::direct(0x11c8af7, "e8 64 c3 84 ff", "Culture conversion cost");
static BUILD: CheckedCall<7> = CheckedCall::direct(0x1201b6b, "e8 40 91 12 ff", "Building eligibility");
static COST: CheckedCall<4> = CheckedCall::direct(0x1201852, "e8 c9 8b 12 ff", "Building price");
static BENEFIT: CheckedCall<7> = CheckedCall::direct(0x12018ce, "e8 6d 8e fe fe", "Building improvement");
static RECRUIT: CheckedCall<10> = CheckedCall::direct(0x11c1e28, "e8 43 47 18 ff", "Regular unit recruitment");
static UNREST: CheckedCall<3> = CheckedCall::direct(0x6de680, "e8 9b 8c 32 00", "Displayed unrest");
const DATABASE_LOAD: usize = 0x1e5419;
static FREE_SLOTS: CheckedCall<1> = CheckedCall::direct(0x12017f3, "e8 f8 1c 80 ff", "Remaining building slots");
static TAX: CheckedCall<7> = CheckedCall::direct(0x40620e, "e8 6d a2 60 00", "Province tax for exploitation");
static SAILORS: CheckedCall<6> = CheckedCall::direct(0x4065b7, "e8 14 61 60 00", "Province sailors for exploitation");
static MANPOWER: CheckedCall<7> = CheckedCall::direct(0x40690e, "e8 2d 4e 60 00", "Province manpower for exploitation");
const TAX_MONTHS: usize = 0x406213;
const SAILOR_MONTHS: usize = 0x4065bc;
const MANPOWER_MONTHS: usize = 0x406917;
pub(super) fn points() -> Vec<Point> {
    vec![
        CORE.point(),
        RAISE.point(),
        LOWER.point(),
        EXPLOIT.point(),
        FREE_SLOTS.point(),
        TAX.point(),
        SAILORS.point(),
        MANPOWER.point(),
        Point::keep(TAX_MONTHS, "48 63 0d 0a 7a f3 01", "Exploit tax months"),
        Point::keep(SAILOR_MONTHS, "48 63 1d 59 76 f3 01", "Exploit sailor months"),
        Point::keep(MANPOWER_MONTHS, "48 63 05 02 73 f3 01", "Exploit manpower months"),
        CONVERT.point(),
        PRICE.point(),
        TARGETS.point(),
        BUILD.point(),
        COST.point(),
        BENEFIT.point(),
        RECRUIT.point(),
        UNREST.point(),
        Point::keep(0x6de66a, "41 8b 80 e4 2d 00 00", "Province unrest before modifiers").uses(&[Province::BASE_UNREST]),
        Point::keep(0x9d7ffc, "41 8b 9f 28 04 00 00", "Province local autonomy").uses(&[Province::LOCAL_AUTONOMY]),
        Point::keep(0x6de959, "41 8b 88 f0 2d 00 00", "Province autonomy floor").uses(&[Province::AUTONOMY_FLOOR]),
        Point::keep(0x6de967, "41 8b 80 f4 2d 00 00", "Province autonomy ceiling").uses(&[Province::AUTONOMY_CEILING]),
        Point::keep(DATABASE_LOAD, "48 8b 05 68 66 24 02", "Read the installed building database"),
    ]
}
fn buildings(m: &Memory) -> GResult<PtrVec<Building>> {
    let end = m.at(DATABASE_LOAD) + 7;
    let db = m.ptr(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    if db == 0 {
        return Err("missing building definitions".to_string().into());
    }
    Ok(PtrVec::from_addr(db + 0x10).ok_or_else(|| "missing building list".to_string())?)
}
fn selected(m: &Memory, c: Country, kind: u8) -> GResult<Option<eu4_harmony_core_native::objects::UnitType>> {
    if kind >= 7 {
        return Ok(None);
    }
    let Some(unit) = c.unit_types().get(m, kind as usize)? else { return Ok(None) };
    Ok((m.ptr(unit.addr())? == m.at(classes::UNIT_TYPE) && unit.kind(m)? == i32::from(kind)).then_some(unit))
}
fn selection(m: &Memory, query: Query, key: String) -> GResult<Selection> {
    let lookup = CString::new(key.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Selection { query, key: text(key)?, name: text(game_string::localized(m, lookup.as_ptr() as usize)?)? })
}
fn menu(m: &Memory, c: Country, tab: Tab) -> GResult<Snapshot> {
    let mut options = Vec::new();
    if tab == Tab::Buildings {
        for (index, b) in buildings(m)?.slots(m, 10000)?.into_iter().enumerate().skip(1) {
            if let Some(b) = b.filter(|b| b.index(m) == Ok(index as i32)) {
                options.push(selection(m, Query::Building(index as u32), b.name().key(m)?)?);
            }
        }
    } else {
        for kind in if tab == Tab::Land { 0..3 } else { 3..7 } {
            if let Some(u) = selected(m, c, kind)? {
                options.push(selection(m, Query::Recruit(kind), u.name().key(m)?)?)
            }
        }
    }
    Ok(Snapshot::Menu(options.into_boxed_slice()))
}

fn culture(m: &Memory, target: Culture) -> GResult<GameText> {
    text(commands::culture_bytes(m, crate::domain::CultureId(target.token(m)?)).ok_or_else(|| "missing culture name".to_string())?)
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
            Action::Diplomatic { .. } => false,
            Action::Area(_) | Action::Estate(_) | Action::Save(_) => false,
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
            Action::Recruit { kind, unit } => {
                let Some(u) = selected(m, c, *kind)? else { return Ok(false) };
                u.name().read(m)? == unit.as_bytes() && RECRUIT.target().call(m, [country, province, u.addr(), 0, 0, 1, out, 0, 0, 0])? as u8 != 0
            }
            Action::Build(index) => {
                let Some(b) = buildings(m)?.get(m, *index as usize, 10000)? else { return Ok(false) };
                if *index == 0 || b.index(m)? != *index as i32 {
                    return Ok(false);
                }
                let may = BUILD.target().call(m, [country, b.addr(), province, out, 0, 0, 0])? as u8 != 0;
                COST.target().call(m, [country, output(&mut cost), b.addr(), province])?;
                if may {
                    let mut current = 0;
                    let mut decimals = 0;
                    BENEFIT.target().call(m, [b.addr(), province, output(&mut current), output(&mut gain), output(&mut decimals), 0, 0])?;
                }
                may && cost <= c.treasury(m)?
            }
        })
    })?;
    Ok(Choice {
        confirm: None,
        cost,
        gain,
        tooltip: text(why)?,
        order: allowed.then_some(cmd),
        label: GameText::empty(),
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
        Confirmation::Missionary { recall: false } => (c"CONFIRMMISSIONTITLE", c"CONFIRMMISSIONTEXT", None),
        Confirmation::Missionary { recall: true } => (c"CONFIRMCANCELMISSIONTITLE", c"CONFIRMCANCELMISSIONTEXT", None),
        Confirmation::Culture(key) => {
            let name = CString::new(key.as_bytes()).map_err(|_| "invalid culture key".to_string())?;
            culture = game_string::localized(m, name.as_ptr() as usize)?;
            (c"CONFIRMCHANGECULTURE", c"CONFIRMCHANGECULTURETEXT", Some((c"CONFIRMCHANGECULTURECOST", c"MON_DIP_LONG")))
        }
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
    Ok(ConfirmPrompt { title: text(title)?, body: text(body)? })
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
        return companies::list(m, c);
    }
    if let Query::Tab(tab @ (Tab::Land | Tab::Navy | Tab::Buildings)) = q {
        return menu(m, c, tab);
    }
    let mut rows = Vec::new();
    let mut areas = std::collections::BTreeSet::new();
    let mut owners = std::collections::BTreeMap::from([(actor.0, c)]);
    let q = match q {
        Query::BuildingWithSubjects(_) | Query::DevelopmentWithSubjects | Query::MissionariesWithSubjects => {
            for tag in c.subjects().read(m, 4096)? {
                if tag.normal() {
                    owners.insert(tag.0, crate::country(m, ctx, tag)?);
                }
            }
            match q {
                Query::BuildingWithSubjects(index) => Query::Building(index),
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
        let actions = match q {
            Query::Tab(Tab::Development) => (0..3).map(Action::Develop).collect(),
            Query::Tab(Tab::Exploit) => (0..3).map(Action::Exploit).collect(),
            Query::Tab(Tab::Autonomy) => vec![Action::Autonomy(true), Action::Autonomy(false)],
            Query::Tab(Tab::Cores) => {
                if p.cores().read(m, 32768)?.contains(&actor) {
                    continue;
                }
                vec![Action::Core]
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
                let key = culture(m, current)?;
                let lookup = CString::new(key.as_bytes()).map_err(|e| e.to_string())?;
                detail = text(game_string::localized(m, lookup.as_ptr() as usize)?)?;
                vec![Action::Culture(culture(m, target)?)]
            }
            Query::Tab(Tab::Missionaries) => {
                let active = missionaries::CONSTRUCTION.call(m, [p.addr()])?;
                let recall = active != 0 && m.u64(active + missionaries::SENDER)? == actor.0;
                if !recall && p.religion(m)? == local.state_religion(m)? {
                    continue;
                }
                if let Some(religion) = p.religion(m)? {
                    detail = text(game_string::read(m, religion.addr() + 0xb0)?)?;
                }
                vec![Action::Missionary(recall)]
            }
            Query::Building(index) => vec![Action::Build(index)],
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
            Query::Recruit(kind) => {
                let Some(u) = selected(m, c, kind)? else { continue };
                vec![Action::Recruit { kind, unit: text(u.name().read(m)?)? }]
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
        let mut unrest = 0;
        if q == Query::Tab(Tab::Autonomy) {
            let mut base = p.base_unrest(m)?;
            UNREST.target().call(m, [p.addr(), output(&mut unrest), output(&mut base)])?;
        }
        let autonomy =
            m.i32(p.addr() + Province::LOCAL_AUTONOMY)?.max(m.i32(p.addr() + Province::AUTONOMY_FLOOR)?).min(m.i32(p.addr() + Province::AUTONOMY_CEILING)?);
        let free_slots = if matches!(q, Query::Building(_)) { FREE_SLOTS.target().call(m, [p.addr()])? as i32 } else { 0 };
        let icon = match q {
            Query::Tab(Tab::Development) => p.trade_good(m)?.map(|g| m.i32(g.addr() + 0x78)).transpose()?.unwrap_or_default(),
            Query::Tab(Tab::Missionaries) => p.religion(m)?.map(|r| r.icon(m)).transpose()?.unwrap_or_default(),
            _ => 0,
        };
        let progress = matches!(q, Query::Tab(Tab::Missionaries)).then(|| p.missionary_progress(m)).transpose()?.filter(|&v| v > 0);
        let territory = match q {
            Query::Tab(Tab::Cores) => p.state(m)?.is_none(),
            Query::Tab(Tab::Development | Tab::Exploit) => match p.state(m)? {
                Some(state) => m.u64(state.addr() + 0x1c)? != owner.0,
                None => true,
            },
            _ => false,
        };
        let name = name(m, p)?;
        for choice in &mut choices {
            if let Some(request) = choice.order.as_ref().and_then(Command::confirmation) {
                choice.confirm = Some(Box::new(confirmation(m, request, territory, &name, choice)?));
            }
        }
        rows.push(Row {
            territory,
            province,
            icon,
            progress,
            name,
            development: crate::domain::development(m, p)?,
            choices,
            autonomy,
            unrest,
            detail,
            free_slots,
        });
    }
    Ok(Snapshot::Provinces(rows.into_boxed_slice()))
}
