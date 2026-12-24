//! Only the text-producing calls of the province dialogs run here. Their
//! constructors also reach the interface and change map highlights.
use super::*;
use crate::{
    domain::CheckedCall,
    economy::{localized, Value},
};
use eu4_harmony_core_native::objects::{Building, GreatProject, GreatProjectDef};

static CULTURE_MONTHS: CheckedCall<3> = CheckedCall::direct(0x13677fe, "e8 2d 3d 02 ff", "culture conversion duration and reasons");
static BUILDING_NAME: CheckedCall<3> = CheckedCall::direct(0x1387a2a, "e8 61 88 e5 fe", "building name for the selected province");
static DESTROY_EFFECT: CheckedCall<4> = CheckedCall::direct(0x1387a13, "e8 58 aa e5 fe", "effects of destroying a building");
static CANCEL_EFFECT: CheckedCall<4> = CheckedCall::direct(0x138744a, "e8 f1 be e5 fe", "effects of canceling a building");
const REFUND_THRESHOLD: usize = 0x233da5c;
const CANCEL_BEGIN: usize = 0x718;
const CANCEL_END: usize = 0x720;
const PROJECT_NAME: usize = 0x30;
const UPGRADE_COST: usize = 0x70;
const UPGRADE_DAYS: usize = 0x68;
const UPGRADE_BENEFITS: usize = 0x88;

pub(super) fn points() -> Vec<Point> {
    vec![
        CULTURE_MONTHS.point(),
        BUILDING_NAME.point(),
        DESTROY_EFFECT.point(),
        CANCEL_EFFECT.point(),
        Point::keep(0x13872ce, "8b 0d 88 67 fb 00", "construction progress above which half is returned").uses(&[REFUND_THRESHOLD]),
        Point::keep(0x1387423, "48 8b 81 20 07 00 00 48 2b 81 18 07 00 00", "building cancellation effects").uses(&[CANCEL_END, CANCEL_BEGIN]),
        Point::keep(0x1397203, "4c 8b 48 10 49 83 c1 30", "great project name in the dialog").uses(&[GreatProject::DEFINITION, PROJECT_NAME]),
        Point::keep(0x13970c8, "ff 50 70", "great project upgrade cost").uses(&[UPGRADE_COST]),
        Point::keep(0x1397101, "4c 8b 52 68", "great project upgrade duration").uses(&[UPGRADE_DAYS]),
        Point::keep(0x139713c, "ff 90 88 00 00 00", "great project upgrade benefits").uses(&[UPGRADE_BENEFITS]),
    ]
}

pub(super) fn culture(m: &Memory, ctx: &Ctx, p: Province, page: &Page, culture: &[u8], cost: i32) -> GResult<ConfirmPrompt> {
    let mut body =
        localized(m, c"CONFIRMCHANGECULTURETEXT", [(c"PROV", Value::Text(details::province_name(page))), (c"CULTURE", Value::Text(culture))])?.into_bytes();
    if !body.is_empty() && !body.ends_with(b"\n") {
        body.push(b'\n');
    }
    let power = localized(m, c"MON_DIP_LONG", [])?;
    let price = localized(m, c"CONFIRMCHANGECULTURECOST", [(c"COST", Value::Integer(cost)), (c"TYPE", Value::Text(power.as_bytes()))])?;
    let (months, reason) = game_string::written(m, |out| CULTURE_MONTHS.target().call(m, [ctx.country.addr(), p.addr(), out]))?;
    let time = localized(m, c"CUL_TIME_MONTHS", [(c"MONTHS", Value::Integer(months as i32)), (c"REASON", Value::Text(&reason))])?;
    body.extend_from_slice(price.as_bytes());
    body.push(b' ');
    body.extend_from_slice(time.as_bytes());
    Ok(ConfirmPrompt { title: localized(m, c"CONFIRMCHANGECULTURE", [])?, body: text(body)? })
}

fn building_name(m: &Memory, building: Building, p: Province) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| BUILDING_NAME.target().call(m, [building.addr(), out, p.addr()]))?.1)
}

pub(super) fn destroy(m: &Memory, p: Province, page: &Page, building: Building) -> GResult<ConfirmPrompt> {
    let effect = game_string::written(m, |out| DESTROY_EFFECT.target().call(m, [building.addr(), out, p.addr(), page.actor.0 as usize]))?.1;
    let name = building_name(m, building, p)?;
    let body = localized(
        m,
        c"CONFIRM_BUILDING_DESTROY",
        [(c"PROVINCE", Value::Text(details::province_name(page))), (c"BUILDING", Value::Text(&name)), (c"EFFECT", Value::Text(&effect))],
    )?;
    Ok(ConfirmPrompt { title: localized(m, c"CONFIRM_BUILDING_DESTROY_TITLE", [])?, body })
}

fn refund(progress: i32, threshold: i32) -> i32 {
    if progress > threshold {
        500
    } else {
        1000
    }
}

pub(super) fn cancel(m: &Memory, p: Province, page: &Page, building: Building, progress: i32) -> GResult<ConfirmPrompt> {
    let returned = refund(progress, m.i32(m.at(REFUND_THRESHOLD))?);
    let name = building_name(m, building, p)?;
    let mut body = localized(
        m,
        c"CANCEL_BUILDING_PROGRESS",
        [(c"BUILDING", Value::Text(&name)), (c"PROVINCE", Value::Text(details::province_name(page))), (c"PERCENTAGE_RETURNED", Value::Fixed(returned))],
    )?
    .into_bytes();
    if m.ptr(building.addr() + CANCEL_END)?.saturating_sub(m.ptr(building.addr() + CANCEL_BEGIN)?) >= size_of::<usize>() {
        let effect = game_string::written(m, |out| CANCEL_EFFECT.target().call(m, [building.addr(), out, p.addr(), page.owner.0 as usize]))?.1;
        if !effect.is_empty() {
            body.extend_from_slice(b"\n\n");
            body.extend_from_slice(localized(m, c"ON_CONSTRUCTION_CANCELED", [])?.as_bytes());
            body.push(b'\n');
            body.extend_from_slice(&effect);
        }
    }
    Ok(ConfirmPrompt { title: localized(m, c"CANCEL_BUILDING", [])?, body: text(body)? })
}

pub(super) fn move_to_capital(m: &Memory, capital: Province, def: GreatProjectDef) -> GResult<ConfirmPrompt> {
    let name = game_string::read(m, def.addr() + PROJECT_NAME)?;
    let destination = capital.geometry(m)?.ok_or_else(|| "missing capital geometry".to_string())?.name().read(m)?;
    let body = localized(m, c"CONFIRMGREATPROJECT_MOVE_TEXT", [(c"GREATPROJECT", Value::Text(&name)), (c"PROVINCE", Value::Text(&destination))])?;
    Ok(ConfirmPrompt { title: localized(m, c"CONFIRMGREATPROJECT_MOVE_TITLE", [])?, body })
}

pub(super) fn upgrade(m: &Memory, ctx: &Ctx, page: &Page, project: GreatProject, def: GreatProjectDef) -> GResult<ConfirmPrompt> {
    let at = project.addr();
    let country = ctx.country.addr();
    let mut cost = 0i32;
    let mut days = 0i32;
    let cost_breakdown = game_string::written(m, |out| m.call(m.vslot(at, UPGRADE_COST)?, &[at, &raw mut cost as usize, country, out]))?.1;
    let time_breakdown = game_string::written(m, |out| m.call(m.vslot(at, UPGRADE_DAYS)?, &[at, &raw mut days as usize, country, out]))?.1;
    let benefits = game_string::written(m, |out| m.call(m.vslot(at, UPGRADE_BENEFITS)?, &[at, out, country]))?.1;
    let mut body = localized(
        m,
        c"CONFIRMGREATPROJECTUPGRADEDESC",
        [
            (c"BENEFITS", Value::Text(&benefits)),
            (c"COST", Value::Integer(cost / 1000)),
            (c"COST_BREAKDOWN", Value::Text(&cost_breakdown)),
            (c"UPGRADE_TIME_DAYS", Value::Integer(days / 1000)),
            (c"UPGRADE_TIME_DAYS_DESC", Value::Text(&time_breakdown)),
        ],
    )?
    .into_bytes();
    let name = game_string::read(m, def.addr() + PROJECT_NAME)?;
    let ledger = localized(
        m,
        c"CONFIRMGREATPROJECTUPGRADETEXTLEDGER",
        [(c"GREATPROJECT", Value::Text(&name)), (c"PROVINCE", Value::Text(details::province_name(page)))],
    )?;
    body.push(b'\n');
    body.extend_from_slice(ledger.as_bytes());
    Ok(ConfirmPrompt { title: localized(m, c"CONFIRMGREATPROJECTUPGRADETITLE", [])?, body: text(body)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refund_uses_unrounded_progress_and_includes_the_last_full_refund_day() {
        assert_eq!(refund(500, 500), 1000);
        assert_eq!(refund(501, 500), 500);
    }
}
