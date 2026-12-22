//! Naval doctrines: the doctrines of the game's database as the military
//! view's list offers them, and choosing one through the game's own command
//! (docs/game/countries/power-spending.md, "The country's other spendings").
use super::content::{self, checks};
use super::{action, power, thousandths, Ctx, GResult, Session};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_remote::choices::{Amount, Choice, Resource};
use eu4_harmony_remote::naval_doctrines::{args, NavalDoctrineOption};

use eu4_harmony_core_world::domain::internal::naval_doctrines::*;
pub use eu4_harmony_core_world::domain::internal::naval_doctrines_points as points;





/// Whether the player can choose the doctrine `it` now, as the view's
/// list and the doctrine's tooltip say, and its cost.
fn choice(m: &Memory, ctx: &Ctx, it: usize) -> GResult<Choice> {
    let cost_of = written(m, COST, ctx.country.addr(), it)?;
    let cost = vec![Amount::new(Resource::Ducats, thousandths(cost_of))];
    let least = m.i32(m.at(LEAST_FORCE_LIMIT))?;
    if whole(written(m, FORCE_LIMIT, ctx.country.addr(), 0)?) < least {
        return Ok(Choice::cannot(power::tooltip(m, c"NAVAL_DOCTRINE_NOT_ENOUGH_FORCE_LIMIT", &[(c"VALUE", least.to_string())])?, cost));
    }
    if ctx.country.read_at::<usize>(m, DOCTRINE)? == it {
        return Ok(Choice::cannot(power::tooltip(m, c"NAVAL_DOCTRINE_CURRENT", &[])?, cost));
    }
    let (can, mut reasons) = content::checked(m, |reasons| Ok(CAN_SELECT.call(m, [it, ctx.player.0 as usize, reasons])?))?;
    if !can {
        let mut lines = power::tooltip(m, c"NAVAL_DOCTRINE_NOT_AVAILABLE", &[])?;
        lines.append(&mut reasons);
        return Ok(Choice::cannot(lines, cost));
    }
    if ctx.country.treasury(m)? < cost_of {
        return Ok(Choice::cannot(power::tooltip(m, c"NAVAL_DOCTRINE_CANNOT_AFFORD", &[])?, cost));
    }
    Ok(Choice::can(cost))
}

/// What the list offers for one doctrine.
fn offered(m: &Memory, ctx: &Ctx, it: usize) -> GResult<NavalDoctrineOption> {
    let key = game_string::key(m, it + KEY)?;
    let current = ctx.country.read_at::<usize>(m, DOCTRINE)? == it;
    Ok(NavalDoctrineOption { name: content::name(m, &key)?, doctrine: key, current, choice: choice(m, ctx, it)? })
}

/// The doctrines, as the military view's list offers them.
pub fn options(Session { m, ctx, .. }: Session) -> GResult<Vec<NavalDoctrineOption>> {
    doctrines(m)?.into_iter().map(|it| offered(m, &ctx, it)).collect()
}


/// Chooses a doctrine, as its button in the view's list does.
pub fn choose(Session { m, ctx, commands, .. }: Session, args::Choose { doctrine }: args::Choose) -> GResult<()> {
    for it in doctrines(m)? {
        if game_string::key(m, it + KEY)? == doctrine {
            let choice = choice(m, &ctx, it)?;
            return action::carry_out(commands, &choice, &format!("choose the naval doctrine {doctrine}"), || Ok(command(ctx.player, &doctrine)));
        }
    }
    Err(checks::not_found("naval doctrine", &doctrine))
}

crate::catalogue::bind! {
    eu4_harmony_remote::naval_doctrines: NavalDoctrineRequest => NavalDoctrineAnswer;
    Options => options;
    Choose => choose;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_game::buffers::tur;

    #[test]
    fn the_command_names_the_country_then_the_doctrine() {
        assert_eq!(command(tur(), "merchant_navy"), r#"naval_doctrine={ members={ dummy="TUR" dummy="merchant_navy" } }"#);
    }

    #[test]
    fn the_force_limit_is_rounded_to_the_nearest_ship() {
        assert_eq!((whole(19_499), whole(19_500), whole(20_000), whole(-1_500)), (19, 20, 20, -2));
    }
}
