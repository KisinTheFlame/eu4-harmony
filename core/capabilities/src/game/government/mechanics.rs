//! Government mechanics: the powers and interactions a government's reforms
//! give it, as the government view shows them, and using an interaction
//! through the game's own command (docs/game/countries/government.md,
//! "Government mechanics"). Part of the government group.
use super::super::content::checks;
use super::super::{action, conditions, content, modifiers, thousandths, Country, Ctx, GResult, Session, Tag};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::ModifierSet;
use eu4_harmony_core_native::points::GameFunction;
use eu4_harmony_remote::government::args;
use eu4_harmony_remote::{
    choices::{Amount, Choice, Resource},
    countries::ModifierValue,
    government::{Mechanic, MechanicInteraction, MechanicPower},
    Date,
};

use eu4_harmony_core_world::domain::governance::mechanics::*;
pub use eu4_harmony_core_world::domain::governance::mechanics_points as points;

/// The game's array of [`entry::STRIDE`]-byte entries at `array`.
fn entries(m: &Memory, array: usize) -> GResult<Vec<usize>> {
    let data = m.ptr(array + containers::ARRAY_DATA)?;
    let count = containers::bounded(m.i32(array + containers::ARRAY_COUNT)?, MOST)?;
    Ok((0..count).map(|i| data + i * entry::STRIDE).collect())
}

/// How much of its modifiers a scaled modifier gives at `value`, in
/// thousandths, as the game works it out (`0x7b9b50`): a range modifier all
/// within its span and none outside; a scaled one in proportion within its
/// span, none below it and above it all or none as it extends beyond it; a
/// reverse scaled one the rest of that, all below its span or none.
fn factor(value: i32, start: i32, end: i32, extend: bool, range: bool, reverse: bool) -> i64 {
    if range && !reverse {
        return if (start..=end).contains(&value) { 1000 } else { 0 };
    }
    let share = if end == start {
        if value == end {
            1000
        } else {
            0
        }
    } else {
        (value as i64 - start as i64) * 1000 / (end as i64 - start as i64)
    };
    if reverse {
        let share = if share > 1000 {
            1000
        } else if share < 0 {
            if extend {
                0
            } else {
                1000
            }
        } else {
            share
        };
        1000 - share
    } else if share < 0 {
        0
    } else if share > 1000 {
        if extend {
            1000
        } else {
            0
        }
    } else {
        share
    }
}

/// What a power adds to the country's modifiers now, each modifier once, in
/// the order the power's script first names it.
fn effects(m: &Memory, player: Tag, definition: usize, value: i32) -> GResult<Vec<ModifierValue>> {
    let mut sums: Vec<(i32, i64)> = Vec::new();
    for (list, reverse) in [(power::SCALED, false), (power::REVERSE, true)] {
        for at in entries(m, definition + list)? {
            if !conditions::holds(m, at, player, 0)? {
                continue;
            }
            let share =
                factor(value, m.i32(at + entry::START)?, m.i32(at + entry::END)?, m.u8(at + entry::EXTEND)? != 0, m.u8(at + entry::RANGE)? != 0, reverse);
            let Some(set) = ModifierSet::from_addr(at + entry::MODIFIERS) else {
                continue;
            };
            let pairs = set.pairs(m)?;
            for i in 0..containers::bounded(set.count(m)?, MOST)? {
                let (modifier, amount) = (m.i32(pairs + i * 8)?, m.i32(pairs + i * 8 + 4)?);
                if modifier == ModifierSet::NONE {
                    continue;
                }
                let added = amount as i64 * share / 1000;
                match sums.iter_mut().find(|(k, _)| *k == modifier) {
                    Some((_, sum)) => *sum += added,
                    None => sums.push((modifier, added)),
                }
            }
        }
    }
    sums.into_iter()
        .filter(|(_, sum)| *sum != 0)
        .map(|(modifier, sum)| Ok(ModifierValue { modifier: modifiers::key(m, modifier)?, value: thousandths(sum as i32) }))
        .collect()
}

/// A name the government view gives, written by `name`.
fn named(m: &Memory, name: GameFunction<3>, object: usize, country: Country) -> GResult<String> {
    let (_, text) = game_string::written(m, |out| name.call(m, [object, out, country.addr()]))?;
    Ok(eu4_harmony_core_native::game_text::plain(&text))
}

/// The day the interaction's cooldown ends, while one runs.
fn ready_on(m: &Memory, country: Country, today: i32, interaction: usize) -> GResult<Option<Date>> {
    let token = match m.u32(interaction + self::interaction::COOLDOWN)? {
        0 => m.u32(interaction + self::interaction::TOKEN)?,
        token => token,
    };
    for pair in containers::entries(m, country.addr() + COOLDOWNS, 8, containers::MOST)? {
        let date = m.i32(pair + 4)?;
        if m.u32(pair)? == token && date > today {
            return Ok(Some(Date(date)));
        }
    }
    Ok(None)
}

/// The key of the power the definition `definition` has with the token
/// `token`.
fn power_key(m: &Memory, definition: usize, token: u32) -> GResult<Option<String>> {
    for power in containers::array(m, definition + self::definition::POWERS, MOST)? {
        if m.u32(power + self::power::TOKEN)? == token {
            return Ok(Some(game_string::key(m, power + self::power::KEY)?));
        }
    }
    Ok(None)
}

/// An interaction the mechanic offers, with whether the player may use it.
fn offered(m: &Memory, ctx: &Ctx, state: usize, definition: usize, at: usize) -> GResult<MechanicInteraction> {
    let (can, reasons) = content::checked(m, |reasons| Ok(MAY_USE.call(m, [at, state, reasons])?))?;
    let token = m.u32(at + interaction::COST_POWER)?;
    let cost_power = if token == 0 { None } else { power_key(m, definition, token)? };
    let cost = if token == 0 { Vec::new() } else { vec![Amount::new(Resource::MechanicPower, thousandths(m.i32(at + interaction::COST)?))] };
    Ok(MechanicInteraction {
        interaction: game_string::key(m, at + interaction::KEY)?,
        name: named(m, INTERACTION_NAME, at, ctx.country)?,
        choice: if can { Choice::can(cost) } else { Choice::cannot(reasons, cost) },
        cost_power,
        ready_on: ready_on(m, ctx.country, ctx.date, at)?,
    })
}

/// The player's government mechanics, as the government view shows them.
pub fn mechanics(Session { m, ctx, .. }: Session) -> GResult<Vec<Mechanic>> {
    let mut listed = Vec::new();
    for state in states(m, ctx.country)? {
        let definition = m.ptr(state + state::DEFINITION)?;
        let key = game_string::key(m, definition + self::definition::KEY)?;
        let mut powers = Vec::new();
        for power in containers::array(m, definition + self::definition::POWERS, MOST)? {
            let entry = POWER.call(m, [state, m.u32(power + self::power::TOKEN)? as usize])?;
            let value = if entry == 0 { 0 } else { m.i32(entry + VALUE)? };
            powers.push(MechanicPower {
                power: game_string::key(m, power + self::power::KEY)?,
                name: named(m, POWER_NAME, power, ctx.country)?,
                value: thousandths(value),
                min: thousandths(m.i32(power + self::power::MIN)?),
                max: thousandths(m.i32(power + self::power::MAX)?),
                effects: effects(m, ctx.player, power, value)?,
            });
        }
        let interactions = interactions(m, ctx.player, definition)?.into_iter().map(|at| offered(m, &ctx, state, definition, at)).collect::<GResult<_>>()?;
        // The government view names a mechanic by `ability_` and its key
        // (`0x7a4a29`).
        listed.push(Mechanic { name: content::name(m, &format!("ability_{key}"))?, mechanic: key, powers, interactions });
    }
    Ok(listed)
}

/// Uses an interaction of one of the player's government mechanics.
pub fn interact(Session { m, ctx, commands, .. }: Session, args::Interact { mechanic, interaction: wanted }: args::Interact) -> GResult<()> {
    let mut found = None;
    for state in states(m, ctx.country)? {
        let definition = m.ptr(state + state::DEFINITION)?;
        if game_string::key(m, definition + self::definition::KEY)? == mechanic {
            found = Some((state, definition));
        }
    }
    let Some((state, definition)) = found else {
        return Err(checks::not_found("government mechanic", &mechanic));
    };
    for at in interactions(m, ctx.player, definition)? {
        if game_string::key(m, at + interaction::KEY)? != wanted {
            continue;
        }
        let choice = offered(m, &ctx, state, definition, at)?.choice;
        let doing = format!("use the interaction {wanted}");
        return action::carry_out(commands, &choice, &doing, || Ok(written(ctx.player, &mechanic, &wanted)));
    }
    Err(checks::not_found("mechanic interaction", &wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mam() -> Tag {
        Tag(u64::from_le_bytes(*b"MAM\0\0\0\0\0"))
    }

    #[test]
    fn the_interaction_command_names_the_mechanic_and_the_interaction_by_key() {
        assert_eq!(
            written(mam(), "mamluk_mechanic", "recruit_from_culture_lands"),
            r#"government_interaction_command={ country="MAM" parent=mamluk_mechanic index=recruit_from_culture_lands }"#
        );
    }

    #[test]
    fn a_scaled_modifier_grows_with_the_power_within_its_span() {
        // OMA's arabic trade influence at 1.4 of 100: 1.4% of its modifiers.
        assert_eq!(factor(1400, 0, 100_000, true, false, false), 14);
        assert_eq!(factor(-5, 0, 100_000, true, false, false), 0);
        assert_eq!(factor(150_000, 0, 100_000, true, false, false), 1000);
        assert_eq!(factor(150_000, 0, 100_000, false, false, false), 0);
        assert_eq!(factor(7, 7, 7, true, false, false), 1000);
        assert_eq!(factor(6, 7, 7, true, false, false), 0);
    }

    #[test]
    fn a_range_modifier_applies_whole_within_its_span_alone() {
        assert_eq!(factor(50_000, 0, 100_000, true, true, false), 1000);
        assert_eq!(factor(100_001, 0, 100_000, true, true, false), 0);
        assert_eq!(factor(-1, 0, 100_000, true, true, false), 0);
    }

    #[test]
    fn a_reverse_scaled_modifier_gives_the_rest() {
        // Persia's asha vahishta below 0: the reverse modifier from -100 to 0.
        assert_eq!(factor(-100_000, -100_000, 0, true, false, true), 1000);
        assert_eq!(factor(-50_000, -100_000, 0, true, false, true), 500);
        assert_eq!(factor(10_000, -100_000, 0, true, false, true), 0);
        assert_eq!(factor(-200_000, -100_000, 0, true, false, true), 1000);
        assert_eq!(factor(-200_000, -100_000, 0, false, false, true), 0);
    }
}
