//! Advisors: the player's advisors and the pool the court view offers to
//! hire from, and hiring, firing and promoting them through the game's own
//! commands, as the court view posts them (docs/game/countries/advisors.md).
use super::{action, commands, content, thousandths, Ctx, GResult, Session};

use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Culture, Province, Religion};

use eu4_harmony_remote::advisors::args;
use eu4_harmony_remote::{
    advisors::{Advisor, AdvisorOption, HiredAdvisor},
    choices::{Amount, Choice, Resource},
};

use eu4_harmony_core_world::domain::governance::advisors::*;
pub use eu4_harmony_core_world::domain::governance::advisors_points as points;

/// The refusals the framework words itself for advisors.
pub mod checks {
    use crate::game::{Fail, Status};

    /// The refusal of an advisor the player does not have, or that the court
    /// view does not offer.
    pub fn no_advisor(id: u32, whose: &str) -> Fail {
        Fail::new(Status::NotFound, format!("no advisor {id} {whose}"))
    }
}

/// The key of a culture's or a religion's token, none for none.
fn token_key(m: &Memory, object: usize, token: usize) -> GResult<Option<String>> {
    if object == 0 || m.call(m.vslot(object, Province::VALID)?, &[object])? as u8 == 0 {
        return Ok(None);
    }
    let token = m.u32(object + token)?;
    Ok(Some(commands::type_name(m, token).ok_or_else(|| format!("token {token:#x} has no name"))?))
}

/// The advisor as the court view shows it.
fn read(m: &Memory, ctx: &Ctx, advisor: usize) -> GResult<Advisor> {
    let skill = m.i32(advisor + advisor::SKILL)?;
    let power = power(m, advisor)?;
    let (culture, religion) = (m.ptr(advisor + advisor::CULTURE)?, m.ptr(advisor + advisor::RELIGION)?);
    let mut discount = m.i32(advisor + advisor::DISCOUNT)?;
    let mut salary = 0i32;
    SALARY.call(
        m,
        [&mut salary as *mut i32 as usize, ctx.player.0 as usize, skill as usize, seat(power), culture, religion, &mut discount as *mut i32 as usize, 0],
    )?;
    Ok(Advisor {
        id: m.u32(advisor + advisor::NUMBER)?,
        name: game_string::shown(m, advisor + advisor::NAME)?,
        kind: game_string::key(m, m.ptr(advisor + advisor::TYPE)? + kind::KEY)?,
        power,
        skill: skill.max(0) as u32,
        culture: token_key(m, culture, Culture::TOKEN)?,
        religion: token_key(m, religion, Religion::TOKEN)?,
        salary: thousandths(salary),
    })
}

/// Whether the player may fire the advisor now, and why not.
fn fire_choice(m: &Memory, advisor: usize) -> GResult<Choice> {
    let (can, reasons) = content::checked(m, |reasons| Ok(MAY_FIRE.call(m, [advisor, reasons])?))?;
    Ok(if can { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// Whether the player may promote the advisor now, why not, and its cost.
fn promote_choice(m: &Memory, ctx: &Ctx, advisor: usize) -> GResult<Choice> {
    let cost = vec![Amount::new(Resource::Ducats, thousandths(cost(m, PROMOTE_COST, advisor, ctx.player)?))];
    let (can, reasons) = content::checked(m, |reasons| Ok(MAY_PROMOTE.call(m, [advisor, ctx.player.0 as usize, reasons])?))?;
    Ok(if can { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// Whether the player may hire the advisor now, why not, and its cost, as
/// the court view's hire button decides (`0xecc8a3`): a treasury above the
/// cost, and an advisor of its power that may be fired, if there is one.
fn hire_choice(m: &Memory, ctx: &Ctx, advisor: usize) -> GResult<Choice> {
    let price = cost(m, HIRE_COST, advisor, ctx.player)?;
    let cost = vec![Amount::new(Resource::Ducats, thousandths(price))];
    let mut reasons = Vec::new();
    let treasury = ctx.country.treasury(m)?;
    if price >= treasury {
        reasons.push(format!("the treasury is {} ducats, and hiring this advisor costs {}", thousandths(treasury), thousandths(price)));
    }
    let current = m.ptr(ctx.country.addr() + SEATS + seat(power(m, advisor)?) * 8)?;
    if real(m, current)? {
        let fire = fire_choice(m, current)?;
        if !fire.can && fire.reasons.is_empty() {
            reasons.push("the advisor in its seat cannot be fired now".to_string());
        }
        reasons.extend(fire.reasons);
    }
    Ok(if reasons.is_empty() { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// The player's advisors.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<HiredAdvisor>> {
    seated(m, &ctx)?
        .into_iter()
        .map(|a| Ok(HiredAdvisor { advisor: read(m, &ctx, a)?, fire: fire_choice(m, a)?, promote: promote_choice(m, &ctx, a)? }))
        .collect()
}

/// The advisors the court view offers to hire.
pub fn options(Session { m, ctx, .. }: Session) -> GResult<Vec<AdvisorOption>> {
    pool(m, &ctx)?.into_iter().map(|a| Ok(AdvisorOption { advisor: read(m, &ctx, a)?, choice: hire_choice(m, &ctx, a)? })).collect()
}

/// The advisor among `advisors` with the number `id`.
fn find(m: &Memory, advisors: Vec<usize>, id: u32, whose: &str) -> GResult<usize> {
    for advisor in advisors {
        if m.u32(advisor + advisor::NUMBER)? == id && m.u32(advisor + advisor::ID)? == advisor::ID_TYPE {
            return Ok(advisor);
        }
    }
    Err(checks::no_advisor(id, whose))
}

/// Hires an advisor the court view offers.
pub fn hire(Session { m, ctx, commands, .. }: Session, args::Hire { advisor: id }: args::Hire) -> GResult<()> {
    let advisor = find(m, pool(m, &ctx)?, id, "offered to the player")?;
    let choice = hire_choice(m, &ctx, advisor)?;
    action::carry_out(commands, &choice, "hire this advisor", || Ok(change_text(ctx.player, power(m, advisor)?, Some(id))))
}

/// Fires one of the player's advisors.
pub fn fire(Session { m, ctx, commands, .. }: Session, args::Fire { advisor: id }: args::Fire) -> GResult<()> {
    let advisor = find(m, seated(m, &ctx)?, id, "of the player's")?;
    let choice = fire_choice(m, advisor)?;
    action::carry_out(commands, &choice, "fire this advisor", || Ok(change_text(ctx.player, power(m, advisor)?, None)))
}

/// Promotes one of the player's advisors.
pub fn promote(Session { m, ctx, commands, .. }: Session, args::Promote { advisor: id }: args::Promote) -> GResult<()> {
    let advisor = find(m, seated(m, &ctx)?, id, "of the player's")?;
    let choice = promote_choice(m, &ctx, advisor)?;
    action::carry_out(commands, &choice, "promote this advisor", || Ok(promote_text(ctx.player, id)))
}

crate::catalogue::bind! {
    eu4_harmony_remote::advisors: AdvisorRequest => AdvisorAnswer;
    List => list;
    Options => options;
    Hire => hire;
    Fire => fire;
    Promote => promote;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Tag;
    use eu4_harmony_remote::choices::PowerKind;

    fn mam() -> Tag {
        Tag(u64::from_le_bytes(*b"MAM\0\0\0\0\0"))
    }

    #[test]
    fn hiring_and_firing_name_the_seat_and_the_advisor() {
        assert_eq!(change_text(mam(), PowerKind::Dip, Some(3550)), r#"change_advisor={ country="MAM" index=1 advisor={ id=3550 type=51 } }"#);
        assert_eq!(change_text(mam(), PowerKind::Mil, None), r#"change_advisor={ country="MAM" index=2 }"#);
    }

    #[test]
    fn promoting_carries_the_country_and_the_advisor_as_members() {
        assert_eq!(promote_text(mam(), 3549), r#"promote_advisor={ members={ dummy="MAM" dummy={ id=3549 type=51 } } }"#);
    }
}
