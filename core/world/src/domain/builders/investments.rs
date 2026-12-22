use super::*;
const ROOT: usize = 0xb4286b;
const ITEMS: usize = 0x88;
const COUNT: usize = 0x94;
const INDEX: usize = 0x10;
pub(super) const AREA: usize = 0x40;
pub(super) const AREA_NAME: usize = 0x48;
static MAY: CheckedCall<5> = CheckedCall::direct(0x1343cc7, "e8 54 c8 7f ff", "Investment availability and reasons");
static PRICE: CheckedCall<5> = CheckedCall::direct(0x1343cfc, "e8 7f b8 7f ff", "Investment price");
static NAME: CheckedCall<3> = CheckedCall::direct(0xb40b76, "e8 45 d2 ff ff", "Investment title");
pub(super) fn points() -> Vec<Point> {
    vec![
        MAY.point(),
        PRICE.point(),
        NAME.point(),
        Point::keep(ROOT, "48 83 ec 20 48 8b 05 ca 95 8e 01", "Investment database load"),
        Point::keep(0xb40b25, "0f 85 65 01 00 00 49 8b be 88 00 00 00 49 63 86 94 00 00 00", "Investment list bounds").uses(&[ITEMS, COUNT]),
        Point::keep(0x1343cdb, "8b 70 20 41 8b 7d 10", "Investment number for an order").uses(&[INDEX]),
        Point::keep(0x1343ceb, "4c 8b 48 40", "Area for investment price").uses(&[AREA]),
        Point::keep(0xac2c33, "48 8b ce 48 83 c3 48", "Area name key").uses(&[AREA_NAME]),
    ]
}
fn entries(m: &Memory) -> GResult<Vec<usize>> {
    let end = m.at(ROOT) + 11;
    let db = m.ptr(end.wrapping_add_signed(m.i32(end - 4)? as isize))?;
    let mut items = Vec::new();
    if db != 0 {
        let data = m.ptr(db + ITEMS)?;
        let n = m.u32(db + COUNT)? as usize;
        if n > 4096 || n != 0 && data == 0 {
            return Err("invalid investment list".to_string().into());
        }
        for i in 0..n {
            let item = m.ptr(data + 8 * i)?;
            if item != 0 {
                items.push(item)
            }
        }
    }
    Ok(items)
}
pub(super) fn menu(m: &Memory, actor: Tag) -> GResult<Snapshot> {
    let mut items = Vec::new();
    for item in entries(m)? {
        let index = m.i32(item + INDEX)?;
        let (_, name) = game_string::written(m, |out| NAME.target().call(m, [item, out, actor.0 as usize]))?;
        items.push(Selection { query: Query::Invest(index), key: GameText::empty(), name: text(name)? });
    }
    Ok(Snapshot::Menu(items.into_boxed_slice()))
}
pub(super) fn area(m: &Memory, p: Province) -> GResult<Option<usize>> {
    if p.hidden(m)? & Province::TRADE_COMPANY_BIT == 0 {
        return Ok(None);
    }
    let Some(geometry) = p.geometry(m)? else { return Ok(None) };
    let at = m.ptr(geometry.addr() + AREA)?;
    Ok((at != 0).then_some(at))
}
pub(super) fn name(m: &Memory, area: usize) -> GResult<GameText> {
    let key = std::ffi::CString::new(game_string::read(m, area + AREA_NAME)?).map_err(|e| e.to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
pub(super) fn allowed(m: &Memory, actor: Tag, p: Province, index: i32, cost: &mut i32, out: usize) -> GResult<bool> {
    let Some(area) = area(m, p)? else { return Ok(false) };
    for item in entries(m)? {
        if m.i32(item + INDEX)? != index {
            continue;
        }
        let mut made = 0u8;
        let may = MAY.target().call(m, [actor.0 as usize, item, p.addr(), std::ptr::from_mut(&mut made) as usize, out])?;
        PRICE.target().call(m, [item, std::ptr::from_mut(cost) as usize, actor.0 as usize, area, 0])?;
        return Ok(may as u8 != 0 && made == 0);
    }
    Ok(false)
}
