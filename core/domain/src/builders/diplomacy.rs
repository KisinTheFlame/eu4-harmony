use super::*;
use crate::foreign::Outgoing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DiplomacyGroup {
    Alliance,
    Influence,
    Dynasty,
    Economy,
    Papacy,
    Emperor,
    GreatPowers,
}

impl DiplomacyGroup {
    pub const ALL: [Self; 7] = [Self::Alliance, Self::Influence, Self::Dynasty, Self::Economy, Self::Papacy, Self::Emperor, Self::GreatPowers];

    pub const fn token(self) -> u32 {
        match self {
            Self::Alliance => 0x28dd,
            Self::Influence => 0x2a81,
            Self::Dynasty => 0x2bb4,
            Self::Economy => 0x29eb,
            Self::Papacy => 0x29c7,
            Self::Emperor => 0x2939,
            Self::GreatPowers => 0x343a,
        }
    }

    pub const fn category_key(self) -> &'static str {
        match self {
            Self::Alliance => "DIPLOMACYACTION_CATEGORY_alliance",
            Self::Influence => "DIPLOMACYACTION_CATEGORY_influence",
            Self::Dynasty => "DIPLOMACYACTION_CATEGORY_dynasty",
            Self::Economy => "DIPLOMACYACTION_CATEGORY_economy",
            Self::Papacy => "DIPLOMACYACTION_CATEGORY_papacy",
            Self::Emperor => "DIPLOMACYACTION_CATEGORY_emperor",
            Self::GreatPowers => "DIPLOMACYACTION_CATEGORY_great_powers",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActionId {
    pub token: u32,
    pub offer: bool,
    pub script: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: ActionId,
    pub name: GameText,
    pub accepting_label: GameText,
    pub tooltip: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub target: Tag,
    pub capital: Option<ProvinceId>,
    pub name: GameText,
    pub help: GameText,
    pub enabled: bool,
    pub acceptance: Option<(bool, GameText)>,
    pub sort_score: i32,
    pub outgoing: Option<Outgoing>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionMenu {
    pub can_papal: bool,
    pub can_hre: bool,
    pub can_great_power: bool,
    pub header_tips: [GameText; 8],
    pub action_type_label: GameText,
    pub target_list_label: GameText,
    pub offers: Box<[Offer]>,
    pub candidates: Box<[Candidate]>,
    pub rules: Box<[ImproveRule]>,
}

impl ActionMenu {
    pub fn variable_bytes(&self) -> usize {
        self.header_tips.iter().map(GameText::byte_len).sum::<usize>()
            + self.action_type_label.byte_len()
            + self.target_list_label.byte_len()
            + size_of_val(&*self.offers)
            + size_of_val(&*self.rules)
            + self.rules.iter().map(ImproveRule::bytes).sum::<usize>()
            + self.offers.iter().map(|o| o.name.byte_len() + o.accepting_label.byte_len() + o.tooltip.byte_len()).sum::<usize>()
            + size_of_val(&*self.candidates)
            + self
                .candidates
                .iter()
                .map(|c| {
                    c.name.byte_len()
                        + c.help.byte_len()
                        + c.acceptance.as_ref().map_or(0, |(_, label)| label.byte_len())
                        + c.outgoing.as_ref().map_or(0, Outgoing::variable_bytes)
                })
                .sum::<usize>()
    }
}
