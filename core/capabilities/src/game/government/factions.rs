//! A government's factions: their influence, as the government view's
//! factions panel shows them, and boosting one, the spending its button
//! makes (docs/game/countries/power-spending.md, "The country's other
//! spendings").
use super::super::content::{self, checks};
use super::super::{power, thousandths, Country, Ctx, GResult, Session};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::{
    choices::{Amount, Choice, PowerKind},
    government::{args, Faction},
};

use eu4_harmony_core_world::domain::mechanics::factions::*;

// Shared dependency points are registered by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

/// A faction of the player's: its type and its influence.
struct Entry {
    kind: usize,
    influence: i32,
}

fn entries(m: &Memory, country: Country) -> GResult<Vec<Entry>> {
    let first = country.read_at::<usize>(m, FACTIONS)?;
    let mut out = Vec::new();
    for at in containers::chain(m, first, ENTRY_NEXT, MOST)? {
        out.push(Entry { kind: m.ptr(at + ENTRY_TYPE)?, influence: m.i32(at + ENTRY_INFLUENCE)? });
    }
    Ok(out)
}

fn power_kind(m: &Memory, kind: usize) -> GResult<PowerKind> {
    match m.i32(kind + TYPE_POWER)? {
        0 => Ok(PowerKind::Adm),
        1 => Ok(PowerKind::Dip),
        2 => Ok(PowerKind::Mil),
        other => Err(format!("a faction of monarch points {other}").into()),
    }
}

/// Whether the player can boost the faction now, as its button lets it,
/// and the cost: the framework words the refusals, which the panel shows
/// none of.
fn choice(m: &Memory, ctx: &Ctx, entry: &Entry) -> GResult<Choice> {
    let skill = power_kind(m, entry.kind)?;
    let cost = power::cost(m, ctx.player, BOOST_FACTION, skill, m.i32(entry.kind + TYPE_INDEX)?)?;
    let price = vec![Amount::new(skill.resource(), cost as f64)];
    if entry.influence >= MOST_INFLUENCE {
        return Ok(Choice::cannot(vec![wording::AT_MOST.to_string()], price));
    }
    let have = power::points_of(m, ctx.country.addr(), skill)?;
    if cost > have {
        return Ok(Choice::cannot(vec![wording::too_few(cost, have)], price));
    }
    Ok(Choice::can(price))
}

fn listed(m: &Memory, ctx: &Ctx, entry: &Entry) -> GResult<Faction> {
    let key = game_string::key(m, entry.kind + TYPE_KEY)?;
    Ok(Faction { name: content::name(m, &key)?, faction: key, influence: thousandths(entry.influence), choice: choice(m, ctx, entry)? })
}

/// The player's government's factions, as the panel shows them.
pub fn factions(Session { m, ctx, .. }: Session) -> GResult<Vec<Faction>> {
    entries(m, ctx.country)?.iter().map(|e| listed(m, &ctx, e)).collect()
}

/// Boosts a faction, as its button does.
pub fn boost_faction(Session { m, ctx, commands, .. }: Session, args::BoostFaction { faction }: args::BoostFaction) -> GResult<()> {
    for entry in entries(m, ctx.country)? {
        if game_string::key(m, entry.kind + TYPE_KEY)? != faction {
            continue;
        }
        let doing = format!("boost the faction {faction}");
        super::super::action::allowed(&choice(m, &ctx, &entry)?, &doing)?;
        let skill = power_kind(m, entry.kind)?;
        return power::spend(commands, ctx.player, BOOST_FACTION, skill, m.i32(entry.kind + TYPE_INDEX)?, &doing);
    }
    Err(checks::not_found("faction", &faction))
}

/// The refusals the framework words itself in the factions panel.
pub mod wording {
    /// A faction at the most influence: the game's check refuses it
    /// without a word.
    pub const AT_MOST: &str = "This faction's influence is at its most.";

    /// Too few points: the button does nothing, without a word.
    pub fn too_few(cost: i32, have: i32) -> String {
        format!("Boosting this faction costs {cost} points; the player has {have}.")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn too_few_points_say_the_cost_and_what_the_player_has() {
        assert_eq!(super::wording::too_few(30, 12), "Boosting this faction costs 30 points; the player has 12.");
    }
}
