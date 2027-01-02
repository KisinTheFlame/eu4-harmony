//! Values exchanged with the in-game dialogs. No native object survives evaluation.
use crate::{commands::NativeCommand, economy::GameText, GResult, Tag, World};
pub use eu4_harmony_core_domain::dialogs::{len, Command, Query, Snapshot};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{campaign::functions, Country, GameSession},
    points::Point,
};
use {
    names::RenameExt as _,
    rename::{RenameExt as _, SubunitExt, UnitChangeExt},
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
mod unit_cursor;
pub mod war;
pub use hover::{country_cores, tab_fallback_key, Hover, MapTarget, Modifiers};
pub use offers::{Check, Decision, Offer, OfferId, Rule};

fn text(bytes: Vec<u8>) -> GResult<GameText> {
    GameText::from_vec(bytes).map_err(|_| "dialog text too long".to_owned().into())
}

fn country_name(m: &Memory, ctx: &World, tag: Tag) -> GResult<GameText> {
    let country = crate::country(m, ctx, tag)?;
    let at = functions::COUNTRY_NAME.call(m, [country.addr() + Country::TAG, 0, 0, 0])?;
    text(game_string::read(m, at)?)
}

pub fn points() -> Vec<Point> {
    let mut points = offers::points();
    points.extend(succession::points());
    points.extend(loans::points());
    points.extend(finder::points());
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
    points.extend(unit_cursor::points());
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
        Query::UnitCursor { unit, target } => unit_cursor::evaluate(m, ctx, *unit, *target).map(Snapshot::UnitCursor),
    }
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if let Command::Answer { offer, accept, automatic } = command {
        let recipient = actor.filter(|a| *a == offer.to && a.normal())?;
        return offers::answer(m, ctx, recipient, *offer, *accept, *automatic).ok().flatten();
    }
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
