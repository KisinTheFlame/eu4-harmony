//! Country page reads. Native handles never enter the publication.
pub use eu4_harmony_core_domain::development::{
    bytes, Amount, Budget, Command, Debasement, Group, Idea, Ideas, Institution, InstitutionTips, Loan, LoanId, Offer, Preview, Query, Requirement, Research,
    Slot, Snapshot, Table, WarTaxes,
};
mod budget;
pub use budget::Hovers;
pub(in crate::domain) use budget::{DEVELOPMENT, DLC_CONDOTTIERI, DLC_RANK, MAX_WAR_EXHAUSTION, TRADE_GOOD_IS_GOLD, UNION_RANK};
mod ledger;
mod maintenance;
use super::ConfirmPrompt;
pub use super::Tip;
pub(in crate::domain) use maintenance::{DRILLING, GROWTH_DATE, GROWTH_YEARS};
mod effects;
pub(in crate::domain) use effects::number;
mod unlocks;
pub use effects::{Benefit, Effect};
pub use unlocks::BuildingUnlock;
pub(in crate::domain) use unlocks::{unit_text, BUILDING_DETAILS};
pub mod economy;
mod groups;
pub(in crate::domain) use groups::{modifier_lines, modifier_name, religious_idea_prompt, texture, texture_count, DESCRIPTIONS};
pub(in crate::domain) use research::{has_effects, INNOVATION_ACTIVE};
pub mod ideas;
pub mod institutions;
pub mod loans;
mod research;
pub use research::DLC_DISABLED;
pub mod technology;

use crate::{
    commands::{write, Block, NativeCommand},
    economy::{EconomySliders, GameText},
    power, Country, GResult, Tag, World,
};
use eu4_harmony_core_native::{game_string, memory::Memory, objects::GameSession, points::Point};
pub use eu4_harmony_remote::choices::PowerKind;
use std::ffi::{CStr, CString};

pub fn points() -> Vec<Point> {
    [
        economy::points(),
        loans::points(),
        technology::points(),
        institutions::points(),
        ideas::points(),
        budget::points(),
        ledger::points(),
        maintenance::points(),
        vec![Point::keep(0x10168a2, "ff 50 58", "Describe a country effect").uses(&[DESCRIBE_EFFECT])],
        effects::points(),
        unlocks::points(),
        research::points(),
        groups::points(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

const DESCRIBE_EFFECT: usize = 0x58;

// Each description owns a fresh country scope. The native formatter consumes
// the prefix and clears temporary event targets before returning.
fn effect_lines(m: &Memory, actor: Tag, effect: usize) -> GResult<GameText> {
    let mut scope = crate::conditions::Scope::new(m, actor, 0)?;
    let method = m.vslot(effect, DESCRIBE_EFFECT)?;
    let mut prefix = game_string::empty();
    let (_, lines) = game_string::written(m, |out| m.call(method, &[effect, out, scope.address(), 1, prefix.as_mut_ptr() as usize, 0, 0]))?;
    text(lines)
}

fn effect_tip(m: &Memory, actor: Tag, effect: usize, key: &CStr) -> GResult<GameText> {
    let lines = effect_lines(m, actor, effect)?;
    if lines.is_empty() {
        return Ok(GameText::empty());
    }
    format_text(m, key, &[(c"EFFECT", lines.as_bytes())])
}

fn text(value: impl AsRef<[u8]>) -> GResult<GameText> {
    GameText::from_bytes(value).map_err(|_| "country page text too long".to_string().into())
}
fn loc(m: &Memory, key: &str) -> GResult<GameText> {
    let key = CString::new(key).map_err(|_| "invalid localisation key".to_string())?;
    text(game_string::localized(m, key.as_ptr() as usize)?)
}
fn format_text(m: &Memory, key: &CStr, values: &[(&CStr, &[u8])]) -> GResult<GameText> {
    text(game_string::localized_with(m, key.as_ptr() as usize, values)?)
}
fn lines(items: &[&GameText]) -> GResult<GameText> {
    text(items.iter().map(|t| t.as_bytes()).filter(|b| !b.is_empty()).collect::<Vec<_>>().join(&b'\n'))
}

pub fn evaluate(m: &Memory, ctx: &World, query: &Query) -> GResult<Snapshot> {
    if *query == Query::Empty {
        return Ok(Snapshot::Empty);
    }
    let actor = ctx.player.seen_as();
    let country = crate::country(m, ctx, actor)?;
    match *query {
        Query::Empty => Ok(Snapshot::Empty),
        Query::Economy { preview } => Ok(Snapshot::Economy(Box::new(budget::capture(m, ctx, country, actor, preview)?))),
        Query::Technology => Ok(Snapshot::Technology(Box::new(research::capture(m, ctx, country, actor)?))),
        Query::Institution { index } => Ok(Snapshot::Institution(Box::new(research::institution_tips(m, ctx, country, index)?))),
        Query::Ideas { picker } => Ok(Snapshot::Ideas(Box::new(groups::capture(m, ctx, country, actor, picker)?))),
    }
}

fn write_command(command: &Command, actor: Tag, key: Option<&str>) -> Option<String> {
    let country = || Block::new().tag("country", actor.letters());
    Some(match *command {
        Command::WarTaxes { expected_raised, target_raised } => {
            if expected_raised == target_raised || !actor.normal() {
                return None;
            }
            crate::economy::written_war_taxes(actor, target_raised)
        }
        Command::Written(ref t) => std::str::from_utf8(t.as_bytes()).ok()?.to_owned(),
        Command::Debase(n) if n > 1 => write("debase_currency", country().word("multiples", n)),
        Command::Debase(1) => write("debase_currency", country()),
        Command::Debase(_) => return None,
        Command::TakeLoan => write("take_bank_loan", country()),
        Command::Repay(LoanId { id, kind }) => write("pay_loan", country().block("loan", Block::new().word("id", id).word("type", kind))),
        Command::RepayAll => write("pay_all_loans", country()),
        Command::Bankruptcy => write("go_bankrupt", country()),
        Command::ReduceInflation => power::written(actor.letters(), power::REDUCE_INFLATION, PowerKind::Adm, 0),
        Command::Research { index, kind, .. } => power::written(actor.letters(), power::ADVANCE_TECH, kind, index),
        Command::Embrace(index) => {
            write("embrace_institution_command", Block::new().word("country", actor.index()).word("institutions", index).word("message", "yes"))
        }
        Command::Choose { abandon, .. } => write(if abandon { "abandon_idea_group" } else { "add_idea_group" }, country().quoted("idea_group", key?)),
        Command::Buy { index, kind, special } => power::written(actor.letters(), groups::spending_category(special), kind, index.try_into().ok()?),
    })
}

pub fn build_command<'m>(m: &'m Memory, ctx: &World, _session: GameSession, actor: Option<Tag>, command: &Command) -> Option<NativeCommand<'m>> {
    let actor = actor.filter(|a| Some(*a) == ctx.player.acting())?;
    let country = crate::country(m, ctx, actor).ok()?;
    let mut key = None;
    match *command {
        Command::WarTaxes { expected_raised, .. } => {
            if country.war_taxes(m).ok()? != expected_raised {
                return None;
            }
        }
        Command::Debase(n) => {
            if !budget::may_debase(m, ctx, country, n).ok()? {
                return None;
            }
        }
        Command::Repay(id) => {
            let loan = loans::loans_of(m, country).ok()?.into_iter().find(|l| budget::loan_id(m, *l).ok() == Some(id))?;
            if loans::price(m, loan).ok()? > i64::from(country.treasury(m).ok()?) {
                return None;
            }
        }
        Command::Research { index, kind, level } => {
            technology::categories(m, country).ok()?.iter().find(|t| t.index == index && t.kind == kind && t.level == level && level < t.last)?;
        }
        Command::Choose { index, abandon } => {
            let g = ideas::groups(m).ok()?.into_iter().find(|g| groups::index(m, g).ok() == Some(index))?;
            let taken = ideas::taken(m, country).ok()?.iter().any(|(h, _)| *h == Some(g.handle));
            if taken != abandon || g.handle.free(m).ok()? {
                return None;
            }
            if !abandon
                && (ideas::SLOT_FREE.call(m, [country.addr()]).ok()? & 255 == 0
                    || ideas::GROUP_ALLOWED.call(m, [g.handle.addr(), actor.0 as usize]).ok()? & 255 == 0)
            {
                return None;
            }
            key = Some(g.key);
        }
        Command::Buy { index, kind, special } => {
            let at = *eu4_harmony_core_native::containers::pointers(m, ideas::database(m).ok()? + ideas::IDEAS, eu4_harmony_core_native::containers::MOST)
                .ok()?
                .get(index as usize)?;
            if groups::special_idea(m, at).ok()? != special
                || power::cost(m, actor, groups::spending_category(special), kind, index.try_into().ok()?).ok()?
                    > power::points_of(m, country.addr(), kind).ok()?
            {
                return None;
            }
            let taken = ideas::taken(m, country).ok()?;
            if !ideas::groups(m)
                .ok()?
                .iter()
                .any(|g| ideas::power_of(g.category) == kind && taken.iter().any(|(h, n)| *h == Some(g.handle) && g.ideas.get(*n as usize) == Some(&at)))
            {
                return None;
            }
        }
        Command::Embrace(i) => {
            if !research::can_embrace(m, country, i).ok()? {
                return None;
            }
        }
        Command::Bankruptcy => {
            if game_string::written(m, |out| economy::MAY_GO_BANKRUPT.call(m, [country.addr(), out])).ok()?.0 & 255 == 0 {
                return None;
            }
        }
        Command::TakeLoan => {
            if economy::MAY_TAKE_LOAN.call(m, [country.addr(), 0]).ok()? & 255 == 0 || economy::ruin_blocked(m, ctx, country).ok()? {
                return None;
            }
        }
        Command::ReduceInflation => {
            if economy::MAY_REDUCE_INFLATION.call(m, [country.addr(), 0]).ok()? & 255 == 0 {
                return None;
            }
        }
        Command::Written(_) | Command::RepayAll => {}
    }
    NativeCommand::from_written(m, &write_command(command, actor, key.as_deref())?).ok()
}

#[cfg(test)]
mod tests;
