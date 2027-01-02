//! Province controls whose captions and hover text are separate.
use super::*;
use crate::domain::CheckedCall;
use Field::*;

static REGION: CheckedCall<1> = CheckedCall::direct(0x137c0ee, "e8 fd d0 da fe", "Trade company region of a province");
pub(super) static MEMBER: CheckedCall<2> = CheckedCall::direct(0x137c126, "e8 25 fc 7b ff", "Trade company of the owner in the region");
pub(super) static COMPANY: CheckedCall<2> = CheckedCall::direct(0x137c151, "e8 6a df 7b ff", "Trade company name");
static DEFINITION: CheckedCall<1> = CheckedCall::direct(0x137c1a2, "e8 c9 df d1 fe", "Trade company region definition");
static REGION_NAME: CheckedCall<1> = CheckedCall::direct(0x137c1aa, "e8 71 cd 7b ff", "Trade company region name");
static ENEMY: CheckedCall<2> = CheckedCall::direct(0x137c989, "e8 52 36 69 ff", "Allied objective opponent");
const VALID: usize = 8;

pub(super) fn points() -> Vec<Point> {
    vec![
        REGION.point(),
        MEMBER.point(),
        COMPANY.point(),
        DEFINITION.point(),
        REGION_NAME.point(),
        ENEMY.point(),
        Point::keep(0x137c0f9, "ff 52 08", "Valid trade company region").uses(&[VALID]),
    ]
}

fn company(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let region = REGION.target().call(m, [p.addr()])?;
    if region == 0 {
        return Ok(());
    }
    let owner = page.owner.0 as usize;
    let valid = m.call(m.vslot(region, VALID)?, &[region])? as u8 != 0;
    let member = valid && MEMBER.target().call(m, [region, owner])? as u8 != 0;
    let (key, arg, at) = if member {
        (c"IS_IN_TRADE_COMPANY", c"COMPANY", COMPANY.target().call(m, [region, owner])?)
    } else {
        let def = DEFINITION.target().call(m, [region])?;
        if def == 0 {
            return Ok(());
        }
        (c"MAY_BE_IN_TRADE_COMPANY", c"REGION", REGION_NAME.target().call(m, [def])?)
    };
    let name = game_string::read(m, at)?;
    page.explain(CompanyIcon, game_string::localized_with(m, key.as_ptr() as usize, &[(c"PROVINCE", details::province_name(page)), (arg, &name)])?)
}

fn objective(m: &Memory, p: Province, page: &mut Page, enabled: bool) -> GResult<()> {
    let actor = page.actor.0 as usize;
    let mut ally = 0u64;
    overview::OBJECTIVE.target().call(m, [p.addr(), &raw mut ally as usize, actor])?;
    let body = if Tag(ally).valid() {
        game_string::localized_with(m, c"ALLIED_OBJECTIVE_SET_DESC".as_ptr() as usize, &[(c"ALLIED", &details::country_name(m, Tag(ally))?)])?
    } else if overview::OBJECTIVE_AVAILABLE.target().call(m, [p.addr(), actor])? as u8 == 0 {
        let mut enemy = 0u64;
        ENEMY.target().call(m, [p.addr(), &raw mut enemy as usize])?;
        game_string::localized_with(m, c"ALLIED_OBJECTIVE_NO_WAR".as_ptr() as usize, &[(c"ENEMY", &details::country_name(m, Tag(enemy))?)])?
    } else {
        let key = if enabled { c"ALLIED_OBJECTIVE_DESC" } else { c"NO_WAR_ALLIES_IN_WAR" };
        game_string::localized_with(
            m,
            key.as_ptr() as usize,
            &[(c"ENEMY", &details::country_name(m, page.owner)?), (c"PROVINCE", details::province_name(page))],
        )?
    };
    page.explain(Objective, body)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if let Some(enabled) = page.overview.objective {
        objective(m, p, page, enabled)?;
    }
    if page.owner != page.controller && page.controller.normal() {
        let name = details::country_name(m, page.controller)?;
        page.explain(Controller, game_string::localized_with(m, c"PROVVIEW_OCCUPIED_BY".as_ptr() as usize, &[(c"WHO", &name)])?)?;
    }
    if page.owner != page.actor {
        if let Some(member) = page.overview.empire {
            let key = if member { c"PROVINCE_IS_PART_OF_HRE" } else { c"PROVINCE_IS_NOT_PART_OF_HRE" };
            page.explain(EmpireIcon, game_string::localized_with(m, key.as_ptr() as usize, &[(c"PROVINCENAME", details::province_name(page))])?)?;
        }
        if page.overview.company.is_some() {
            company(m, p, page)?;
        }
    }
    for (show, field, check) in [(page.overview.client, ClientState, &overview::CLIENT), (page.overview.trade_post.is_some(), TradePostTip, &overview::POST)] {
        if show {
            let (_, main) = game_string::written(m, |out| check.target().call(m, [ctx.country.addr(), p.addr(), out]))?;
            page.explain(field, main)?;
        }
    }
    Ok(())
}
