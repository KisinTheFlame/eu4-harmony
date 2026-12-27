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
pub(super) const REFUND_THRESHOLD: usize = 0x233da5c;
const CANCEL_BEGIN: usize = 0x718;
const CANCEL_END: usize = 0x720;
pub(super) const PROJECT_NAME: usize = 0x30;
const UPGRADE_COST: usize = 0x70;
const UPGRADE_DAYS: usize = 0x68;
const UPGRADE_BENEFITS: usize = 0x88;

static MAY_RETURN: CheckedCall<2> = CheckedCall::direct(0x137491d, "e8 ce 95 68 ff", "Province return requirements");
static RECIPIENT: CheckedCall<3> = CheckedCall::direct(0x1380707, "e8 a4 db 67 ff", "Province return recipient");
static OPINION_TEXT: CheckedCall<4> = CheckedCall::direct(0x13806f1, "e8 ea e0 13 00", "Format opinion change");
static COST_APPLIES: CheckedCall<1> = CheckedCall::direct(0x1380788, "e8 53 cc 06 ff", "Province return cost applies");
static KARMA: CheckedCall<1> = CheckedCall::direct(0x13808d0, "e8 7b dd 6f ff", "Religion uses karma");
static KARMA_GAIN: CheckedCall<3> = CheckedCall::direct(0x138099c, "e8 ff 9b 07 ff", "Karma from province return");
static BASE_TAX: CheckedCall<4> = CheckedCall::direct(0x1380917, "e8 94 cd 68 ff", "Tax for karma");
static BASE_PRODUCTION: CheckedCall<4> = CheckedCall::direct(0x138092c, "e8 bf d6 68 ff", "Production for karma");
static BASE_MEN: CheckedCall<4> = CheckedCall::direct(0x1380942, "e8 09 d2 68 ff", "Manpower for karma");
pub(super) fn points() -> Vec<Point> {
    vec![
        MAY_RETURN.point(),
        RECIPIENT.point(),
        OPINION_TEXT.point(),
        COST_APPLIES.point(),
        KARMA.point(),
        KARMA_GAIN.point(),
        BASE_TAX.point(),
        BASE_PRODUCTION.point(),
        BASE_MEN.point(),
        Point::keep(0x13806a9, "48 8b 05 58 f8 fb 00", "Opinion modifier database")
            .uses(&[eu4_harmony_core_native::objects::campaign::globals::OPINION_MODIFIERS_GLOBAL]),
        Point::keep(0x13806d6, "48 8b 88 18 10 00 00", "Province return opinion modifier").uses(&[RETURN_MODIFIER]),
        Point::keep(0x13806e2, "8b 51 50", "Opinion change").uses(&[eu4_harmony_core_native::objects::OpinionModifierType::OPINION_CHANGE]),
        Point::keep(0x138079c, "48 63 0d 75 dd fb 00", "Province return cost").uses(&[RETURN_COST]),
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

pub(super) fn building_name(m: &Memory, building: Building, p: Province) -> GResult<Vec<u8>> {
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

pub(super) fn refund(progress: i32, threshold: i32) -> i32 {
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

const RETURN_MODIFIER: usize = 0x1018;

const RETURN_COST: usize = 0x233e518;

pub(super) fn total_development(m: &Memory, p: Province) -> GResult<i32> {
    let mut total = 0i32;
    for get in [&BASE_TAX, &BASE_PRODUCTION, &BASE_MEN] {
        let mut value = 0i32;
        get.target().call(m, [p.addr(), &raw mut value as usize, 1, 0])?;
        total = total.wrapping_add(value);
    }
    Ok(total)
}

pub(super) fn return_province(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use eu4_harmony_core_native::objects::campaign::globals::OPINION_MODIFIERS_GLOBAL;
    let (can, tip) = game_string::written(m, |s| MAY_RETURN.target().call(m, [p.addr(), s]))?;
    if can as u8 == 0 {
        return page.choice(Action::Return(page.owner), tip, None);
    }
    let mut recipient = 0u64;
    RECIPIENT.target().call(m, [p.addr(), &raw mut recipient as usize, 0])?;
    let recipient = Tag(recipient);
    let name = details::country_name(m, recipient)?;
    let db = m.ptr(m.at(OPINION_MODIFIERS_GLOBAL))?;
    let modifier = if db != 0 { m.ptr(db + RETURN_MODIFIER)? } else { 0 };
    let value = if modifier != 0 { m.i32(modifier + eu4_harmony_core_native::objects::OpinionModifierType::OPINION_CHANGE)? } else { 0 };
    let (_, amt) = game_string::written(m, |s| OPINION_TEXT.target().call(m, [s, value as usize, 1, 0]))?;
    let mut body = game_string::localized_with(
        m,
        c"RETURN_PROVINCE_DESC_1".as_ptr() as usize,
        &[(c"PROV", details::province_name(page)), (c"COUNTRY", &name), (c"AMT", &amt)],
    )?;
    if COST_APPLIES.target().call(m, [ctx.country.addr()])? as u8 != 0 {
        let cost = reads::decimal(m.i32(m.at(RETURN_COST))?.wrapping_neg(), 0);
        body.push(b' ');
        body.extend(game_string::localized_with(m, c"RETURN_PROVINCE_DESC_2".as_ptr() as usize, &[(c"COST", cost.as_bytes())])?);
    }
    if ctx.country.state_religion(m)?.map(|religion| KARMA.target().call(m, [religion.addr()])).transpose()?.is_some_and(|v| v as u8 != 0) {
        let total = total_development(m, p)?;
        let mut gain = 0i32;
        KARMA_GAIN.target().call(m, [ctx.country.addr(), &raw mut gain as usize, &raw const total as usize])?;
        body.push(b' ');
        body.extend(game_string::localized_with(m, c"KARMA_INCREASE".as_ptr() as usize, &[(c"VAL", reads::decimal(gain, 0).as_bytes())])?);
    }
    let title = game_string::localized(m, c"RETURN_PROVINCE_TITLE".as_ptr() as usize)?;
    let prompt = ConfirmPrompt { title: text(&title)?, body: text(body)? };
    let command = write("return_province_command", Block::new().tag("country", page.actor.letters()).word("province", page.province.get()));
    page.offer(Action::Return(recipient), Tip::new(text(title)?, text(tip)?), Some(command), Some(prompt))
}

pub(super) fn ask(page: &mut Page, kind: Action, title: Vec<u8>, body: Vec<u8>, command: String) -> GResult<()> {
    let prompt = ConfirmPrompt { title: text(&title)?, body: text(body)? };
    page.offer(kind, Tip::new(text(title)?, GameText::empty()), Some(command), Some(prompt))
}
pub(super) fn settle(m: &Memory, page: &mut Page, costs: [i32; 3], gains: [i32; 3], tip: Option<Tip>) -> GResult<()> {
    let title = game_string::localized(m, c"CONFIRM_SETTLE".as_ptr() as usize)?;
    let mut prices = Vec::new();
    for (key, cost) in [c"ADM", c"DIP", c"MIL"].into_iter().zip(costs) {
        if cost > 0 {
            let power = game_string::localized(m, key.as_ptr() as usize)?;
            prices.push(game_string::localized_with(
                m,
                c"CONFIRM_SETTLE_DESC_COST".as_ptr() as usize,
                &[(c"POWER", &power), (c"COST", cost.to_string().as_bytes())],
            )?);
        }
    }
    let [adm, dip, mil] = gains.map(|v| v.to_string());
    let cost = prices.join(b", ".as_slice());
    let body = game_string::localized_with(
        m,
        c"CONFIRM_SETTLE_DESC".as_ptr() as usize,
        &[(c"PROV", details::province_name(page)), (c"ADM", adm.as_bytes()), (c"DIP", dip.as_bytes()), (c"MIL", mil.as_bytes()), (c"COST", &cost)],
    )?;
    let name = crate::commands::type_name(m, 0x3b0c).ok_or_else(|| "missing settlement command".to_string())?;
    let members = Block::new().word("dummy", page.province.get()).tag("dummy", page.actor.letters()).word("dummy", "no");
    let prompt = ConfirmPrompt { title: text(title)?, body: text(body)? };
    let tip = tip.unwrap_or_else(|| Tip::new(prompt.title.clone(), GameText::empty()));
    page.offer(Action::Settle, tip, Some(write(&name, Block::new().block("members", members))), Some(prompt))
}
pub(super) fn abandon(m: &Memory, page: &mut Page) -> GResult<()> {
    let title = game_string::localized(m, c"ABANDON_CORE_TITLE".as_ptr() as usize)?;
    let cost = reads::decimal(m.i32(m.at(RETURN_COST))?.wrapping_neg(), 0);
    let body = game_string::localized_with(m, c"ABANDON_CORE_COST".as_ptr() as usize, &[(c"COST", cost.as_bytes())])?;
    let command = write("abandon_core_command", Block::new().tag("country", page.actor.letters()).word("province", page.province.get()));
    ask(page, Action::Abandon, title, body, command)
}
pub(super) fn trade_post(m: &Memory, p: Province, page: &mut Page, modifier: usize) -> GResult<()> {
    use eu4_harmony_core_native::objects::RouteOptions;
    let effects = crate::domain::dialogs::hover::topbar::describe(m, modifier, Tag(RouteOptions::NO_TAG))?;
    let title = game_string::localized(m, c"CONFIRCREATETRADEPOST".as_ptr() as usize)?;
    let mut body =
        game_string::localized_with(m, c"CONFIRCREATETRADEPOSTTEXT".as_ptr() as usize, &[(c"NAME", details::province_name(page)), (c"EFFECTS", &effects)])?;
    let cost = crate::power::Spending::about_province(m, 29, p.addr(), 0)?.cost(m, page.actor)?;
    let kind = game_string::localized(m, c"MON_ADM_LONG".as_ptr() as usize)?;
    body.push(b'\n');
    body.extend(game_string::localized_with(m, c"CONFIRCREATETRADEPOSTCOST".as_ptr() as usize, &[(c"COST", cost.to_string().as_bytes()), (c"TYPE", &kind)])?);
    ask(page, Action::TradePost, title, body, actions::spend(page.actor, page.province, 29, 0))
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
