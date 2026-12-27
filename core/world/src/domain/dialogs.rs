//! Values exchanged with the in-game dialogs. No native object survives evaluation.
use crate::{commands::NativeCommand, economy::GameText, GResult, Tag, World};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions, Country, GameSession},
    points::Point,
};

pub mod customize;
pub mod declare;
pub mod finder;
pub mod formatting;
pub mod loans;
pub mod names;
pub use loans::{LoanAction, LoanKey, LoanState};
pub mod goto;
pub(super) mod hover;
pub mod offers;
pub mod succession;
pub use succession::{DialogCommandBuild, SuccessionWarKey};
pub mod outgoing;
pub mod peace;
pub mod rename;
pub mod war;
pub use hover::{Hover, MapTarget, Modifiers};
pub use offers::{Check, Decision, Offer, OfferId, Rule};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Query {
    Customize(customize::Query),
    Loans(Box<[LoanKey]>),
    GoTo(goto::Request),
    Action(outgoing::Action),
    Declare(declare::DeclareWarDraft),
    Wars,
    Find { input: GameText, exact: bool },
    Offers(Box<[Check]>),
    SuccessionWars(Box<[SuccessionWarKey]>),
    Peace(peace::Draft),
    Suggest { target: u64, demand: bool },
    War { enemy: u64 },
    Hover { target: Hover, modifiers: Modifiers },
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
            Self::Hover { .. } => 0,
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
}

impl Snapshot {
    pub fn variable_bytes(&self) -> usize {
        match self {
            Self::Customize(data) => size_of::<customize::Snapshot>() + data.variable_bytes(),
            Self::SuccessionWars(rows) => size_of_val(rows.as_ref()),
            Self::Loans(rows) => size_of_val(rows.as_ref()),
            Self::GoTo(_) | Self::DeclarationExpired => 0,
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

fn len(text: &GameText) -> usize {
    text.as_bytes().len()
}

fn text(bytes: Vec<u8>) -> GResult<GameText> {
    GameText::from_vec(bytes).map_err(|_| "dialog text too long".to_owned().into())
}

fn country_name(m: &Memory, ctx: &World, tag: Tag) -> GResult<GameText> {
    let country = crate::country(m, ctx, tag)?;
    let at = functions::COUNTRY_NAME.call(m, [country.addr() + Country::TAG, 0, 0, 0])?;
    text(game_string::read(m, at)?)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Customize(Box<customize::Change>),
    Loan { loan_id: u64, action: LoanAction },
    StopImproving { target: Tag },
    RenameUnit(rename::UnitChange),
    Confirm(Box<(outgoing::Action, Option<GameText>)>),
    Declare(Box<(declare::DeclareWarDraft, Option<crate::domain::ConfirmPrompt>)>),
    RenameSubunit(rename::Subunit),
    Rename(rename::Rename),
    Name(names::Rename),
    SuccessionWar { key: SuccessionWarKey, accept: bool },
    Answer { offer: OfferId, accept: bool, automatic: bool },
    Send(Box<peace::Draft>),
    AssumeWarLeadership { enemy: Tag },
}

pub fn points() -> Vec<Point> {
    let mut points = offers::points();
    points.extend(succession::points());
    points.extend(loans::points());
    points.extend(goto::points());
    points.push(hover::MODE_TEXT.point());
    points.push(hover::RANK_TEXT.point());
    points.extend(hover::points());
    points.extend(outgoing::points());
    points.extend(declare::points());
    points.extend(rename::points());
    points.extend(names::points());
    points.extend(customize::points());
    points.extend(peace::points());
    points.extend(war::points());
    points
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    match query {
        Query::Customize(key) => customize::read(m, ctx, *key).map(|data| Snapshot::Customize(Box::new(data))),
        Query::Loans(keys) => loans::read(m, ctx, keys).map(Snapshot::Loans),
        Query::GoTo(request) => goto::read(m, ctx, *request).map(Snapshot::GoTo),
        Query::Action(key) => outgoing::evaluate(m, ctx, key),
        Query::Declare(draft) => declare::evaluate(m, ctx, draft),
        Query::Wars => war::shields(m, ctx),
        Query::Find { input, exact } => finder::search(m, ctx, input, *exact),
        Query::SuccessionWars(keys) => succession::read(m, ctx, keys),
        Query::Offers(keys) => offers::read(m, ctx, keys).map(Snapshot::Offers),
        Query::Peace(draft) => peace::evaluate(m, ctx, draft),
        Query::Suggest { target, demand } => peace::suggest(m, ctx, Tag(*target), *demand),
        Query::War { enemy } => war::read(m, ctx, Tag(*enemy)),
        Query::Hover { target, modifiers } => hover::read(m, ctx, target, *modifiers),
    }
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let actor = actor.filter(|a| Some(*a) == ctx.player.acting())?;
    match command {
        Command::Customize(change) => customize::build(m, ctx, actor, change),
        // This choice can settle without posting. Only the ordered executor handles it.
        Command::SuccessionWar { .. } => None,
        Command::Loan { loan_id, action } => loans::build(m, ctx, actor, *loan_id, *action),
        Command::StopImproving { target } => goto::stop(m, ctx, actor, *target),
        Command::RenameUnit(change) => change.build(m, ctx, actor),
        Command::Confirm(boxed) => outgoing::send(m, ctx, &boxed.0, boxed.1.as_ref()),
        Command::Declare(boxed) => declare::send(m, ctx, actor, &boxed.0, boxed.1.as_ref()),
        Command::Rename(change) => change.build(m, ctx, actor),
        Command::Name(change) => change.build(m, ctx, actor),
        Command::RenameSubunit(change) => change.build(m, ctx, actor),
        Command::Answer { offer, accept, automatic } => offers::answer(m, ctx, actor, *offer, *accept, *automatic).ok().flatten(),
        Command::Send(draft) => peace::send(m, ctx, draft),
        Command::AssumeWarLeadership { enemy } => war::assume(m, ctx, actor, *enemy),
    }
}
