//! State controls use a representative owned province. Re-resolve the area,
//! state and its capital at dispatch, including after a capital change.
use super::*;
use crate::economy::{localized, Value};
pub use eu4_harmony_core_domain::builders::areas::{Area, Change};
use eu4_harmony_core_native::{containers, objects::EdictDefinition};
use std::collections::BTreeMap;
static MAKE: CheckedCall<3> = CheckedCall::direct(0x11d5c93, "e8 58 d8 21 ff", "Make state");
static ABANDON: CheckedCall<3> = CheckedCall::direct(0x11d5b43, "e8 88 e0 21 ff", "Abandon state");
use crate::domain::provinces::{AREA_KEY, ENACT as EDICT, OWNER_KEY};
static INCOME: CheckedCall<3> = CheckedCall::direct(0x11d644b, "e8 f0 6f 6b ff", "Income of owned area provinces");
static CAPITAL: CheckedCall<1> = CheckedCall::direct(0x1341538, "e8 03 a8 77 ff", "State capital");
static CENTRALIZE: CheckedCall<2> = CheckedCall::direct(0x11d6cb0, "e8 cb ec 09 ff", "Centralization eligibility");
static CONCENTRATE: CheckedCall<8> = CheckedCall::direct(0x11d6c36, "e8 c5 c3 8e ff", "Concentration eligibility");
static CORE_ALL: CheckedCall<3> = CheckedCall::direct(0x11d6d52, "e8 d9 d8 21 ff", "Core the area");
static ELAPSED: CheckedCall<2> = CheckedCall::direct(0x11d8209, "e8 f2 e7 50 ff", "Edict duration");
static LEVIATHAN_ACTIVE: CheckedCall<0> = CheckedCall::direct(0x11d6c5a, "e8 51 e5 79 ff", "Leviathan state actions active");
const DEFINITIONS: usize = 0xabaa75;
const AREA_DATA: usize = 0x1c88;
const AREA_PROVINCES: usize = 0x88;
pub(super) fn points() -> Vec<Point> {
    vec![
        MAKE.point(),
        ABANDON.point(),
        INCOME.point(),
        CAPITAL.point(),
        CENTRALIZE.point(),
        CONCENTRATE.point(),
        CORE_ALL.point(),
        ELAPSED.point(),
        LEVIATHAN_ACTIVE.point(),
        Point::keep(0x11d66b1, "48 8b 99 90 00 00 00 48 2b 99 88 00 00 00", "Area province vector").uses(&[AREA_PROVINCES + 8, AREA_PROVINCES]),
        Point::keep(DEFINITIONS, "48 8b 05 4c 13 97 01", "Edict definitions"),
        Point::keep(0xabcf6a, "48 8b 56 1c", "Country of the state").uses(&[0x1c]),
        Point::keep(0x11d7f59, "8b 4f 18", "Edict start").uses(&[0x18]),
        Point::keep(
            0x11d6bf5,
            "48 8b 90 88 1c 00 00 48 85 d2 74 16 48 63 41 10 48 69 c8 98 00 00 00 48 8b 42 18 48 8b 4c 01 38",
            "Area data for concentration",
        )
        .uses(&[AREA_DATA, 0x10, 0x98, 0x18, 0x38]),
        Point::keep(0x1341a4e, "c7 40 44 e7 3b 00 00", "Centralization command"),
        Point::keep(0x1340027, "c7 40 44 ac 3b 00 00", "Concentration command"),
        Point::keep(0x5dd07e, "ba 9d 28 00 00", "Concentration country"),
    ]
}
fn area(m: &Memory, p: Province) -> GResult<usize> {
    let Some(g) = p.geometry(m)? else { return Ok(0) };
    Ok(m.ptr(g.addr() + investments::AREA)?)
}
fn definitions(m: &Memory) -> GResult<Vec<EdictDefinition>> {
    let end = m.at(DEFINITIONS) + 7;
    let db = m.ptr(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    if db == 0 {
        return Ok(vec![]);
    }
    let data = m.ptr(db + 0x10)?;
    let count = containers::span(data, m.ptr(db + 0x18)?, 8, 1000)?;
    (0..count).map(|i| EdictDefinition::from_addr(m.ptr(data + i * 8)?).ok_or_else(|| "missing edict".to_string().into())).collect()
}
fn title(m: &Memory, e: EdictDefinition) -> GResult<GameText> {
    let key = std::ffi::CString::new(e.key().read(m)?).map_err(|e| e.to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn runtime_area(m: &Memory, w: &World, a: usize) -> GResult<usize> {
    let manager = m.ptr(w.world.addr() + AREA_DATA)?;
    if manager == 0 || a == 0 {
        return Ok(0);
    }
    let data = m.ptr(manager + 0x18)?;
    let index = m.u32(a + 0x10)? as usize;
    if data == 0 || index > 32768 {
        return Ok(0);
    }
    Ok(m.ptr(data + 0x98 * index + 0x38)?)
}
fn check(m: &Memory, w: &World, c: Country, p: Province, change: Change, out: usize) -> GResult<bool> {
    let actor = c.tag(m)?;
    let a = area(m, p)?;
    if a == 0 || p.owner(m)? != actor {
        return Ok(false);
    }
    let state = p.state(m)?.filter(|s| m.u64(s.addr() + 0x1c) == Ok(actor.0));
    let ok = match change {
        Change::Make => MAKE.target().call(m, [c.addr(), p.addr(), out])?,
        Change::Abandon => ABANDON.target().call(m, [c.addr(), p.addr(), out])?,
        Change::Edict(which) => {
            let Some(state) = state else { return Ok(false) };
            let target = match which {
                Some(id) => definitions(m)?.get(id as usize).copied().map_or(0, EdictDefinition::addr),
                None => {
                    if state.edict(m)?.is_some() {
                        0
                    } else {
                        return Ok(false);
                    }
                }
            };
            if which.is_some() && target == 0 {
                return Ok(false);
            }
            EDICT.target().call(m, [state.addr(), target, out])?
        }
        Change::Centralize(capital) => {
            let Some(s) = state else { return Ok(false) };
            let at = CAPITAL.target().call(m, [s.addr()])?;
            if at == 0 || m.u32(at + Province::ID)? != capital {
                return Ok(false);
            }
            CENTRALIZE.target().call(m, [s.addr(), out])?
        }
        Change::Concentrate => {
            let at = runtime_area(m, w, a)?;
            if at == 0 {
                return Ok(false);
            }
            CONCENTRATE.target().call(m, [at, actor.0 as usize, actor.0 as usize, 0, 0, 0, 0, out])?
        }
    };
    Ok(ok as u8 != 0)
}
pub(super) fn written(m: &Memory, w: &World, c: Country, p: Province, change: Change) -> Option<String> {
    if !check(m, w, c, p, change, 0).ok()? {
        return None;
    }
    let id = p.id(m).ok()?;
    let actor = c.tag(m).ok()?.letters();
    let key = |t| commands::type_name(m, t);
    let province = Block::new().word("province", id);
    Some(match change {
        Change::Make => commands::write("make_state_command", province),
        Change::Abandon => commands::write("abandon_state_command", province),
        Change::Centralize(capital) => commands::write(&key(0x3be7)?, Block::new().word("province", capital)),
        Change::Edict(which) => {
            commands::write("enact_edict", Block::new().tag("country", actor).word("province", id).word("which", which.map_or(-1, |i| i as i32)))
        }
        Change::Concentrate => {
            let raw = game_string::read(m, area(m, p).ok()? + investments::AREA_NAME).ok()?;
            let name = std::str::from_utf8(&raw).ok()?;
            if name.contains(['"', '\\', '\n', '\r']) {
                return None;
            }
            commands::write(&key(0x3bac)?, Block::new().quoted(&key(AREA_KEY)?, name).tag(&key(0x289d)?, actor).tag(&key(OWNER_KEY)?, actor))
        }
    })
}
pub(super) fn capture(m: &Memory, w: &World, actor: Tag, q: Query) -> GResult<Snapshot> {
    let c = crate::country(m, w, actor)?;
    let leviathan = LEVIATHAN_ACTIVE.target().call(m, [])? as u8 != 0;
    let core_all_tooltip =
        if q == Query::Tab(Tab::States) { text(game_string::localized(m, c"CORE_ALL_PROVINCES".as_ptr() as usize)?)? } else { GameText::empty() };
    let mut groups = BTreeMap::<usize, Vec<Province>>::new();
    for p in crate::provinces_owned_by(m, w.world, actor)? {
        let a = area(m, p)?;
        if a != 0 {
            groups.entry(a).or_default().push(p)
        }
    }
    let mut rows = Vec::new();
    for (a, provinces) in groups {
        let p = provinces[0];
        let Some(province) = ProvinceId::new(p.id(m)? as u32) else { continue };
        if matches!(q,Query::PickEdict(id) if id!=province.get()) {
            continue;
        }
        let state = p.state(m)?.filter(|s| m.u64(s.addr() + 0x1c) == Ok(actor.0));
        let area_name = investments::name(m, a)?;
        let prosperity = state.map(|s| s.prosperity(m)).transpose()?;
        let mut row = Area {
            province,
            name: area_name,
            count: provinces.len() as u32,
            provinces_text: GameText::empty(),
            development: 0,
            development_text: GameText::empty(),
            income: 0,
            income_text: GameText::empty(),
            prosperity,
            prosperity_text: None,
            status_tooltip: GameText::empty(),
            core_all_tooltip: core_all_tooltip.clone(),
            company: false,
            leviathan,
            edict: GameText::empty(),
            time: GameText::empty(),
            days: 0,
            choices: Box::new([]),
            cores: Box::new([]),
            core_all_confirm: None,
        };
        let raw_area_name = game_string::read(m, a + 0x68)?;
        let edicts = definitions(m)?;
        let choice = |change, label, head: Option<&std::ffi::CStr>| -> GResult<Choice> {
            let (enabled, why) = game_string::written::<_, crate::Fail>(m, |out| check(m, w, c, p, change, out))?;
            let (tooltip, delayed) = match head {
                Some(key) => (text(game_string::localized(m, key.as_ptr() as usize)?)?, text(why)?),
                None => (text(why)?, GameText::empty()),
            };
            let confirm = if enabled {
                let prompt = match change {
                    Change::Make => crate::domain::provinces::prompts::make_state(m, w.world, c, actor, p, a, &raw_area_name)?,
                    Change::Abandon => crate::domain::provinces::prompts::abandon_state(m, w.world, c, actor, p, a, &raw_area_name)?,
                    Change::Concentrate => crate::domain::provinces::prompts::concentrate(m, runtime_area(m, w, a)?, &raw_area_name, actor, actor)?,
                    Change::Centralize(_) => {
                        let s = state.ok_or_else(|| "missing state for centralize prompt".to_string())?;
                        crate::domain::provinces::prompts::centralize(m, c, s.addr(), &raw_area_name)?
                    }
                    Change::Edict(which) => {
                        let def = which.and_then(|id| edicts.get(id as usize).copied());
                        crate::domain::provinces::prompts::edict(m, &raw_area_name, def)?
                    }
                };
                Some(Box::new(prompt))
            } else {
                None
            };
            Ok(Choice {
                confirm,
                label,
                tooltip,
                delayed,
                order: enabled.then_some(Command { actor, owner: actor, province: Some(province), action: Action::Area(change) }),
                ..Choice::default()
            })
        };
        if q == Query::Tab(Tab::States) {
            let total_provinces = containers::span(m.ptr(a + AREA_PROVINCES)?, m.ptr(a + AREA_PROVINCES + 8)?, 4, 256)? as i32;
            let mut cores = Vec::new();
            let can_core = CORE_ALL.target().call(m, [c.addr(), a, 0])? as u8 != 0;
            for item in provinces {
                let d = crate::domain::development(m, item)?;
                row.development += d.tax + d.production + d.manpower;
                row.company |= item.hidden(m)? & Province::TRADE_COMPANY_BIT != 0;
                if can_core && !item.cores().read(m, 32768)?.contains(&actor) {
                    let cmd = Command { actor, owner: actor, province: ProvinceId::new(item.id(m)? as u32), action: Action::Core };
                    if let Some(cmd) = province::choice(m, c, item, cmd)?.order {
                        cores.push(cmd)
                    }
                }
            }
            if !cores.is_empty() && total_provinces > 0 {
                use crate::domain::provinces::details::{CoreCandidates, CORE_ALL as STATE_CORE_ALL, CORE_ARRAY};
                let cap = (total_provinces as usize).max(cores.len());
                let mut storage = vec![0usize; cap];
                let mut candidates = CoreCandidates { table: m.at(CORE_ARRAY), data: storage.as_mut_ptr(), capacity: cap as i32, count: 0 };
                let mut total_cost = 0i32;
                let mut eligible = 0i32;
                STATE_CORE_ALL.target().call(m, [c.addr(), a, &raw mut candidates as usize, &raw mut total_cost as usize, &raw mut eligible as usize])?;
                let count = containers::bounded(candidates.count, cap)?;
                if candidates.data == storage.as_mut_ptr() && count > 0 {
                    row.core_all_confirm = Some(crate::domain::provinces::prompts::core_all_state(
                        m,
                        &raw_area_name,
                        &raw const candidates as usize,
                        count as i32,
                        eligible,
                        total_cost,
                    )?);
                }
            }
            row.cores = cores.into_boxed_slice();
            INCOME.target().call(m, [a, std::ptr::from_mut(&mut row.income) as usize, actor.0 as usize])?;
            row.provinces_text =
                localized(m, c"MACRO_STATES_NUM_PROVINCES", [(c"VAL", Value::Integer(row.count as i32)), (c"SIZE", Value::Integer(total_provinces))])?;
            row.development_text = localized(m, c"MACRO_STATES_DEVELOPMENT", [(c"VAL", Value::Fixed(row.development))])?;
            row.income_text = localized(m, c"MACRO_STATES_INCOME", [(c"VAL", Value::Fixed(row.income))])?;
            row.prosperity_text = prosperity.map(|v| localized(m, c"MACRO_STATES_PROSPERITY", [(c"VAL", Value::Fixed(v))])).transpose()?;
            let status_key = if state.is_some() { c"IS_A_STATE" } else { c"IS_A_TERRITORY" };
            row.status_tooltip = localized(m, status_key, [(c"STATE", Value::Text(row.name.as_bytes()))])?;
            let mut choices = vec![if state.is_some() {
                choice(Change::Abandon, GameText::empty(), Some(c"ABANDON_STATE"))?
            } else {
                choice(Change::Make, GameText::empty(), Some(c"MAKE_STATE"))?
            }];
            if leviathan {
                choices.push(choice(Change::Concentrate, GameText::empty(), Some(c"CONFIRM_CONSOLIDATE_DEVELOPMENT_TITLE"))?);
                if let Some(s) = state {
                    let capital = CAPITAL.target().call(m, [s.addr()])?;
                    if capital != 0 {
                        choices.push(choice(Change::Centralize(m.u32(capital + Province::ID)?), GameText::empty(), None)?);
                    } else {
                        choices.push(Choice::default());
                    }
                } else {
                    choices.push(Choice { delayed: text(game_string::localized(m, c"CENTRALIZE_STATE_TERRITORY".as_ptr() as usize)?)?, ..Choice::default() });
                }
            }
            row.choices = choices.into_boxed_slice();
        } else {
            let Some(s) = state else { continue };
            if let Some(active) = s.edict(m)? {
                if let Some(e) = active.definition(m)? {
                    row.edict = title(m, e)?
                }
                row.days = (w.date - m.i32(active.addr() + 0x18)?) / 24;
                row.time = text(game_string::written(m, |out| ELAPSED.target().call(m, [out, row.days as usize]))?.1)?;
            }
            if matches!(q, Query::PickEdict(_)) {
                let mut choices: Vec<Choice> =
                    edicts.iter().copied().enumerate().map(|(i, e)| choice(Change::Edict(Some(i as u32)), title(m, e)?, None)).collect::<GResult<_>>()?;
                if s.edict(m)?.is_some() {
                    choices.push(choice(Change::Edict(None), localized(m, c"NO_EDICT", [])?, None)?);
                }
                row.choices = choices.into_boxed_slice();
            }
        }
        rows.push(row)
    }
    rows.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()));
    Ok(Snapshot::Areas(rows.into_boxed_slice()))
}
