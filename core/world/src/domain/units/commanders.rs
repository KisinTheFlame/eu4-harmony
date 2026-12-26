use super::*;
use crate::economy::{localized, Value::Text};
use tooltips::localized as loc;

pub(super) fn kind(m: &Memory, frame: i32) -> GResult<Tip> {
    let (key, desc) = match frame {
        1 => (c"GENERAL", c"GENERAL_DESC"),
        2 => (c"ADMIRAL", c"ADMIRAL_DESC"),
        3 => (c"CONQUISTADOR", c"CONQUISTADOR_DESC"),
        4 => (c"EXPLORER", c"EXPLORER_DESC"),
        5 => (c"RULER_AS_GENERAL", c"RULER_AS_GENERAL_DESC"),
        6 => (c"HEIR_AS_GENERAL", c"HEIR_AS_GENERAL_DESC"),
        7 => (c"RULER_AS_ADMIRAL", c"RULER_AS_ADMIRAL_DESC"),
        _ => return Ok(Tip::default()),
    };
    Ok(Tip::new(text(loc(m, key)?)?, text(loc(m, desc)?)?))
}

pub(super) fn hostile(m: &Memory, c: Country, other: Tag) -> GResult<bool> {
    let own = i32::from(c.tag(m)?.index());
    let other = i32::from(other.index());
    if own == other {
        return Ok(false);
    }
    let special = crate::special_countries(m)?;
    if special.contains(&own) || special.contains(&other) {
        return Ok(true);
    }
    let count = c.hostile_count(m)? as usize;
    if count > super::super::TAGS {
        return Err("invalid hostile country count".to_owned().into());
    }
    let at = c.hostile(m)?;
    for i in 0..count {
        if m.i32(at + i * Country::HOSTILE_SIZE)? == other {
            return Ok(true);
        }
    }
    Ok(false)
}

fn name(m: &Memory, u: Unit) -> GResult<Vec<u8>> {
    Ok(game_string::read(m, m.call(m.vslot(u.addr(), Unit::DISPLAY_NAME)?, &[u.addr()])?)?)
}

pub(super) struct Candidate {
    pub row: Commander,
    pub source: Option<u64>,
    pub allowed: bool,
    pub tip: Tip,
    pub confirm: Option<Box<ConfirmPrompt>>,
}

pub(super) fn eligible(m: &Memory, c: Country, u: Unit, kind: MapUnitKind) -> GResult<Vec<Candidate>> {
    let mut rows = vec![];
    let company = u.company(m)?;
    if company != 0 {
        let template = m.ptr(company + 0x48)?;
        if template != 0 && m.call(m.vslot(template, 0x50)?, &[template])? as u8 != 0 {
            return Ok(rows);
        }
    }
    let rented = m.call(m.vslot(u.addr(), 0x90)?, &[u.addr()])? as u8 != 0 || m.call(m.vslot(u.addr(), 0x98)?, &[u.addr()])? as u8 != 0;
    for l in c.leaders().read(m, MAX_ROWS)? {
        if (l.kind(m)? & 1 != 0) != (kind == MapUnitKind::Navy) || (rented && (l.royal_ruler(m)? != 0 || l.royal_heir(m)? != 0)) {
            continue;
        }
        let assigned = l.unit(m)?;
        if let Some(old) = assigned {
            if old == u || old.retreating().get(m, 0)? {
                continue;
            }
            if let Some(location) = old.location(m)? {
                if hostile(m, c, location.controller(m)?)? {
                    continue;
                }
            }
        }
        let mut row = Commander::read(m, l)?;
        let mut main = [b"\xa7Y".as_slice(), &loc(m, c"LEADER")?, b"\xa7!"].concat();
        let mut confirm = None;
        if let Some(old) = assigned {
            row.name = text([row.name.as_bytes(), b" \xa7Y(", &loc(m, c"ASSIGNED")?, b")\xa7!"].concat())?;
            let mission = old.task(m)?;
            if mission != 0 && m.call(m.vslot(mission, Unit::MISSION_KIND_SLOT)?, &[mission])? as i32 == 15 {
                row.drilling = Some(trim(m, &loc(m, c"LEADER_CURRENTLY_DRILLING")?)?.into());
            }
            let label = name(m, old)?;
            let line = localized(m, c"LEADER_ASSIGNED_TO_UNIT", [(c"UNIT", Text(&label))])?;
            main.extend(b"\n\xa7R");
            main.extend(line.as_bytes());
            main.extend(b"\xa7!");
        }
        main.push(b'\n');
        let (ok, main) = game_string::written(m, |out| {
            game_string::append_checked(m, out, &main)?;
            let take = native_leaders::MAY_TAKE.call(m, [l.addr(), u.addr(), out])?;
            if take as u8 != 0 && assigned.is_some() {
                native_leaders::MAY_LEAVE.call(m, [l.addr(), out])
            } else {
                Ok(take)
            }
        })?;
        let allowed = ok as u8 != 0;
        let delayed = if allowed {
            if let Some(old) = assigned {
                let province = place(m, u.location(m)?.ok_or_else(|| "missing army location".to_string())?)?;
                confirm = Some(Box::new(ConfirmPrompt {
                    title: text(loc(m, c"CONFIRM_REASSIGN_LEADER_TITLE")?)?,
                    body: localized(
                        m,
                        c"CONFIRM_REASSIGN_LEADER_DESC",
                        [(c"UNIT", Text(&name(m, old)?)), (c"TARGET", Text(&name(m, u)?)), (c"PROVINCE", Text(province.as_bytes()))],
                    )?,
                }));
            }
            text(loc(m, c"SELECT_LEADER")?)?
        } else {
            GameText::empty()
        };
        rows.push(Candidate { row, source: assigned.map(|v| v.id(m)).transpose()?, allowed, tip: Tip::new(text(main)?, delayed), confirm });
    }
    Ok(rows)
}
