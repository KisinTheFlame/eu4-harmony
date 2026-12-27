use super::{len, merchants as merchant, rows, text, trade as t, Choice, Command, GameText};
use crate::{
    commands::{write, Block},
    domain::{
        development::{economy::SIGNED_BALANCE, institutions::scaled_sources, DEVELOPMENT},
        dialogs::hover::topbar,
        discovered, CheckedCall, Tip,
    },
    economy::FORMAT_MODIFIER_BREAKDOWN,
    envoys, modifiers, power, province_array, Ctx, GResult, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions::COUNTRY_NAME, RouteOptions},
    points::{GameFunction, Point},
};
use eu4_harmony_remote::{choices::PowerKind, merchants::Mission};
use std::ffi::CStr;

mod shields;

static INLAND: CheckedCall<2> = CheckedCall::direct(0x10222f1, "e8 9a b8 3c ff", "inland merchant power");
const TRADE_POWER: usize = 0x23;
const STEERING: usize = 0x95;
const PRIVATEER: usize = 0xb7;
const GOODS: usize = 0xb8;
const EMBARGO: usize = 0x9c;
static EFFICIENCY: CheckedCall<4> = CheckedCall::direct(0x102169a, "e8 d1 19 31 ff", "trade efficiency");
static COLLECT: CheckedCall<5> = CheckedCall::direct(0x101dc74, "e8 17 b2 b3 ff", "trade page collected income");
static TRANSFER: CheckedCall<3> = CheckedCall::direct(0x101dd68, "e8 43 d7 b3 ff", "trade page transferred value");
static RANGE: CheckedCall<2> = CheckedCall::direct(0x1021c83, "e8 48 e7 32 ff", "trade range");
static PROMOTE: CheckedCall<3> = CheckedCall::direct(0x1022461, "e8 3a 23 3d ff", "trade page mercantilism check");
const BASE_INCOME: usize = 0x778;

static RANGE_LABEL: CheckedCall<2> = CheckedCall::direct(0x10201fa, "e8 41 39 6e 00", "Trade range label");
static MERCANTILISM_LABEL: CheckedCall<4> = CheckedCall::direct(0x10202b5, "e8 e6 de 49 00", "Mercantilism label");
static IN_RANGE: CheckedCall<3> = CheckedCall::direct(0x1023913, "e8 b8 e7 32 ff", "Trade page node range check");
static DISTANCE: CheckedCall<5> = CheckedCall::direct(0x102642d, "e8 7e c2 32 ff", "Trade distance to a known node");
static TRANSFERS: CheckedCall<3> = CheckedCall::direct(0x101dacc, "e8 3f e5 b3 ff", "Trade node transfers power");
static PROPAGATED: CheckedCall<3> = CheckedCall::direct(0x101db00, "e8 7b 99 b3 ff", "Trade node upstream indicator");
static LEADER: CheckedCall<3> = CheckedCall::direct(0x101d7ee, "e8 ad 99 b3 ff", "Leading country and power in a trade node");
static ROW_VALUE: CheckedCall<2> = CheckedCall::direct(0x101dc80, "e8 7b f6 ff ff", "Trade row number");
static DECIMAL: CheckedCall<4> = CheckedCall::direct(0x101ea94, "e8 a7 51 6e 00", "Trade tooltip number");
static PERCENT: CheckedCall<5> = CheckedCall::direct(0x1026d96, "e8 f5 50 49 00", "Trade tooltip percentage");
static ROUND: CheckedCall<3> = CheckedCall::direct(0x102539e, "e8 fd d4 6e 00", "Round estimated node income");
static CARAVAN: CheckedCall<8> = CheckedCall::direct(0x1025f7b, "e8 c0 b0 b3 ff", "Inland caravan power description");
static GOODS_TEXT: CheckedCall<4> = CheckedCall::direct(0x1025d6d, "e8 8e 41 8c ff", "Trade goods modifier name");
static STEERING_TEXT: CheckedCall<4> = CheckedCall::direct(0x10262bb, "e8 90 7e b2 ff", "Trade steering from nodes");
static ARRIVAL: CheckedCall<3> = CheckedCall::direct(0x101cdf2, "e8 89 33 6e ff", "Merchant arrival time");
static ENVOY_TEXT: CheckedCall<3> = CheckedCall::direct(0x101d113, "e8 58 25 6e ff", "Merchant status");
static MERCHANT_LOCATION: CheckedCall<2> = CheckedCall::direct(0x10258fd, "e8 8e a6 6d ff", "Merchant location for recall");
static RETURN_DAYS: CheckedCall<2> = CheckedCall::direct(0x102592c, "e8 cf 60 23 ff", "Remaining merchant return days");
static TRAVEL_DAYS: CheckedCall<3> = CheckedCall::direct(0x1025995, "e8 c6 6b 23 ff", "Merchant travel days to capital");
const COLLECT_TEXT: GameFunction<3> = GameFunction::at(0x38ab10);
const UPSTREAM: GameFunction<5> = GameFunction::at(0xb5fd20);
pub(in crate::domain) const MISSION_TEXT: GameFunction<3> = GameFunction::at(0xb5c9b0);
const POWER_TEXT: GameFunction<3> = GameFunction::at(0xb57890);
const POWER_SOURCES: GameFunction<4> = GameFunction::at(0xb5b5a0);
const INCOMING: GameFunction<2> = GameFunction::at(0xb56fc0);
const OUTGOING: usize = 0xbc;
const ENVOY_NAME: usize = 0x20;
const DESTINATION: usize = 0x38;
const FORCED_STEERING: usize = 0x1764;
const TRADE_MANAGER: usize = 0x2198;
const MERCANTILISM: usize = 0x3148;
const TRADE_EFFICIENCY: usize = 0xe;
const TRADE_RANGE: usize = 0x91;
const INLAND_POWER: usize = 0xb0;
const TECH_RANGE: usize = 0x54;
const TECH_EFFICIENCY: usize = 0x20;
const LAST_MONTH: [usize; 10] = [crate::Country::LAST_INCOME, 0x784, 0x788, 0x774, 0x77c, 0x780, 0x798, 0x79c, 0x7a4, 0x78c];

pub(super) fn points() -> Vec<Point> {
    let mut points = shields::points();
    points.extend([
        ARRIVAL.point(),
        ENVOY_TEXT.point(),
        Point::keep(0x101ced0, "4d 8d 4b 20", "Merchant name").uses(&[ENVOY_NAME]),
        RANGE_LABEL.point(),
        MERCANTILISM_LABEL.point(),
        IN_RANGE.point(),
        DISTANCE.point(),
        TRANSFERS.point(),
        PROPAGATED.point(),
        LEADER.point(),
        ROW_VALUE.point(),
        DECIMAL.point(),
        PERCENT.point(),
        ROUND.point(),
        CARAVAN.point(),
        GOODS_TEXT.point(),
        STEERING_TEXT.point(),
        MERCHANT_LOCATION.point(),
        RETURN_DAYS.point(),
        TRAVEL_DAYS.point(),
        Point::keep(COLLECT_TEXT, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 56 41", "Describe collected trade income"),
        Point::keep(UPSTREAM, "48 89 5c 24 18 48 89 4c 24 08 55 56 57 41 54 41", "Upstream trade power"),
        Point::keep(MISSION_TEXT, "48 89 5c 24 18 48 89 54 24 10 55 56 57 41 54 41", "Merchant mission tooltip"),
        Point::keep(POWER_TEXT, "48 89 5c 24 20 48 89 54 24 10 55 56 57 41 54 41", "Current trade power description"),
        Point::keep(POWER_SOURCES, "4c 8b dc 41 56 48 83 ec 60 49 89 7b e0 49 8b f8", "Sources of trade power"),
        Point::keep(INCOMING, "45 33 c0 4c 8b c9 44 89 02 48 8b 81 f8 00 00 00", "Incoming trade value"),
        Point::keep(0x101df9a, "41 2b 83 bc 00 00 00", "Trade value leaving the node").uses(&[OUTGOING]),
        Point::keep(0x101e1da, "4c 8b 42 38", "Merchant destination").uses(&[DESTINATION]),
        Point::keep(0x101e0a7, "83 b8 64 17 00 00 00", "Forced trade steering").uses(&[FORCED_STEERING]),
        Point::keep(0x10262a8, "48 81 c1 98 21 00 00", "Trade manager").uses(&[TRADE_MANAGER]),
        Point::keep(0x10261ba, "48 8d 88 48 31 00 00", "Mercantilism modifiers").uses(&[MERCANTILISM]),
        Point::keep(0x10269e1, "c7 85 80 00 00 00 91 00 00 00", "Trade range modifier").uses(&[TRADE_RANGE]),
        Point::keep(0x1026e8c, "c7 85 80 00 00 00 0e 00 00 00", "Trade efficiency modifier").uses(&[TRADE_EFFICIENCY]),
        Point::keep(0x102695c, "8b 48 54", "Trade range from technology").uses(&[TECH_RANGE]),
        Point::keep(0x1026d73, "8b 48 20", "Trade efficiency from technology").uses(&[TECH_EFFICIENCY]),
        Point::keep(0x1025ec9, "41 b8 b0 00 00 00", "Inland caravan power modifier").uses(&[INLAND_POWER]),
        Point::keep(
            0x102249d,
            "41 8b 95 70 07 00 00 41 89 96 5c 03 00 00 41 8b 85 84 07 00 00 41 89 86 60 03 00 00 41 8b 8d 88 07 00 00",
            "Trade pie tax income",
        )
        .uses(&[LAST_MONTH[0], LAST_MONTH[1], LAST_MONTH[2]]),
        Point::keep(0x102255a, "41 8b 85 74 07 00 00", "Trade pie production income").uses(&[LAST_MONTH[3]]),
        Point::keep(0x102262a, "41 8b 85 7c 07 00 00 41 89 86 7c 03 00 00 41 8b 85 80 07 00 00", "Trade pie gold and tariff income")
            .uses(&[LAST_MONTH[4], LAST_MONTH[5]]),
        Point::keep(
            0x10226a0,
            "41 8b 8d 98 07 00 00 41 89 8e 88 03 00 00 41 8b 95 9c 07 00 00 03 d1 41 89 96 88 03 00 00 \
             45 8b 85 a4 07 00 00 44 03 c2 45 89 86 88 03 00 00 41 8b 95 8c 07 00 00",
            "Other income in the trade pie",
        )
        .uses(&[LAST_MONTH[6], LAST_MONTH[7], LAST_MONTH[8], LAST_MONTH[9]]),
        COLLECT.point(),
        INLAND.point(),
        Point::keep(0x1021770, "83 3c c1 23", "global trade power modifier").uses(&[TRADE_POWER]),
        Point::keep(0x1021d30, "81 3c c1 95 00 00 00", "trade steering modifier").uses(&[STEERING]),
        Point::keep(0x1022241, "41 b8 b7 00 00 00", "privateer modifier").uses(&[PRIVATEER]),
        Point::keep(0x1022381, "41 b8 b8 00 00 00", "trade goods modifier").uses(&[GOODS]),
        Point::keep(0x1022c8d, "41 b8 9c 00 00 00", "embargo modifier").uses(&[EMBARGO]),
        TRANSFER.point(),
        EFFICIENCY.point(),
        RANGE.point(),
        PROMOTE.point(),
        Point::keep(0x10225c8, "49 63 9d 78 07 00 00", "Trade income last month").uses(&[BASE_INCOME]),
    ]);
    points
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trade {
    pub efficiency: GameText,
    pub range: GameText,
    pub steering: GameText,
    pub global: GameText,
    pub privateer: GameText,
    pub goods: GameText,
    pub inland: GameText,
    pub embargo: GameText,
    pub income: GameText,
    pub mercantilism: GameText,
    pub promote: Choice,
    pub promote_delayed: GameText,
    pub tips: TradeTips,
    pub shields: shields::Shields,
    pub nodes: Box<[Node]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub location: i32,
    pub destination: Option<TradeDestination>,
    pub name: GameText,
    pub leader: Option<Tag>,
    pub leader_tip: GameText,
    pub income_frame: Option<i32>,
    pub indicator_tip: Tip,
    pub income_tip: Tip,
    pub power_tip: Tip,
    pub total_tip: Tip,
    pub value_tip: Tip,
    pub mission_tip: Tip,
    pub send_tip: GameText,
    pub send_label: GameText,
    pub may_send: bool,
    pub income_label: GameText,
    pub total_label: GameText,
    pub power_label: GameText,
    pub value_label: GameText,
    pub power: i32,
    pub total: i32,
    pub share: i32,
    pub value: i32,
    pub income: i32,
    pub collects: bool,
    pub home: bool,
    pub mission: Option<bool>,
    pub arriving: bool,
    pub merchant_name: GameText,
    pub collect_delayed: GameText,
    pub transfer_delayed: GameText,
    pub collect: Choice,
    pub transfer: Choice,
    pub recall: Choice,
}
impl Trade {
    pub(super) fn bytes(&self) -> usize {
        [&self.efficiency, &self.range, &self.steering, &self.global, &self.privateer, &self.goods, &self.embargo, &self.income, &self.mercantilism]
            .into_iter()
            .map(len)
            .sum::<usize>()
            + len(&self.inland)
            + self.promote.bytes()
            + len(&self.promote_delayed)
            + self.tips.bytes()
            + self.shields.bytes()
            + rows(&self.nodes, |n| {
                len(&n.name)
                    + len(&n.leader_tip)
                    + n.indicator_tip.bytes()
                    + n.income_tip.bytes()
                    + n.power_tip.bytes()
                    + n.total_tip.bytes()
                    + n.value_tip.bytes()
                    + n.mission_tip.bytes()
                    + len(&n.send_tip)
                    + len(&n.send_label)
                    + len(&n.income_label)
                    + len(&n.power_label)
                    + len(&n.total_label)
                    + len(&n.value_label)
                    + len(&n.merchant_name)
                    + len(&n.collect_delayed)
                    + len(&n.transfer_delayed)
                    + n.collect.bytes()
                    + n.transfer.bytes()
                    + n.recall.bytes()
            })
    }
}

fn tip(main: Vec<u8>, delayed: Vec<u8>) -> GResult<Tip> {
    Ok(Tip::new(text(main)?, text(delayed)?))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TradeTips {
    pub efficiency: Tip,
    pub global: Tip,
    pub range: Tip,
    pub steering: Tip,
    pub mercantilism: Tip,
    pub privateer: Tip,
    pub inland: Tip,
    pub goods: Tip,
    pub embargo: Tip,
    pub income: Tip,
    pub pie: Tip,
}

impl TradeTips {
    fn bytes(&self) -> usize {
        [
            &self.efficiency,
            &self.global,
            &self.range,
            &self.steering,
            &self.mercantilism,
            &self.privateer,
            &self.inland,
            &self.goods,
            &self.embargo,
            &self.income,
            &self.pie,
        ]
        .into_iter()
        .map(Tip::bytes)
        .sum()
    }
}

fn loc(m: &Memory, key: &CStr) -> GResult<Vec<u8>> {
    Ok(game_string::localized(m, key.as_ptr() as usize)?)
}
fn decimal(m: &Memory, value: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| DECIMAL.target().call(m, [out, &raw const value as usize, digits, 0]))?.1)
}
fn percent(m: &Memory, value: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::written(m, |out| PERCENT.target().call(m, [out, &raw const value as usize, digits, 1, 1]))?.1)
}
fn amount(m: &Memory, key: &CStr, value: i32, digits: usize) -> GResult<Vec<u8>> {
    Ok(game_string::localized_with(m, key.as_ptr() as usize, &[(c"VAL", &decimal(m, value, digits)?)])?)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeDestination {
    pub province: crate::domain::ProvinceId,
    pub node: crate::domain::alerts::TradeNodeId,
}

pub(in crate::domain) fn country_name(m: &Memory, tag: Tag) -> GResult<Vec<u8>> {
    let name = COUNTRY_NAME.call(m, [&raw const tag.0 as usize, 0, 0, 0])?;
    Ok(game_string::read(m, name)?)
}
fn label(m: &Memory, value: i32, currency: bool) -> GResult<GameText> {
    let mut bytes = game_string::written(m, |out| ROW_VALUE.target().call(m, [out, &raw const value as usize]))?.1;
    if currency {
        bytes.push(0xa4);
    }
    text(bytes)
}

pub(in crate::domain) struct Income {
    value: i32,
    pub(in crate::domain) frame: Option<i32>,
    pub(in crate::domain) indicator: Tip,
    field: Tip,
}

pub(in crate::domain) fn node_income(m: &Memory, ctx: &Ctx, node: usize, country: &[u8]) -> GResult<Income> {
    let actor = ctx.player.0 as usize;
    let mut value = 0i32;
    let out = &raw mut value as usize;
    if t::collects(m, node, ctx.player)? {
        let main = game_string::written(m, |s| COLLECT_TEXT.call(m, [ctx.country.addr(), s, node]))?.1;
        let delayed = game_string::written(m, |s| COLLECT.target().call(m, [node, out, actor, 1, s]))?.1;
        // Only the indicator removes the formatter's final line break.
        let indicator = tip(main.strip_suffix(b"\n").unwrap_or(&main).to_vec(), delayed.strip_suffix(b"\n").unwrap_or(&delayed).to_vec())?;
        return Ok(Income { value, frame: Some(1), indicator, field: tip(main, delayed)? });
    }
    let power = |key: &CStr, val: &[u8]| game_string::localized_with(m, key.as_ptr() as usize, &[(c"COUNTRY", country), (c"VAL", val)]);
    if TRANSFERS.target().call(m, [node, actor, 0])? as u8 != 0 {
        TRANSFER.target().call(m, [node, out, actor])?;
        let push = |digits| tip(power(c"TRADE_POWER_PUSH", &decimal(m, value, digits)?)?, Vec::new());
        return Ok(Income { value, frame: Some(2), indicator: push(1)?, field: push(2)? });
    }
    PROPAGATED.target().call(m, [node, out, actor])?;
    if value == 0 {
        return Ok(Income { value, frame: None, indicator: Tip::default(), field: tip(loc(m, c"TRADE_NO_POWER")?, Vec::new())? });
    }
    // The upstream formatter has an unused first argument. The text box uses
    // the literal zero while the icon reports the actual upstream power.
    UPSTREAM.call(m, [0, out, node, actor, 0])?;
    let delayed = loc(m, c"TRADE_POWER_UPSTREAM_DESC")?;
    let upstream = |val: &[u8]| {
        let mut main = power(c"TRADE_POWER_UPSTREAM", val)?;
        main.push(b'\n');
        tip(main, delayed.clone())
    };
    Ok(Income { value, frame: Some(3), indicator: upstream(&decimal(m, value, 1)?)?, field: upstream(b"0.0")? })
}

pub(in crate::domain) fn current_power(m: &Memory, node: usize, actor: Tag, power: i32) -> GResult<Tip> {
    let mut scratch = 0i32;
    let (_, delayed) = game_string::written(m, |out| {
        POWER_TEXT.call(m, [node, out, actor.0 as usize])?;
        game_string::append_checked(m, out, b"\n\n")?;
        POWER_SOURCES.call(m, [node, &raw mut scratch as usize, actor.0 as usize, out])
    })?;
    tip(amount(m, c"OUR_CURRENT_POWER", power, 1)?, delayed)
}

pub(in crate::domain) struct Leader {
    pub(in crate::domain) tag: Option<Tag>,
    pub(in crate::domain) tip: GameText,
}
pub(in crate::domain) fn leader(m: &Memory, node: usize, name: &GameText) -> GResult<Leader> {
    let mut owner = 0u64;
    let mut power = 0i32;
    LEADER.target().call(m, [node, &raw mut owner as usize, &raw mut power as usize])?;
    let tag = Tag(owner);
    if !tag.valid() {
        return Ok(Leader { tag: None, tip: GameText::empty() });
    }
    let main = game_string::localized_with(
        m,
        c"TRADE_POWER_LEADER".as_ptr() as usize,
        &[(c"COUNTRY", &country_name(m, tag)?), (c"NODE", name.as_bytes()), (c"POWER", &decimal(m, power, 2)?)],
    )?;
    Ok(Leader { tag: Some(tag), tip: text(main)? })
}

struct MerchantButton {
    enabled: bool,
    label: GameText,
    tip: GameText,
}

fn send_button(m: &Memory, ctx: &Ctx, province: usize, arrived: bool) -> GResult<MerchantButton> {
    let country = ctx.country.addr();
    if arrived {
        return Ok(MerchantButton {
            enabled: m.i32(country + FORCED_STEERING)? <= 0,
            label: text(loc(m, c"TRADER_CHANGE")?)?,
            tip: text(loc(m, c"CHANGE_MERCHANT_MISSION")?)?,
        });
    }
    let (allowed, reason) = game_string::written(m, |out| merchant::MAY_SEND.call(m, [country, province, out, 1, 1, 0]))?;
    if allowed as u8 != 0 {
        return Ok(MerchantButton { enabled: true, label: text(loc(m, c"SEND")?)?, tip: text(loc(m, c"SEND_MERCHANT_TO_NODE")?)? });
    }
    for envoy in envoys::all(m, country, envoys::Kind::Merchant)? {
        if envoys::free(m, envoy)? {
            continue;
        }
        let mission = m.ptr(envoy + merchant::MISSION)?;
        let destination = if mission == 0 { ctx.country.capital(m)?.map_or(0, |p| p.addr()) } else { m.ptr(mission + DESTINATION)? };
        if destination == province {
            return Ok(MerchantButton { enabled: false, label: text(loc(m, c"TRADE_ENROUTE_STATUS")?)?, tip: text(loc(m, c"MERCHANT_TRAVELLING_TO_NODE")?)? });
        }
    }
    Ok(MerchantButton { enabled: false, label: text(loc(m, c"SEND")?)?, tip: text(reason)? })
}

struct MissionOption {
    choice: Choice,
    delayed: GameText,
}

struct Assignment<'a> {
    node: &'a merchant::Node,
    province: usize,
    location: i32,
    home: bool,
    envoy: Option<usize>,
}

impl Assignment<'_> {
    fn option(&self, m: &Memory, ctx: &Ctx, mission: Mission) -> GResult<MissionOption> {
        let actor = ctx.player;
        let country = ctx.country.addr();
        let mut main = Vec::new();
        let mut delayed = Vec::new();
        let mut allowed = m.i32(country + FORCED_STEERING)? <= 0;
        let mut away = false;
        let mut here = false;
        if let Some(envoy) = self.envoy {
            away = m.u8(envoy + envoys::AWAY)? == 1;
            here = MERCHANT_LOCATION.target().call(m, [envoy, actor.0 as usize])? == self.province;
            if allowed && away {
                allowed = false;
                main = if here && m.ptr(envoy + merchant::MISSION)? != 0 {
                    game_string::written(m, |out| ARRIVAL.target().call(m, [envoy, out, self.node.address]))?.1
                } else {
                    loc(m, c"TRADE_MERCHANT_UNABLE")?
                };
            } else if allowed && here && t::collects(m, self.node.address, actor)? == (mission == Mission::Collect) {
                allowed = false;
                let key = if mission == Mission::Steer { c"TRADE_MERCHANT_ALREADY_TRANSFERRING" } else { c"TRADE_MERCHANT_ALREADY_COLLECTING" };
                main = game_string::localized_with(m, key.as_ptr() as usize, &[(c"ENVOY", &game_string::read(m, envoy + ENVOY_NAME)?)])?;
            }
        }
        if allowed && !here {
            let (may, reason) = game_string::written(m, |out| merchant::MAY_SEND.call(m, [country, self.province, out, 0, 1, 0]))?;
            if may as u8 == 0 {
                allowed = false;
                main = loc(m, c"TRADE_MERCHANT_UNABLE")?;
                delayed = reason;
            } else if self.home && mission == Mission::Steer {
                allowed = false;
                main = loc(m, c"TRADE_TRANSIT_NODE_CAPITAL")?;
            }
        }
        let mut command = None;
        if let Some(envoy) = self.envoy {
            if main.is_empty() {
                let (key, desc) = if mission == Mission::Steer {
                    (c"TRADE_TRANSIT_NODE", c"TRADE_TRANSIT_NODE_DESC")
                } else {
                    (c"TRADE_SEND_MERCHANT", c"TRADE_SEND_MERCHANT_DESC")
                };
                main = loc(m, key)?;
                if away {
                    main.push(b'\n');
                    main.extend(game_string::written(m, |out| ENVOY_TEXT.target().call(m, [envoy, out, RouteOptions::NO_TAG as usize]))?.1);
                }
                delayed = loc(m, desc)?;
            }
            if allowed {
                let id = m.i32(envoy + merchant::ENVOY_ID)?;
                command = Some(Command::new(actor, None, merchant::send_written(actor, self.location, id, mission))?);
            }
        }
        Ok(MissionOption { choice: Choice { command, tooltip: text(main)? }, delayed: text(delayed)? })
    }
}

fn recall_tip(m: &Memory, ctx: &Ctx, province: usize) -> GResult<GameText> {
    let actor = ctx.player.0 as usize;
    for envoy in envoys::all(m, ctx.country.addr(), envoys::Kind::Merchant)? {
        let destination = MERCHANT_LOCATION.target().call(m, [envoy, actor])?;
        let mission = m.ptr(envoy + merchant::MISSION)?;
        if destination != province || mission == 0 {
            continue;
        }
        let days = if m.u8(envoy + envoys::AWAY)? == 1 {
            RETURN_DAYS.target().call(m, [mission, ctx.world.date_addr()])?
        } else {
            let capital = ctx.country.capital(m)?.map_or(0, |p| p.addr());
            TRAVEL_DAYS.target().call(m, [actor, province, capital])?
        };
        return text(game_string::localized_with(m, c"TRADE_CANCEL_TIME".as_ptr() as usize, &[(c"DATE", (days as i32).to_string().as_bytes())])?);
    }
    Ok(GameText::empty())
}

fn range_list(m: &Memory, mut outside: Vec<(i32, GameText)>) -> GResult<Vec<u8>> {
    if outside.is_empty() {
        return Ok(Vec::new());
    }
    outside.sort_by_key(|(distance, _)| *distance);
    let mut result = loc(m, c"TRADE_NODES_OUT_OF_RANGE")?;
    for (i, (distance, name)) in outside.into_iter().enumerate() {
        if i != 0 {
            result.push(b'\n');
        }
        result.extend_from_slice(b"\xa7Y");
        result.extend_from_slice(name.as_bytes());
        result.extend_from_slice(b"\xa7! (");
        result.extend(decimal(m, distance, 0)?);
        result.push(b')');
    }
    Ok(result)
}

fn income_details(m: &Memory, nodes: &[Node], income: i32) -> GResult<Tip> {
    let mut next = 0i32;
    let mut list = Vec::new();
    for node in nodes.iter().filter(|n| n.collects && n.income > 0) {
        if !list.is_empty() {
            list.extend_from_slice(b",\n");
        }
        next = next.wrapping_add(node.income);
        let mut rounded = 0i32;
        ROUND.target().call(m, [&raw mut rounded as usize, &raw const node.income as usize, 2])?;
        list.extend_from_slice(b"- ");
        list.extend_from_slice(node.name.as_bytes());
        list.extend_from_slice(b"(\xa7Y");
        list.extend(decimal(m, rounded, 2)?);
        list.extend_from_slice(b"\xa7W\xa4)");
    }
    if list.is_empty() {
        return tip(loc(m, c"NO_INCOME_FROM_NODES")?, Vec::new());
    }
    let mut delayed = amount(m, c"INCOME_FROM_NODES_D", next, 2)?;
    delayed.extend(list);
    tip(amount(m, c"INCOME_FROM_NODES_I", income, 2)?, delayed)
}

fn income_pie(m: &Memory, country: usize, income: i32) -> GResult<Tip> {
    let mut total = income;
    for offset in LAST_MONTH {
        total = total.wrapping_add(m.i32(country + offset)?);
    }
    let fraction = if total == 0 { -1 } else { (i64::from(income) * 1000 / i64::from(total)) as i32 };
    let main = game_string::localized_with(m, c"PART_OF_INCOME_FROM_TRADE_I".as_ptr() as usize, &[(c"VAL", &percent(m, fraction, 1)?)])?;
    let delayed = game_string::localized_with(
        m,
        c"PART_OF_INCOME_FROM_TRADE_D".as_ptr() as usize,
        &[(c"TRADEVAL", &decimal(m, income, 2)?), (c"TOTALVAL", &decimal(m, total, 2)?)],
    )?;
    tip(main, delayed)
}

fn header(m: &Memory, ctx: &Ctx, values: usize, inland: i32, outside: Vec<(i32, GameText)>) -> GResult<TradeTips> {
    let country = ctx.country.addr();
    let tech = ctx.country.technology(m)?.ok_or_else(|| "missing trade technology".to_string())?.addr();
    let mut efficiency = loc(m, c"COUNTRY_TRAD_EFF_IRO")?;
    efficiency.extend(game_string::localized_with(
        m,
        c"COUNTRY_TRADE_EFF_TECH".as_ptr() as usize,
        &[(c"VAL", &percent(m, m.i32(tech + TECH_EFFICIENCY)?, 1)?)],
    )?);
    efficiency.push(b'\n');
    efficiency.extend(scaled_sources(m, values, TRADE_EFFICIENCY, true)?.into_bytes());
    let mut global = loc(m, c"COUNTRY_TRAD_POW_IRO")?;
    global.extend(scaled_sources(m, values, TRADE_POWER, true)?.into_bytes());
    let mut range = game_string::localized_with(m, c"TRADE_RANGE_IRO".as_ptr() as usize, &[(c"TECH", &decimal(m, m.i32(tech + TECH_RANGE)?, 0)?)])?;
    range.extend(scaled_sources(m, values, TRADE_RANGE, false)?.into_bytes());
    let scale = 1000i32;
    let factor = &raw const scale as usize;
    let breakdown = |modifier: usize, indent: usize| -> GResult<Vec<u8>> {
        Ok(game_string::written(m, |out| {
            FORMAT_MODIFIER_BREAKDOWN.call(m, [values, out, modifier, factor, indent, 0])?;
            if modifier == STEERING {
                STEERING_TEXT.target().call(m, [ctx.world.addr() + TRADE_MANAGER, ctx.player.0 as usize, 0, out])?;
            }
            Ok::<_, String>(())
        })?
        .1)
    };
    let modified = |key: &CStr, modifier: usize| -> GResult<Tip> {
        let mut main = loc(m, key)?;
        let details = breakdown(modifier, 0)?;
        if !details.is_empty() {
            if modifier == EMBARGO {
                main.push(b'\n');
            }
            main.extend(loc(m, c"TSI_CURR_MOD_BY")?);
            main.extend(details);
        }
        tip(main, Vec::new())
    };
    let mut mercantilism = loc(m, c"MERC_DETAILED_IRO")?;
    mercantilism.extend(topbar::describe(m, modifiers::of_country(m, country)? + MERCANTILISM, Tag(RouteOptions::NO_TAG))?);
    let development = decimal(m, m.i32(country + DEVELOPMENT)?, 0)?;
    let inland_modifier = percent(m, modifiers::value(m, values, INLAND_POWER as i32)?, 2)?;
    let caravan = game_string::with_string(m, &development, |base| {
        game_string::with_string(m, &inland_modifier, |modifier| {
            Ok(game_string::written(m, |out| CARAVAN.target().call(m, [out, 0, 0, &raw const inland as usize, 0, base, 0, modifier]))?.1)
        })
    })?;
    let mut goods = loc(m, c"GLOBAL_TRADEGOODS_SIZE_DESC")?;
    goods.push(b'\n');
    let mut goods_details = game_string::written(m, |out| GOODS_TEXT.target().call(m, [values, out, GOODS, factor]))?.1;
    goods_details.push(b'\n');
    goods_details.extend(breakdown(GOODS, 3)?);
    Ok(TradeTips {
        efficiency: tip(efficiency, loc(m, c"COUNTRY_TRAD_EFF_DRO")?)?,
        global: tip(global, loc(m, c"COUNTRY_TRAD_POW_DRO")?)?,
        range: tip(range, range_list(m, outside)?)?,
        steering: modified(c"TRADE_STEERING_IRO", STEERING)?,
        mercantilism: tip(mercantilism, Vec::new())?,
        privateer: modified(c"START_PRIVATEER_MISSION_DESC", PRIVATEER)?,
        inland: tip(caravan, breakdown(INLAND_POWER, 0)?)?,
        goods: tip(goods, goods_details)?,
        embargo: modified(c"EMBARGO_EFFICIENCY_EXPL", EMBARGO)?,
        ..TradeTips::default()
    })
}
pub(super) fn read(m: &Memory, ctx: &Ctx) -> GResult<Trade> {
    let country = ctx.country.addr();
    let actor = ctx.player;
    let set = modifiers::values(m, country)?;
    let mut efficiency = 0i32;
    EFFICIENCY.target().call(m, [country, std::ptr::addr_of_mut!(efficiency) as usize, set, 0])?;
    let mut range = 0i32;
    RANGE.target().call(m, [country, std::ptr::addr_of_mut!(range) as usize])?;

    let ((allowed, why), mut delayed) = game_string::written(m, |later| game_string::written(m, |main| PROMOTE.target().call(m, [country, main, later])))?;
    if delayed.last() == Some(&b'\n') {
        delayed.pop();
    }
    let promote = Choice {
        tooltip: text(why)?,
        command: if allowed as u8 != 0 {
            Some(Command::new(actor, None, power::written(actor.letters(), power::PROMOTE_MERCANTILISM, PowerKind::Dip, 0))?)
        } else {
            None
        },
    };
    let provinces = province_array(m, ctx.world)?;

    let mut nodes = Vec::new();
    let mut outside = Vec::new();
    let country_text = country_name(m, actor)?;
    let all_nodes = merchant::nodes(m, ctx)?;
    let shields = shields::read(m, ctx, &all_nodes, &country_text)?;
    for n in all_nodes {
        let location = m.i32(n.definition + merchant::LOCATION)?;
        let Some(province) = provinces.get(location as usize) else { continue };
        let entry = merchant::entry(m, ctx, &n)?;
        let fixed = |off: usize| m.i32(entry + off);
        let bound = (i64::from(fixed(t::MAX_DEMAND)?) * i64::from(fixed(t::MAX_POWER)?) / 1000) as i32;
        let power = fixed(t::OWN_POWER)?.min(bound.max(0)).wrapping_add(fixed(t::GOT)?).wrapping_sub(fixed(t::GIVEN)?);
        let scale = 1000i32;
        let in_range = IN_RANGE.target().call(m, [country, province.addr(), &raw const scale as usize])? as u8 != 0;
        let known = discovered(m, province, actor)?;
        if !known && power <= 0 {
            continue;
        }
        let name = text(game_string::read(m, n.definition + t::NAME)?)?;
        if !in_range && known {
            let mut distance = 0i32;
            let limit = 99_999_000i32;
            DISTANCE.target().call(m, [country, &raw mut distance as usize, province.addr(), 0, &raw const limit as usize])?;
            outside.push((distance, name.clone()));
        }
        if !in_range && power <= 0 {
            continue;
        }
        let home = m.u8(entry + t::HOME)? != 0;
        let current = merchant::present(m, ctx, &n)?;
        let mut share = 0i32;
        t::SHARE.call(m, [n.address, &raw mut share as usize, actor.0 as usize])?;
        let envoy = merchant::selected(m, ctx, &n)?;
        let merchant_name = if let Some(at) = envoy { text(game_string::read(m, at + ENVOY_NAME)?)? } else { GameText::empty() };
        let assignment = Assignment { node: &n, province: province.addr(), location, home, envoy };
        let collect = assignment.option(m, ctx, Mission::Collect)?;
        let transfer = assignment.option(m, ctx, Mission::Steer)?;
        let recall = Choice {
            tooltip: recall_tip(m, ctx, province.addr())?,
            command: if current.is_some_and(|p| !p.arriving) {
                Some(Command::new(actor, None, write("cancel_merchant", Block::new().word("node", location).tag("country", actor.letters())))?)
            } else {
                None
            },
        };

        let income = node_income(m, ctx, n.address, &country_text)?;
        let total = m.i32(n.address + t::TOTAL_POWER)?;
        let mut incoming = 0i32;
        INCOMING.call(m, [n.address, &raw mut incoming as usize])?;
        let gross = incoming.wrapping_add(m.i32(n.address + t::LOCAL_VALUE)?);
        let value = gross.wrapping_sub(m.i32(n.address + OUTGOING)?);
        let leader = leader(m, n.address, &name)?;
        let (main, later) = topbar::with_tooltip_aggregate(m, |out| MISSION_TEXT.call(m, [n.address, actor.0 as usize, out]).map(|_| ()))?;
        let arrived = m.u8(entry + t::HAS_MERCHANT)? != 0;
        let button = send_button(m, ctx, province.addr(), arrived)?;
        // Positive power keeps a distant node in the list. Both navigation
        // gestures still require discovery and range (0x101e2b0, 0x101e400).
        let destination = if known && in_range {
            crate::domain::alerts::TradeNodeId::identify(m, ctx.world, n.address)?
                .zip(crate::domain::ProvinceId::new(location as u32))
                .map(|(node, province)| TradeDestination { node, province })
        } else {
            None
        };
        nodes.push(Node {
            destination,
            leader: leader.tag,
            leader_tip: leader.tip,
            mission_tip: tip(main, later)?,
            send_label: button.label,
            send_tip: button.tip,
            may_send: button.enabled,
            income_frame: income.frame,
            indicator_tip: income.indicator,
            income_tip: income.field,
            power_tip: current_power(m, n.address, actor, power)?,
            total_tip: tip(amount(m, c"TRADEMAP_TOTAL_POWER", total, 1)?, loc(m, c"TRADE_TOTAL_POWER_SORT_DELAYED")?)?,
            value_tip: tip(amount(m, c"TRADEMAP_TOTAL", gross, 2)?, loc(m, c"TRADEMAP_TOTAL_EXP")?)?,
            income_label: if let Some(frame) = income.frame { label(m, income.value, frame != 3)? } else { GameText::empty() },
            power_label: label(m, power, false)?,
            total_label: label(m, total, false)?,
            value_label: label(m, value, true)?,
            income: income.value,
            collects: income.frame == Some(1),
            location,
            name,
            home,
            power,
            share,
            total,
            value,
            mission: arrived.then_some(income.frame != Some(1)),
            arriving: current.is_some_and(|p| p.arriving),
            merchant_name,
            collect: collect.choice,
            transfer: transfer.choice,
            collect_delayed: collect.delayed,
            transfer_delayed: transfer.delayed,
            recall,
        });
    }
    let mut inland = 0i32;
    INLAND.target().call(m, [country, &raw mut inland as usize])?;
    let modifier = |index: usize| text(percent(m, modifiers::value(m, set, index as i32)?, 1)?);
    let income = m.i32(country + BASE_INCOME)?;
    let mut income_label = decimal(m, income, 2)?;
    income_label.push(0xa4);
    let mercantilism = ctx.country.mercantilism(m)?;
    Ok(Trade {
        shields,
        tips: TradeTips { income: income_details(m, &nodes, income)?, pie: income_pie(m, country, income)?, ..header(m, ctx, set, inland, outside)? },
        nodes: nodes.into(),
        efficiency: text(percent(m, efficiency, 1)?)?,
        range: text(game_string::written(m, |out| RANGE_LABEL.target().call(m, [out, &raw const range as usize]))?.1)?,
        inland: text(game_string::written(m, |out| SIGNED_BALANCE.target().call(m, [out, &raw const inland as usize, 0, 1, 0]))?.1)?,
        global: modifier(TRADE_POWER)?,
        steering: modifier(STEERING)?,
        privateer: modifier(PRIVATEER)?,
        goods: modifier(GOODS)?,
        embargo: modifier(EMBARGO)?,
        income: text(income_label)?,
        mercantilism: text(game_string::written(m, |out| MERCANTILISM_LABEL.target().call(m, [out, &raw const mercantilism as usize, 1, 1]))?.1)?,
        promote,
        promote_delayed: text(delayed)?,
    })
}
