//! Islamic piety's two actions, enforcing faithful adherence and calling on
//! religious followers, as the religion view's buttons post them, with the
//! view's own lines (docs/game/provinces/religion.md, "Piety").
use super::super::{action, content, Country, Ctx, GResult, Session};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::GameFunction;
use eu4_harmony_remote::choices::{Amount, Choice, Resource};
use eu4_harmony_remote::religion::ReligionOption;

use eu4_harmony_core_world::domain::internal::piety::*;
pub use eu4_harmony_core_world::domain::internal::piety_points as points;



/// Whether the player may take the action `check` asks about now, with
/// the view's lines when it may not, and how far it moves piety.
fn choice(m: &Memory, country: Country, check: GameFunction<2>) -> GResult<Choice> {
    let (may, reasons) = content::checked(m, |text| Ok(check.call(m, [country.addr(), text])?))?;
    let cost = vec![Amount::new(Resource::Piety, f64::from(m.i32(m.at(PIETY_COST))?) / 10.0)];
    Ok(if may { Choice::can(cost) } else { Choice::cannot(reasons, cost) })
}

/// The two actions, while the player's religion uses piety.
pub fn options(m: &Memory, ctx: &Ctx) -> GResult<Vec<ReligionOption>> {
    if !uses_piety(m, ctx.country)? {
        return Ok(Vec::new());
    }
    let entry = |action: &str, name: &str, check| -> GResult<ReligionOption> {
        Ok(ReligionOption {
            action: action.into(),
            key: action.into(),
            name: content::name(m, name)?,
            current: false,
            province: None,
            choice: choice(m, ctx.country, check)?,
        })
    };
    Ok(vec![entry("enforce_faithful_adherence", "positive_piety", MAY_ENFORCE)?, entry("call_on_religious_followers", "negative_piety", MAY_CALL)?])
}


fn take(Session { m, ctx, commands, .. }: Session, command: &str, check: GameFunction<2>, doing: &str) -> GResult<()> {
    if !uses_piety(m, ctx.country)? {
        return Err(super::checks::not_of_religion("piety"));
    }
    action::carry_out(commands, &choice(m, ctx.country, check)?, doing, || Ok(text(command, ctx.player)))
}

/// Enforces faithful adherence: Legalism's action, `use_high_piety`.
pub fn enforce(session: Session, _: eu4_harmony_remote::religion::args::EnforceFaithfulAdherence) -> GResult<()> {
    take(session, "use_high_piety", MAY_ENFORCE, "enforce faithful adherence")
}

/// Calls on religious followers: Mysticism's action, `use_low_piety`.
pub fn call(session: Session, _: eu4_harmony_remote::religion::args::CallOnReligiousFollowers) -> GResult<()> {
    take(session, "use_low_piety", MAY_CALL, "call on religious followers")
}

#[cfg(test)]
mod tests {
    use eu4_harmony_core_world::Tag;
    use super::*;

    #[test]
    fn the_commands_name_the_country_as_their_members() {
        let mut bytes = [0u8; 8];
        bytes[..3].copy_from_slice(b"TUR");
        let tur = Tag(u64::from_le_bytes(bytes));
        assert_eq!(text("use_high_piety", tur), r#"use_high_piety={ members={ dummy="TUR" } }"#);
        assert_eq!(text("use_low_piety", tur), r#"use_low_piety={ members={ dummy="TUR" } }"#);
    }
}
