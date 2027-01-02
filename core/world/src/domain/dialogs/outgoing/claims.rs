//! The two claim pickers both send a province, including the state picker.
use super::*;
use eu4_harmony_core_native::containers;
const AREA_LABEL: usize = 0x68;
const IDS: usize = 0x88;
const END: usize = 0x90;
static CAN_CLAIM: CheckedCall<4> = CheckedCall::direct(0x1075487, "e8 14 d4 9a ff", "provinces eligible for a claim");
static AREAS: CheckedCall<3> = CheckedCall::direct(0x10784c8, "e8 33 f4 52 ff", "states eligible for a claim");
static DEVELOPMENT: CheckedCall<3> = CheckedCall::direct(0x1074f41, "e8 ba 83 81 ff", "development in a claimable state");

pub(super) fn points() -> Vec<Point> {
    vec![
        CAN_CLAIM.point(),
        AREAS.point(),
        DEVELOPMENT.point(),
        Point::keep(0x1074f11, "49 8d 55 68", "state name on a claim row").uses(&[AREA_LABEL]),
        Point::keep(0x1078a42, "4d 8b 9a 88 00 00 00", "first province in the state").uses(&[IDS]),
        Point::keep(0x1078a58, "49 3b 92 90 00 00 00", "end of state provinces").uses(&[END]),
    ]
}

// The collector only reserves when capacity is below half the owned
// province count, then appends at most one area per owned province.
// The caller supplies the entire buffer. No allocation or virtual call is needed.
#[repr(C)]
struct Areas {
    table: usize,
    data: usize,
    capacity: i32,
    count: i32,
}

pub(super) fn choices(m: &Memory, ctx: &Ctx, recipient: Country, key: &Action) -> GResult<Box<[Claim]>> {
    let count = containers::bounded(recipient.owned_count(m)?, crate::MAX_PROVINCES)?;
    let map = crate::province_array(m, ctx.world)?;
    let mut rows = Vec::new();
    if key.token == STATE_CLAIM {
        let mut data = vec![0usize; count];
        let mut areas = Areas { table: 0, data: data.as_mut_ptr() as usize, capacity: count as i32, count: 0 };
        AREAS.target().call(m, [key.from as usize, key.to as usize, std::ptr::from_mut(&mut areas) as usize])?;
        let n = containers::bounded(areas.count, count)?;
        for &area in &data[..n] {
            let begin = m.ptr(area + IDS)?;
            let end = m.ptr(area + END)?;
            let len = containers::span(begin, end, 4, crate::MAX_PROVINCES)?;
            for i in 0..len {
                let Some(province) = ProvinceId::new(m.u32(begin + 4 * i)?) else { continue };
                let Some(p) = map.get(province.get() as usize) else { continue };
                if p.owner(m)?.0 != key.to || p.claims().read(m, 32768)?.contains(&ctx.player) {
                    continue;
                }
                let mut amount = 0i32;
                DEVELOPMENT.target().call(m, [area, std::ptr::from_mut(&mut amount) as usize, key.to as usize])?;
                rows.push(Claim { province, name: text(game_string::read(m, area + AREA_LABEL)?)?, development: amount / 1000 });
                break;
            }
        }
    } else {
        let data = recipient.owned(m)?;
        for i in 0..count {
            let Some(province) = ProvinceId::new(m.u32(data + i * 4)?) else { continue };
            let Some(p) = map.get(province.get() as usize) else { continue };
            if p.owner(m)?.0 != key.to || CAN_CLAIM.target().call(m, [p.addr(), key.from as usize, 0, 1])? as u8 == 0 {
                continue;
            }
            let Some(g) = p.geometry(m)? else { continue };
            let d = crate::domain::development(m, p)?;
            rows.push(Claim { province, name: text(g.name().read(m)?)?, development: d.tax + d.production + d.manpower });
        }
    }
    rows.sort_by(|a, b| a.name.as_bytes().cmp(b.name.as_bytes()).then(a.province.cmp(&b.province)));
    Ok(rows.into_boxed_slice())
}
