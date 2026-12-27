use super::*;
use crate::ProvinceId;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionNode {
    pub index: i32,
    pub location: ProvinceId,
    pub name: GameText,
    pub leader: Option<Tag>,
    pub leader_tip: GameText,
    pub trader_frame: i32,
    pub income_frame: Option<i32>,
    pub trader_tip: Tip,
    pub income_tip: Tip,
    pub power_tip: Tip,
    pub power_label: GameText,
    pub send_tip: GameText,
    pub power: i32,
    pub trader_rank: u8,
    pub income_rank: u8,
    pub shield_rank: i16,
    pub command: Option<Command>,
}

impl MissionNode {
    pub fn bytes(&self) -> usize {
        self.name.byte_len()
            + self.leader_tip.byte_len()
            + self.power_label.byte_len()
            + self.send_tip.byte_len()
            + self.trader_tip.bytes()
            + self.income_tip.bytes()
            + self.power_tip.bytes()
            + self.command.as_ref().map_or(0, |c| size_of_val(&*c.targets) + c.written.byte_len())
    }
}
