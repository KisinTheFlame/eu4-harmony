use super::len;
use super::Command;
use super::GameText;
use super::Metric;
use super::Tag;
use super::Tip;
use crate::foreign::Order;
use crate::ProvinceId;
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
    pub fn bytes(&self) -> usize {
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
