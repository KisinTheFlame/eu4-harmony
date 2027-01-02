//! Values owned by one publication. Native definitions and people stay on the
//! simulation thread. Commands carry the displayed subject across a rebind.
use crate::{commands::NativeCommand, economy::GameText, Ctx, GResult, Tag, World};
pub use eu4_harmony_core_domain::governance::{
    Action, AdvisorOrder, Command, CultureModifier, CultureRow, Government, Interaction, MechanicRow, Modifier, PowerBar, Query, RankModifier, Reform,
    ReformModifier, Slice, Snapshot, Tier,
};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
use std::ffi::CString;

pub mod advisors;

// The capability catalog collects these shared checks once, also
// when drawing is disabled. Keep their existing group entry points.
pub use advisors::points as advisors_points;
pub use cultures::points as cultures_points;
pub use estates::points as estates_points;
pub use focus::points as focus_points;
pub use mechanics::points as mechanics_points;
pub use reforms::points as reforms_points;
mod advisor_tips;
pub(super) use advisor_tips::texture as modifier_texture;
mod court;
pub(in crate::domain) use court::{election, CLAIM, CLAIM_VALUE, ELECTIVE, HEREDITARY, RIGHTS};
mod royal;
pub use court::{Advisor, AdvisorModifier, Court, Person, RoyalAction, Seat, Succession};
pub mod cultures;
pub mod estates;
pub mod focus;
mod government;
mod government_tips;
mod modifier_boxes;
mod revolution;
mod states_general;
pub(in crate::domain) use government::{government_frame, government_title};
pub use government_tips::GovernmentTips;
pub use modifier_boxes::GovernmentModifier;
pub(in crate::domain) use modifier_boxes::FILES;
pub use revolution::{Revolution, RevolutionOrder, RevolutionSpread};
pub use states_general::{StatesGeneral, StatesGeneralSide};
mod land;
pub mod mechanics;
pub mod reforms;
#[cfg(test)]
mod tests;

mod privileges;
mod rank;
pub(in crate::domain) mod reform_tips;
mod stats;

pub use crate::domain::Tip;
pub use land::{Agenda, Estate, EstateEffect, Estates};
pub use privileges::{Impact, PickerRow, Privilege};

fn text(s: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(s).map_err(|_| "governance text exceeds the publication limit".to_string().into())
}
fn loc(m: &Memory, key: &std::ffi::CStr, values: &[(&std::ffi::CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
fn local(m: &Memory, key: &str) -> GResult<GameText> {
    let name = CString::new(key).map_err(|_| "invalid localisation key".to_string())?;
    text(game_string::localized(m, name.as_ptr() as usize)?)
}
fn lines(parts: &[&[u8]]) -> GResult<GameText> {
    text(parts.iter().copied().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(&b'\n'))
}
fn action(enabled: bool, tooltip: impl Into<Tip>, written: String) -> GResult<Action> {
    Ok(Action::new(enabled, tooltip, Command::Written(text(written)?)))
}
pub fn points() -> Vec<Point> {
    let mut p = court::points();
    p.extend(advisor_tips::points());
    p.extend(royal::points());
    p.extend(government::points());
    p.extend(government_tips::points());
    p.extend(modifier_boxes::points());
    p.extend(revolution::points());
    p.extend(states_general::points());
    p.extend(land::points());
    p.extend(privileges::points());
    p.extend(rank::points());
    p.extend(reform_tips::points());
    p.extend(stats::points());
    p
}
fn context(m: &Memory, w: &World) -> GResult<Ctx> {
    let player = w.player.acting().ok_or_else(|| "no country in view".to_string())?;
    Ok(Ctx { world: w.world, date: w.date, countries: w.countries, player, country: crate::country(m, w, player)? })
}
pub fn evaluate(m: &Memory, w: &World, q: &Query) -> GResult<Snapshot> {
    if *q == Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let ctx = context(m, w)?;
    Ok(match q {
        Query::Empty => Snapshot::Empty,
        Query::Court => Snapshot::Court(Box::new(court::capture(m, &ctx)?)),
        Query::Government => Snapshot::Government(Box::new(government::capture(m, &ctx)?)),
        Query::Estates => Snapshot::Estates(Box::new(land::capture(m, &ctx)?)),
    })
}
pub fn build_command<'m>(m: &'m Memory, w: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let ctx = context(m, w).ok()?;
    if actor != Some(ctx.player) {
        return None;
    }
    let written = match command {
        Command::Succession(order) => court::succession_order(m, &ctx, *order).ok()??,
        Command::Revolution(order) => revolution::order(m, &ctx, *order).ok()??,
        Command::Interaction { mechanic, interaction } => government::interaction_order(m, &ctx, mechanic, interaction).ok()??,
        Command::Written(s) => std::str::from_utf8(s.as_bytes()).ok()?.to_owned(),
        Command::Focus { before, after } => {
            if m.i32(ctx.country.addr() + focus::FOCUS).ok()? != *before || focus::MAY_CHANGE.call(m, [ctx.country.addr(), 0]).ok()? as u8 == 0 {
                return None;
            }
            focus::written(ctx.player.letters(), *after)
        }
        Command::Advisor { seat, occupant, order } => court::order(m, &ctx, *seat, *occupant, *order).ok()??,
    };
    NativeCommand::from_written(m, &written).ok()
}
