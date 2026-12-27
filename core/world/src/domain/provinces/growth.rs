//! The settlement growth toggle is independent of the colony panel.
use super::*;
use crate::{
    commands::movement::HUNT_SETTING as DHARMA,
    domain::CheckedCall,
    economy::{localized, Value},
};
use eu4_harmony_core_native::objects::Construction;

#[cfg(test)]
mod tests;

const INCREASE: usize = 0x233da18;
const PROGRESS_CLASS: usize = 0x1c4bad0;
const CANCEL_COMMAND: usize = 0x1c64150;
static CONSTRUCTION: CheckedCall<2> = CheckedCall::direct(0x137a03a, "e8 51 1a 6a ff", "Settlement growth in progress");
static MAY_GROW: CheckedCall<3> = CheckedCall::direct(0x137a119, "e8 42 7f ee fe", "Settlement growth requirements");
static CHANCE: CheckedCall<2> = CheckedCall::direct(0x137a129, "e8 22 7d ee fe", "Settlement growth chance");
static PERCENT: CheckedCall<4> = CheckedCall::direct(0x137a169, "e8 b2 24 14 00", "Colored settlement growth chance");

pub(super) fn points() -> Vec<Point> {
    vec![
        CONSTRUCTION.point(),
        MAY_GROW.point(),
        CHANCE.point(),
        PERCENT.point(),
        Point::keep(0x1373c3c, "80 3d 55 c3 fc 00 00", "Dharma settlement growth switch").uses(&[DHARMA]),
        Point::keep(0x1373d13, "81 79 08 a2 38 00 00", "Settlement growth construction kind").uses(&[Construction::SETTLEMENT_GROWTH]),
        Point::keep(0x137a12e, "8b 15 e4 38 fc 00", "Development gained from settlement growth").uses(&[INCREASE]),
        Point::keep(0x2549e4, "41 89 7f 20", "Colonist assignment date").uses(&[Construction::START]),
        Point::keep(0x445e21, "48 8d 05 a8 5c 80 01 48 89 46 10", "Settlement growth description").uses(&[PROGRESS_CLASS, Construction::DESCRIPTION]),
        Point::method(PROGRESS_CLASS, construction::PROGRESS_TIP, 0x261640, "Describe a traveling or working settlement colonist"),
        Point::keep(0x1386107, "4c 8d 0d ea e0 8d 00", "Send colonist command for settlement growth")
            .uses(&[eu4_harmony_core_native::objects::commands_rva::SEND_COLONIST]),
        Point::method(eu4_harmony_core_native::objects::commands_rva::SEND_COLONIST, 0x20, 0x446140, "Read settlement growth on a send colonist command"),
        Point::keep(0x138614c, "c7 40 44 ca 28 00 00", "Send colonist token for settlement growth"),
        Point::keep(0x138616c, "c6 43 60 01", "Send colonist with settlement growth enabled"),
        Point::keep(0x13862ce, "48 8d 15 7b de 8d 00", "Cancel colonist command for settlement growth").uses(&[CANCEL_COMMAND]),
        Point::method(CANCEL_COMMAND, 0x20, 0x4466b0, "Read settlement growth on a cancel colonist command"),
        Point::keep(0x13862df, "c7 40 44 09 2b 00 00", "Cancel colonist token for settlement growth"),
        Point::keep(0x13862f9, "c6 43 5c 01", "Cancel colonist with settlement growth enabled"),
    ]
}

fn description(m: &Memory, ctx: &Ctx, p: Province) -> GResult<Vec<u8>> {
    let (_, mut reasons) = game_string::written(m, |out| MAY_GROW.target().call(m, [ctx.country.addr(), p.addr(), out]))?;
    let mut chance = 0i32;
    CHANCE.target().call(m, [&raw mut chance as usize, p.addr()])?;
    let (_, percent) = game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const chance as usize, 1, 1]))?;
    let increase = m.i32(m.at(INCREASE))?.to_string();
    reasons.extend(localized(m, c"SETTLEMENT_GROWTH_DESC", [(c"CHANCE", Value::Text(&percent)), (c"INC", Value::Text(increase.as_bytes()))])?.as_bytes());
    Ok(reasons)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if page.owner.index() != page.actor.index() || ctx.country.native(m)? != 0 || !overview::dlc(m, DHARMA)? {
        return Ok(());
    }
    let active = Construction::from_addr(CONSTRUCTION.target().call(m, [p.addr(), Construction::SETTLEMENT_GROWTH])?);
    // Rebuilding the choice on confirmation rejects a cancellation if a
    // different assignment has started since the player opened the dialog.
    let action = Action::SettlementGrowth { start: active.map(|c| c.start(m)).transpose()? };
    let (main, title, body, order) = if active.is_some() {
        (c"STOP_SETTLEMENT_GROWTH", c"CONFIRM_CANCEL_SETTLEMENT_GROWTH", c"CONFIRM_CANCEL_SETTLEMENT_GROWTH_DESC", "cancel_colonist")
    } else {
        (c"START_SETTLEMENT_GROWTH", c"CONFIRM_SETTLEMENT_GROWTH", c"CONFIRM_SETTLEMENT_GROWTH_DESC", "send_colonist")
    };
    let delayed = if let Some(c) = active {
        let progress = construction::progress_tip(m, c, p)?;
        [b"\n".as_slice(), progress.main.as_bytes(), b"\n"].concat()
    } else {
        description(m, ctx, p)?
    };
    let tip = Tip::new(localized(m, main, [])?, text(delayed)?);
    if active.is_none() && MAY_GROW.target().call(m, [ctx.country.addr(), p.addr(), 0])? as u8 == 0 {
        return page.offer(action, tip, None, None);
    }
    let prompt = ConfirmPrompt { title: localized(m, title, [])?, body: localized(m, body, [(c"PROV", Value::Text(details::province_name(page)))])? };
    let fields = Block::new().tag("country", page.actor.letters()).word("location", page.province.get()).word("settlement_growth_construction", "yes");
    page.offer(action, tip, Some(write(order, fields)), Some(prompt))
}
