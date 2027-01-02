use super::len;
use super::rows;
use super::Command;
use super::GameText;
use crate::dialogs::formatting;
use crate::Tag;
pub use actions::Outgoing;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Feedback {
    pub checked: bool,
    pub command: Option<Command>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Interest {
    pub id: u32,
    pub name: GameText,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diplomacy {
    pub tips: Box<[(&'static std::ffi::CStr, formatting::Tip)]>,
    pub interests: Box<[Interest]>,
    pub feedback: Box<[Feedback]>,
    pub target: Tag,
    pub name: GameText,
    pub header: header::Header,
    pub trust: i32,
    pub favors: i32,
    pub opinions: Box<[Opinion]>,
    pub actions: actions::Actions,
    pub statuses: status::Statuses,
    pub rivals: rivals::Rivals,
    pub vassals: Option<super::vassals::Vassals>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpinionValue {
    pub score: i16,
    pub label: GameText,
    pub tooltip: GameText,
}

impl OpinionValue {
    pub fn bytes(&self) -> usize {
        len(&self.label) + len(&self.tooltip)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opinion {
    pub tag: Tag,
    pub name: GameText,
    pub towards: OpinionValue,
    pub from: OpinionValue,
    pub neighbor: bool,
    pub human: bool,
    pub hostile: bool,
    pub access: bool,
}

impl Diplomacy {
    pub fn bytes(&self) -> usize {
        formatting::tip_bytes(&self.tips)
            + rows(&self.interests, |i| len(&i.name))
            + rows(&self.feedback, |_| 0)
            + len(&self.name)
            + self.header.bytes()
            + rows(&self.opinions, |o| len(&o.name) + o.towards.bytes() + o.from.bytes())
            + self.actions.bytes()
            + self.statuses.bytes()
            + self.rivals.bytes()
            + self.vassals.as_ref().map_or(0, super::vassals::Vassals::bytes)
    }
}

pub mod actions;
pub mod header;
pub mod rivals;
pub mod status;
