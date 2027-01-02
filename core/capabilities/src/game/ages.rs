//! The ages: the age the world is in, the player's splendor, and the age's
//! abilities, taking one through the game's own command
//! (docs/game/provinces/institutions-ages-monuments.md, "Ages").

use eu4_harmony_core_world::domain::ReadDefine;
use super::content::{self, checks};
use super::{action, thousandths, Country, Ctx, GResult, NativeWorld, Session};
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::gui::functions::ADD_MONTHS;
use eu4_harmony_core_native::objects::{Age as NativeAge, AgeAbility};
use eu4_harmony_core_native::points::Point;
use eu4_harmony_remote::ages::{args, Age, AgeAbilityOption, GoldenEra};
use eu4_harmony_remote::choices::{Amount, Choice, Resource};

use eu4_harmony_core_world::domain::mechanics::ages::*;

// Shared dependency points are registered by the world domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

/// The age the world is in.
fn age(m: &Memory, world: NativeWorld) -> GResult<NativeAge> {
    world.age(m)?.ok_or_else(|| checks::not_now("the world is in no age yet"))
}

/// The player's golden era: the day it ends while the player is in one, and
/// whether the player can enact it now, as the button's tooltip says.
fn golden_era(m: &Memory, ctx: &Ctx) -> GResult<GoldenEra> {
    let start = ctx.country.golden_era_start(m)?;
    let mut until = None;
    if start > NO_GOLDEN_ERA {
        let mut end = start.saturating_add(GOLDEN_ERA_YEARS.read(m)?.saturating_mul(YEAR));
        let months = ctx.country.golden_era_months(m)?;
        ADD_MONTHS.call(m, [&mut end as *mut i32 as usize, months as i64 as usize])?;
        if end > ctx.date {
            until = Some(eu4_harmony_remote::Date(end));
        }
    }
    let (may, why) = game_string::written(m, |text| MAY_ENACT_GOLDEN_ERA.call(m, [ctx.country.addr(), text]))?;
    let choice = if may & 0xff != 0 { Choice::can(Vec::new()) } else { Choice::cannot(super::power::plain_lines(&why), Vec::new()) };
    Ok(GoldenEra { until, choice })
}

/// The age the world is in, the player's splendor and its golden era.
pub fn get(Session { m, ctx, .. }: Session) -> GResult<Age> {
    let key = age(m, ctx.world)?.key().key(m)?;
    let golden_era = golden_era(m, &ctx)?;
    Ok(Age { name: content::name(m, &key)?, age: key, splendor: thousandths(ctx.country.splendor(m)?), golden_era })
}

/// Enacts the player's golden era, as the view's button does.
pub fn enact_golden_era(Session { m, ctx, commands, .. }: Session) -> GResult<()> {
    let choice = golden_era(m, &ctx)?.choice;
    action::carry_out(commands, &choice, "enact the golden era", || Ok(golden_era_command(ctx.player)))
}

/// The abilities of the age the world is in, in the database's order.
fn abilities(m: &Memory, world: NativeWorld) -> GResult<Vec<AgeAbility>> {
    let now = age(m, world)?;
    let mut out = Vec::new();
    for ab in all_abilities(m)? {
        if ab.age(m)? == Some(now) {
            out.push(ab);
        }
    }
    Ok(out)
}

/// What the view offers for one ability: nothing once taken.
fn offered(m: &Memory, country: Country, taken: &[AgeAbility], ab: AgeAbility) -> GResult<AgeAbilityOption> {
    let key = ab.key().key(m)?;
    let had = taken.contains(&ab);
    let cost = vec![Amount::new(Resource::Splendor, thousandths(m.i32(m.at(ABILITY_COST))?))];
    let choice = if had {
        Choice::cannot(Vec::new(), Vec::new())
    } else {
        let (can, reasons) = content::checked(m, |reasons| Ok(CAN_TAKE.call(m, [country.addr(), ab.addr(), reasons])?))?;
        if can {
            Choice::can(cost)
        } else {
            Choice::cannot(reasons, cost)
        }
    };
    Ok(AgeAbilityOption { name: content::name(m, &key)?, ability: key, taken: had, choice })
}

/// The age's abilities, as the ages view offers them.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<AgeAbilityOption>> {
    let had = taken(m, ctx.country)?;
    abilities(m, ctx.world)?.into_iter().map(|ab| offered(m, ctx.country, &had, ab)).collect()
}

/// Takes an ability of the age, as the view's button does.
pub fn take_ability(Session { m, ctx, commands, .. }: Session, args::TakeAbility { ability: wanted }: args::TakeAbility) -> GResult<()> {
    let had = taken(m, ctx.country)?;
    let all = all_abilities(m)?;
    let Some(&ab) = all.iter().find(|&&ab| ab.key().key(m).is_ok_and(|k| k == wanted)) else {
        return Err(checks::not_found("age ability", &wanted));
    };
    if had.contains(&ab) {
        return Err(checks::not_now(format!("the player has taken {wanted} already")));
    }
    if !abilities(m, ctx.world)?.contains(&ab) {
        return Err(checks::not_now(format!("{wanted} is not an ability of the age the world is in")));
    }
    let choice = offered(m, ctx.country, &had, ab)?.choice;
    let index = ab.index(m)?;
    action::carry_out(commands, &choice, &format!("take {wanted}"), || Ok(command(ctx.player, index)))
}

crate::catalogue::bind! {
    eu4_harmony_remote::ages: AgeRequest => AgeAnswer;
    Get => get;
    Abilities => list;
    TakeAbility => take_ability;
    EnactGoldenEra => enact_golden_era;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_game::buffers::tur;

    #[test]
    fn the_ability_command_names_the_country_and_the_ability_by_index() {
        assert_eq!(command(tur(), 7), r#"age_ability_command={ country="TUR" which=7 }"#);
        assert_eq!(golden_era_command(tur()), r#"enact_golden_age={ country="TUR" }"#);
    }
}
