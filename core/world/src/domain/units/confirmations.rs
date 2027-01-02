//! Only native text and the corresponding order leave the simulation thread.
use super::*;
use crate::{
    domain::{CheckedCall, MAX_SAILORS, SAILORS},
    Country,
};

static RECOVERY: CheckedCall<2> = CheckedCall::direct(0x147cf06, "e8 c5 2b 48 ff", "Company recovery date");
static DATE: CheckedCall<2> = CheckedCall::direct(0x147cf13, "e8 08 7d 26 ff", "Format the recovery date");
static RETURNS: CheckedCall<1> = CheckedCall::direct(0x147cf64, "e8 67 f3 8c ff", "Unit can return manpower or sailors");
static ADD_RETURNS: CheckedCall<3> = CheckedCall::direct(0x147cfb2, "e8 a9 66 66 ff", "Accumulate regiment or ship returns");
static AMOUNT: CheckedCall<3> = CheckedCall::direct(0x147d4b6, "e8 55 b7 66 ff", "Format manpower or sailors returned");

pub(super) fn points() -> Vec<Point> {
    vec![
        RECOVERY.point(),
        DATE.point(),
        RETURNS.point(),
        ADD_RETURNS.point(),
        AMOUNT.point(),
        Point::keep(0x147ce4f, "ff 50 40", "Unit name for disbanding").uses(&[Unit::DISPLAY_NAME]),
        Point::keep(0x147d53f, "ff 50 50", "Disband warning for a real leader").uses(&[Leader::REAL]),
        Point::keep(0x147d552, "48 8b 40 28 f6 80 28 02 00 00 08", "Fleet leader warning at sea").uses(&[
            Province::GEOMETRY,
            ProvinceGeometry::TERRAIN,
            ProvinceGeometry::LAND as usize,
        ]),
    ]
}

pub(super) fn upgrade(m: &Memory, description: &[u8]) -> GResult<Box<ConfirmPrompt>> {
    Ok(Box::new(ConfirmPrompt::new(text(tooltips::localized(m, c"CONFIRM_UPGRADE_FLEET_TITLE")?)?, text(description.to_vec())?)))
}

pub(super) fn stop_drilling(m: &Memory, unit: Unit) -> GResult<Box<ConfirmPrompt>> {
    let name = game_string::read(m, m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?)?;
    let body = game_string::localized_with(m, c"CONFIRM_STOP_DRILLING_TEXT".as_ptr() as usize, &[(c"ARMY", &name)])?;
    Ok(Box::new(ConfirmPrompt::new(text(tooltips::localized(m, c"CONFIRM_STOP_DRILLING_TITLE")?)?, text(body)?)))
}

pub(super) fn disband(m: &Memory, owner: Country, unit: Unit, kind: MapUnitKind) -> GResult<Box<ConfirmPrompt>> {
    let name = game_string::read(m, m.call(m.vslot(unit.addr(), Unit::DISPLAY_NAME)?, &[unit.addr()])?)?;
    let mut body = game_string::localized_with(m, c"CONFIRM_DISBAND_DESC".as_ptr() as usize, &[(c"NAME", &name)])?;
    let company = unit.company(m)?;
    if company != 0 {
        let mut recovery = 0i32;
        let date = RECOVERY.target().call(m, [company, &raw mut recovery as usize])?;
        let (_, formatted) = game_string::written(m, |out| DATE.target().call(m, [date, out]))?;
        body.extend(game_string::localized_with(m, c"DISBAND_MERC_DRO".as_ptr() as usize, &[(c"DATE", &formatted)])?);
    } else if RETURNS.target().call(m, [unit.addr()])? as u8 != 0 {
        // Both native loops sum the same values. Keep one total per pool
        // and compare it with the amount that fits.
        let mut manpower = 0i32;
        let mut sailors = 0i32;
        for row in unit.regiments().read(m, MAX_ROWS)? {
            ADD_RETURNS.target().call(m, [row.addr(), &raw mut manpower as usize, &raw mut sailors as usize])?;
        }
        if manpower > 0 {
            let pool = Pool { returned: manpower, current: owner.manpower(m)?, maximum: owner.max_manpower(m)? };
            body.push(b'\n');
            body.extend(pool.describe(m, 1000, c"DISBAND_UNIT_RETURN_MANPOWER", c"DISBAND_UNIT_RETURN_MANPOWER_CAPPED")?);
        }
        if sailors > 0 {
            let pool = Pool { returned: sailors, current: m.i32(owner.addr() + SAILORS)?, maximum: m.i32(owner.addr() + MAX_SAILORS)? };
            let scale = if kind == MapUnitKind::Navy { 1 } else { 1000 };
            body.push(b'\n');
            body.extend(pool.describe(m, scale, c"DISBAND_UNIT_RETURN_SAILORS", c"DISBAND_UNIT_RETURN_SAILORS_CAPPED")?);
        }
    }
    if kind == MapUnitKind::Navy {
        if let Some(leader) = unit.leader(m)? {
            if m.call(m.vslot(leader.addr(), Leader::REAL)?, &[leader.addr()])? as u8 != 0 && at_sea(m, unit)? {
                body.push(b'\n');
                body.extend(game_string::localized_with(m, c"CONFIRM_DISBAND_WARN_LEADER".as_ptr() as usize, &[(c"LEADER", &leader.name().read(m)?)])?);
            }
        }
    }
    Ok(Box::new(ConfirmPrompt::new(text(tooltips::localized(m, c"CONFIRM_DISBAND_TITLE")?)?, text(body)?)))
}

fn at_sea(m: &Memory, unit: Unit) -> GResult<bool> {
    let Some(place) = unit.location(m)? else { return Ok(false) };
    let Some(geometry) = place.geometry(m)? else { return Ok(false) };
    Ok(geometry.terrain(m)? & ProvinceGeometry::LAND == 0)
}

struct Pool {
    returned: i32,
    current: i32,
    maximum: i32,
}

impl Pool {
    fn accepted(&self) -> i32 {
        self.returned.min(self.maximum.saturating_sub(self.current)).max(0)
    }

    fn describe(&self, m: &Memory, scale: usize, full: &std::ffi::CStr, capped: &std::ffi::CStr) -> GResult<Vec<u8>> {
        let format = |value: i32| game_string::written(m, |out| AMOUNT.target().call(m, [out, &raw const value as usize, scale])).map(|(_, bytes)| bytes);
        let accepted = self.accepted();
        let number = format(accepted)?;
        if accepted < self.returned {
            Ok(game_string::localized_with(m, capped.as_ptr() as usize, &[(c"NUMBER", &number), (c"MAX", &format(self.maximum)?)])?)
        } else {
            Ok(game_string::localized_with(m, full.as_ptr() as usize, &[(c"NUMBER", &number)])?)
        }
    }
}

#[test]
fn disband_returns_stop_at_capacity_even_when_already_over() {
    let mut pool = Pool { returned: 300, current: 700, maximum: 1000 };
    assert_eq!(pool.accepted(), 300);
    pool.current = 901;
    assert_eq!(pool.accepted(), 99);
    pool.current = 1010;
    assert_eq!(pool.accepted(), 0);
}
