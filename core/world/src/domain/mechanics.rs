//! Standalone windows. Identity and presentation data travel together. No
//! native address or deferred query crosses the publication boundary.
pub use eu4_harmony_core_domain::mechanics::{
    tips_bytes, Action, Choice, Command, Council, Era, Field, Group, Page, Query, ReformStatus, Row, Snapshot, Window,
};
pub mod ages;
mod capture;
pub use capture::religion::Site;
pub mod hints;
pub(in crate::domain) use capture::{country_government_reforms, current_age_tooltip, AGE_ABSOLUTISM, POSSESSIVE, POWERS, SIGNED_BALANCE};
pub mod celestial_empire;
pub mod curia;
pub mod empire;
pub mod factions;
pub mod parliament;
mod strip;
pub use super::Tip;
pub(in crate::domain) use strip::REVOLUTION;
pub use strip::{FactionLayout, Slot, StripKind};

use crate::{commands::NativeCommand, economy::GameText, GResult, Tag, World};
use eu4_harmony_core_native::{memory::Memory, objects::GameSession, points::Point};

// The GUI hooks these same providers. Only a simulation-owned private
// selector can enter the native formatter in ordered play.
pub const COURT_HELP: eu4_harmony_core_native::points::GameFunction<3> = eu4_harmony_core_native::points::GameFunction::at(0xe27c90);
pub const NATIVE_HELP: eu4_harmony_core_native::points::GameFunction<3> = eu4_harmony_core_native::points::GameFunction::at(0xf4bba0);

pub fn points() -> Vec<Point> {
    [
        ages::points(),
        hints::points(),
        empire::points(),
        celestial_empire::points(),
        curia::points(),
        parliament::points(),
        factions::points(),
        strip::points(),
        capture::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    match query {
        Query::Empty => Ok(Snapshot::Empty),
        Query::Hints(indices) => Ok(Snapshot::Hints(hints::select(m, ctx, indices)?)),
        Query::Strip => Ok(Snapshot::Strip { slots: strip::read(m, ctx)?, reforms: capture::government_reforms(m, ctx)? }),
        Query::Window(window) => Ok(Snapshot::Window(Box::new(capture::read(m, ctx, *window)?))),
    }
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    if actor != Some(command.actor) || ctx.player.acting() != actor || !command.current(&capture::read(m, ctx, command.window).ok()?) {
        return None;
    }
    NativeCommand::from_written(m, std::str::from_utf8(command.written.as_bytes()).ok()?).ok()
}
