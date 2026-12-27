//! The province header and the state page use the same province and player.
//! Only their simulation helpers belong here. Neither window is an input.
use super::*;
use crate::{
    domain::{dialogs::hover::topbar::describe, mechanics::parliament::PARLIAMENT},
    modifiers,
    power::Spending,
};
use eu4_harmony_core_native::objects::{
    campaign::functions::{MAY_MOVE_CAPITAL, MAY_MOVE_TRADE_PORT},
    Adjacency, ProvinceGeometry, RouteOptions,
};
use std::ffi::CStr;
use Field::*;

static PARLIAMENT_TITLE: CheckedCall<2> = CheckedCall::direct(0x134bf93, "e8 88 5e 61 ff", "Name of the province owner's parliament");
static GIVE_SEAT: CheckedCall<3> = CheckedCall::direct(0x134c1af, "e8 8c 67 61 ff", "Give a seat requirements");
static TAKE_SEAT: CheckedCall<3> = CheckedCall::direct(0x134c37b, "e8 d0 68 61 ff", "Remove a seat requirements");
static TERRAIN_EFFECTS: CheckedCall<7> = CheckedCall::direct(0x134d035, "e8 96 a8 82 ff", "Dominant terrain modifiers");
static BLOCKED: CheckedCall<2> = CheckedCall::direct(0x134d320, "e8 2b 23 62 ff", "Strait blocked for the player");
static FAITH: CheckedCall<2> = CheckedCall::direct(0x134d56d, "e8 fe 01 6d ff", "Institution spread in the state religion");
static COST_VALUE: CheckedCall<2> = CheckedCall::direct(0x134cedb, "e8 c0 6a 3b 00", "Capital move cost in points");
static COST_LINE: CheckedCall<4> = CheckedCall::direct(0x134cee8, "e8 f3 7e 00 00", "Capital move cost with its power icon");
const SEAT_EFFECT: usize = 0x4b0;
const STRAIT_FIRST: usize = 0x1a0;
const NEXT: usize = 0x10;
const CAPITAL_ATTACK: usize = 0xdf;
const SPREAD_LOCAL: usize = 0xd1;
const SPREAD_NATIONAL: usize = 0xd2;
const SPREAD_FAITH: usize = 0x10f;

pub(super) fn points() -> Vec<Point> {
    vec![
        PARLIAMENT_TITLE.point(),
        GIVE_SEAT.point(),
        TAKE_SEAT.point(),
        TERRAIN_EFFECTS.point(),
        BLOCKED.point(),
        FAITH.point(),
        COST_VALUE.point(),
        COST_LINE.point(),
        Point::keep(0x134bff6, "48 8b 88 b0 04 00 00", "Parliament seat modifier").uses(&[SEAT_EFFECT]),
        Point::keep(0x134d252, "48 8b 9b a0 01 00 00", "First strait").uses(&[STRAIT_FIRST]),
        Point::keep(0x134d46c, "48 8b 43 10", "Next strait").uses(&[NEXT]),
        Point::keep(0x134d281, "48 63 47 08", "Strait sea zone").uses(&[Adjacency::THROUGH]),
        Point::keep(0x134d080, "41 b8 df 00 00 00", "Capital terrain attack").uses(&[CAPITAL_ATTACK]),
        Point::keep(0x134d4f4, "41 b8 d1 00 00 00", "Province institution spread").uses(&[SPREAD_LOCAL]),
        Point::keep(0x134d52f, "41 b8 d2 00 00 00", "Country institution spread").uses(&[SPREAD_NATIONAL]),
        Point::keep(0x134d5a0, "41 b8 0f 01 00 00", "State religion institution spread").uses(&[SPREAD_FAITH]),
    ]
}
fn loc(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}
fn with(m: &Memory, key: &CStr, values: &[(&CStr, &[u8])]) -> GResult<Vec<u8>> {
    Ok(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
fn next_line(main: &mut Vec<u8>) {
    if !main.is_empty() && !main.ends_with(b"\n") {
        main.push(b'\n');
    }
}
fn value(page: &Page, field: Field) -> &[u8] {
    page.values.iter().find(|(f, _)| *f == field).map_or(&[], |(_, v)| v.as_bytes())
}
pub(super) fn colony(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    terrain(m, ctx, p, page)
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    for (field, key, name) in [(Area, c"PROVVIEW_IS_IN_AREA", c"AREA"), (Region, c"PROVVIEW_IS_IN_REGION", c"REGION")] {
        let location = value(page, field);
        if !location.is_empty() {
            page.explain(field, with(m, key, &[(c"NAME", details::province_name(page)), (name, location)])?)?;
        }
    }
    page.explain(History, loc(m, c"PROVINCE_HISTORY")?)?;
    for (visible, field, current, foreign) in [
        (page.overview.capital, CapitalIcon, c"MOVE_CAPITAL_CURRENT", c"PROVINCEVIEW_OTHERS_CAPITAL"),
        (page.overview.trade_port, TradePortIcon, c"MOVE_TRADE_PORT_CURRENT", c"PROVINCEVIEW_OTHERS_TRADE_PORT"),
    ] {
        if visible {
            page.explain(
                field,
                if page.actor == page.owner { loc(m, current)? } else { with(m, foreign, &[(c"COUNTRY", &details::country_name(m, page.owner)?)])? },
            )?;
        }
    }
    move_buttons(m, ctx, p, page)?;
    parliament(m, owner, p, page)?;
    terrain(m, ctx, p, page)?;
    crossings(m, ctx, p, page)?;
    if page.query.detail == Detail::Institutions {
        growth(m, p, owner, page)?;
    }
    if matches!(page.query.detail, Detail::State | Detail::Edicts) {
        state::tips(m, ctx, p, page)?;
    }
    Ok(())
}

fn move_buttons(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    for (visible, kind, check) in
        [(page.overview.move_capital, Action::MoveCapital, MAY_MOVE_CAPITAL), (page.overview.move_port, Action::MovePort, MAY_MOVE_TRADE_PORT)]
    {
        if !visible {
            continue;
        }
        let Some(choice) = page.choices.iter_mut().find(|c| c.action == kind) else { continue };
        let (may, why) = game_string::written(m, |out| check.call(m, [ctx.country.addr(), p.addr(), out, 0]))?;
        let mut main = why;
        if kind == Action::MoveCapital {
            let cost = Spending::about_province(m, 16, p.addr(), 0)?.cost_breakdown(m, page.actor)?;
            if may as u8 != 0 {
                main = loc(m, c"MOVE_CAPITAL_SHORT")?;
                main.push(b' ');
                // The formatter takes ownership of the number's string and leaves it empty.
                let (_, line) = game_string::with_output(m, |amount| {
                    COST_VALUE.target().call(m, [amount, cost.points as usize])?;
                    game_string::written(m, |out| COST_LINE.target().call(m, [out, 0, 0, amount]))
                })?;
                main.extend(line);
            }
            let mut delayed = cost.modifiers;
            next_line(&mut delayed);
            delayed.push(b'\n');
            delayed.extend(loc(m, c"MOVE_CAPITAL_LONG")?);
            choice.delayed = text(delayed)?;
        } else {
            if may as u8 != 0 {
                main = loc(m, c"MOVE_TRADE_PORT_SHORT")?
            }
            choice.delayed = text(loc(m, c"MOVE_TRADE_PORT_LONG")?)?;
        }
        choice.tip = text(main)?;
    }
    Ok(())
}

fn parliament(m: &Memory, owner: Country, p: Province, page: &mut Page) -> GResult<()> {
    let button = page.choices.iter().position(|c| matches!(c.action, Action::Seat(_)));
    if !page.overview.seat && button.is_none() {
        return Ok(());
    }
    let parliament = m.ptr(owner.addr() + PARLIAMENT)?;
    if parliament == 0 {
        return Ok(());
    }
    let name = game_string::written(m, |out| PARLIAMENT_TITLE.target().call(m, [parliament, out]))?.1;
    let effect = describe(m, m.ptr(STATIC_MODIFIERS.call(m, [])? + SEAT_EFFECT)?, Tag(RouteOptions::NO_TAG))?;
    let province = details::province_name(page);
    if page.overview.seat {
        let main = with(m, c"SEAT_IN_PARLIAMENT", &[(c"NAME", province), (c"PARL", &name)])?;
        let mut delayed = loc(m, c"SEAT_PARLIAMENT_DESC")?;
        delayed.extend(effect);
        return page.explain_pair(SeatIcon, main, delayed);
    }
    let Some(index) = button else { return Ok(()) };
    let remove = page.choices[index].action == Action::Seat(true);
    let (title, body, check) = if remove {
        (c"CONFIRM_REMOVE_SEAT_IN_PARLIAMENT_TITLE", c"CONFIRM_REMOVE_SEAT_IN_PARLIAMENT_TEXT", &TAKE_SEAT)
    } else {
        (c"CONFIRADDSEATINPARLIAMENTITLE", c"CONFIRMADDSEATINPARLIAMENTTEXT", &GIVE_SEAT)
    };
    let mut main = with(m, title, &[(c"NAME", &name)])?;
    if !remove {
        next_line(&mut main);
        main.extend(with(m, c"ADD_SEAT_IN_PARLIAMENT_LONG", &[(c"NAME", &name)])?);
    }
    let (can, why) = game_string::written(m, |out| check.target().call(m, [parliament, p.addr(), out]))?;
    let delayed = if can as u8 == 0 { why } else { with(m, body, &[(c"PROV", province), (c"EFF", &effect), (c"NAME", &name)])? };
    page.choices[index].tip = text(main)?;
    page.choices[index].delayed = text(delayed)?;
    Ok(())
}

fn terrain(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let Some(g) = p.geometry(m)? else { return Ok(()) };
    let Some(t) = g.terrain_type(m)? else { return Ok(()) };
    let mut main = with(m, c"DOMINANT_TERRAIN", &[(c"TERRAIN", value(page, Terrain))])?;
    main.push(b'\n');
    main.extend(game_string::written(m, |out| TERRAIN_EFFECTS.target().call(m, [t.addr(), out, 0, 0, 0, RouteOptions::NO_TAG as usize, 0]))?.1);
    let attack = modifiers::value(m, modifiers::values(m, ctx.country.addr())?, CAPITAL_ATTACK as i32)? / 1000;
    let home = ctx.country.capital(m)?.map(|capital| capital.geometry(m)).transpose()?.flatten();
    if attack != 0 && home.map(|home| home.terrain_type(m)).transpose()?.flatten() == Some(t) {
        next_line(&mut main);
        let key =
            if attack > 0 { c"MODIFIER_ATTACK_BONUS_IN_CAPITAL_TERRAIN_IN_PROV_BONUS" } else { c"MODIFIER_ATTACK_BONUS_IN_CAPITAL_TERRAIN_IN_PROV_PENALTY" };
        main.extend(crate::economy::localized(m, key, [(c"VALUE", crate::economy::Value::Integer(attack))])?.as_bytes());
        main.extend(loc(m, c"MODIFIER_ATTACK_BONUS_IN_CAPITAL_TERRAIN_IN_PROV")?);
    }
    let delayed = details::name(m, &format!("{}_desc", t.name().key(m)?))?;
    page.explain_pair(Terrain, main, delayed.as_bytes())
}

fn crossings(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    if !page.river && !page.strait {
        return Ok(());
    }
    let provinces = crate::province_array(m, ctx.world)?;
    if page.river {
        let Some(g) = p.geometry(m)? else { return Ok(()) };
        let mut main = Vec::new();
        for edge in g.adjacent().read(m, 4096)? {
            if edge.kind(m)? != Adjacency::RIVER {
                continue;
            }
            let Some(to) = provinces.get(edge.to(m)? as usize) else { continue };
            let Some(other) = to.geometry(m)? else { continue };
            if other.terrain(m)? & ProvinceGeometry::LAND != 0 && other.climate(m)? & ProvinceGeometry::IMPASSABLE == 0 {
                main.extend(with(m, c"RIVERS", &[(c"PROV", &other.name().read(m)?)])?);
                main.push(b'\n');
            }
        }
        page.explain_pair(Rivers, main, loc(m, c"RIVERSDESC")?)?;
    }
    if page.strait {
        let mut node = m.ptr(p.addr() + STRAIT_FIRST)?;
        let mut main = Vec::new();
        for _ in 0..4096 {
            if node == 0 {
                break;
            }
            let Some(edge) = Adjacency::from_addr(m.ptr(node)?) else { break };
            node = m.ptr(node + NEXT)?;
            let Some(to) = provinces.get(edge.to(m)? as usize) else { continue };
            let Some(sea) = provinces.get(edge.through(m)? as usize) else { continue };
            let (Some(other), Some(water)) = (to.geometry(m)?, sea.geometry(m)?) else { continue };
            main.extend(with(m, c"STRAITS", &[(c"PROV", &other.name().read(m)?), (c"SEA", &water.name().read(m)?)])?);
            main.push(b'\n');
            let blocked = BLOCKED.target().call(m, [page.actor.0 as usize, edge.addr()])? as u8 != 0;
            let status = if blocked { reads::colored(b'R', &loc(m, c"BLOCKED")?) } else { reads::colored(b'G', &loc(m, c"PASSABLE")?) };
            main.extend(with(m, c"STRAITSTATUS_DESC", &[(c"STRAITSTATUS", &status)])?);
            main.push(b'\n');
        }
        page.explain_pair(Straits, main, loc(m, c"STRAITSDESC")?)?;
    }
    Ok(())
}
fn growth(m: &Memory, p: Province, owner: Country, page: &mut Page) -> GResult<()> {
    let scale = 1000i32;
    let breakdown =
        |set, kind| game_string::written(m, |out| crate::economy::FORMAT_MODIFIER_BREAKDOWN.call(m, [set, out, kind, &raw const scale as usize, 0, 0]));
    let mut lines = breakdown(p.modifiers().addr(), SPREAD_LOCAL)?.1;
    let country = modifiers::values(m, owner.addr())?;
    lines.extend(breakdown(country, SPREAD_NATIONAL)?.1);
    if let Some(faith) = owner.state_religion(m)? {
        if Some(faith) == p.religion(m)? && FAITH.target().call(m, [p.addr(), faith.addr()])? as u8 != 0 {
            lines.extend(breakdown(country, SPREAD_FAITH)?.1);
        }
    }
    let mut main = loc(m, if lines.is_empty() { c"NO_MODIFIER_ON_INSTIGROW" } else { c"INSTRI_GROWS_BY_LOCAL" })?;
    main.extend(lines);
    page.explain(GrowthModifier, main)
}
