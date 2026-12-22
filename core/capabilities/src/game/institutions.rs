//! Institutions: those that have appeared in the world, as the institutions
//! view lists them, and embracing one through the game's own command
//! (docs/game/provinces/institutions-ages-monuments.md, "Institutions").
use super::commands::{write, Block};
use super::content::{self, checks};
use super::provinces::INSTITUTIONS;
use super::{action, thousandths, Country, GResult, NativeWorld, Session, Tag};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Institution, PtrVec};
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_remote::choices::{Amount, Choice, Resource};
use eu4_harmony_remote::institutions::{args, InstitutionOption};

use eu4_harmony_core_world::domain::development::institutions::*;

// Shared dependency points are registered by the development domain.
pub fn points() -> Vec<Point> {
    Vec::new()
}

/// The institutions of the game's database, in the order of their index,
/// with the world's appearances.
fn database(m: &Memory, world: NativeWorld) -> GResult<Vec<(Institution, bool)>> {
    let db = INSTITUTIONS.call(m, [])?;
    if db == 0 {
        return Err("institutions database is null".to_string().into());
    }
    let Some(list) = db.checked_add(Institution::DATABASE_LIST).and_then(PtrVec::<Institution>::from_addr) else {
        return Err("institutions database address overflow".to_string().into());
    };
    let slots = list.slots(m, MOST)?;
    let appeared = world.institutions().read(m, MOST)?;
    slots
        .into_iter()
        .enumerate()
        .map(|(i, slot)| {
            let Some(it) = slot else {
                return Err(format!("null institution in slot {i}").into());
            };
            Ok((it, appeared.get(i).copied().unwrap_or(0) != 0))
        })
        .collect()
}

fn embraced(m: &Memory, country: Country, index: i32) -> GResult<bool> {
    let Ok(idx) = usize::try_from(index) else {
        return Ok(false);
    };
    Ok(country.embraced().get(m, idx, MOST)?.unwrap_or(0) != 0)
}

/// An i32 a function of the game's writes into the place it is given.
fn written(m: &Memory, function: GameFunction<4>, country: Country, it: Institution) -> GResult<i32> {
    let mut out = 0i32;
    function.call(m, [country.addr(), &mut out as *mut i32 as usize, it.addr(), 0])?;
    Ok(out)
}

/// What the view offers for one institution: nothing once embraced.
fn offered(m: &Memory, country: Country, it: Institution) -> GResult<InstitutionOption> {
    let key = it.key().key(m)?;
    let index = it.index(m)?;
    let embraced = embraced(m, country, index)?;
    let share = thousandths(written(m, SHARE, country, it)?) * 100.0;
    let choice = if embraced {
        Choice::cannot(Vec::new(), Vec::new())
    } else {
        let cost = vec![Amount::new(Resource::Ducats, thousandths(written(m, COST, country, it)?))];
        let (can, reasons) = content::checked(m, |reasons| Ok(CAN_EMBRACE.call(m, [country.addr(), it.addr(), reasons, 1])?))?;
        if can {
            Choice::can(cost)
        } else {
            Choice::cannot(reasons, cost)
        }
    };
    Ok(InstitutionOption { name: content::name(m, &key)?, institution: key, embraced, share, choice })
}

/// The institutions that have appeared in the world, as the view lists
/// them.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<InstitutionOption>> {
    database(m, ctx.world)?.into_iter().filter(|&(_, appeared)| appeared).map(|(it, _)| offered(m, ctx.country, it)).collect()
}

/// The embrace command, the country and the institution by their indices,
/// as the view's button sends it.
fn command(player: Tag, index: i32) -> String {
    write("embrace_institution_command", Block::new().word("country", player.index()).word("institutions", index).word("message", "yes"))
}

/// Embraces an institution, as the view's button does.
pub fn embrace(Session { m, ctx, commands, .. }: Session, args::Embrace { institution: wanted }: args::Embrace) -> GResult<()> {
    for (it, appeared) in database(m, ctx.world)? {
        if it.key().key(m)? != wanted {
            continue;
        }
        let index = it.index(m)?;
        if embraced(m, ctx.country, index)? {
            return Err(checks::not_now(format!("the player has embraced {wanted} already")));
        }
        let choice = match appeared {
            true => offered(m, ctx.country, it)?.choice,
            false => {
                let (_, reasons) = content::checked(m, |reasons| Ok(CAN_EMBRACE.call(m, [ctx.country.addr(), it.addr(), reasons, 1])?))?;
                Choice::cannot(reasons, Vec::new())
            }
        };
        return action::carry_out(commands, &choice, &format!("embrace {wanted}"), || Ok(command(ctx.player, index)));
    }
    Err(checks::not_found("institution", &wanted))
}

crate::catalogue::bind! {
    eu4_harmony_remote::institutions: InstitutionRequest => InstitutionAnswer;
    List => list;
    Embrace => embrace;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_game::buffers::tur;

    #[test]
    fn the_embrace_command_names_the_country_and_the_institution_by_index() {
        assert_eq!(command(tur(), 2), format!("embrace_institution_command={{ country={} institutions=2 message=yes }}", tur().index()));
    }
}
