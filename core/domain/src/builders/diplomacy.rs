use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId {
    pub token: u32,
    pub offer: bool,
    pub script: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: ActionId,
    pub group: GameText,
    pub category: GameText,
    pub name: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub target: Tag,
    pub name: GameText,
    pub help: GameText,
    pub score: Option<i32>,
    pub open: bool,
    pub order: Option<Command>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionMenu {
    pub can_papal: bool,
    pub can_hre: bool,
    pub can_great_power: bool,
    pub header_tips: [GameText; 8],
    pub offers: Box<[Offer]>,
    pub candidates: Box<[Candidate]>,
    pub rules: Box<[ImproveRule]>,
}

impl ActionMenu {
    pub fn variable_bytes(&self) -> usize {
        self.header_tips.iter().map(GameText::byte_len).sum::<usize>()
            + size_of_val(&*self.offers)
            + size_of_val(&*self.rules)
            + self.rules.iter().map(ImproveRule::bytes).sum::<usize>()
            + self.offers.iter().map(|o| o.name.byte_len() + o.group.byte_len() + o.category.byte_len()).sum::<usize>()
            + size_of_val(&*self.candidates)
            + self.candidates.iter().map(|c| c.name.byte_len() + c.help.byte_len() + c.order.as_ref().map_or(0, Command::bytes)).sum::<usize>()
    }
}
