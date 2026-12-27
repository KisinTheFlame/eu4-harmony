use super::len;
use super::rows;
use super::Choice;
use super::GameText;
use crate::Tag;
use crate::Tip;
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
    pub fn bytes(&self) -> usize {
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
    pub fn bytes(&self) -> usize {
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TradeDestination {
    pub province: crate::ProvinceId,
    pub node: crate::alerts::TradeNodeId,
}

pub mod shields;
