//! The defender of the faith: the country that defends the player's
//! religion, and claiming it as the religion view's button does, through
//! the game's own command (docs/game/provinces/religion.md, "The defender of the
//! faith").
use super::super::{action, country as country_at, Ctx, GResult, Session};
use eu4_harmony_core_native::memory::Memory;

use eu4_harmony_remote::{
    choices::{Amount, Choice, Resource},
    religion::DefenderOfTheFaith,
    CountryTag,
};

use eu4_harmony_core_world::domain::internal::faith::*;
pub use eu4_harmony_core_world::domain::internal::faith_points as points;



/// Whether the player can claim it now, as the button's tooltip says.
fn choice(m: &Memory, ctx: &Ctx) -> GResult<Choice> {
    let cost = vec![Amount::new(Resource::Ducats, m.i32(m.at(COST))? as f64)];
    let (can, reasons) = super::super::content::checked(m, |text| Ok(MAY_CLAIM.call(m, [ctx.country.addr(), 0, text])?))?;
    Ok(if can { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// The defender of the faith of the player's religion, and what claiming
/// it offers now.
pub fn defender(Session { m, ctx, .. }: Session) -> GResult<DefenderOfTheFaith> {
    let defender = match defender_of(m, &ctx)? {
        Some(tag) => {
            country_at(m, &ctx, tag)?;
            Some(CountryTag(tag.letters()))
        }
        None => None,
    };
    Ok(DefenderOfTheFaith { defender, choice: choice(m, &ctx)? })
}


/// Claims to be the defender of the faith, as the button does.
pub fn claim(Session { m, ctx, commands, .. }: Session) -> GResult<()> {
    action::carry_out(commands, &choice(m, &ctx)?, "claim to be the defender of the faith", || Ok(command(ctx.player)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_game::buffers::tur;

    #[test]
    fn the_command_names_the_country_alone() {
        assert_eq!(command(tur()), r#"claimdefender={ country="TUR" }"#);
    }
}
