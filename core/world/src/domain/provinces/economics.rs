//! Economic figures and their explanations. All producers below write one
//! game string at a time. The province window pairs them after each call.
use super::*;
use crate::{
    commands::movement::SETTING,
    domain::{foreign::trade as nodes, governance::RIGHTS, CheckedCall},
    economy::STATIC_MODIFIER_DESCRIBE_SLOT,
};
use eu4_harmony_core_native::{
    containers,
    objects::{campaign::functions::STATIC_MODIFIERS, RouteOptions, TradeGood},
};
use std::ffi::CStr;
use Field::*;

const MANPOWER_PER_POINT: usize = 0x233dcb8;
const TAX_SET: usize = 0x3f0;
const PRODUCTION_SET: usize = 0x400;
const MANPOWER_SET: usize = 0x380;
static TOTAL: CheckedCall<2> = CheckedCall::direct(0x138040e, "e8 8d 1b 00 00", "Monthly income breakdown");
static NUMBER: CheckedCall<2> = CheckedCall::direct(0x137eb01, "e8 3a 50 38 00", "Base development text");
static MEN: CheckedCall<3> = CheckedCall::direct(0x137fa78, "e8 93 91 76 ff", "Manpower per development point");
static AMOUNT: CheckedCall<4> = CheckedCall::direct(0x137fb93, "e8 38 e2 e6 fe", "Localisation with a decimal amount");
static TRIBAL: CheckedCall<3> = CheckedCall::direct(0x137fb7d, "e8 9e 5a 59 ff", "Tribal development by category");
static COUNT: CheckedCall<1> = CheckedCall::direct(0x1380186, "e8 35 a9 67 ff", "Development increases");
static DEVELOPMENT: CheckedCall<1> = CheckedCall::direct(0x138025b, "e8 a0 d8 aa ff", "Province development modifiers");
static POWER: CheckedCall<6> = CheckedCall::direct(0xa216dc, "e8 bf f5 ff ff", "Local trade power breakdown");
static LEADER: CheckedCall<3> = CheckedCall::direct(0x137d25c, "e8 6f 2a 7e ff", "Trade leader power");
static GLOBAL_OUTPUT: CheckedCall<2> = CheckedCall::direct(0x137e22d, "e8 4e 3c 9b ff", "World production of a trade good");
static GOODS_SET: CheckedCall<1> = CheckedCall::direct(0x137e79b, "e8 a0 dd 5d ff", "Trade good modifiers");
pub(super) static GOLD: CheckedCall<1> = CheckedCall::direct(0x137e820, "e8 1b b5 d1 fe", "Gold mine");
static PRODUCER: CheckedCall<2> = CheckedCall::direct(0x137e897, "e8 14 b0 67 ff", "Trade good production leader");
static DEPLETION: CheckedCall<4> = CheckedCall::direct(0x137e916, "e8 45 3b 69 ff", "Gold mine depletion");
static DESCRIPTION: CheckedCall<2> = CheckedCall::direct(0x137e922, "e8 49 2f 9b ff", "Trade good description");
static INCOMING: CheckedCall<2> = CheckedCall::direct(0x137d03e, "e8 7d 9f 7d ff", "Incoming value of the province's node");
static OUTGOING: CheckedCall<2> = CheckedCall::direct(0x137d0d2, "e8 89 52 3c ff", "Outgoing value of the province's node");
static ROUND: CheckedCall<1> = CheckedCall::direct(0x137245d, "e8 fe 03 3a 00", "Round a trade chart percentage");
static LEAVES: CheckedCall<6> = CheckedCall::direct(0x137cf32, "e8 29 3e 23 ff", "Outgoing trade chart sector");
static STAYS: CheckedCall<6> = CheckedCall::direct(0x137cf70, "e8 9b 8c 00 00", "Retained trade chart sector");

pub(super) fn points() -> Vec<Point> {
    vec![
        TOTAL.point(),
        NUMBER.point(),
        MEN.point(),
        AMOUNT.point(),
        TRIBAL.point(),
        COUNT.point(),
        DEVELOPMENT.point(),
        POWER.point(),
        LEADER.point(),
        GLOBAL_OUTPUT.point(),
        GOODS_SET.point(),
        GOLD.point(),
        PRODUCER.point(),
        DEPLETION.point(),
        DESCRIPTION.point(),
        INCOMING.point(),
        OUTGOING.point(),
        ROUND.point(),
        LEAVES.point(),
        STAYS.point(),
        Point::keep(0x137fa58, "48 8d 15 59 e2 fb 00", "Manpower per point").uses(&[MANPOWER_PER_POINT]),
        Point::keep(0x137fa1f, "48 8d 88 80 03 00 00", "Base manpower modifiers").uses(&[MANPOWER_SET]),
        Point::keep(0x137eaac, "48 8d 88 00 04 00 00", "Base production modifiers").uses(&[PRODUCTION_SET]),
        Point::keep(0x13802d2, "48 8d 88 f0 03 00 00", "Base tax modifiers").uses(&[TAX_SET]),
    ]
}

fn address(value: &mut i32) -> usize {
    std::ptr::from_mut(value) as usize
}

pub(super) fn decimal(m: &Memory, value: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| reads::FORMAT_COST.target().call(m, [out, &raw const value as usize, digits, 0]))?.1)
}

fn amount(m: &Memory, key: &CStr, name: &CStr, value: i32) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| AMOUNT.target().call(m, [out, key.as_ptr() as usize, name.as_ptr() as usize, &raw const value as usize]))?.1)
}

fn modifiers(m: &Memory, set: usize, precision: usize, goods: bool) -> GResult<Vec<u8>> {
    let method = m.vslot(set, STATIC_MODIFIER_DESCRIBE_SLOT)?;
    Ok(game_string::written(m, |out| m.call(method, &[set, out, 0, precision, usize::from(goods), RouteOptions::NO_TAG as usize, 0]))?.1)
}

fn base_development(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    let tribe = if page.owner.valid() { crate::country(m, ctx, page.owner)?.native(m)? } else { 0 };
    let values = crate::domain::development(m, p)?;
    let db = STATIC_MODIFIERS.call(m, [])?;
    for (index, (field, key, set, raw)) in [
        (Tax, c"PP_BASE_TAX_VALUE2", TAX_SET, values.tax),
        (Production, c"PP_BASE_PROD_VALUE", PRODUCTION_SET, values.production),
        (Manpower, c"PP_BASE_MP_VALUE", MANPOWER_SET, values.manpower),
    ]
    .into_iter()
    .enumerate()
    {
        let changes = modifiers(m, m.ptr(db + set)?, 2, false)?;
        let main = if field == Manpower {
            let mut rate = m.i32(m.at(MANPOWER_PER_POINT))?;
            let (_, each) = game_string::written(m, |out| MEN.target().call(m, [out, address(&mut rate), 1000]))?;
            game_string::localized_with(m, key.as_ptr() as usize, &[(c"VAL", &decimal(m, raw, 0)?), (c"EACH", &each), (c"PROV", &changes)])?
        } else {
            let (_, value) = game_string::written(m, |out| NUMBER.target().call(m, [out, &raw const raw as usize]))?;
            game_string::localized_with(m, key.as_ptr() as usize, &[(c"VAL", &value), (c"EACH", &changes)])?
        };
        let delayed = if tribe != 0 && page.overview.capital {
            let mut raw = 0;
            TRIBAL.target().call(m, [tribe, address(&mut raw), index])?;
            amount(m, c"TRIBAL_DEVELOPMENT_VALUE", c"VAL", raw)?
        } else {
            Vec::new()
        };
        page.explain_pair(field, main, delayed)?;
    }
    let changes = modifiers(m, DEVELOPMENT.target().call(m, [p.addr()])?, 0, false)?;
    page.explain(Development, game_string::localized_with(m, c"PP_DEVELOPMENT".as_ptr() as usize, &[(c"EFFECT", &changes)])?)
}

fn development(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    base_development(m, ctx, p, page)?;
    let count = COUNT.target().call(m, [p.addr()])? as i32;
    let mut cost = 0;
    let mut base = 0;
    let (_, delayed) =
        game_string::written(m, |out| reads::IMPROVE.target().call(m, [ctx.country.addr(), address(&mut cost), p.addr(), 0, out, address(&mut base)]))?;
    let price = decimal(m, cost, 0)?;
    let name = p.geometry(m)?.map(|g| g.name().read(m)).transpose()?.unwrap_or_default();
    let main =
        game_string::localized_with(m, c"IMP_PROV_COST".as_ptr() as usize, &[(c"VAL", &price), (c"PROV", &name), (c"COUNT", count.to_string().as_bytes())])?;
    page.put(ImproveCost, price)?;
    page.explain_pair(ImproveCost, main, delayed)
}

pub(super) fn colony(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    base_development(m, ctx, p, page)
}

fn income(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    let (mut tax, mut base, mut rate, mut production) = (0, 0, 0, 0);
    let (_, mut main) =
        game_string::written(m, |out| reads::MONTHLY_TAX.target().call(m, [p.addr(), address(&mut tax), out, 1, address(&mut base), address(&mut rate)]))?;
    if !page.owner.valid() {
        main = game_string::localized(m, c"PROV_BASETAX_DESCR".as_ptr() as usize)?;
    }
    let annual = amount(m, c"PROV_TAX_MONTHLY_DESCR", c"YEARLY", tax.wrapping_mul(12))?;
    let (_, delayed) = game_string::written(m, |out| {
        game_string::append_checked(m, out, &annual)?;
        game_string::append_checked(m, out, b" ")?;
        game_string::append_checked(m, out, &game_string::localized(m, c"PROV_TAX_DESCR".as_ptr() as usize)?)
    })?;
    page.explain_pair(TaxIncome, main, delayed)?;
    let (_, main) = game_string::written(m, |out| reads::MONTHLY_OUTPUT.target().call(m, [p.addr(), address(&mut production), out, 1]))?;
    page.explain_pair(ProductionIncome, main, amount(m, c"PROV_PRODUCTION_DESCR", c"YEARLY", production.wrapping_mul(12))?)?;
    let (_, total) = game_string::written(m, |out| TOTAL.target().call(m, [out, p.addr()]))?;
    page.explain(TotalIncome, total)?;
    page.put(TaxIncome, reads::income(tax))?;
    page.put(ProductionIncome, reads::income(production))?;
    page.put(TotalIncome, reads::income(tax.wrapping_add(production)))
}

fn trade(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    // Use the inner producer with a private string. Its caller normally
    // leaves the explanation in the province's temporary storage.
    let mut scratch = [0i32; 4];
    let (_, mut main) = game_string::written(m, |out| {
        POWER.target().call(m, [p.addr(), address(&mut scratch[0]), out, address(&mut scratch[1]), address(&mut scratch[2]), address(&mut scratch[3])])
    })?;
    if main.is_empty() {
        main = game_string::localized(m, c"NO_MODIFIERS".as_ptr() as usize)?;
    }
    page.explain_pair(TradePower, main, game_string::localized(m, c"PROV_TRADEPOWER_DESCR".as_ptr() as usize)?)?;
    for (field, key) in [(TradeValue, c"PROV_TRADEVALUE_DESCR"), (Produced, c"PROV_GOODSPROD_DESCR")] {
        let delayed = game_string::localized(m, key.as_ptr() as usize)?;
        if let Some((_, tip)) = page.explanations.iter_mut().find(|(f, _)| *f == field) {
            tip.delayed = text(delayed)?;
        } else {
            page.explain_pair(field, [], delayed)?;
        }
    }
    let Some(node) = p.trade_node(m)? else { return Ok(()) };
    let Some(def) = node.definition(m)? else { return Ok(()) };
    if m.call(m.vslot(node.addr(), overview::VALID_NODE)?, &[node.addr()])? as u8 == 0 {
        return Ok(());
    }
    let node_name = def.name().read(m)?;
    trade_chart(m, node.addr(), def.name().addr(), page)?;
    let key = if page.overview.node_known { c"GOTO_TRADENODE" } else { c"GOTO_TRADENODE_DISABLED" };
    page.explain(NodeName, game_string::localized_with(m, key.as_ptr() as usize, &[(c"NAME", &node_name)])?)?;
    if let Some(tag) = page.overview.trade_leader {
        let entries = m.ptr(node.addr() + nodes::ENTRIES)?;
        if entries != 0 {
            let entry = entries + tag.index() as usize * nodes::ENTRY_SIZE;
            let mut power = 0;
            LEADER.target().call(m, [entry, address(&mut power), 0])?;
            let name = details::country_name(m, tag)?;
            page.explain(
                TradeLeader,
                game_string::localized_with(
                    m,
                    c"TRADE_POWER_LEADER".as_ptr() as usize,
                    &[(c"COUNTRY", &name), (c"NODE", &node_name), (c"POWER", &decimal(m, power, 2)?)],
                )?,
            )?;
        }
    }
    Ok(())
}

fn trade_chart(m: &Memory, node: usize, name: usize, page: &mut Page) -> GResult<()> {
    let local = m.i32(node + nodes::LOCAL_VALUE)?;
    let (mut incoming, mut outgoing) = (0, 0);
    INCOMING.target().call(m, [node, address(&mut incoming)])?;
    OUTGOING.target().call(m, [node, address(&mut outgoing)])?;
    let gross = local.wrapping_add(incoming);
    // The chart divides in thousandths before scaling and rounding.
    let ratio = (i64::from(outgoing) * 1000).checked_div(i64::from(gross)).unwrap_or(-1) as i32;
    let percent = ratio.wrapping_mul(100);
    let leaves = ROUND.target().call(m, [&raw const percent as usize])? as i32;
    page.trade_outgoing = Some(leaves);
    let (_, delayed) = game_string::written(m, |out| -> GResult<()> {
        for (key, raw) in [(c"TRADEMAP_LOCAL", local), (c"TRADEMAP_INCOMING", incoming), (c"TRADEMAP_OUTGOING_SMALL", outgoing)] {
            let line = game_string::localized_with(m, key.as_ptr() as usize, &[(c"VAL", &decimal(m, raw, 2)?)])?;
            game_string::append_checked(m, out, &line)?;
            game_string::append_checked(m, out, b"\n")?;
        }
        Ok(())
    })?;
    for (field, weight, call, key, value) in
        [(TradeLeaves, leaves, &LEAVES, c"PART_OF_OUTGOING", c"OUT"), (TradeStays, 100i32.wrapping_sub(leaves), &STAYS, c"OTHER_OF_OUTGOING", c"STAY")]
    {
        let (_, main) = game_string::written(m, |out| {
            call.target().call(m, [out, key.as_ptr() as usize, value.as_ptr() as usize, &raw const weight as usize, c"NAME".as_ptr() as usize, name])
        })?;
        page.explain_pair(field, main, &delayed)?;
    }
    Ok(())
}

fn prices(m: &Memory, p: Province, good: TradeGood, page: &mut Page) -> GResult<()> {
    let (mut price, mut base) = (0, 0);
    hover::BASE_PRICE.target().call(m, [good.addr(), address(&mut base)])?;
    hover::PRICE.target().call(m, [good.addr(), address(&mut price), 0])?;
    let current = decimal(m, price, 2)?;
    let initial = decimal(m, base, 2)?;
    let money = |number: &[u8]| -> GResult<Vec<u8>> {
        Ok(game_string::written(m, |out| {
            game_string::append_checked(m, out, b"\xa7Y")?;
            game_string::append_checked(m, out, number)?;
            game_string::append_checked(m, out, b"\xa7!\xa4")
        })?
        .1)
    };
    let current_money = money(&current)?;
    let base_money = money(&initial)?;
    let with_base = game_string::localized_with(m, c"LEDGER_CURRENT_PRICE_WITH_BASE".as_ptr() as usize, &[(c"PRICE", &current_money), (c"BASE", &base_money)])?;
    page.put(ResourcePrice, &current)?;
    page.put(MarketPrice, &current)?;
    page.put(BasePrice, initial)?;
    // The ledger's two price rows have separate headings. The small price
    // beside the resource instead shows both prices in the same sentence.
    for (field, header, value) in [
        (BasePrice, game_string::localized(m, c"LEDGER_BASE_PRICE".as_ptr() as usize)?, Some(&base_money)),
        (MarketPrice, game_string::localized(m, c"LEDGER_CURRENT_PRICE".as_ptr() as usize)?, Some(&current_money)),
        (ResourcePrice, with_base, None),
    ] {
        let (_, tip) = game_string::written(m, |out| -> GResult<()> {
            game_string::append_checked(m, out, &header)?;
            if let Some(value) = value {
                game_string::append_checked(m, out, b": ")?;
                game_string::append_checked(m, out, value)?;
            }
            if field != BasePrice {
                game_string::append_checked(m, out, b"\n")?;
                hover::PRICE.target().call(m, [good.addr(), address(&mut price), out])?;
            }
            Ok(())
        })?;
        page.explain(field, tip)?;
    }
    let (mut global, mut local, mut amount, mut rate) = (0, 0, 0, 0);
    GLOBAL_OUTPUT.target().call(m, [good.addr(), address(&mut global)])?;
    reads::OUTPUT.target().call(m, [p.addr(), address(&mut local), 0, address(&mut amount), address(&mut rate)])?;
    let output = decimal(m, local, 2)?;
    let world_total = decimal(m, global, 2)?;
    page.put(GoodsProduction, [reads::decimal(local, 2).as_bytes(), b"/", reads::decimal(global, 2).as_bytes()].concat())?;
    page.explain(
        GoodsProduction,
        game_string::localized_with(m, c"PROVINCE_VIEW_TRADEGOODS_PRODUCTION".as_ptr() as usize, &[(c"NUM", &output), (c"TOTAL", &world_total)])?,
    )?;
    resource(m, p, good, page, &current)
}

fn resource(m: &Memory, p: Province, good: TradeGood, page: &mut Page, current: &[u8]) -> GResult<()> {
    let (_, main) = game_string::written(m, |out| -> GResult<()> {
        let (_, name) = game_string::written(m, |target| hover::GOOD.target().call(m, [good.addr(), target]))?;
        game_string::append_checked(m, out, b"\xa7Y")?;
        game_string::append_checked(m, out, &name)?;
        game_string::append_checked(m, out, b"\xa7!\n")?;
        if SETTING.call(m, [m.at(RIGHTS)])? as u8 != 0 {
            let changes = modifiers(m, GOODS_SET.target().call(m, [good.addr()])?, 0, true)?;
            if !changes.is_empty() {
                game_string::append_checked(m, out, &changes)?;
                game_string::append_checked(m, out, b"\n")?;
            }
        }
        if GOLD.target().call(m, [good.addr()])? as u8 != 0 {
            let (mut depletion, mut extra) = (0, 0);
            DEPLETION.target().call(m, [p.addr(), address(&mut depletion), out, address(&mut extra)])?;
        } else if hover::UNKNOWN.target().call(m, [good.addr()])? as u8 == 0 {
            let line = game_string::localized_with(m, c"RESOURCE_PRICE_DATA2".as_ptr() as usize, &[(c"PRICE", current)])?;
            game_string::append_checked(m, out, &line)?;
            let (_, producer) = game_string::written(m, |target| PRODUCER.target().call(m, [p.addr(), target]))?;
            if !producer.is_empty() {
                game_string::append_checked(m, out, b"\n")?;
                game_string::append_checked(m, out, &producer)?;
            }
        }
        Ok(())
    })?;
    let (_, delayed) = game_string::written(m, |out| DESCRIPTION.target().call(m, [good.addr(), out]))?;
    page.explain_pair(GoodDescription, main, delayed)?;
    if p.is_city(m)? {
        hover::distribution(m, p, page.owner, true, |table| {
            let [first, end, _] = table.vector;
            if containers::span(first, end, size_of::<hover::WeightedGood>(), 4096)? == 0 {
                return Ok(());
            }
            let Some(latent) = TradeGood::from_addr(m.ptr(first)?) else { return Ok(()) };
            page.overview.latent = Some(latent.frame(m)?);
            let (_, main) = game_string::written(m, |out| hover::EXPLAIN.target().call(m, [p.addr(), out, std::ptr::from_ref(table) as usize, 1]))?;
            let (_, name) = game_string::written(m, |out| hover::GOOD.target().call(m, [latent.addr(), out]))?;
            page.explain_pair(LatentGoods, main, game_string::localized_with(m, c"LATENT_RESOURCE_DESC".as_ptr() as usize, &[(c"GOODS", &name)])?)
        })?;
    }
    Ok(())
}

pub(super) fn capture(m: &Memory, ctx: &Ctx, p: Province, page: &mut Page) -> GResult<()> {
    development(m, ctx, p, page)?;
    income(m, p, page)?;
    trade(m, p, page)?;
    if let Some(good) = p.trade_good(m)? {
        prices(m, p, good, page)?;
    }
    Ok(())
}
