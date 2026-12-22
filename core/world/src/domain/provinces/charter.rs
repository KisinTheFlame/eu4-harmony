//! A charter is a diplomatic offer. The temporary action belongs to the
//! simulation's panel enumeration and never crosses a publication boundary.
use super::*;
use crate::domain::foreign::diplomacy::{Panel, COMMAND_DESTROY};
use eu4_harmony_core_native::{
    layout::NativeObject,
    objects::{diplomacy::classes, DiplomaticAction},
};

const PRICE: usize = 0x40;
const LOCATION: usize = 0x44;

pub(super) fn points() -> Vec<Point> {
    vec![Point::keep(0x471b21, "8b 81 14 02 00 00 41 89 40 40 8b 81 10 02 00 00 41 89 40 44", "charter price and province").uses(&[PRICE, LOCATION])]
}

fn prepare(m: &Memory, panel: &Panel<'_>, id: ProvinceId, price: i32) -> GResult<Option<DiplomaticAction>> {
    let mut selected = None;
    for &a in &panel.actions {
        if crate::commands::type_name(m, a.kind_token(m)?).as_deref() == Some("charter_company") && a.offer(m)? && selected.replace(a).is_some() {
            return Ok(None);
        }
    }
    if let Some(a) = selected {
        m.write(a.addr() + PRICE, &price.to_le_bytes())?;
        m.write(a.addr() + LOCATION, &id.get().to_le_bytes())?;
    }
    Ok(selected)
}
pub(super) fn capture(m: &Memory, ctx: &Ctx, page: &mut Page) -> GResult<()> {
    if page.choices.iter().any(|c| c.action == Action::Occupation) {
        page.put(Field::TransferTitle, game_string::localized(m, c"TRANSFER_OCCUPATION_TITLE".as_ptr() as usize)?)?;
    }
    if page.actor == page.owner || !page.owner.normal() {
        return Ok(());
    }
    let title = game_string::localized(m, c"CHARTER_COMPANYTITLE".as_ptr() as usize)?;
    page.put(Field::CharterTitle, &title)?;
    let Some(price) = page.query.charter else { return Ok(()) };
    let panel = Panel::list(m, ctx, page.owner)?;
    let Some(a) = prepare(m, &panel, page.province, price)? else { return page.choice(Action::Charter(price), title, None) };
    let mut allowed = price >= 0 && i64::from(price) * 1000 <= i64::from(ctx.country.treasury(m)?);
    let mut tip = title;
    tip.extend(format!("  {price} ").as_bytes());
    tip.push(0xa4);
    for slot in [DiplomaticAction::OFFERED, DiplomaticAction::ALLOWED] {
        let method = a.vslot(m, slot)?;
        allowed &= m.call(method, &[a.addr(), 0, 0])? as u8 != 0;
        let why = game_string::written(m, |s| m.call(method, &[a.addr(), s, 0]))?.1;
        if !why.is_empty() && !tip.ends_with(&why) {
            tip.push(b'\n');
            tip.extend(why)
        }
    }
    page.bind(Action::Charter(price), tip, allowed.then_some(Order::Charter))
}

// Called only after evaluating the exact choice again. Create the dated
// command at dispatch so a day change alone cannot invalidate the offer.
pub(super) fn make(m: &Memory, ctx: &Ctx, page: &Page) -> GResult<Option<String>> {
    let Some(price) = page.query.charter else { return Ok(None) };
    let panel = Panel::list(m, ctx, page.owner)?;
    let Some(a) = prepare(m, &panel, page.province, price)? else { return Ok(None) };
    a.set_made(m, ctx.date)?;
    let Some(cmd) = a.make_command(m)? else { return Ok(None) };
    if !cmd.is_class(m, classes::ACTION_COMMAND)? {
        return Err("unexpected charter command".to_string().into());
    }
    let written = crate::commands::text(m, cmd.addr());
    COMMAND_DESTROY.call(m, [cmd.addr(), 1])?;
    written.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offers_bind_owner_location_and_amount() {
        let offer = |owner, id, price| {
            let mut q = Query::selected(View::Province, 8).unwrap();
            q.charter = Some(price);
            let mut p = Page::new(q, Tag(1), ProvinceId::new(id).unwrap(), Tag(owner), Tag(owner));
            p.bind(Action::Charter(price), b"offer", Some(Order::Charter)).unwrap();
            p.choices.pop().unwrap().command.unwrap()
        };
        let original = offer(3, 7, 120);
        assert_ne!(original, offer(3, 7, 121));
        assert_ne!(original, offer(3, 8, 120));
        assert_ne!(original, offer(4, 7, 120));
        assert_eq!(original.order.bytes(), 0);
    }
}
