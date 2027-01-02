use crate::economy::GameText;
use crate::Tag;
pub use hover::Hover;
pub use hover::MapTarget;
pub use hover::Modifiers;
pub use loans::LoanAction;
pub use loans::LoanKey;
pub use loans::LoanState;
pub use offers::Check;
pub use offers::Decision;
pub use offers::Offer;
pub use offers::OfferId;
pub use offers::Rule;
pub use succession::SuccessionWarKey;
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Customize(customize::Query),
    Loans(Box<[LoanKey]>),
    GoTo(goto::Request),
    Action(outgoing::Action),
    Declare(declare::DeclareWarDraft),
    Wars,
    Find { input: GameText, exact: bool },
    Offers(Box<[(Tag, Check)]>),
    SuccessionWars(Box<[SuccessionWarKey]>),
    Peace(peace::Draft),
    Suggest { target: u64, demand: bool },
    War { enemy: u64 },
    Hover { target: Hover, modifiers: Modifiers },
    UnitCursor { unit: crate::MapUnitId, target: MapTarget },
}

impl Query {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Customize(_) => 0,
            Self::SuccessionWars(rows) => size_of_val(rows.as_ref()),
            Self::Loans(rows) => size_of_val(rows.as_ref()),
            Self::GoTo(_) => 0,
            Self::Action(key) => key.variable_bytes(),
            Self::Declare(draft) => draft.variable_bytes(),
            Self::Find { input, .. } => len(input),
            Self::Offers(keys) => size_of_val(keys.as_ref()),
            Self::Wars | Self::War { .. } | Self::Suggest { .. } => 0,
            Self::Peace(draft) => draft.variable_bytes(),
            Self::Hover { target: Hover::Control { name, def_main, def_delayed }, .. } => len(name) + len(def_main) + len(def_delayed),
            Self::Hover { .. } | Self::UnitCursor { .. } => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Snapshot {
    Customize(Box<customize::Snapshot>),
    Loans(Box<[LoanState]>),
    GoTo(goto::Navigation),
    Action(Box<outgoing::Verdict>),
    Declare(Box<declare::Evaluation>),
    DeclarationExpired,
    Wars(Box<[war::Shield]>),
    Find(finder::Results),
    Offers(Box<[Offer]>),
    SuccessionWars(Box<[succession::Choice]>),
    Peace(Box<peace::Evaluation>),
    Suggested(peace::Draft),
    War(Box<war::Overview>),
    Hover { main: GameText, delayed: GameText },
    UnitCursor(u8),
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Customize(data) => size_of::<customize::Snapshot>() + data.variable_bytes(),
            Self::SuccessionWars(rows) => size_of_val(rows.as_ref()),
            Self::Loans(rows) => size_of_val(rows.as_ref()),
            Self::GoTo(_) | Self::DeclarationExpired | Self::UnitCursor(_) => 0,
            Self::Action(value) => size_of::<outgoing::Verdict>() + value.variable_bytes(),
            Self::Declare(value) => size_of::<declare::Evaluation>() + value.variable_bytes(),
            Self::Wars(rows) => {
                size_of_val(rows.as_ref()) + rows.iter().map(|row| len(&row.progress) + row.tip.bytes() + row.enthusiasm.bytes()).sum::<usize>()
            }
            Self::Find(value) => value.variable_bytes(),
            Self::Offers(rows) => size_of_val(rows.as_ref()) + rows.iter().map(|row| len(&row.sender)).sum::<usize>(),
            Self::Peace(value) => size_of::<peace::Evaluation>() + value.variable_bytes(),
            Self::Suggested(draft) => draft.variable_bytes(),
            Self::War(value) => size_of::<war::Overview>() + value.variable_bytes(),
            Self::Hover { main, delayed } => len(main) + len(delayed),
        }
    }
}

pub fn len(text: &GameText) -> usize {
    text.as_bytes().len()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Customize(Box<customize::Change>),
    Loan { loan_id: u64, action: LoanAction },
    StopImproving { target: Tag },
    RenameUnit(rename::UnitChange),
    Confirm(Box<(outgoing::Action, Option<GameText>)>),
    Declare(Box<(declare::DeclareWarDraft, Option<crate::ConfirmPrompt>)>),
    RenameSubunit(rename::Subunit),
    Rename(rename::Rename),
    Name(names::Rename),
    SuccessionWar { key: SuccessionWarKey, accept: bool },
    Answer { offer: OfferId, accept: bool, automatic: bool },
    Send(Box<peace::Draft>),
    AssumeWarLeadership { enemy: Tag },
}

pub mod customize;
pub mod declare;
pub mod finder;
pub mod formatting;
pub mod goto;
pub mod hover;
pub mod loans;
pub mod names;
pub mod offers;
pub mod outgoing;
pub mod peace;
pub mod rename;
pub mod succession;
pub mod war;
