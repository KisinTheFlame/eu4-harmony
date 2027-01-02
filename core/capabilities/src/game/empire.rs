//! The Holy Roman Empire's view: its reforms, each with whether the player
//! can pass it as the game's own check says, and passing and revoking them
//! through the game's own commands; and what the Celestial Empire's view
//! shares with it, an empire's reforms (docs/game/countries/empires.md).

use super::{action, conditions, content, envoys, questions, script, thousandths, Ctx, GResult, Session, Tag};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Event, EventOption};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_remote::choices::{Amount, Choice, Resource};
use eu4_harmony_remote::empire::{args, EmpireReforms, ImperialIncident, ImperialReform, IncidentOption};
use eu4_harmony_remote::{CountryTag, Date};

pub(super) use eu4_harmony_core_world::domain::mechanics::empire::*;

// Shared dependency points are registered by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

/// The empire's emperor, when it has one.
pub(super) fn emperor(m: &Memory, empire: usize) -> GResult<Option<CountryTag>> {
    let tag = Tag(m.u64(empire + field::EMPEROR)?);
    Ok(tag.normal().then(|| CountryTag(tag.letters())))
}

/// A reform as the view lists it, with whether the player may pass it as
/// `may_pass` says, at `cost`.
pub(super) fn listed(m: &Memory, ctx: &Ctx, empire: usize, at: usize, passed: &[usize], may_pass: GameFunction<4>, cost: Vec<Amount>) -> GResult<ImperialReform> {
    let reform = game_string::key(m, at + reform::KEY)?;
    let (_, name) = game_string::written(m, |out| REFORM_NAME.call(m, [at, out]))?;
    let container = game_string::key(m, at + reform::CONTAINER)?;
    let is_passed = passed.contains(&at);
    let choice = if is_passed {
        Choice::cannot(Vec::new(), cost)
    } else {
        let (can, reasons) = content::checked(m, |reasons| Ok(may_pass.call(m, [empire, ctx.player.0 as usize, at, reasons])?))?;
        if can {
            Choice::can(cost)
        } else {
            Choice::cannot(reasons, cost)
        }
    };
    Ok(ImperialReform {
        reform,
        name: eu4_harmony_core_native::game_text::plain(&name),
        branch: (!container.is_empty()).then_some(container),
        passed: is_passed,
        choice,
    })
}

/// Passes a reform of the empire of `token` the view offers, as its button
/// does, through the game's own command.
pub(super) fn pass(Session { m, ctx, commands, .. }: Session, empire: usize, token: u32, may_pass: GameFunction<4>, key: &str) -> GResult<()> {
    let found = offered(m, ctx.player, token)?.into_iter().map(|at| Ok((game_string::key(m, at + reform::KEY)?, at))).collect::<GResult<Vec<_>>>()?;
    let Some(&(_, at)) = found.iter().find(|(k, _)| k == key) else {
        return Err(content::checks::not_found("reform", key));
    };
    let (can, reasons) = content::checked(m, |reasons| Ok(may_pass.call(m, [empire, ctx.player.0 as usize, at, reasons])?))?;
    if !can || passed(m, empire)?.contains(&at) {
        return Err(action::not_allowed("pass this reform", &reasons));
    }
    action::post(commands, &written_pass(key), "pass this reform")
}

/// The Empire as its view shows it.
pub fn reforms(Session { m, ctx, .. }: Session) -> GResult<EmpireReforms> {
    let hre = ctx.world.addr() + HRE;
    // Passing a reform takes all the authority, which is at least the
    // least it may be passed at.
    let least = m.i32(m.at(REFORM_COST))?.saturating_mul(1000);
    let cost = vec![Amount::new(Resource::ImperialAuthority, thousandths(m.i32(hre + field::VALUE)?.max(least)))];
    let passed = passed(m, hre)?;
    let reforms = offered(m, ctx.player, HRE_TOKEN)?.into_iter().map(|at| listed(m, &ctx, hre, at, &passed, MAY_PASS, cost.clone())).collect::<GResult<_>>()?;
    Ok(EmpireReforms { emperor: emperor(m, hre)?, authority: thousandths(m.i32(hre + field::VALUE)?), reforms, revoke: revoke_choice(m, &ctx)? })
}

/// Whether the player may revoke the last reform passed now.
fn revoke_choice(m: &Memory, ctx: &Ctx) -> GResult<Choice> {
    let hre = ctx.world.addr() + HRE;
    let cost = vec![Amount::new(Resource::ImperialAuthority, thousandths(m.i32(m.at(REVOKE_COST))?))];
    if Tag(m.u64(hre + field::EMPEROR)?).index() != ctx.player.index() {
        return Ok(Choice::cannot(vec![checks::NOT_EMPEROR.to_string()], cost));
    }
    let (can, reasons) = content::checked(m, |reasons| Ok(MAY_REVOKE.call(m, [hre, reasons])?))?;
    Ok(if can { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// Passes one of the Empire's reforms.
pub fn pass_reform(session: Session, args::PassReform { reform }: args::PassReform) -> GResult<()> {
    let hre = session.ctx.world.addr() + HRE;
    pass(session, hre, HRE_TOKEN, MAY_PASS, &reform)
}

/// Revokes the last reform the Empire passed.
pub fn revoke_reform(Session { m, ctx, commands, .. }: Session) -> GResult<()> {
    let choice = revoke_choice(m, &ctx)?;
    if !choice.can {
        return Err(action::not_allowed("revoke a reform", &choice.reasons));
    }
    action::post(commands, &written_revoke(ctx.player), "revoke a reform")
}

/// The imperial incident in progress, read as the view reads it.
struct Incident {
    at: usize,
    definition: usize,
    event: Event,
}

/// The incident in progress and its event, when there is one and the
/// Empire stands.
fn in_progress(m: &Memory, ctx: &Ctx) -> GResult<Option<Incident>> {
    if m.u8(ctx.world.addr() + world_field::GONE)? != 0 {
        return Ok(None);
    }
    let at = m.ptr(ctx.world.addr() + world_field::INCIDENT)?;
    if at == 0 {
        return Ok(None);
    }
    let definition = m.ptr(at + incident::DEFINITION)?;
    if definition == 0 {
        return Ok(None);
    }
    let id = game_string::read(m, definition + definition::EVENT)?;
    Ok(script::find_event(m, &id)?.map(|event| Incident { at, definition, event }))
}

/// Whether the player is the emperor, and whether a member: who may pick an
/// incident's option, as the pick command's check asks.
fn standing(m: &Memory, ctx: &Ctx) -> GResult<(bool, bool)> {
    let emperor = Tag(m.u64(ctx.world.addr() + HRE + field::EMPEROR)?).index() == ctx.player.index();
    let members = m.ptr(ctx.world.addr() + world_field::MEMBERS)?;
    let index = m.i32(ctx.country.addr() + MEMBER_INDEX)?;
    let member = members != 0 && index >= 0 && m.u8(members + index as usize)? != 0;
    Ok((emperor, member))
}

/// The members' picks: each member's tag and the option it supports.
fn votes(m: &Memory, at: usize) -> GResult<Vec<(Tag, i32)>> {
    let data = m.ptr(at + incident::VOTES + containers::ARRAY_DATA)?;
    let count = m.i32(at + incident::VOTES + containers::ARRAY_COUNT)?;
    if data == 0 || count <= 0 {
        return Ok(Vec::new());
    }
    let count = (count as usize).min(MOST_VOTES);
    (0..count)
        .map(|i| {
            let entry = data + i * incident::VOTE_SIZE;
            Ok((Tag(m.u64(entry)?), m.i32(entry + incident::VOTE_OPTION)?))
        })
        .collect()
}

/// The option the player has picked: the one the emperor favors, or the
/// one the player supports; none before a pick.
fn picked(m: &Memory, ctx: &Ctx, at: usize, emperor: bool) -> GResult<Option<i32>> {
    if emperor {
        return Ok(Some(m.i32(at + incident::FAVORED)?));
    }
    Ok(votes(m, at)?.into_iter().find(|(tag, _)| tag.index() == ctx.player.index()).map(|(_, option)| option))
}

/// Whether the player may pick each of the incident's options, as the pick
/// command's check asks: the player must be the emperor or a member, and
/// the option's conditions must hold in the incident's scope.
fn choices(m: &Memory, ctx: &Ctx, incident: &Incident) -> GResult<Vec<(EventOption, Choice)>> {
    let (emperor, member) = standing(m, ctx)?;
    let mut scope = conditions::Scope::copy(m, incident.at + incident::SCOPE)?;
    questions::options(m, incident.event)?
        .into_iter()
        .map(|option| {
            let choice = if !emperor && !member {
                Choice::cannot(vec![checks::NOT_A_MEMBER.to_string()], Vec::new())
            } else {
                let (can, reasons) = scope.check(option.trigger_addr())?;
                if can {
                    Choice::can(Vec::new())
                } else {
                    Choice::cannot(reasons, Vec::new())
                }
            };
            Ok((option, choice))
        })
        .collect()
}

/// The imperial incident in progress, as the Empire's view shows it.
pub fn incident(Session { m, ctx, .. }: Session) -> GResult<ImperialIncident> {
    let princes = m.i32(ctx.world.addr() + world_field::PRINCES)?.max(0) as u32;
    let Some(found) = in_progress(m, &ctx)? else {
        return Ok(ImperialIncident { incident: None, name: String::new(), event: None, ends: None, princes, options: Vec::new() });
    };
    let key = game_string::key(m, found.definition + definition::KEY)?;
    let (emperor, _) = standing(m, &ctx)?;
    let favored = m.i32(found.at + incident::FAVORED)?;
    let mine = picked(m, &ctx, found.at, emperor)?;
    let votes = votes(m, found.at)?;
    let mut scope = conditions::Scope::copy(m, found.at + incident::SCOPE)?;
    let options = choices(m, &ctx, &found)?
        .into_iter()
        .enumerate()
        .map(|(index, (option, choice))| {
            let index = index as i32;
            Ok(IncidentOption {
                option: index as u32,
                name: questions::localize(m, scope.address(), &option.name().read(m)?)?,
                votes: votes.iter().filter(|(_, o)| *o == index).count() as u32,
                favored: favored == index,
                picked: mine == Some(index),
                choice,
            })
        })
        .collect::<GResult<_>>()?;
    Ok(ImperialIncident {
        name: envoys::localized(m, &key)?,
        incident: Some(key),
        event: Some(game_string::key(m, found.definition + definition::EVENT)?),
        ends: Some(Date(m.i32(found.at + incident::ENDS)?)),
        princes,
        options,
    })
}

/// Picks one of the incident's options, as its button does.
pub fn pick_incident_option(Session { m, ctx, commands, .. }: Session, args::PickIncidentOption { option }: args::PickIncidentOption) -> GResult<()> {
    let Some(found) = in_progress(m, &ctx)? else {
        return Err(checks::no_incident());
    };
    let choices = choices(m, &ctx, &found)?;
    let Some((_, choice)) = choices.get(option as usize) else {
        return Err(content::checks::not_found("incident option", &option.to_string()));
    };
    if !choice.can {
        return Err(action::not_allowed("pick this option", &choice.reasons));
    }
    action::post(commands, &written_pick(ctx.player, option), "pick this option")
}

/// The refusals the framework words itself.
pub mod checks {
    use crate::game::{Fail, Status};

    /// Revoking is the emperor's alone; the game's check does not say so,
    /// since its button is not shown to another.
    pub const NOT_EMPEROR: &str = "Only the emperor can revoke a reform.";
    /// Picking an incident's option is the emperor's and the members'; the
    /// view shows no buttons to another.
    pub const NOT_A_MEMBER: &str = "Only the emperor and the Empire's members can pick an option of an imperial incident.";

    /// No imperial incident is in progress.
    pub fn no_incident() -> Fail {
        Fail::new(Status::NotFound, "no imperial incident is in progress")
    }
}

crate::catalogue::bind! {
    eu4_harmony_remote::empire: EmpireRequest => EmpireAnswer;
    Reforms => reforms;
    PassReform => pass_reform;
    RevokeReform => revoke_reform;
    Incident => incident;
    PickIncidentOption => pick_incident_option;
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_commands_name_the_reform_and_the_emperor() {
        assert_eq!(super::written_pass("emperor_reichsreform"), r#"enact_imperial_reform={ which="emperor_reichsreform" }"#);
        let hab = super::Tag(u64::from_le_bytes(*b"HAB\0\0\0\0\0"));
        assert_eq!(super::written_revoke(hab), r#"revoke_imperial_reform={ members={ dummy="HAB" } }"#);
        assert_eq!(super::written_pick(hab, 2), r#"pick_imperial_incident_option={ members={ dummy="HAB" dummy=2 } }"#);
    }
}
