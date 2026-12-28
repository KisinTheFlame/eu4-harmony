pub mod acts;
use crate::economy::GameText;
use crate::Tag;
pub use commerce::Node;
pub use commerce::Trade;
pub use commerce::TradeDestination;
pub use countries::Diplomacy;
pub use countries::Opinion;
pub use countries::OpinionValue;
pub use countries::Outgoing;
pub use dependencies::Colony;
pub use dependencies::Company;
pub use dependencies::Government;
pub use dependencies::Interaction;
pub use dependencies::InteractionAction;
pub use dependencies::Metric;
pub use dependencies::Ongoing;
pub use dependencies::Subject;
pub use dependencies::SubjectOption;
pub use dependencies::Subjects;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Target(u64);

impl Target {
    pub fn new(tag: Tag) -> Self {
        Self(tag.0)
    }
    pub fn tag(self) -> Tag {
        Tag(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tab {
    Actions,
    Opinions,
    Feedback,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Empty,
    Diplomacy { target: Target, tab: Tab, rivals: Option<Target> },
    Trade,
    Subjects { selected: Option<Target> },
    SubjectOptions { subject: Target, interaction: u32 },
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Empty,
    Diplomacy(Box<countries::Diplomacy>),
    Trade(Box<commerce::Trade>),
    Subjects(Box<dependencies::Subjects>),
}

// The common tab strip asks these questions even while opening a single
// country page. Keep both answers in the same publication as that page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tabs {
    pub subjects: bool,
    pub estates: bool,
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Empty => 0,
            Self::Diplomacy(d) => size_of::<Diplomacy>() + d.bytes(),
            Self::Trade(t) => size_of::<Trade>() + t.bytes(),
            Self::Subjects(s) => size_of::<Subjects>() + s.bytes(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub actor: Tag,
    pub subject: Option<Tag>,
    pub order: Order,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    PromoteInvestments { province: super::ProvinceId, active: bool },
    Rival { previous: Tag },
    Feedback { index: usize, checked: bool },
    Written(GameText),
    Interaction(GameText),
    SubjectChoice(Box<dependencies::picker::Selection>),
    Release { colony: bool, play_as: bool },
}

impl Command {
    pub fn release(actor: Tag, subject: Tag, play_as: bool) -> Self {
        Self { actor, subject: Some(subject), order: Order::Release { colony: true, play_as } }
    }
    pub fn release_vassal(actor: Tag, subject: Tag, play_as: bool) -> Self {
        Self { actor, subject: Some(subject), order: Order::Release { colony: false, play_as } }
    }
    pub fn play_as(&self) -> Option<Tag> {
        match self.order {
            Order::Release { play_as: true, .. } => self.subject,
            _ => None,
        }
    }
    pub fn bytes(&self) -> usize {
        match &self.order {
            Order::Rival { .. } | Order::Release { .. } | Order::Feedback { .. } | Order::PromoteInvestments { .. } => 0,
            Order::Written(s) | Order::Interaction(s) => len(s),
            Order::SubjectChoice(s) => size_of_val(s.as_ref()) + s.bytes(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub tooltip: GameText,
    pub command: Option<Command>,
    pub confirm: Option<super::ConfirmPrompt>,
}

impl Choice {
    pub fn bytes(&self) -> usize {
        len(&self.tooltip) + self.command.as_ref().map_or(0, Command::bytes) + self.confirm.as_ref().map_or(0, super::ConfirmPrompt::bytes)
    }
}

/// The country pages supply these localized lines when a button has no
/// tooltip in its definition. Shortcuts belong to the control itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ButtonTip {
    pub name: &'static std::ffi::CStr,
    pub main: GameText,
}

pub fn len(t: &GameText) -> usize {
    t.as_bytes().len()
}

pub mod commerce;
pub mod countries;
pub mod dependencies;
pub mod vassals;

pub fn rows<T>(items: &[T], bytes: impl Fn(&T) -> usize) -> usize {
    size_of_val(items) + items.iter().map(bytes).sum::<usize>()
}
