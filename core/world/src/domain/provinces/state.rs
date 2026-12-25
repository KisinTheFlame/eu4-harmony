use super::*;
mod descriptions;
use crate::domain::CheckedCall;
pub(super) use descriptions::{adjective, income_header, income_line, tips};
use eu4_harmony_core_native::{containers, game_heap};
static STATE_TYPES: CheckedCall<0> = CheckedCall::direct(0x135174d, "e8 be 5d 78 ff", "state view definitions");
static SELECT: CheckedCall<3> = CheckedCall::direct(0x1351760, "e8 6b 66 78 ff", "visible state views");
static DATABASE: CheckedCall<0> = CheckedCall::direct(0x13c6f97, "e8 c4 b8 77 ff", "trade company investment definitions");
static MAY: CheckedCall<5> = CheckedCall::direct(0x13c5f03, "e8 18 a6 77 ff", "trade company investment requirements");
pub(in crate::domain) static PRICE: CheckedCall<5> = CheckedCall::direct(0x1343cfc, "e8 7f b8 7f ff", "trade company investment price");
static NAME: CheckedCall<3> = CheckedCall::direct(0x13c5a8d, "e8 2e 83 77 ff", "trade company investment title");
const FIRST: usize = 0x88;
const COUNT: usize = 0x94;
const NUMBER: usize = 0x10;
const GROUP: usize = 0x40;
pub(super) fn points() -> Vec<Point> {
    let mut all = descriptions::points();
    all.extend([
        STATE_TYPES.point(),
        SELECT.point(),
        DATABASE.point(),
        MAY.point(),
        PRICE.point(),
        NAME.point(),
        Point::keep(0x13517f3, "81 f9 11 39 00 00", "metropolitan view type"),
        Point::keep(0x1351805, "81 e9 a6 2f 00 00 74 79 81 e9 53 09 00 00", "investment and holy order view types"),
        Point::keep(0x13518fc, "81 e9 12 39 00 00", "pasha view type"),
        Point::keep(0xb4294d, "48 89 b7 88 00 00 00", "investment array").uses(&[FIRST]),
        Point::keep(0xb40b32, "49 63 86 94 00 00 00", "investment count").uses(&[COUNT]),
        Point::keep(0x11a417, "41 8b 5e 10", "investment command number").uses(&[NUMBER]),
        Point::keep(0x13c625b, "48 83 c2 40", "investment category key").uses(&[GROUP]),
    ]);
    all
}
#[repr(C)]
#[derive(Default)]
struct StateTypes {
    table: usize,
    data: usize,
    capacity: u32,
    count: i32,
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let db = STATE_TYPES.target().call(m, [])?;
    if db == 0 {
        return Ok(());
    }
    let mut types = StateTypes::default();
    let result = SELECT.target().call(m, [db, &raw mut types as usize, p.addr()]);
    let views = (|| -> GResult<Vec<_>> {
        result?;
        let count = containers::bounded(types.count, 128)?;
        let mut views = Vec::new();
        for i in 0..count {
            let view = match m.u32(types.data + i * 4)? {
                0x3911 => StateView::Metropolitan,
                0x3912 => StateView::Pasha,
                0x2fa6 => StateView::Investments,
                0x38f9 => StateView::HolyOrders,
                _ => continue,
            };
            if !views.contains(&view) {
                views.push(view)
            }
        }
        Ok(views)
    })();
    if types.data != 0 {
        game_heap::delete(m, types.data, types.capacity as usize * 4)?;
    }
    page.state_views = views?;
    if page.state_views.contains(&StateView::Investments) {
        investments(m, ctx, p, page)?;
    }
    Ok(())
}
fn invest(actor: Tag, index: i32, province: ProvinceId) -> String {
    let fields = Block::new().tag("dummy", actor.letters()).word("dummy", index).word("dummy", province.get());
    write("make_trade_company_investment", Block::new().block("members", fields))
}
fn investments(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(geo) = p.geometry(m)? else { return Ok(()) };
    let area = m.ptr(geo.addr() + reads::AREA)?;
    let db = DATABASE.target().call(m, [])?;
    if area == 0 || db == 0 {
        return Ok(());
    }
    let first = m.ptr(db + FIRST)?;
    let count = containers::bounded(m.i32(db + COUNT)?, 4096)?;
    if first == 0 {
        return Ok(());
    }
    let tag = ctx.player.0 as usize;
    for slot in 0..count {
        let at = m.ptr(first + slot * size_of::<usize>())?;
        if at == 0 {
            continue;
        }
        let index = m.i32(at + NUMBER)?;
        let key = game_string::key(m, at + GROUP)?;
        let id = KEYS.hash_one(&key);
        let mut made = 0u8;
        let (allowed, reasons) = game_string::written(m, |out| MAY.target().call(m, [tag, at, p.addr(), &raw mut made as usize, out]))?;
        let mut cost = 0i32;
        PRICE.target().call(m, [at, &raw mut cost as usize, tag, area, 0])?;
        let (_, mut tip) = game_string::written(m, |out| NAME.target().call(m, [at, out, tag]))?;
        tip.push(b'\n');
        tip.extend_from_slice(&reasons);
        page.choice(Action::Invest(index), tip, (allowed as u8 != 0 && made == 0).then(|| invest(ctx.player, index, page.province)))?;
        let item = Investment { index, made: made != 0, price: text(format!("{:.2}", crate::thousandths(cost)))? };
        if let Some(group) = page.categories.iter_mut().find(|group| group.id == id) {
            group.items.push(item);
        } else {
            page.categories.push(Category { id, label: details::name(m, &key)?, items: vec![item] });
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn investments_write_country_index_then_province() {
        let actor = Tag(u32::from_le_bytes(*b"POR\0") as u64);
        assert_eq!(invest(actor, 3, ProvinceId::new(1234).unwrap()), r#"make_trade_company_investment={ members={ dummy="POR" dummy=3 dummy=1234 } }"#);
    }
}
