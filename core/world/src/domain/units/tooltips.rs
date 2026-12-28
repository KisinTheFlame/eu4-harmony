//! Unit descriptions are complete before the card leaves the simulation thread.
use super::*;
use crate::{domain::builders, Country};
use eu4_harmony_core_native::{objects::UnitType, points::GameFunction};
use std::ffi::CStr;
const CAVALRY_RATIO: i32 = 299;

const REGIMENT_ORIGIN_TIP: GameFunction<2> = GameFunction::at(0xae5630);
const REGIMENT_STATS_TIP: GameFunction<2> = GameFunction::at(0xae7cf0);
const MODEL_MAINTENANCE: GameFunction<4> = GameFunction::at(0x3c5c40);
const REGIMENT_MAINTENANCE: GameFunction<4> = GameFunction::at(0x3c5d20);
const DISBAND_UNIT_DELAYED: GameFunction<2> = GameFunction::at(0x147fd60);
pub(super) const UNIT_PROVIDER: usize = 0x1d86d60;
pub(in crate::domain) const LEADER_SUMMARY_TIP: GameFunction<2> = GameFunction::at(0x865190);
const CHOOSE_LEADER_ELIGIBILITY: GameFunction<2> = GameFunction::at(0x1481dc0);
pub(super) const UNIT_CAN_REORGANIZE: GameFunction<3> = GameFunction::at(0xd45de0);
pub(in crate::domain) const FORMAT_REASON_LINE: GameFunction<3> = GameFunction::at(0x14bbc00);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(REGIMENT_ORIGIN_TIP, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Regiment origin"),
        Point::keep(REGIMENT_STATS_TIP, "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57", "Regiment and ship statistics"),
        Point::keep(MODEL_MAINTENANCE, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20 57", "Maintenance by unit type"),
        Point::keep(REGIMENT_MAINTENANCE, "4c 8b dc 49 89 5b 08 57 48 81 ec 00 01 00 00 49", "Regiment maintenance including company modifiers"),
        Point::keep(DISBAND_UNIT_DELAYED, "48 89 5c 24 20 48 89 54 24 10 55 56 57 41 54 41", "Disband unit delayed tooltip"),
        Point::keep(LEADER_SUMMARY_TIP, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10 55", "Assigned leader summary"),
        Point::keep(CHOOSE_LEADER_ELIGIBILITY, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 20 55", "Unit leader selection eligibility and reasons"),
        Point::keep(UNIT_CAN_REORGANIZE, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "Unit reorganization eligibility"),
        Point::keep(0x145d438, "81 38 2b 01 00 00", "Cavalry ratio in the reorganization window").uses(&[CAVALRY_RATIO as usize]),
        Point::keep(0x146e586, "48 8d 4d 60", "Reorganization compares the unit type key").uses(&[UnitType::NAME]),
        Point::keep(FORMAT_REASON_LINE, "48 89 5c 24 08 55 48 8b ec 48 81 ec 80 00 00 00", "Format a unit order requirement"),
        Point::keep(0x14640b8, "48 8d 05 a1 2c 92 00", "Selected unit provider").uses(&[UNIT_PROVIDER]),
        Point::keep(0x147fda7, "48 8b 49 08 48 8b 01 ff 50 08", "Disband reads the selected unit provider").uses(&[8]),
        Point::keep(0x9a170, "48 8b 41 08 c3", "Read the unit from its provider").uses(&[8]),
        Point::keep(0x9b120, "48 8b 41 10 c3", "Read the unit provider context").uses(&[0x10]),
        Point::keep(0x1482407, "ff 52 50", "Is an assigned leader").uses(&[0x50]),
        Point::keep(0x148870b, "ff 92 60 01 00 00", "Units already being built").uses(&[0x160]),
        Point::keep(0x1488864, "ff 90 90 00 00 00", "Unit is rented out").uses(&[0x90]),
        Point::keep(0x1488874, "ff 90 98 00 00 00", "Unit has an outstanding rental offer").uses(&[0x98]),
        Point::keep(0x1468c7f, "48 8b 48 48 8b 41 58", "Army company and its manpower").uses(&[Unit::COMPANY, 0x58]),
        Point::keep(0x144cf0b, "48 63 58 54", "Full complement of a unit type").uses(&[0x54]),
        Point::keep(0x144cf26, "ff 50 68", "Check for sailors").uses(&[0x68]),
        Point::keep(0x144d4e4, "ff 50 60", "Use regiment maintenance").uses(&[0x60]),
        Point::keep(0x144d509, "49 8b 4e 40 48 8b 01 ff 50 68", "Parent army of a regiment").uses(&[0x40, 0x68]),
        Point::keep(0x144d54a, "45 8b 4e 64 44 8b 40 10", "Maintenance category and special unit kind").uses(&[0x64, UnitType::KIND]),
        Point::keep(0x144d578, "48 83 c1 58 41 b8 5e 01 00 00", "Flagship maintenance modifier").uses(&[0x58, 0x15e]),
    ]
}

pub(super) fn localized(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}

pub(super) fn reorg_tips(m: &Memory, country: Country, kind: MapUnitKind) -> GResult<[GameText; 7]> {
    use crate::{economy::Value, modifiers};
    let mut tips = <[GameText; 7]>::default();
    for (index, key) in [c"INFANTRY", c"CAVALRY", c"ARTILLERY", c"HEAVY_SHIP", c"LIGHT_SHIP", c"GALLEY", c"TRANSPORT"].into_iter().enumerate() {
        if (index < 3) != (kind == MapUnitKind::Army) {
            continue;
        }
        let mut lines = localized(m, key)?;
        if index == 1 {
            // Country values include base_values. Vanilla supplies 0.5 there.
            let limit = modifiers::value(m, modifiers::values(m, country.addr())?, CAVALRY_RATIO)?;
            let percent = limit.wrapping_mul(100) / 1000;
            lines.push(b'\n');
            lines.extend(crate::economy::localized(m, c"CAV_TO_INF_RATIO", [(c"MAX", Value::Integer(percent))])?.as_bytes());
        }
        tips[index] = trim(m, &lines)?;
    }
    Ok(tips)
}

fn append_line(target: &mut Vec<u8>, line: &[u8]) {
    if !target.is_empty() && !line.is_empty() && !target.ends_with(b"\n") && !line.starts_with(b"\n") {
        target.push(b'\n');
    }
    target.extend_from_slice(line);
}

pub(super) fn red_dash(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    let reason = localized(m, key)?;
    let (_, line) = game_string::with_string(m, &reason, |msg| game_string::written(m, |out| FORMAT_REASON_LINE.call(m, [out, msg, 0])))?;
    Ok(line)
}

pub(super) fn description(m: &Memory, action: Action, reason: Vec<u8>) -> GResult<GameText> {
    let mut delayed = match action {
        Action::Merge => localized(m, c"MERGE_UNITS_DRO")?,
        Action::Consolidate { .. } => localized(m, c"CONSOLIDATE_BUTTON2")?,
        Action::Embark => localized(m, c"CONNECT_TO_SHIP_DESC")?,
        Action::DetachSiege => {
            let mut desc = localized(m, c"DETSIEG_EXPL")?;
            desc.extend(localized(m, c"DETSIEG_HOLD_SHIFT")?);
            desc
        }
        Action::ChooseAttachment => localized(m, c"UNIT_ATTACH_DESC")?,
        Action::DetachSpecial => localized(m, c"DETMER_EXPL")?,
        Action::AutoTransport => localized(m, c"AUTO_TRANSFER_MODE_DESC")?,
        Action::Mothball => localized(m, c"MOTHBALL_DESC")?,
        Action::Attack => localized(m, c"UNIT_ATTACK_NATIVES_DESC")?,
        Action::Upgrade => localized(m, c"UPGRADE_SHIPS_DESC")?,
        _ => return text(reason),
    };
    append_line(&mut delayed, &reason);
    text(delayed)
}

pub(super) fn disband(m: &Memory, unit: Unit, reason: Vec<u8>) -> GResult<Vec<u8>> {
    // This formatter only asks the provider for its unit. Neither object
    // outlives the call or points at the interface.
    let provider = [m.at(UNIT_PROVIDER), unit.addr()];
    let source = [0usize, provider.as_ptr() as usize];
    let (_, mut delayed) = game_string::written(m, |out| DISBAND_UNIT_DELAYED.call(m, [source.as_ptr() as usize, out]))?;
    append_line(&mut delayed, &reason);
    Ok(delayed)
}

fn choose_leader_eligibility(m: &Memory, u: Unit, out: usize) -> GResult<bool> {
    // The base check only tests the context for presence. It reads the unit through the other getter.
    let provider = [m.at(UNIT_PROVIDER), u.addr(), u.addr()];
    let source = [0usize, provider.as_ptr() as usize];
    Ok(CHOOSE_LEADER_ELIGIBILITY.call(m, [source.as_ptr() as usize, out])? as u8 != 0)
}

pub(super) fn may_choose(m: &Memory, u: Unit) -> GResult<bool> {
    choose_leader_eligibility(m, u, 0)
}

pub(super) fn leader(m: &Memory, unit: Unit) -> GResult<Tip> {
    let (_, delayed) = game_string::written(m, |out| {
        match unit.leader(m)? {
            Some(l) if m.call(m.vslot(l.addr(), Leader::REAL)?, &[l.addr()])? as u8 != 0 => {
                LEADER_SUMMARY_TIP.call(m, [l.addr(), out])?;
            }
            _ => game_string::localize_into(m, out, c"SELECT_LEADER".as_ptr() as usize, 0, 0)?,
        }
        choose_leader_eligibility(m, unit, out)
    })?;
    Ok(Tip::new(text(localized(m, c"LEADER")?)?, text(delayed)?))
}

pub(super) fn conform(m: &Memory, ctx: &World, owner: Country, u: Unit, kind: MapUnitKind) -> GResult<Choice> {
    let army = kind == MapUnitKind::Army;
    let at = u.addr();
    let mut delayed = localized(m, if army { c"CONFORM_TO_TEMPLATE_ARMY_DESC" } else { c"CONFORM_TO_TEMPLATE_NAVY_DESC" })?;
    let mut enabled = true;
    let mut refuse = |key: &CStr| -> GResult<()> {
        enabled = false;
        append_line(&mut delayed, &red_dash(m, key)?);
        Ok(())
    };
    if u.owner(m)? != ctx.player.seen_as() {
        refuse(c"CANNOT_PERFORM_ACTION_NOT_YOUR_UNIT")?;
    }
    if u.retreating().get(m, 1)? {
        refuse(c"UNIT_IS_SHATTERED")?;
    }
    if m.call(m.vslot(at, 0x160)?, &[at])? as i32 > 0 {
        refuse(c"ALREADY_BULDING_TO_UNIT")?;
    }
    if !builders::has_local_template(m, owner, army)? {
        refuse(if army { c"NO_TEMPLATES_ARMY" } else { c"NO_TEMPLATES_NAVY" })?;
    }
    if m.call(m.vslot(at, 0x90)?, &[at])? as u8 != 0 {
        refuse(c"NO_CONFORM_TO_TEMPLATE_CONDOTTIERI")?;
    } else if m.call(m.vslot(at, 0x98)?, &[at])? as u8 != 0 {
        refuse(c"NO_CONFORM_TO_TEMPLATE_PENDING_CONDOTTIERI")?;
    }
    if u.company(m)? != 0 {
        refuse(c"NO_CONFORM_TO_TEMPLATE_MERCENARY_COMPANY")?;
    }
    if movement::locked(m, u)? {
        refuse(if army { c"NO_CONFORM_TO_TEMPLATE_MOVE_LOCKED" } else { c"NO_CONFORM_TO_TEMPLATE_MOVE_LOCKED_NAVY" })?;
    }
    if u.battle(m)?.is_some() {
        refuse(if army { c"NO_TEMPLATES_IN_COMBAT" } else { c"NO_TEMPLATES_IN_COMBAT_NAVY" })?;
    }
    if army && u.fleet(m)?.is_some() {
        refuse(c"ARMY_IS_EMBARKED")?;
    } else if !army && u.aboard().count(m)? > 0 {
        refuse(c"NAVY_HAS_UNITS_EMBARKED")?;
    }
    Ok(Choice {
        confirm: None,
        action: Action::ConformToTemplate,
        enabled,
        active: false,
        help: text(localized(m, c"CONFORM_TO_TEMPLATE")?)?,
        delayed: text(delayed)?,
        command: None,
    })
}

pub(super) fn selection(m: &Memory, selected: &[(MapUnitId, Unit)], page: &mut Snapshot) -> GResult<bool> {
    let pair = |title, description| -> GResult<Tip> { Ok(Tip::new(text(localized(m, title)?)?, text(localized(m, description)?)?)) };
    page.deselect_all = pair(c"DESELECT_ALL", c"DESELECT_ALL_DESC")?;
    page.close_unit = pair(c"CLOSE_UNIT_VIEW", c"CLOSE_TROOP_WINDOW")?;
    page.center_unit = text(localized(m, c"CLICK_TO_CENTER")?)?.into();
    page.reorg_select = text(localized(m, c"CLICK_TO_SELECT_UNIT")?)?.into();
    let mut select = localized(m, c"RIGHT_CLICK_TO_CENTER")?;
    append_line(&mut select, &localized(m, c"HOLD_SHIFT_TO_DESELECT_UNIT")?);
    page.select_unit = Tip::new(text(localized(m, c"SELECT_THIS_UNIT")?)?, text(select)?);
    let mut delayed = localized(m, c"REORGANISE_UNITS_DRO")?;
    let reason = reorganize(m, selected)?;
    if let Some(line) = &reason {
        append_line(&mut delayed, line);
    }
    page.reorganize = Tip::new(text(localized(m, c"REORGANIZE_UNITS")?)?, text(delayed)?);
    Ok(reason.is_none())
}

pub(super) fn reorganize(m: &Memory, selected: &[(MapUnitId, Unit)]) -> GResult<Option<Vec<u8>>> {
    let refuse = |key| red_dash(m, key).map(Some);
    let &[(first, a), (second, b)] = selected else {
        return refuse(c"REORGANIZE_WRONG_NUMBER_OF_UNITS");
    };
    if first.kind != second.kind {
        return refuse(c"REORGANIZE_WRONG_NUMBER_OF_UNITS");
    }
    if a.location(m)? != b.location(m)? {
        return refuse(c"NO_REORGANISE_UNITS_DIFFERENT_LOCATION");
    }
    let companies = [a.company(m)?, b.company(m)?];
    if companies == [0, 0] && a.contexts().get(m, 0)? != b.contexts().get(m, 0)? {
        return refuse(c"CANT_SPLIT_WHILE_TRANSFER");
    }
    for (u, company) in [a, b].into_iter().zip(companies) {
        if company == 0 {
            let (allowed, reason) = game_string::written(m, |out| UNIT_CAN_REORGANIZE.call(m, [u.addr(), 0, out]))?;
            if allowed as u8 == 0 {
                return Ok(Some(reason));
            }
        }
    }
    if first.kind == MapUnitKind::Navy && a.mothballed(m)? != b.mothballed(m)? {
        return refuse(c"MERGE_MOTHBALLED");
    }
    if a.exiled(m)? != b.exiled(m)? {
        return refuse(c"UNIT_EXILE_DESC");
    }
    if companies != [0, 0] {
        return refuse(c"CANT_MERGE_MERCENARY_COMPANY");
    }
    Ok(None)
}

fn personnel(current: i32, maximum: i32, ship: bool) -> String {
    let divisor = if ship { 1000 } else { 1 };
    let filled = i64::from(current) * i64::from(maximum) / 1000;
    format!("{}/{}", filled / divisor, i64::from(maximum) / divisor)
}

fn maintenance(m: &Memory, country: Country, r: Regiment, kind: usize) -> GResult<i32> {
    let at = r.addr();
    let mut cost = 0i32;
    if m.call(m.vslot(at, 0x60)?, &[at])? as u8 != 0 {
        // The regiment calculation accepts a null company for regular armies.
        let parent = m.ptr(at + 0x40)?;
        let army = if parent == 0 { 0 } else { m.call(m.vslot(parent, 0x68)?, &[parent])? };
        let company = if army == 0 { 0 } else { m.ptr(army + Unit::COMPANY)? };
        REGIMENT_MAINTENANCE.call(m, [country.addr(), &raw mut cost as usize, at, company])?;
    } else {
        MODEL_MAINTENANCE.call(m, [country.addr(), &raw mut cost as usize, kind, r.special_category(m)? as usize])?;
        let design = r.flagship_design(m)?;
        if design != 0 && m.u8(design + 0x50)? == 0 {
            cost = cost.saturating_add(crate::modifiers::value(m, design + 0x58, 0x15e)?);
        }
    }
    Ok(cost)
}

pub(super) fn subunit(m: &Memory, country: Country, r: Regiment, model: UnitType, strength: i32, kind: usize) -> GResult<Tip> {
    let (_, main) = game_string::written(m, |out| REGIMENT_ORIGIN_TIP.call(m, [r.addr(), out]))?;
    let (_, mut delayed) = game_string::written(m, |out| REGIMENT_STATS_TIP.call(m, [r.addr(), out]))?;
    let maximum = m.i32(model.addr() + 0x54)?;
    if maximum > 0 {
        if !delayed.is_empty() {
            if !delayed.ends_with(b"\n") {
                delayed.push(b'\n');
            }
            if !delayed.ends_with(b"\n\n") {
                delayed.push(b'\n');
            }
        }
        let ship = m.call(m.vslot(r.addr(), 0x68)?, &[r.addr()])? as u8 != 0;
        delayed.extend(localized(m, if ship { c"sailors" } else { c"manpower" })?);
        delayed.extend(b": \xa7Y");
        delayed.extend(personnel(strength, maximum, ship).as_bytes());
        delayed.extend(b"\xa7!");
    }
    let cost = maintenance(m, country, r, kind)?;
    append_line(&mut delayed, &localized(m, c"MAINTENANCE")?);
    delayed.extend(b": \xa7Y");
    delayed.extend(format!("{:.2}", f64::from(cost) / 1000.0).as_bytes());
    delayed.extend(b"\xa7W");
    delayed.extend(localized(m, c"MAINTENANCE_DUC")?);
    Ok(Tip::new(text(main)?, text(delayed)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_preserve_native_line_breaks_and_game_text() {
        let mut out = b"\xa7YHelp\xa7!".to_vec();
        for line in [b"".as_slice(), b"first\n", b"second", b"\nthird\n"] {
            append_line(&mut out, line);
        }
        assert_eq!(out, b"\xa7YHelp\xa7!\nfirst\nsecond\nthird\n");
    }

    #[test]
    fn manpower_and_sailors_use_distinct_scales() {
        assert_eq!(personnel(875, 1000, false), "875/1000");
        assert_eq!(personnel(875, 200_000, true), "175/200");
    }
}
