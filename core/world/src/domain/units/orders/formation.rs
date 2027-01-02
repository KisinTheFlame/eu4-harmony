//! The single unit and template views create an empty unit before transferring
//! regiments. Reserve its identity only at dispatch, under the game's lock.
use super::*;
const LOCK: usize = 0x23587e0;
const TYPE: usize = 0x2340150;
const NEXT: usize = 0x2340154;
const CREATE: usize = 0x1c4dd58;
static ACQUIRE: CheckedCall<1> = CheckedCall::direct(0x1474ce7, "e8 34 cb 10 00", "Lock the unit ID counter");
static EXILED: CheckedCall<1> = CheckedCall::direct(0x1474e3f, "e8 5c 4e c2 fe", "Exile state for a new unit");
static REFUSAL: CheckedCall<1> = CheckedCall::direct(0x14829ad, "e8 ee fe ff ff", "Missing second regiment");
pub(super) fn points() -> Vec<Point> {
    vec![
        ACQUIRE.point(),
        EXILED.point(),
        REFUSAL.point(),
        Point::keep(0x1474cc2, "48 8b 0d 17 3b ee 00", "Unit identity lock").uses(&[LOCK]),
        Point::keep(0x1474cec, "44 8b 05 61 b4 ec 00", "Unit identity counter").uses(&[NEXT]),
        Point::keep(0x1474cf5, "0f b7 0d 54 b4 ec 00", "Unit identity type").uses(&[TYPE]),
        Point::keep(0x1474d06, "81 c1 68 12 00 00", "Unit type offset").uses(&[0x1268]),
        Point::keep(0x1474d0c, "44 89 05 41 b4 ec 00", "Reserve a unit identity").uses(&[NEXT]),
        Point::keep(0x1474d1d, "c6 00 00", "Release the unit identity lock"),
        Point::keep(0x1474e5a, "4c 8d 0d f7 8e 7d 00", "Create an empty unit").uses(&[CREATE]),
        Point::keep(0x1474ee1, "c7 46 44 d9 29 00 00", "New unit order").uses(&[0x29d9]),
        Point::keep(0x1474d56, "b9 a0 00 00 00", "New unit order size").uses(&[0xa0]),
        Point::keep(0x1474ef3, "48 89 4e 50 44 89 46 58 48 89 56 5c", "Country, province and new identity").uses(&[0x50, 0x58, 0x5c]),
        Point::keep(0x1474e92, "88 46 64 8b 84 24 80 00 00 00 89 46 6c 0f b6 44 24 70 88 46 70", "Unit kind and movement").uses(&[0x64, 0x6c, 0x70]),
        Point::keep(
            0x1474eae,
            "88 5e 65 48 8b 5c 24 78 44 88 7e 66 4c 8b 7c 24 30 44 88 6e 67 4c 8b 6c 24 38 44 89 66 68",
            "Exile, attachment and fleet options",
        )
        .uses(&[0x65, 0x66, 0x67, 0x68]),
        Point::keep(0x1474f07, "48 89 86 80 00 00 00", "Mission settings in a new unit order").uses(&[0x80]),
        Point::keep(0x1474f1d, "48 c7 86 90 00 00 00 02 00 00 00", "New unit repair threshold").uses(&[0x90]),
        Point::keep(0x1474f3e, "48 89 86 98 00 00 00", "New unit company identity").uses(&[0x98]),
        Point::keep(0x1474d9b, "0f b6 87 06 02 00 00", "Movement state carried to a new unit").uses(&[Unit::MOVEMENT_STATE]),
        Point::keep(0x1474da6, "48 8b 87 f8 00 00 00", "Unit movement origin").uses(&[Unit::ORIGIN]),
        Point::keep(0x1474dc5, "48 8b 87 f0 00 00 00", "Unit movement destination").uses(&[Unit::DESTINATION]),
        Point::keep(0x1474e34, "44 0f b6 bf 0e 02 00 00", "Attachment permission").uses(&[Unit::ALLOW_ATTACH]),
        Point::keep(0x1474f4a, "8b 45 10 89 86 90 00 00 00 8b 45 14 89 86 94 00 00 00", "Copy fleet settings to the new unit").uses(&[0x90, 0x94]),
    ]
}

pub(super) fn choice(m: &Memory, u: Unit, id: MapUnitId) -> GResult<Choice> {
    let action = Action::NewUnit;
    let count = u.regiments().len(m, MAX_ROWS)?;
    let (allowed, reason) = game_string::written(m, |out| {
        game_string::append_checked(m, out, &game_string::localized(m, c"NEW_UNIT_DRO".as_ptr() as usize)?)?;
        if count <= 1 {
            REFUSAL.target().call(m, [out])?;
            Ok(0)
        } else {
            tooltips::UNIT_CAN_REORGANIZE.call(m, [u.addr(), 0, out])
        }
    })?;
    let enabled = allowed as u8 != 0;
    let command = enabled.then(|| Command {
        created: None,
        transfer: Box::default(),
        action,
        areas: Box::default(),
        targets: Box::new([id]),
        previous: count as u64,
        written: GameText::empty(),
    });
    Ok(Choice { action, enabled, active: false, command, help: text(tooltips::localized(m, c"NEW_UNIT")?)?, delayed: text(reason)?, confirm: None })
}

fn reserve(m: &Memory) -> GResult<u64> {
    let lock = m.ptr(m.at(LOCK))?;
    ACQUIRE.target().call(m, [lock])?;
    let result = (|| -> GResult<u64> {
        let kind = u32::from(m.u16(m.at(TYPE))?) + 0x1268;
        let id = m.u32(m.at(NEXT))?.checked_add(1).ok_or("unit identity overflow".to_string())?;
        m.write(m.at(NEXT), &id.to_le_bytes())?;
        Ok((u64::from(id) << 32) | u64::from(kind))
    })();
    m.write(lock, &[0])?;
    result
}

#[repr(C)]
struct Create {
    class: usize,
    marker: u64,
    flags: u64,
    name: [usize; 4],
    stamp: i32,
    zero: [u8; 8],
    token: u32,
    sender: u64,
    country: u64,
    province: i32,
    id: [u32; 2],
    naval: u8,
    exiled: u8,
    attach: u8,
    mothballed: u8,
    destination: i32,
    origin: i32,
    movement: u8,
    reserved: [u8; 15],
    settings: usize,
    settings_marker: u64,
    repair: i32,
    aggression: i32,
    company: u64,
}

pub(super) struct NewUnit<'m> {
    pub id: MapUnitId,
    pub command: NativeCommand<'m>,
}
pub(super) fn create<'m>(m: &'m Memory, u: Unit, kind: MapUnitKind) -> GResult<NewUnit<'m>> {
    let naval = kind == MapUnitKind::Navy;
    let province = u.location(m)?.ok_or_else(|| "missing new unit location".to_owned())?.id(m)?;
    let place = |at| -> GResult<i32> {
        match Province::from_addr(m.ptr(u.addr() + at)?) {
            Some(p) => Ok(p.id(m)?),
            None => Ok(0),
        }
    };
    let company = u.company(m)?;
    let settings = u.addr() + Unit::FLEET_SETTINGS;
    let mut order = Create {
        class: m.at(CREATE),
        marker: 0x165,
        flags: 0,
        name: game_string::empty(),
        stamp: -1,
        zero: [0; 8],
        token: 0x29d9,
        sender: 0xffff,
        country: u.owner(m)?.0,
        province,
        id: [0; 2],
        naval: naval as u8,
        exiled: EXILED.target().call(m, [u.addr()])? as u8,
        attach: controls::allow_attach(m, u)? as u8,
        mothballed: (naval && u.mothballed(m)?) as u8,
        destination: place(Unit::DESTINATION)?,
        origin: place(Unit::ORIGIN)?,
        movement: u.movement_state(m)?,
        reserved: [0; 15],
        settings: m.at(controls::SETTINGS_CLASS),
        settings_marker: 0x165,
        repair: if naval { m.i32(settings + 0x10)? } else { 2 },
        aggression: if naval { m.i32(settings + 0x14)? } else { 0 },
        company: if company != 0 { m.u64(company + 0x10)? } else { 0 },
    };
    let id = reserve(m)?;
    order.id = [id as u32, (id >> 32) as u32];
    let written = crate::commands::text(m, &raw mut order as usize)?;
    let command = NativeCommand::from_written(m, &written).map_err(|e| format!("invalid new unit order {e:?}"))?;
    Ok(NewUnit { id: MapUnitId { kind, id }, command })
}

#[test]
fn new_unit_order_layout() {
    assert_eq!(size_of::<Create>(), 0xa0);
    assert_eq!(std::mem::offset_of!(Create, id), 0x5c);
    assert_eq!(std::mem::offset_of!(Create, settings), 0x80);
}
