//! The colony and province hover paths share data producers. Only the
//! simulation calls these functions. No native tooltip receives a widget.
use super::*;
use crate::domain::CheckedCall;
use eu4_harmony_core_native::{containers, game_heap, objects::RebelFaction};

static MINIMUM: CheckedCall<3> = CheckedCall::direct(0x137b0fd, "e8 ee f6 69 ff", "local autonomy floor");
static LIMIT: CheckedCall<4> = CheckedCall::direct(0x137b154, "e8 47 f8 69 ff", "local autonomy ceiling");
static DISTANCE: CheckedCall<3> = CheckedCall::direct(0xe3327c, "e8 1f f2 49 ff", "distance to a colony");
static JOURNEY: CheckedCall<2> = CheckedCall::direct(0xe33293, "e8 78 f9 51 ff", "days to a colony");
static SETTLE: CheckedCall<4> = CheckedCall::direct(0xe3332d, "e8 1e fa 51 ff", "colonist placement chance");
static BASE_PRICE: CheckedCall<2> = CheckedCall::direct(0x137e574, "e8 b7 b7 d1 fe", "trade good base price");
static PRICE: CheckedCall<3> = CheckedCall::direct(0x137e490, "e8 5b 34 9b ff", "trade good current price and changes");
static UNKNOWN: CheckedCall<1> = CheckedCall::direct(0xe34da5, "e8 a6 e0 ef ff", "unrevealed trade good");
static WEIGHTS: CheckedCall<5> = CheckedCall::direct(0xe34e89, "e8 f2 e9 bc ff", "colonial trade good weights");
static LATENT: CheckedCall<5> = CheckedCall::direct(0xe35074, "e8 07 e8 bc ff", "latent trade good weights");
static EXPLAIN: CheckedCall<4> = CheckedCall::direct(0xe3508b, "e8 90 ee bc ff", "latent trade good explanation");
static GOOD: CheckedCall<2> = CheckedCall::direct(0xe34d86, "e8 d5 2a 3c ff", "trade good description");
static FACTION: CheckedCall<1> = CheckedCall::direct(0x137b20a, "e8 81 a3 6a ff", "likely provincial revolt");
static REASONS: CheckedCall<2> = CheckedCall::direct(0x137b236, "e8 75 bb 72 ff", "rebel demands");
const GOOD_FRAME: usize = 0x78;
const REBEL_TYPE_IMAGE: usize = eu4_harmony_core_native::objects::RebelFactionType::IMAGE;

pub(super) fn points() -> Vec<Point> {
    vec![
        MINIMUM.point(),
        LIMIT.point(),
        DISTANCE.point(),
        JOURNEY.point(),
        SETTLE.point(),
        BASE_PRICE.point(),
        PRICE.point(),
        UNKNOWN.point(),
        WEIGHTS.point(),
        LATENT.point(),
        EXPLAIN.point(),
        GOOD.point(),
        FACTION.point(),
        REASONS.point(),
        Point::keep(0xe32ff4, "8b 52 78", "resource icon frame").uses(&[GOOD_FRAME]),
        Point::keep(0x1376a1e, "48 8b 48 20 44 8b 61 38", "rebel type shield").uses(&[RebelFaction::TYPE, REBEL_TYPE_IMAGE]),
    ]
}
#[repr(C)]
#[derive(Default)]
struct Distribution {
    vector: [usize; 3],
    total: i32,
}
#[repr(C)]
struct WeightedGood {
    definition: usize,
    weight: i32,
}
fn distribution<T>(m: &Memory, p: Province, viewer: Tag, latent: bool, read: impl FnOnce(&Distribution) -> GResult<T>) -> GResult<T> {
    let mut table = Distribution::default();
    let call = if latent { &LATENT } else { &WEIGHTS };
    let result = call.target().call(m, [p.addr(), &raw mut table as usize, viewer.0 as usize, usize::from(!latent), usize::from(latent)]);
    let result = match result {
        Ok(_) => read(&table),
        Err(e) => Err(e.into()),
    };
    game_heap::free_vector(m, table.vector)?;
    result
}
fn percentage(weight: i32, total: i32) -> Option<String> {
    if weight <= 0 || total <= 0 {
        return None;
    }
    let tenths = i64::from(weight) * 1000 / i64::from(total);
    Some(format!("{}.{:01}%", tenths / 10, tenths % 10))
}
fn probabilities(m: &Memory, p: Province, viewer: Tag, tip: &mut Vec<u8>) -> GResult<()> {
    distribution(m, p, viewer, false, |table| {
        let [first, end, _] = table.vector;
        let count = containers::span(first, end, size_of::<WeightedGood>(), 4096)?;
        if count > 0 {
            tip.push(b'\n');
            tip.extend(game_string::localized(m, c"TRADE_GOODS_ONMAP_UNKNOWN_1".as_ptr() as usize)?);
        }
        for i in 0..count {
            let at = first + i * size_of::<WeightedGood>();
            let Some(percent) = percentage(m.i32(at + std::mem::offset_of!(WeightedGood, weight))?, table.total) else { continue };
            let good = m.ptr(at)?;
            if good == 0 {
                continue;
            }
            let (_, label) = game_string::written(m, |out| GOOD.target().call(m, [good, out]))?;
            tip.push(b'\n');
            tip.extend(label);
            tip.extend_from_slice(format!("  {percent}").as_bytes());
        }
        Ok(())
    })?;
    distribution(m, p, viewer, true, |table| {
        if table.vector[0] != table.vector[1] {
            let (_, body) = game_string::written(m, |out| EXPLAIN.target().call(m, [p.addr(), out, std::ptr::from_ref(table) as usize, 0]))?;
            if !body.is_empty() {
                tip.push(b'\n');
                tip.extend(game_string::localized_with(m, c"LATENT_TRADE_GOODS_TOOLTIP_HEADER".as_ptr() as usize, &[(c"BODY", &body)])?);
            }
        }
        Ok(())
    })
}
pub(super) fn capture(m: &Memory, p: Province, page: &mut Page) -> GResult<()> {
    if let Some(good) = p.trade_good(m)? {
        page.good_frame = m.i32(good.addr() + GOOD_FRAME)?;
        if page.query.view == View::Province {
            let mut amount = 0i32;
            BASE_PRICE.target().call(m, [good.addr(), &raw mut amount as usize])?;
            page.put(Field::BasePrice, format!("{:.2}", crate::thousandths(amount)))?;
            let (_, changes) = game_string::written(m, |out| PRICE.target().call(m, [good.addr(), &raw mut amount as usize, out]))?;
            page.put(Field::MarketPrice, format!("{:.2}", crate::thousandths(amount)))?;
            page.explain(Field::MarketPrice, changes)?;
        }
        let (_, mut tip) = game_string::written(m, |out| GOOD.target().call(m, [good.addr(), out]))?;
        if page.query.view == View::Colony && UNKNOWN.target().call(m, [good.addr()])? as u8 != 0 {
            probabilities(m, p, page.actor, &mut tip)?;
        }
        page.put(Field::GoodDescription, tip)?;
    }
    if page.query.view != View::Province {
        return Ok(());
    }
    let mut limit = 0i32;
    let (_, mut bounds) = game_string::written(m, |out| MINIMUM.target().call(m, [p.addr(), &raw mut limit as usize, out]))?;
    let (_, max) = game_string::written(m, |out| LIMIT.target().call(m, [p.addr(), &raw mut limit as usize, 0, out]))?;
    if !max.is_empty() {
        bounds.push(b'\n');
        bounds.extend(max);
    }
    page.explain(Field::Autonomy, bounds)?;
    let Some(faction) = RebelFaction::from_addr(FACTION.target().call(m, [p.addr()])?) else { return Ok(()) };
    let Some(kind) = faction.r#type(m)? else { return Ok(()) };
    page.rebel_shield = Some(!m.i32(kind.addr() + REBEL_TYPE_IMAGE)?);
    let mut text = faction.name().read(m)?;
    text.extend_from_slice(format!("  {:.1}%\n", crate::thousandths(faction.progress(m)?)).as_bytes());
    let (_, reason) = game_string::written(m, |out| REASONS.target().call(m, [faction.addr(), out]))?;
    text.extend(reason);
    page.put(Field::Faction, text)
}
pub(super) fn journey(m: &Memory, country: usize, p: Province, page: &mut Page) -> GResult<()> {
    let mut distance = 0i32;
    DISTANCE.target().call(m, [country, &raw mut distance as usize, p.addr()])?;
    if (0..99_999_000).contains(&distance) {
        let days = (JOURNEY.target().call(m, [country, p.addr()])? as i32).to_string();
        page.put(Field::Arrival, game_string::localized_with(m, c"OUTLINER_NUM_DAYS".as_ptr() as usize, &[(c"NUM", days.as_bytes())])?)?;
        page.explain(Field::Arrival, game_string::localized_with(m, c"COLONYTIME".as_ptr() as usize, &[(c"TIME", days.as_bytes())])?)?;
    }
    let mut chance = 0i32;
    let (_, why) = game_string::written(m, |out| SETTLE.target().call(m, [country, &raw mut chance as usize, p.addr(), out]))?;
    colony_chance(m, page, Field::SettlementChance, chance, why)
}
pub(super) fn colony_chance(m: &Memory, page: &mut Page, field: Field, chance: i32, why: Vec<u8>) -> GResult<()> {
    let number = format!("{:.1}", f64::from(chance) / 10.);
    page.put(field, format!("{number}%"))?;
    let mut body = game_string::localized_with(m, c"COLONYCHANCE".as_ptr() as usize, &[(c"CHANCE", number.as_bytes())])?;
    if !why.is_empty() {
        body.push(b'\n');
        body.extend(why);
    }
    page.explain(field, body)
}

pub(super) fn describe(m: &Memory, page: &mut Page) -> GResult<()> {
    use Field::*;
    for (field, amount) in &page.values {
        let key = match field {
            Tax => c"BASE_TAX",
            Production => c"BASE_PRODUCTION",
            Manpower => c"BASE_MANPOWER",
            Unrest => c"LOCAL_UNREST",
            Autonomy => c"MAPMODE_LOCAL_AUTONOMY",
            Devastation => c"LEDGER_DEVASTATION",
            Prosperity => c"PROSPERITY",
            Natives => c"HEADER_NATIVES",
            Aggression => c"AGGRESSIVENESS",
            Ferocity => c"LEDGER_FEROCITY",
            Garrison => c"PW_GARRISON",
            Fort => c"FORT_LEVEL",
            Supply => c"SUPPLY_LIMIT",
            AvailableManpower => c"MANPOWER",
            Sailors => c"SAILORS",
            TradePower => c"TRADE_POWER",
            BasePrice => c"LEDGER_BASE_PRICE",
            MarketPrice => c"LEDGER_CURRENT_PRICE",
            TradeValue => c"TRADE_VALUE",
            Produced => c"LEDGER_TC_GOODS_PRODUCED",
            Income | StateIncome => c"INCOME",
            Leader => c"SIEGE_BONUS_LEADER",
            Artillery => c"SIEGE_BONUS_ARTILLERY",
            Breach => c"SIEGE_BONUS_BREACH",
            FortPenalty => c"SIEGE_BONUS_FORT",
            Roll => c"SIEGE_BONUS_DICE",
            Blockade if amount.as_bytes() == b"0" => c"SIEGE_BONUS_BLOCKADED",
            Blockade => c"SIEGE_BONUS_NOBLOCKADE",
            Progress if page.query.view == View::Siege => c"SIEGE_STATUS_EXPLANATION",
            _ => continue,
        };
        let mut body = game_string::localized(m, key.as_ptr() as usize)?;
        body.push(b' ');
        body.extend(amount.as_bytes());
        if let Some((_, extra)) = page.explanations.iter_mut().find(|(f, _)| f == field) {
            body.push(b'\n');
            body.extend(extra.main.as_bytes());
            extra.main = text(body)?;
        } else {
            page.explanations.push((*field, text(body)?.into()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weights_follow_native_thousandths_before_percent_formatting() {
        assert_eq!(percentage(1, 3).as_deref(), Some("33.3%"));
        assert_eq!(percentage(0, 0), None);
        assert_eq!(percentage(1, 0), None);
        assert_eq!(percentage(i32::MAX, i32::MAX).as_deref(), Some("100.0%"));
    }
}
