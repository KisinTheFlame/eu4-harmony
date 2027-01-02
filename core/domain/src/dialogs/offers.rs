use super::*;
use eu4_harmony_remote::Date;
pub const ANSWER_MONTHS: usize = 2;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rule {
    Ordinary,
    Alliance,
    Marriage,
    Restricted,
    Action,
    Object,
    Peace,
    Tribute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Check {
    pub id: u32,
    pub from: u64,
    pub made: i32,
    pub kind: u32,
    pub rule: Rule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Open,
    Close,
    Expired,
    Automatic(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferId {
    pub check: Check,
    pub from: Tag,
    pub to: Tag,
    pub made: i32,
}

impl Check {
    pub fn id(self) -> u32 {
        self.id
    }
    pub fn is_call_to_arms(self) -> bool {
        self.kind == 0x294d
    }
}

impl OfferId {
    pub fn new(id: u32, from: Tag, to: Tag, made: i32, kind: u32, rule: Rule) -> Self {
        let check = Check { id, from: from.0, made, kind, rule };
        Self { check, from, to, made }
    }

    pub fn current(self, actor: Tag, today: i32) -> bool {
        self.to == actor && Date(self.made).months_later(ANSWER_MONTHS as u32).is_some_and(|date| date.0 >= today)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub key: OfferId,
    pub sender: GameText,
    pub decision: Decision,
    pub tribute_truce_blocks_decline: bool,
    pub forced_peace_blocks_decline: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StagedShownOffer {
    pub key: OfferId,
    pub title: String,
    pub description: String,
    pub is_icon: bool,
}

pub struct Evaluation {
    pub decision: Decision,
    pub tribute_truce_blocks_decline: bool,
    pub forced_peace_blocks_decline: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StagedOfferAnswer {
    Answered,
    LetGo,
    NotFound,
}

impl Evaluation {
    pub fn choice(&self, accept: bool) -> Option<bool> {
        match self.decision {
            Decision::Open => Some(accept || self.forced_peace_blocks_decline),
            Decision::Expired => Some(self.forced_peace_blocks_decline),
            Decision::Automatic(choice) => Some(choice),
            Decision::Close => None,
        }
    }
}
