use super::*;
use crate::{commands::movement, domain::dialogs::hover::topbar::describe};
use eu4_harmony_core_native::objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions};
use std::ffi::CStr;
use Field::*;

static ADJECTIVE: CheckedCall<1> = CheckedCall::direct(0x1352b4e, "e8 ad 6a f3 fe", "State owner adjective");
static TAX: CheckedCall<6> = CheckedCall::direct(0x1352caf, "e8 4c d7 6b ff", "Tax in the state breakdown");
static OUTPUT: CheckedCall<8> = CheckedCall::direct(0x1352cf3, "e8 b8 00 6c ff", "Production in the state breakdown");
static AMOUNT: CheckedCall<2> = CheckedCall::direct(0x1352d36, "e8 05 0e 3b 00", "State income and prosperity amounts");
static CAPACITY: CheckedCall<4> = CheckedCall::direct(0x1352a3e, "e8 7d ab 53 ff", "Area governing cost breakdown");
static GROWING: CheckedCall<2> = CheckedCall::direct(0x13531cd, "e8 9e 92 76 ff", "Requirements for prosperity");
static GROWTH: CheckedCall<2> = CheckedCall::direct(0x13531fa, "e8 21 95 76 ff", "Monthly prosperity chance");
static DECLINE: CheckedCall<1> = CheckedCall::direct(0x1353420, "e8 eb 91 76 ff", "Declining prosperity");
static PERCENT: CheckedCall<4> = CheckedCall::direct(0x1353298, "e8 83 93 16 00", "Prosperity chance percentage");
static CORE_AREA: CheckedCall<3> = CheckedCall::direct(0x134ccfd, "e8 2e 79 0a ff", "Core all requirements");
pub(in crate::domain::provinces) static INVESTMENTS: CheckedCall<3> =
    CheckedCall::direct(0x134c665, "e8 26 53 7f ff", "Trade company investments removed on statehood");
pub(in crate::domain::provinces) static POWER_PRICE: CheckedCall<2> = CheckedCall::direct(0x134c6f5, "e8 a6 05 0c ff", "Centralization power cost");
pub(in crate::domain::provinces) static REFORM_PRICE: CheckedCall<3> = CheckedCall::direct(0x134c71d, "e8 2e 04 0c ff", "Centralization reform progress cost");
const PROSPERITY_GAIN: usize = 0x233f7b8;
const PROSPERITY_LOSS: usize = 0x233f79c;
const PROSPERITY_EFFECT: usize = 0x250;
pub(in crate::domain::provinces) const EDICT_EFFECT: usize = 0x120;
pub(in crate::domain::provinces) const TRADE_COMPANY: usize = 0x8a8;
pub(in crate::domain::provinces) const YEARS: usize = 0x233e34c;
pub(in crate::domain::provinces) const REDUCTION: usize = 0x233dafc;

pub(super) fn points() -> Vec<Point> {
    vec![
        ADJECTIVE.point(),
        TAX.point(),
        OUTPUT.point(),
        AMOUNT.point(),
        CAPACITY.point(),
        GROWING.point(),
        GROWTH.point(),
        DECLINE.point(),
        PERCENT.point(),
        CORE_AREA.point(),
        INVESTMENTS.point(),
        POWER_PRICE.point(),
        REFORM_PRICE.point(),
        Point::keep(0x135325f, "8b 05 53 c5 fe 00", "Monthly prosperity increase").uses(&[PROSPERITY_GAIN]),
        Point::keep(0x1353429, "8b 05 6d c3 fe 00", "Monthly prosperity decrease").uses(&[PROSPERITY_LOSS]),
        Point::keep(0x135238b, "48 8b 88 50 02 00 00", "Prosperity modifier").uses(&[PROSPERITY_EFFECT]),
        Point::keep(0x1352937, "48 8d 8b 20 01 00 00", "Edict modifier").uses(&[EDICT_EFFECT]),
        Point::keep(0x134c621, "48 83 b8 a8 08 00 00 00", "Trade company membership for statehood").uses(&[TRADE_COMPANY]),
        Point::keep(0x134c786, "48 8d 05 bf 1b ff 00", "Years to centralize a state").uses(&[YEARS]),
        Point::keep(0x134c79e, "48 8d 05 57 13 ff 00", "Centralization reduction").uses(&[REDUCTION]),
    ]
}

fn loc(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}
fn with(m: &Memory, key: &CStr, values: &[(&CStr, &[u8])]) -> GResult<Vec<u8>> {
    Ok(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
pub(super) fn area_name(page: &Page) -> &[u8] {
    page.values.iter().find(|(f, _)| *f == Area).map_or(&[], |(_, v)| v.as_bytes())
}
fn amount(m: &Memory, n: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| AMOUNT.target().call(m, [out, &raw const n as usize]))?.1)
}
pub(in crate::domain::provinces) fn adjective(m: &Memory, tag: Tag) -> GResult<Vec<u8>> {
    Ok(game_string::read(m, ADJECTIVE.target().call(m, [&raw const tag.0 as usize])?)?)
}
pub(in crate::domain::provinces) fn income_header(m: &Memory, page: &Page) -> GResult<Vec<u8>> {
    let mut body = with(m, c"STATE_INCOME_IRO", &[(c"WHO", &adjective(m, page.owner)?), (c"STATE", area_name(page))])?;
    body.push(b'\n');
    Ok(body)
}
pub(in crate::domain::provinces) fn income_line(m: &Memory, p: Province, body: &mut Vec<u8>) -> GResult<()> {
    let Some(geometry) = p.geometry(m)? else { return Ok(()) };
    let mut tax = 0i32;
    let mut production = 0i32;
    let mut base = 0i32;
    let mut rate = 0i32;
    let mut extra = 0i32;
    TAX.target().call(m, [p.addr(), &raw mut tax as usize, 0, 0, &raw mut base as usize, &raw mut rate as usize])?;
    base = 0;
    rate = 0;
    OUTPUT.target().call(m, [p.addr(), &raw mut production as usize, &raw mut extra as usize, &raw mut base as usize, &raw mut rate as usize, 0, 0, 0])?;
    body.extend(geometry.name().read(m)?);
    body.extend(b": \xa7G");
    body.extend(amount(m, tax.wrapping_add(production) / 12)?);
    body.extend(b"\xa7!\xa4\n");
    Ok(())
}

pub(in crate::domain::provinces) fn tips(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(g) = p.geometry(m)? else { return Ok(()) };
    let area = m.ptr(g.addr() + reads::AREA)?;
    if area == 0 {
        return Ok(());
    }
    let mut total = 0i32;
    let (_, lines) = game_string::written(m, |out| CAPACITY.target().call(m, [area, &raw mut total as usize, page.owner.0 as usize, out]))?;
    page.explain_pair(StateCost, loc(m, c"GOVERNING_CAPACITY")?, lines)?;
    let button = if page.actor != page.owner {
        with(m, c"TOGGLE_EDICTS_NOT_OURS", &[(c"PROV", details::province_name(page))])?
    } else if page.query.detail.has_edicts() {
        loc(m, c"TOGGLE_EDICTS_OFF")?
    } else {
        loc(m, c"TOGGLE_EDICTS_ON")?
    };
    page.explain(ToggleEdicts, button)?;
    for (i, key) in [
        c"STV_LVL_CORE",
        c"STV_LVL_NAME",
        c"STV_LVL_OWNER",
        c"STV_LVL_DEV",
        c"STV_LVL_REL",
        c"STV_LVL_CUL",
        c"STV_LVL_UNREST",
        c"STV_LVL_FORT",
        c"STV_LVL_DEVAST",
    ]
    .into_iter()
    .enumerate()
    {
        page.explain(SortState(i as u8), loc(m, key)?)?;
    }
    if let Some(state) = p.state(m)? {
        if let Some(def) = state.edict(m)?.map(|e| e.definition(m)).transpose()?.flatten() {
            let mut main = reads::colored(b'Y', details::name(m, &def.key().key(m)?)?.as_bytes());
            main.push(b'\n');
            main.extend(describe(m, def.addr() + EDICT_EFFECT, Tag(RouteOptions::NO_TAG))?);
            page.explain(Edict, main)?;
        } else {
            page.explain(Edict, reads::colored(b'Y', &loc(m, c"NO_EDICT_PLAIN")?))?;
        }
        prosperity(m, state.addr(), state.prosperity(m)?, page)?;
    } else {
        page.explain(Prosperity, loc(m, c"PROSPERITY_ONLY_IN_STATES")?)?;
    }
    statehood(m, ctx, p, area, page)
}
fn prosperity(m: &Memory, state: usize, progress: i32, page: &mut Page) -> GResult<()> {
    let name = with(m, c"STATE_OF", &[(c"NAME", area_name(page))])?;
    let key = if progress >= 100_000 { c"PROSPEROUS_STATE" } else { c"PROSPEROUS_POSSIB" };
    let mut body = with(m, key, &[(c"NAME", &name)])?;
    body.push(b'\n');
    let effect = m.ptr(STATIC_MODIFIERS.call(m, [])? + PROSPERITY_EFFECT)?;
    body.extend(describe(m, effect, Tag(RouteOptions::NO_TAG))?);
    body.extend(b"\n ");
    body.extend(loc(m, c"PROSPEROUS_HOW")?);
    page.explain(Prosperity, body)?;
    let (_, shown) = game_string::written(m, |out| reads::FORMAT_COST.target().call(m, [out, &raw const progress as usize, 2, 0]))?;
    let mut body = with(m, c"PROSPERITY_TITLE", &[(c"VAL", &shown)])?;
    let (growing, reasons) = game_string::written(m, |out| GROWING.target().call(m, [state, out]))?;
    if growing as u8 != 0 {
        let (weight, sources) = game_string::written(m, |out| GROWTH.target().call(m, [state, out]))?;
        let chance = (weight as i32).saturating_mul(50).min(1000);
        let (_, percent) = game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const chance as usize, 2, 1]))?;
        body.extend(with(m, c"PROSP_CHANCE", &[(c"CHANCE", &percent), (c"INC", &amount(m, m.i32(m.at(PROSPERITY_GAIN))?)?), (c"WHY", &sources)])?);
    } else if DECLINE.target().call(m, [state])? as u8 != 0 {
        body.extend(with(m, c"PROSP_DECLINE", &[(c"DEC", &amount(m, m.i32(m.at(PROSPERITY_LOSS))?)?), (c"WHY", &reasons)])?);
    }
    page.explain(ProsperityProgress, body)
}

fn statehood(m: &Memory, ctx: &Ctx, p: Province, area: usize, page: &mut Page) -> GResult<()> {
    let name = area_name(page);
    let title = with(m, c"CONFIRM_CORE_ALL_TITLE", &[(c"NAME", name)])?;
    let state = page.overview.state;
    let description = loc(m, c"STATE_DRO")?;
    if state {
        page.explain_pair(StateKind, with(m, c"STATE_IRO", &[(c"NAME", name)])?, &description)?;
    } else {
        page.explain(StateKind, with(m, c"IS_A_TERRITORY", &[(c"STATE", name)])?)?;
    }
    let kind = if state { Action::Territory } else { Action::State };
    if let Some(choice) = page.choices.iter_mut().find(|c| c.action == kind) {
        if !state && choice.command.is_some() && movement::SETTING.call(m, [m.at(movement::HUNT_SETTING)])? as u8 != 0 && m.ptr(p.addr() + TRADE_COMPANY)? != 0
        {
            let (_, tip) = game_string::written(m, |out| {
                game_string::append_checked(m, out, choice.tip.as_bytes())?;
                INVESTMENTS.target().call(m, [page.actor.0 as usize, area, out])
            })?;
            choice.tip = text(tip)?;
        }
        choice.delayed = text(description)?;
    }
    let delayed = if page.actor == page.owner {
        game_string::written(m, |out| CORE_AREA.target().call(m, [ctx.country.addr(), area, out]))?.1
    } else {
        loc(m, c"NOT_OUR_PROVINCE")?
    };
    page.explain_pair(CoreCost, reads::colored(b'Y', &title), delayed)?;
    if page.overview.state_tools {
        centralize(m, ctx, p, page)?;
        let main = reads::colored(b'Y', &loc(m, c"CONFIRM_CONSOLIDATE_DEVELOPMENT_TITLE")?);
        let why = page.choices.iter().find(|c| c.action == Action::Concentrate).map_or(&[][..], |c| c.tip.as_bytes()).to_vec();
        page.explain_pair(ConcentrateDevelopment, main, why)?;
    }
    Ok(())
}

fn centralize(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    use crate::economy::{localized, Value};
    let power = POWER_PRICE.target().call(m, [ctx.country.addr(), p.addr()])? as i32;
    let mut cost = 0i32;
    REFORM_PRICE.target().call(m, [ctx.country.addr(), &raw mut cost as usize, p.addr()])?;
    let main = localized(
        m,
        c"CENTRALIZE_STATE_DESC",
        [
            (c"COST", Value::Fixed(cost)),
            (c"STATE", Value::Text(area_name(page))),
            (c"REDUCTION", Value::Fixed(m.i32(m.at(REDUCTION))?)),
            (c"YEARS", Value::Fixed(m.i32(m.at(YEARS))?)),
            (c"POWER_COST", Value::Integer(power)),
        ],
    )?;
    let why = if page.actor != page.owner {
        loc(m, c"NOT_OUR_PROVINCE")?
    } else if let Some(c) = page.choices.iter().find(|c| c.action == Action::Centralize) {
        c.tip.as_bytes().to_vec()
    } else {
        loc(m, c"CENTRALIZE_STATE_TERRITORY")?
    };
    page.explain_pair(CentralizeState, main.as_bytes(), why)
}
