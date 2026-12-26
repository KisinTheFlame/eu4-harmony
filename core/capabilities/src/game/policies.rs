//! Policies: those the policies view offers, enabling and disabling them,
//! through the game's own commands (docs/game/countries/government.md,
//! "Policies").
#[cfg(test)]
use eu4_harmony_core_world::Tag;
use super::content::checks;
use super::{action, conditions, content, Country, GResult, Session};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_remote::policies::args;
use eu4_harmony_remote::{choices::Choice, policies::Policy};

use eu4_harmony_core_world::domain::internal::policies::*;
pub use eu4_harmony_core_world::domain::internal::policies_points as points;

fn category(category: u32) -> &'static str {
    match category {
        1 => "dip",
        2 => "mil",
        _ => "adm",
    }
}

/// Whether the player can enable `policy`, and why not, as the game's check
/// writes it.
fn choice(m: &Memory, country: Country, policy: usize) -> GResult<Choice> {
    let (can, reasons) = content::checked(m, |reasons| Ok(CHECK.call(m, [country.addr() + Country::ACTIVE_POLICIES, policy, reasons])?))?;
    Ok(if can { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// The policies the policies view offers the player.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<Policy>> {
    let active = active(m, ctx.country)?;
    let mut listed = Vec::new();
    for policy in containers::pointers(m, database(m)? + POLICIES, containers::MOST)? {
        let enabled = active.contains(&policy);
        if !enabled && !conditions::holds(m, policy + POTENTIAL, ctx.player, 0)? {
            continue;
        }
        let key = game_string::key(m, policy + KEY)?;
        listed.push(Policy {
            name: content::name(m, &key)?,
            policy: key,
            category: category(m.u32(policy + CATEGORY)?).to_string(),
            enabled,
            choice: choice(m, ctx.country, policy)?,
        });
    }
    Ok(listed)
}

fn find(m: &Memory, key: &str) -> GResult<usize> {
    for policy in containers::pointers(m, database(m)? + POLICIES, containers::MOST)? {
        if game_string::key(m, policy + KEY)? == key {
            return Ok(policy);
        }
    }
    Err(checks::not_found("policy", key))
}


/// Enables a policy for the player.
pub fn enable(Session { m, ctx, commands, .. }: Session, args::Enable { policy: key }: args::Enable) -> GResult<()> {
    let policy = find(m, &key)?;
    let choice = choice(m, ctx.country, policy)?;
    if !choice.can {
        return Err(action::not_allowed("enable this policy", &choice.reasons));
    }
    action::post(commands, &written("enable_unlockable", ctx.player, &key), "enable this policy")
}

/// Disables a policy the player has enabled.
pub fn disable(Session { m, ctx, commands, .. }: Session, args::Disable { policy: key }: args::Disable) -> GResult<()> {
    let policy = find(m, &key)?;
    if !active(m, ctx.country)?.contains(&policy) {
        return Err(checks::not_now(format!("the player has not enabled the policy {key}")));
    }
    action::post(commands, &written("disable_unlockable", ctx.player, &key), "disable this policy")
}

crate::catalogue::bind! {
    eu4_harmony_remote::policies: PolicyRequest => PolicyAnswer;
    List => list;
    Enable => enable;
    Disable => disable;
}

#[cfg(test)]
mod tests {
    use crate::game::As;
    #[test]
    fn the_commands_name_the_policy_and_the_country() {
        let fra = super::Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        assert_eq!(super::written("enable_unlockable", fra, "the_spy_discovery_act"), r#"enable_unlockable={ policy="the_spy_discovery_act" country="FRA" }"#);
    }

    use super::*;
    use crate::game::{
        buffers::{self, Image, Object},
        commands::record,
        Caller, Fail, Status,
    };

    /// France, of the policies `spy_act` and `land_act`, with the first
    /// enabled; the policies' database a global of the game's.
    fn disabling(key: &str) -> GResult<()> {
        let image = Image::new();
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let (spy, land) = (Object::new(KEY + 0x20).string(KEY, "spy_act"), Object::new(KEY + 0x20).string(KEY, "land_act"));
        let database = Object::new(POLICIES + 0x10).vector(POLICIES, &[spy.at() as u64, land.at() as u64]);
        image.u64(DATABASE, database.at() as u64);
        let enabled = Object::new(Country::POLICY_DEFINITION + 8).u64(Country::POLICY_DEFINITION, spy.at() as u64);
        let country = Object::country(fra, Country::ACTIVE_POLICIES + Country::POLICY_LISTS + 3 * Country::POLICY_STRIDE)
            .vector(Country::ACTIVE_POLICIES + Country::POLICY_LISTS, &[enabled.at() as u64])
            .i32(Country::ACTIVE_POLICIES + Country::POLICY_LISTS - containers::ARRAY_DATA + containers::ARRAY_COUNT, 1);
        let countries = Object::countries(&[&country]);
        let result = disable(buffers::session(image.memory(), 0, fra, country.at(), countries.at(), Caller::Remote(As::Player)), args::Disable { policy: key.into() });
        drop((spy, land, database, enabled, country, countries, image));
        result
    }

    #[test]
    fn a_policy_is_disabled_only_when_enabled() {
        disabling("spy_act").unwrap();
        assert_eq!(record::posted(), [r#"disable_unlockable={ policy="spy_act" country="FRA" }"#]);
        let Err(Fail { status, message }) = disabling("land_act") else { panic!("a policy not enabled was disabled") };
        assert_eq!((status, message.as_str()), (Status::Rejected, "the player has not enabled the policy land_act"));
        let Err(Fail { status, .. }) = disabling("war_act") else { panic!("an unknown policy was disabled") };
        assert_eq!(status, Status::NotFound);
        assert!(record::posted().is_empty());
    }
}
