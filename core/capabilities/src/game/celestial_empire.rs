//! The Celestial Empire's view: its reforms and its emperor's decrees, each
//! with whether the player can pass or enact it as the game's own check
//! says, and passing and enacting them through the game's own commands
//! (docs/game/countries/empires.md).

use super::empire::{self, CELESTIAL, CELESTIAL_TOKEN};
use super::{action, content, thousandths, GResult, Session};

use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::celestial_empire::{args, CelestialDecrees, CelestialReforms, Decree};
use eu4_harmony_remote::choices::{Amount, Choice, Resource};
use eu4_harmony_remote::Date;

use eu4_harmony_core_world::domain::mechanics::celestial_empire::*;

// Shared dependency points are registered by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

/// What a reform costs, as the view says.
fn reform_cost(m: &eu4_harmony_core_native::memory::Memory) -> GResult<Vec<Amount>> {
    Ok(vec![
        Amount::new(Resource::Mandate, thousandths(m.i32(m.at(MANDATE_COST))?)),
        Amount::new(Resource::Stability, thousandths(m.i32(m.at(STABILITY_COST))?)),
    ])
}

/// The Celestial Empire as its view shows it: its reforms.
pub fn reforms(Session { m, ctx, .. }: Session) -> GResult<CelestialReforms> {
    let celestial = ctx.world.addr() + CELESTIAL;
    let cost = reform_cost(m)?;
    let passed = empire::passed(m, celestial)?;
    let reforms =
        empire::offered(m, ctx.player, CELESTIAL_TOKEN)?.into_iter().map(|at| empire::listed(m, &ctx, celestial, at, &passed, MAY_PASS, cost.clone())).collect::<GResult<_>>()?;
    Ok(CelestialReforms { emperor: empire::emperor(m, celestial)?, mandate: thousandths(m.i32(celestial + empire::field::VALUE)?), reforms })
}

/// Passes one of the Celestial Empire's reforms.
pub fn pass_reform(session: Session, args::PassReform { reform }: args::PassReform) -> GResult<()> {
    let celestial = session.ctx.world.addr() + CELESTIAL;
    empire::pass(session, celestial, CELESTIAL_TOKEN, MAY_PASS, &reform)
}

/// The emperor's decrees as the view lists them.
pub fn decrees(Session { m, ctx, .. }: Session) -> GResult<CelestialDecrees> {
    let celestial = ctx.world.addr() + CELESTIAL;
    let in_force = m.ptr(celestial + IN_FORCE)?;
    let (in_force, until) = if in_force == 0 { (None, None) } else { (Some(game_string::key(m, in_force + decree::KEY)?), Some(Date(m.i32(celestial + ENACTED)? + m.i32(in_force + decree::DURATION)? * HOURS_A_DAY))) };
    let mut decrees = Vec::new();
    for (key, at) in offered_decrees(m, ctx.player)? {
        let cost = vec![Amount::new(Resource::Meritocracy, thousandths(m.i32(at + decree::COST)?))];
        let (can, reasons) = content::checked(m, |reasons| Ok(MAY_ENACT.call(m, [at, ctx.player.0 as usize, reasons])?))?;
        let name = content::name(m, &key)?;
        decrees.push(Decree { decree: key, name, choice: if can { Choice::can(cost) } else { Choice::cannot(reasons, cost) } });
    }
    Ok(CelestialDecrees { in_force, until, decrees })
}

/// Enacts one of the emperor's decrees.
pub fn enact_decree(Session { m, ctx, commands, .. }: Session, args::EnactDecree { decree: key }: args::EnactDecree) -> GResult<()> {
    let Some((_, at)) = offered_decrees(m, ctx.player)?.into_iter().find(|(k, _)| *k == key) else {
        return Err(content::checks::not_found("decree", &key));
    };
    let (can, reasons) = content::checked(m, |reasons| Ok(MAY_ENACT.call(m, [at, ctx.player.0 as usize, reasons])?))?;
    if !can {
        return Err(action::not_allowed("enact this decree", &reasons));
    }
    action::post(commands, &written_enact(&key), "enact this decree")
}

crate::catalogue::bind! {
    eu4_harmony_remote::celestial_empire: CelestialEmpireRequest => CelestialEmpireAnswer;
    Reforms => reforms;
    PassReform => pass_reform;
    Decrees => decrees;
    EnactDecree => enact_decree;
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_command_names_the_decree() {
        assert_eq!(super::written_enact("expand_bureaucracy_decree"), r#"enact_decree={ decree_name="expand_bureaucracy_decree" }"#);
    }
}
