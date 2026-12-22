use super::{len, merchants as merchant, rows, text, trade as t, Choice, Command, GameText};
use crate::{
    commands::{write, Block},
    domain::{discovered, CheckedCall},
    modifiers, power, province_array, Ctx, GResult,
};
use eu4_harmony_core_native::{game_string, memory::Memory, points::Point};
use eu4_harmony_remote::{choices::PowerKind, merchants::Mission};
use std::collections::BTreeSet;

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
pub(super) fn points() -> Vec<Point> {
    vec![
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
        Point::keep(0x10225c8, "49 63 9d 78 07 00 00", "trade income before efficiency").uses(&[BASE_INCOME]),
    ]
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trade {
    pub tabs: super::Tabs,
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
    pub nodes: Box<[Node]>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub location: i32,
    pub name: GameText,
    pub summary: GameText,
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
            + rows(&self.nodes, |n| {
                len(&n.name)
                    + len(&n.summary)
                    + len(&n.income_label)
                    + len(&n.power_label)
                    + len(&n.total_label)
                    + len(&n.value_label)
                    + n.collect.bytes()
                    + n.transfer.bytes()
                    + n.recall.bytes()
            })
    }
}
fn percent(value: i32) -> GResult<GameText> {
    text(format!("{:.1}%", value as f64 / 10.0))
}
pub(super) fn read(m: &Memory, ctx: &Ctx) -> GResult<Trade> {
    let country = ctx.country.addr();
    let actor = ctx.player;
    let set = modifiers::values(m, country)?;
    let mut efficiency = 0i32;
    EFFICIENCY.target().call(m, [country, std::ptr::addr_of_mut!(efficiency) as usize, set, 0])?;
    let mut range = 0i32;
    RANGE.target().call(m, [country, std::ptr::addr_of_mut!(range) as usize])?;
    let (allowed, mut why) = game_string::written(m, |out| PROMOTE.target().call(m, [country, out, 0]))?;
    let cost = power::cost(m, actor, power::PROMOTE_MERCANTILISM, PowerKind::Dip, 0)?;
    why.extend_from_slice(format!("\n{cost} ").as_bytes());
    why.extend_from_slice(b"\xa3dip\xa3");
    let promote = Choice {
        tooltip: text(why)?,
        command: if allowed as u8 != 0 {
            Some(Command::new(actor, None, power::written(actor.letters(), power::PROMOTE_MERCANTILISM, PowerKind::Dip, 0))?)
        } else {
            None
        },
    };
    let provinces = province_array(m, ctx.world)?;
    let mut seen = BTreeSet::new();
    for i in 1..provinces.count {
        let Some(p) = provinces.get(i) else { continue };
        if let Some(n) = p.trade_node(m)? {
            if !seen.contains(&n.addr()) && discovered(m, p, actor)? {
                seen.insert(n.addr());
            }
        }
    }
    let mut nodes = Vec::new();
    for n in merchant::nodes(m, ctx)? {
        let entry = merchant::entry(m, ctx, &n)?;
        let home = m.u8(entry + t::HOME)? != 0;
        let current = merchant::present(m, ctx, &n)?;
        if !home && current.is_none() && !seen.contains(&n.address) {
            continue;
        }
        let location = m.i32(n.definition + merchant::LOCATION)?;
        let Some(province) = provinces.get(location as usize) else { continue };
        let mut share = 0i32;
        t::SHARE.call(m, [n.address, std::ptr::addr_of_mut!(share) as usize, actor.0 as usize])?;
        let fixed = |off: usize| m.i32(entry + off);
        let bound = (i64::from(fixed(t::MAX_DEMAND)?) * i64::from(fixed(t::MAX_POWER)?) / 1000).clamp(0, i32::MAX as i64) as i32;
        let power = fixed(t::OWN_POWER)?.min(bound).saturating_add(fixed(t::GOT)?).saturating_sub(fixed(t::GIVEN)?);
        let envoy = merchant::merchant(m, ctx, &n)?;
        let (may, why) = if current.is_none() {
            game_string::written(m, |out| merchant::MAY_SEND.call(m, [country, province.addr(), out, 0, 1, 0]))?
        } else {
            (1, Vec::new())
        };
        let send = |mission| -> GResult<Choice> {
            let blocked = current.is_some_and(|p| p.mission == mission) || (home && mission == Mission::Steer);
            let command = match envoy {
                Some(id) if !blocked && may as u8 != 0 => Some(Command::new(actor, None, merchant::send_written(actor, location, id, mission))?),
                _ => None,
            };
            let key = if mission == Mission::Steer { c"TRADE_MISSION_TRANSIT" } else { c"TRADE_MISSION_OFFICE" };
            let mut tip = game_string::localized(m, key.as_ptr() as usize)?;
            let reason = if current.is_some_and(|p| p.mission == mission) {
                Some(if mission == Mission::Steer { c"TRADE_MERCHANT_ALREADY_TRANSFERRING" } else { c"TRADE_MERCHANT_ALREADY_COLLECTING" })
            } else if home && mission == Mission::Steer {
                Some(c"TRADE_TRANSIT_NODE_CAPITAL")
            } else if envoy.is_none() && may as u8 != 0 {
                Some(c"TRADER_FREE_ENVOY")
            } else {
                None
            };
            if let Some(reason) = reason {
                tip.push(b'\n');
                tip.extend(game_string::localized(m, reason.as_ptr() as usize)?);
            } else if !why.is_empty() {
                tip.push(b'\n');
                tip.extend_from_slice(&why);
            }
            Ok(Choice { command, tooltip: text(tip)? })
        };
        let name = text(game_string::read(m, n.definition + t::NAME)?)?;
        let mut recall_text = game_string::localized(m, c"RECALL".as_ptr() as usize)?;
        recall_text.push(b' ');
        recall_text.extend_from_slice(name.as_bytes());
        let recall = Choice {
            tooltip: text(recall_text)?,
            command: if current.is_some_and(|p| !p.arriving) {
                Some(Command::new(actor, None, write("cancel_merchant", Block::new().word("node", location).tag("country", actor.letters())))?)
            } else {
                None
            },
        };
        let collects = t::collects(m, n.address, actor)?;
        let mut income = 0i32;
        let out = std::ptr::addr_of_mut!(income) as usize;
        if collects {
            COLLECT.target().call(m, [n.address, out, actor.0 as usize, 1, 0])?;
        } else {
            TRANSFER.target().call(m, [n.address, out, actor.0 as usize])?;
        }
        let total = m.i32(n.address + t::TOTAL_POWER)?;
        let value = m.i32(n.address + t::VALUE)?;
        let label = |n: i32| text(format!("{:.2}", n as f64 / 1000.0));
        let mut summary = name.as_bytes().to_vec();
        summary.push(b'\n');
        summary.extend(game_string::localized(m, c"TRADE_POWER".as_ptr() as usize)?);
        summary.extend_from_slice(format!(" {:.2} / {:.2} ({:.1}%)", power as f64 / 1000.0, total as f64 / 1000.0, share as f64 / 10.0).as_bytes());
        nodes.push(Node {
            summary: text(summary)?,
            income_label: label(income)?,
            power_label: label(power)?,
            total_label: label(total)?,
            value_label: label(value)?,
            income,
            collects,
            location,
            name,
            home,
            power,
            share,
            total,
            value,
            mission: current.map(|p| p.mission == Mission::Steer),
            arriving: current.is_some_and(|p| p.arriving),
            collect: send(Mission::Collect)?,
            transfer: send(Mission::Steer)?,
            recall,
        });
    }
    let mut inland = 0i32;
    INLAND.target().call(m, [country, std::ptr::addr_of_mut!(inland) as usize])?;
    let modifier = |index: usize| percent(modifiers::value(m, set, index as i32)?);
    let income = i64::from(m.i32(country + BASE_INCOME)?) * i64::from(efficiency) / 1000;
    Ok(Trade {
        tabs: super::tabs(m, ctx)?,
        nodes: nodes.into(),
        efficiency: percent(efficiency)?,
        range: text((range / 1000).to_string())?,
        inland: text((inland / 1000).to_string())?,
        global: modifier(TRADE_POWER)?,
        steering: modifier(STEERING)?,
        privateer: modifier(PRIVATEER)?,
        goods: modifier(GOODS)?,
        embargo: modifier(EMBARGO)?,
        income: text(format!("{:.2}", income as f64 / 1000.0))?,
        mercantilism: text(format!("{:.1}%", ctx.country.mercantilism(m)? as f64 / 1000.0))?,
        promote,
    })
}
