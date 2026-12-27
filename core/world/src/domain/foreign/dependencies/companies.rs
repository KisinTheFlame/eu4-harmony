//! Trade company entries in the subjects list. The region's province list
//! selects the command target. The participant's provinces supply the node
//! and trade power, and can be a different subset in a different order.
use super::{dlc, len, local, localized, text, values, written, yellow, CheckedCall, Command, Ctx, GResult, GameText, Memory, Metric, Point, Tag, Tip};
use crate::{
    commands::{write, Block},
    domain::{development::modifier_lines, foreign::Order, ProvinceId},
    Province, MAX_PROVINCES,
};
use eu4_harmony_core_native::{
    containers, game_string,
    objects::{campaign::functions::STATIC_MODIFIERS, TradeNode, TradeNodeDefinition},
};

const REGION: usize = 8;
const REGION_NAME: usize = 0x70;
const REGION_PROVINCES: usize = 0x40;
const TOTAL: usize = 0x10;
const POWER: usize = 0x38;
const INCOME: usize = 0x3c;
const PROMOTING: usize = 0x40;
const STRONG: usize = 0x41;
const MEMBERS: usize = 0x1e0;
const LOCAL_POWER: usize = Province::LOCAL_TRADE_POWER;
const PROVINCE_COMPANY: usize = 0x8a8;
use crate::domain::development::DLC_RANK as DHARMA;
use eu4_harmony_core_native::objects::campaign::globals::WEALTH_OF_NATIONS as WEALTH;
const DOMINANCE: usize = 0x233f248;
const MERCHANT_MODIFIER: usize = 0xb10;
const INFLATION: usize = 0x233e168;
const TRADE_BOOST: usize = 0x233f438;
const PROMOTE: usize = 0x1ce6660;
static PARTICIPANT: CheckedCall<2> = CheckedCall::direct(0xf61f67, "e8 c4 9e bd ff", "Trade company participant by country index");
static NAME: CheckedCall<2> = CheckedCall::direct(0xf62734, "e8 87 79 bd ff", "Trade company name for a country");
static FORMAT_INFLATION: CheckedCall<4> = CheckedCall::direct(0xf62b89, "e8 e2 b1 55 00", "Format investment inflation");
static FORMAT_BOOST: CheckedCall<5> = CheckedCall::direct(0xf62bb7, "e8 d4 92 55 00", "Format investment trade power");
static FORMAT_POWER: CheckedCall<4> = CheckedCall::direct(0xf6283f, "e8 fc 13 7a 00", "Format trade company control");

pub(super) fn points() -> Vec<Point> {
    vec![
        PARTICIPANT.point(),
        NAME.point(),
        FORMAT_INFLATION.point(),
        FORMAT_BOOST.point(),
        FORMAT_POWER.point(),
        Point::keep(0xf630ea, "4c 8b 42 08 49 8b 50 40 44 8b 02", "First province of the company region").uses(&[REGION, REGION_PROVINCES]),
        Point::keep(0xcff15, "4c 8b 32 48 8b 6a 08", "Region province vector bounds").uses(&[8]),
        Point::keep(0xf62ff7, "48 8b 40 08 48 83 c0 70", "Company region name").uses(&[REGION, REGION_NAME]),
        Point::keep(0xf61152, "8b 42 38 4c 63 47 10", "Participant and regional trade power").uses(&[POWER, TOTAL]),
        Point::keep(0xf61f71, "8b 40 3c", "Trade company income").uses(&[INCOME]),
        Point::keep(0xf62a3f, "80 78 40 00", "Promoting investments").uses(&[PROMOTING]),
        Point::keep(0xb3d0d4, "0f b6 47 41", "Strong trade company").uses(&[STRONG]),
        Point::keep(0xf5d1cf, "48 81 c2 e0 01 00 00", "Participant province vector").uses(&[MEMBERS]),
        Point::keep(0xf61e66, "4d 8b 4a 08 49 8b 12", "Participant province vector bounds").uses(&[8]),
        Point::keep(0xf5d1a6, "8b 81 90 08 00 00", "Company province trade power").uses(&[LOCAL_POWER]),
        Point::keep(0xf62cea, "48 8b 81 e8 00 00 00 4c 8b b0 a8 00 00 00 49 83 c6 30", "Company trade node name").uses(&[
            Province::TRADE_NODE,
            TradeNode::DEFINITION,
            TradeNodeDefinition::NAME,
        ]),
        Point::keep(0xf61bc2, "80 3d 87 e3 3d 01 00", "Trade company merchant availability").uses(&[WEALTH]),
        Point::keep(0xf61cba, "80 3d 7f e2 3d 01 00", "Company investment availability").uses(&[DHARMA]),
        Point::keep(0xf62862, "48 63 0d df c9 3d 01", "Trade company control threshold").uses(&[DOMINANCE]),
        Point::keep(0xf62910, "48 8b 88 10 0b 00 00", "Strong company modifier").uses(&[MERCHANT_MODIFIER]),
        Point::keep(0xf62b68, "8b 05 fa b5 3d 01", "Investment inflation").uses(&[INFLATION]),
        Point::keep(0xf62b91, "8b 0d a1 c8 3d 01", "Investment trade power").uses(&[TRADE_BOOST]),
        Point::keep(0xf63123, "c7 40 44 2b 32 00 00 48 c7 40 48 ff ff 00 00 48 8d 05 27 35 d8 00", "Promote investments command").uses(&[0x322b, PROMOTE]),
        Point::method(PROMOTE, 0x10, 0xb0b540, "Promote investments writer"),
        Point::keep(0xb0b558, "ba 9d 28 00 00", "Investment country token").uses(&[0x289d]),
        Point::keep(0xb0b571, "8b 5b 58 ba 43 28 00 00", "Investment province token").uses(&[0x2843]),
        Point::keep(0xb0b344, "49 8b 83 a8 08 00 00", "Investment target company").uses(&[PROVINCE_COMPANY]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Company {
    pub province: ProvinceId,
    pub name: Metric,
    pub region: GameText,
    pub payment: Metric,
    pub efficiency_sort: i32,
    pub trade_power: i32,
    pub strong: bool,
    pub merchant: Option<Tip>,
    pub promoting: bool,
    pub investment: Option<Tip>,
}

impl Company {
    pub(super) fn bytes(&self) -> usize {
        self.name.bytes()
            + len(&self.region)
            + self.payment.bytes()
            + self.merchant.as_ref().map_or(0, Tip::bytes)
            + self.investment.as_ref().map_or(0, Tip::bytes)
    }

    pub fn promote(&self, actor: Tag) -> Option<Command> {
        self.investment.as_ref()?;
        Some(Command { actor, subject: None, order: Order::PromoteInvestments { province: self.province, active: self.promoting } })
    }
}

fn first(m: &Memory, region: usize) -> GResult<Option<ProvinceId>> {
    if region == 0 {
        return Ok(None);
    }
    let begin = m.ptr(region + REGION_PROVINCES)?;
    let end = m.ptr(region + REGION_PROVINCES + 8)?;
    if containers::span(begin, end, 4, MAX_PROVINCES)? == 0 {
        return Ok(None);
    }
    Ok(ProvinceId::new(m.u32(begin)?))
}

fn investment(actor: Tag, province: ProvinceId) -> String {
    write("promote_investments", Block::new().tag("country", actor.letters()).word("province", province.get()))
}

// The native command is a toggle. Recheck both its destination and the
// displayed state before writing it, so a stale click cannot undo a change.
pub(in crate::domain::foreign) fn promotion_command(m: &Memory, ctx: &Ctx, province: ProvinceId, active: bool) -> GResult<Option<String>> {
    if !dlc(m, DHARMA)? {
        return Ok(None);
    }
    let Some(p) = crate::province_array(m, ctx.world)?.get(province.get() as usize) else { return Ok(None) };
    let company = m.ptr(p.addr() + PROVINCE_COMPANY)?;
    if company == 0 || first(m, m.ptr(company + REGION)?)? != Some(province) {
        return Ok(None);
    }
    let participant = PARTICIPANT.target().call(m, [company, ctx.player.0 as usize])?;
    Ok((participant != 0 && (m.u8(participant + PROMOTING)? != 0) == active).then(|| investment(ctx.player, province)))
}

fn efficiency(power: i32, total: i32) -> i32 {
    if total == 0 {
        return -100;
    }
    ((i64::from(power) * 1000 / i64::from(total)) as i32).wrapping_mul(100)
}

fn merchant_tip(m: &Memory, company: &GameText, strong: bool, control: i32) -> GResult<Tip> {
    let key = if strong { c"SV_TRADE_COMPANY_STRONG" } else { c"SV_TRADE_COMPANY_NOT_STRONG" };
    let main = localized(m, key, &[(c"NAME", company.as_bytes())])?;
    let threshold = m.i32(m.at(DOMINANCE))?.wrapping_mul(100);
    let required = written(m, |out| FORMAT_POWER.target().call(m, [out, &raw const threshold as usize, 0, 0]))?;
    let share = written(m, |out| FORMAT_POWER.target().call(m, [out, &raw const control as usize, 1, 0]))?;
    let desc = localized(m, c"SV_TRADE_COMPANY_CONTROL_DESC", &[(c"VAL", required.as_bytes()), (c"MYVAL", share.as_bytes())])?;
    let modifier = m.ptr(STATIC_MODIFIERS.call(m, [])? + MERCHANT_MODIFIER)?;
    let lines = modifier_lines(m, modifier, false)?;
    Ok(Tip::new(main, text([desc.as_bytes(), b"\n", lines.as_bytes()].concat())?))
}

fn investment_tip(m: &Memory, active: bool) -> GResult<Tip> {
    let title = local(m, c"PROMOTE_INVESTMENTS")?;
    let key = if active { c"DISABLE_X" } else { c"ENABLE_X" };
    let main = yellow(&localized(m, key, &[(c"X", title.as_bytes())])?, b"")?;
    let inflation = m.i32(m.at(INFLATION))?;
    let boost = m.i32(m.at(TRADE_BOOST))?;
    let cost = written(m, |out| FORMAT_INFLATION.target().call(m, [out, &raw const inflation as usize, 2, 0]))?;
    let value = written(m, |out| FORMAT_BOOST.target().call(m, [out, &raw const boost as usize, 1, 1, 1]))?;
    Ok(Tip::new(main, localized(m, c"promote_investments_desc", &[(c"VAL", value.as_bytes()), (c"INFLATION", cost.as_bytes())])?))
}

fn payment(m: &Memory, income: i32) -> GResult<Metric> {
    let amount = values::decimal(income, false, false)?;
    let one_decimal = &amount.as_bytes()[..len(&amount) - 1];
    Ok(Metric { label: values::decimal(income, false, true)?, tip: localized(m, c"SV_TRADE_COMPANY_INCOME", &[(c"INCOME", one_decimal)])?.into() })
}

struct Holdings {
    trade_power: i32,
    node: GameText,
}

fn holdings(m: &Memory, participant: usize) -> GResult<Holdings> {
    let begin = m.ptr(participant + MEMBERS)?;
    let count = containers::span(begin, m.ptr(participant + MEMBERS + 8)?, 8, MAX_PROVINCES)?;
    let mut trade_power = 0i32;
    let mut node = GameText::empty();
    for index in 0..count {
        let Some(p) = Province::from_addr(m.ptr(begin + 8 * index)?) else { continue };
        trade_power = trade_power.wrapping_add(p.local_trade_power(m)?);
        if index == 0 {
            if let Some(trade) = p.trade_node(m)? {
                if let Some(def) = trade.definition(m)? {
                    node = text(def.name().read(m)?)?;
                }
            }
        }
    }
    Ok(Holdings { trade_power, node })
}

pub(super) fn read(m: &Memory, ctx: &Ctx) -> GResult<Box<[Company]>> {
    let mut rows = Vec::new();
    let companies = containers::pointers(m, ctx.country.addr() + super::super::COMPANIES, MAX_PROVINCES)?;
    if companies.is_empty() || ctx.player.index() < 0 {
        return Ok(Box::default());
    }
    let wealth = dlc(m, WEALTH)?;
    let dharma = dlc(m, DHARMA)?;
    for company in companies {
        if company == 0 {
            continue;
        }
        let args = [company, ctx.player.0 as usize];
        let participant = PARTICIPANT.target().call(m, args)?;
        if participant == 0 {
            continue;
        }
        let region = m.ptr(company + REGION)?;
        let Some(province) = first(m, region)? else { continue };
        let region = text(game_string::read(m, region + REGION_NAME)?)?;
        let label = text(game_string::read(m, NAME.target().call(m, args)?)?)?;
        let Holdings { trade_power, node } = holdings(m, participant)?;
        let tip = Tip::new(
            localized(m, c"SV_TRADE_COMPANY_NAME", &[(c"NAME", label.as_bytes())])?,
            localized(m, c"SV_TRADE_COMPANY_NAME_DESC", &[(c"REGION", region.as_bytes()), (c"NODE", node.as_bytes())])?,
        );
        let efficiency_sort = efficiency(m.i32(participant + POWER)?, m.i32(company + TOTAL)?);
        // The sort key reads participation even when the icon is hidden.
        let strong = m.u8(participant + STRONG)? != 0;
        let merchant = wealth.then(|| merchant_tip(m, &label, strong, efficiency_sort)).transpose()?;
        let promoting = m.u8(participant + PROMOTING)? != 0;
        rows.push(Company {
            province,
            name: Metric { label, tip },
            region,
            payment: payment(m, m.i32(participant + INCOME)?)?,
            efficiency_sort,
            trade_power,
            strong,
            merchant,
            promoting,
            investment: dharma.then(|| investment_tip(m, promoting)).transpose()?,
        });
    }
    Ok(rows.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn member_provinces_supply_the_first_node_and_combined_power() {
        let m = Memory { base: 0 };
        let def = Object::new(0x50).string(TradeNodeDefinition::NAME, "Bengal");
        let node = Object::new(0xb0).points_to(TradeNode::DEFINITION, def);
        let a = Object::new(LOCAL_POWER + 4).points_to(Province::TRADE_NODE, node).i32(LOCAL_POWER, 1200);
        let b = Object::new(LOCAL_POWER + 4).i32(LOCAL_POWER, 345);
        let participant = Object::new(MEMBERS + 24).vector(MEMBERS, &[a.at() as u64, b.at() as u64]);
        let data = holdings(&m, participant.at()).unwrap();
        assert_eq!(data.node.as_bytes(), b"Bengal");
        assert_eq!(data.trade_power, 1545);
        assert_eq!(holdings(&m, Object::new(MEMBERS + 24).at()).unwrap().trade_power, 0);
    }

    #[test]
    fn control_truncates_before_scaling_and_handles_large_values() {
        assert_eq!(efficiency(1, 3), 33300);
        assert_eq!(efficiency(9_000_000, 12_000_000), 75000);
        assert_eq!(efficiency(1, 0), -100);
    }

    #[test]
    fn investment_uses_the_first_region_id_and_rejects_empty_regions() {
        let m = Memory { base: 0 };
        let region = Object::new(0x58).vector(REGION_PROVINCES, &[183 | (207u64 << 32)]);
        let id = first(&m, region.at()).unwrap().unwrap();
        assert_eq!(investment(Tag(0x0100_0001_0041_5246), id), "promote_investments={ country=\"FRA\" province=183 }");
        assert_eq!(first(&m, Object::new(0x58).at()).unwrap(), None);
    }
}
