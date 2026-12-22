//! State controls use a representative owned province. Re-resolve the area,
//! state and its capital at dispatch, including after a capital change.
use super::*;
use eu4_harmony_core_native::{containers, objects::EdictDefinition};
use std::collections::BTreeMap;
static MAKE: CheckedCall<3> = CheckedCall::direct(0x11d5c93, "e8 58 d8 21 ff", "Make state");
static ABANDON: CheckedCall<3> = CheckedCall::direct(0x11d5b43, "e8 88 e0 21 ff", "Abandon state");
static EDICT: CheckedCall<3> = CheckedCall::direct(0x13bc581, "e8 2a 06 70 ff", "Edict availability");
static INCOME: CheckedCall<3> = CheckedCall::direct(0x11d644b, "e8 f0 6f 6b ff", "Income of owned area provinces");
static CAPITAL: CheckedCall<1> = CheckedCall::direct(0x1341538, "e8 03 a8 77 ff", "State capital");
static CENTRALIZE: CheckedCall<2> = CheckedCall::direct(0x11d6cb0, "e8 cb ec 09 ff", "Centralization eligibility");
static CONCENTRATE: CheckedCall<8> = CheckedCall::direct(0x11d6c36, "e8 c5 c3 8e ff", "Concentration eligibility");
static CORE_ALL: CheckedCall<3> = CheckedCall::direct(0x11d6d52, "e8 d9 d8 21 ff", "Core the area");
static ELAPSED: CheckedCall<2> = CheckedCall::direct(0x11d8209, "e8 f2 e7 50 ff", "Edict duration");
const DEFINITIONS: usize = 0xabaa75;
const AREA_DATA: usize = 0x1c88;
pub(super) fn points() -> Vec<Point> {
    vec![
        MAKE.point(),
        ABANDON.point(),
        EDICT.point(),
        INCOME.point(),
        CAPITAL.point(),
        CENTRALIZE.point(),
        CONCENTRATE.point(),
        CORE_ALL.point(),
        ELAPSED.point(),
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
        Point::keep(0x5dd04e, "ba c9 2c 00 00", "Concentration area"),
        Point::keep(0x5dd07e, "ba 9d 28 00 00", "Concentration country"),
        Point::keep(0x5dd08f, "ba 82 32 00 00", "Concentration beneficiary"),
    ]
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    pub province: ProvinceId,
    pub name: GameText,
    pub count: u32,
    pub development: i32,
    pub income: i32,
    pub prosperity: Option<i32>,
    pub company: bool,
    pub edict: GameText,
    pub time: GameText,
    pub days: i32,
    pub choices: Box<[Choice]>,
    pub cores: Box<[Command]>,
}
impl Area {
    pub(super) fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.edict.byte_len()
            + self.time.byte_len()
            + size_of_val(&*self.choices)
            + self.choices.iter().map(Choice::bytes).sum::<usize>()
            + size_of_val(&*self.cores)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Make,
    Abandon,
    Centralize(u32),
    Concentrate,
    Edict(u32),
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
        Change::Edict(id) => {
            let Some(state) = state else { return Ok(false) };
            let Some(e) = definitions(m)?.get(id as usize).copied() else { return Ok(false) };
            EDICT.target().call(m, [state.addr(), e.addr(), out])?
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
            let manager = m.ptr(w.world.addr() + AREA_DATA)?;
            if manager == 0 {
                return Ok(false);
            }
            let data = m.ptr(manager + 0x18)?;
            let index = m.u32(a + 0x10)? as usize;
            if data == 0 || index > 32768 {
                return Ok(false);
            }
            let at = m.ptr(data + 0x98 * index + 0x38)?;
            if at == 0 {
                return Ok(false);
            }
            CONCENTRATE.target().call(m, [at, actor.0 as usize, actor.0 as usize, 0, 0, 0, 0, 0])?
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
        Change::Edict(which) => commands::write("enact_edict", Block::new().tag("country", actor).word("province", id).word("which", which)),
        Change::Concentrate => {
            let raw = game_string::read(m, area(m, p).ok()? + investments::AREA_NAME).ok()?;
            let name = std::str::from_utf8(&raw).ok()?;
            if name.contains(['"', '\\', '\n', '\r']) {
                return None;
            }
            commands::write(&key(0x3bac)?, Block::new().quoted(&key(0x2cc9)?, name).tag(&key(0x289d)?, actor).tag(&key(0x3282)?, actor))
        }
    })
}
pub(super) fn capture(m: &Memory, w: &World, actor: Tag, q: Query) -> GResult<Snapshot> {
    let c = crate::country(m, w, actor)?;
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
        let mut row = Area {
            province,
            name: investments::name(m, a)?,
            count: provinces.len() as u32,
            development: 0,
            income: 0,
            prosperity: state.map(|s| s.prosperity(m)).transpose()?,
            company: false,
            edict: GameText::empty(),
            time: GameText::empty(),
            days: 0,
            choices: Box::new([]),
            cores: Box::new([]),
        };
        let choice = |change, label| -> GResult<Choice> {
            let (enabled, why) = game_string::written::<_, crate::Fail>(m, |out| check(m, w, c, p, change, out))?;
            Ok(Choice {
                label,
                tooltip: text(why)?,
                order: enabled.then_some(Command { actor, owner: actor, province: Some(province), action: Action::Area(change) }),
                ..Choice::default()
            })
        };
        if q == Query::Tab(Tab::States) {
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
            row.cores = cores.into_boxed_slice();
            INCOME.target().call(m, [a, std::ptr::from_mut(&mut row.income) as usize, actor.0 as usize])?;
            let mut choices =
                vec![choice(if state.is_some() { Change::Abandon } else { Change::Make }, GameText::empty())?, choice(Change::Concentrate, GameText::empty())?];
            if let Some(s) = state {
                let capital = CAPITAL.target().call(m, [s.addr()])?;
                if capital != 0 {
                    choices.push(choice(Change::Centralize(m.u32(capital + Province::ID)?), GameText::empty())?)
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
                row.choices = definitions(m)?.into_iter().enumerate().map(|(i, e)| choice(Change::Edict(i as u32), title(m, e)?)).collect::<GResult<_>>()?;
            }
        }
        rows.push(row)
    }
    Ok(Snapshot::Areas(rows.into_boxed_slice()))
}
