//! Estates: the player's estates, their privileges, the estates view's
//! interactions over crown land and the agenda an estate pursues, granting
//! and revoking privileges and the interactions, through the game's own
//! commands (docs/game/countries/government.md, "Estates").
use super::content::checks;
use super::{action, conditions, content, thousandths, Country, GResult, Session, Tag};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::EstateEntry;

use eu4_harmony_remote::estates::args;
use eu4_harmony_remote::{
    choices::Choice,
    estates::{AgendaInProgress, Estate, EstateAgenda, EstateInteraction, Privilege},
};

use eu4_harmony_core_world::domain::governance::estates::*;
pub use eu4_harmony_core_world::domain::governance::estates_points as points;

/// Whether the player can grant `privilege`, or revoke it when `granted`,
/// and why not, as the game's checks write it.
fn choice(m: &Memory, player: Tag, entry: EstateEntry, privilege: usize, granted: bool) -> GResult<Choice> {
    let tag = player.0;
    let (can, reasons) = content::checked(m, |reasons| match granted {
        false => Ok(CAN_GRANT.call(m, [entry.addr(), &tag as *const u64 as usize, privilege, reasons])?),
        true => Ok(CAN_REVOKE.call(m, [entry.addr(), tag as usize, privilege, 0, reasons])?),
    })?;
    Ok(if can { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// The player's estates as the estates view shows them.
pub fn list(Session { m, ctx, .. }: Session) -> GResult<Vec<Estate>> {
    let mut listed = Vec::new();
    for entry in entries(m, ctx.country)? {
        let estate = entry.estate(m)?;
        let key = game_string::key(m, estate + ESTATE_KEY)?;
        let granted = entry.granted().ptr_values(m, MOST)?;
        let mut privileges = Vec::new();
        for privilege in containers::array(m, estate + ESTATE_PRIVILEGES, containers::MOST)? {
            let has = granted.contains(&privilege);
            if !has && !conditions::holds(m, privilege + IS_VALID, ctx.player, 0)? {
                continue;
            }
            let name = game_string::key(m, privilege + PRIVILEGE_KEY)?;
            let shown = content::name_given(m, &name, &[("ESTATE_NAME", &key)])?;
            privileges.push(Privilege { name: shown, privilege: name, granted: has, choice: choice(m, ctx.player, entry, privilege, has)? });
        }
        listed.push(Estate {
            name: content::name(m, &key)?,
            estate: key,
            loyalty: thousandths(entry.loyalty(m)?),
            influence: thousandths(influence(m, ctx.country, entry)?),
            land_share: thousandths(entry.land(m)?),
            privileges,
        });
    }
    Ok(listed)
}

fn interaction_choice(m: &Memory, country: Country, interaction: usize) -> GResult<Choice> {
    let (can, reasons) = content::checked(m, |reasons| Ok(CAN_INTERACT.call(m, [country.addr(), interaction, reasons])?))?;
    Ok(if can { Choice::can(Vec::new()) } else { Choice::cannot(reasons, Vec::new()) })
}

/// The estates view's interactions over crown land.
pub fn interactions_list(Session { m, ctx, .. }: Session) -> GResult<Vec<EstateInteraction>> {
    interactions(m)?
        .into_iter()
        .map(|at| {
            let key = game_string::key(m, at + INTERACTION_KEY)?;
            Ok(EstateInteraction { name: content::name(m, &key)?, interaction: key, choice: interaction_choice(m, ctx.country, at)? })
        })
        .collect()
}

/// The player's estate `estate` and its privilege `privilege`: the entry, the
/// privilege, and whether it is granted.
fn find(m: &Memory, country: Country, estate: &str, privilege: &str) -> GResult<(EstateEntry, usize, usize, bool)> {
    for entry in entries(m, country)? {
        let at = entry.estate(m)?;
        if game_string::key(m, at + ESTATE_KEY)? != estate {
            continue;
        }
        for p in containers::array(m, at + ESTATE_PRIVILEGES, containers::MOST)? {
            if game_string::key(m, p + PRIVILEGE_KEY)? == privilege {
                let has = entry.granted().ptr_values(m, MOST)?.contains(&p);
                return Ok((entry, at, p, has));
            }
        }
        return Err(checks::not_found("privilege", privilege));
    }
    Err(checks::not_found("estate", estate))
}

/// The agenda an estate of the player's pursues, as the estates view shows
/// it: whether its requirements hold, in the agenda's own scope.
pub fn agenda(Session { m, ctx, .. }: Session) -> GResult<AgendaInProgress> {
    let active = m.ptr(ctx.country.addr() + ACTIVE_AGENDA)?;
    if active == 0 {
        return Ok(AgendaInProgress { agenda: None });
    }
    let definition = m.ptr(active + ACTIVE_DEFINITION)?;
    let estate = m.ptr(active + ACTIVE_ESTATE)?;
    if definition == 0 || estate == 0 {
        return Err("an agenda in progress with no agenda or estate".to_string().into());
    }
    let key = game_string::key(m, definition + AGENDA_KEY)?;
    let (met, unmet) = conditions::Scope::copy(m, active + ACTIVE_SCOPE)?.check(definition + AGENDA_REQUIREMENTS)?;
    Ok(AgendaInProgress {
        agenda: Some(EstateAgenda {
            estate: game_string::key(m, estate + ESTATE_KEY)?,
            name: content::name(m, &key)?,
            agenda: key,
            expires: eu4_harmony_remote::Date(m.i32(active + ACTIVE_EXPIRES)?),
            met,
            unmet,
        }),
    })
}

/// Grants an estate of the player's a privilege.
pub fn grant_privilege(Session { m, ctx, commands, .. }: Session, args::GrantPrivilege { estate, privilege }: args::GrantPrivilege) -> GResult<()> {
    let (entry, at, p, has) = find(m, ctx.country, &estate, &privilege)?;
    if has {
        return Err(checks::not_now(format!("{estate} has the privilege {privilege} already")));
    }
    let choice = choice(m, ctx.player, entry, p, false)?;
    if !choice.can {
        return Err(action::not_allowed("grant this privilege", &choice.reasons));
    }
    action::post(commands, &written("grant_privilege", ctx.player, estate_index(m, at)?, privilege_index(m, p)?), "grant this privilege")
}

/// Revokes a privilege the player granted an estate.
pub fn revoke_privilege(Session { m, ctx, commands, .. }: Session, args::RevokePrivilege { estate, privilege }: args::RevokePrivilege) -> GResult<()> {
    let (entry, at, p, has) = find(m, ctx.country, &estate, &privilege)?;
    if !has {
        return Err(checks::not_now(format!("{estate} does not have the privilege {privilege}")));
    }
    let choice = choice(m, ctx.player, entry, p, true)?;
    if !choice.can {
        return Err(action::not_allowed("revoke this privilege", &choice.reasons));
    }
    action::post(commands, &written("revoke_privilege", ctx.player, estate_index(m, at)?, privilege_index(m, p)?), "revoke this privilege")
}

/// Uses one of the estates view's interactions over crown land.
pub fn interact(Session { m, ctx, commands, .. }: Session, args::Interact { interaction: key }: args::Interact) -> GResult<()> {
    for (index, at) in interactions(m)?.into_iter().enumerate() {
        if game_string::key(m, at + INTERACTION_KEY)? != key {
            continue;
        }
        let choice = interaction_choice(m, ctx.country, at)?;
        if !choice.can {
            return Err(action::not_allowed("use this interaction", &choice.reasons));
        }
        return action::post(commands, &written_interaction(ctx.player, index), "use this interaction");
    }
    Err(checks::not_found("crown land interaction", &key))
}

crate::catalogue::bind! {
    eu4_harmony_remote::estates: EstateRequest => EstateAnswer;
    List => list;
    Interactions => interactions_list;
    GrantPrivilege => grant_privilege;
    RevokePrivilege => revoke_privilege;
    Interact => interact;
    Agenda => agenda;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::As;

    #[test]
    fn the_commands_name_the_estate_and_privilege_by_their_indices() {
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        assert_eq!(written("grant_privilege", fra, 3, 45), r#"grant_privilege={ members={ dummy="FRA" dummy=3 dummy=45 } }"#);
        assert_eq!(written_interaction(fra, 2), r#"crown_land_interaction={ members={ dummy="FRA" dummy=2 } }"#);
    }

    use crate::game::{
        buffers::{self, Image, Object},
        commands::record,
        Caller, Fail, Status,
    };

    /// France with the nobles, whose privileges are `nobles_land` and
    /// `nobles_army`, the first granted when `granted`; and the session of
    /// it whose commands are recorded.
    struct France {
        _image: Image,
        _objects: Vec<Object>,
        session: Session,
    }

    fn france(granted: bool) -> France {
        let image = Image::new();
        let fra = Tag(u64::from_le_bytes(*b"FRA\0\0\0\0\0"));
        let (land, army) =
            (Object::new(PRIVILEGE_KEY + 0x20).string(PRIVILEGE_KEY, "nobles_land"), Object::new(PRIVILEGE_KEY + 0x20).string(PRIVILEGE_KEY, "nobles_army"));
        let privileges = [land.at() as u64, army.at() as u64];
        let nobles = Object::new(ESTATE_PRIVILEGES + 0x18)
            .string(ESTATE_KEY, "estate_nobles")
            .vector(ESTATE_PRIVILEGES + containers::ARRAY_DATA, &privileges)
            .i32(ESTATE_PRIVILEGES + containers::ARRAY_COUNT, 2);
        let held = Object::map(if granted { &privileges[..1] } else { &[] });
        let entry = Object::new(EstateEntry::SIZE).points_to(EstateEntry::ESTATE, nobles).points_to(EstateEntry::GRANTED, held);
        let begin = entry.at() as u64;
        let country = Object::country(fra, Country::ESTATES + 0x10).points_to(Country::ESTATES, entry).u64(Country::ESTATES + 8, begin + EstateEntry::SIZE as u64);
        let countries = Object::countries(&[&country]);
        let session = buffers::session(image.memory(), 0, fra, country.at(), countries.at(), Caller::Remote(As::Player));
        France { _image: image, _objects: vec![country, countries, land, army], session }
    }

    fn refused(result: GResult<()>) -> (Status, String) {
        let Err(Fail { status, message }) = result else { panic!("the action was carried out") };
        (status, message)
    }

    #[test]
    fn a_privilege_is_found_by_its_estate_and_its_key_or_refused() {
        let grant = |estate: &str, privilege: &str, granted| {
            refused(grant_privilege(france(granted).session, args::GrantPrivilege { estate: estate.into(), privilege: privilege.into() }))
        };
        let revoke = |estate: &str, privilege: &str, granted| {
            refused(revoke_privilege(france(granted).session, args::RevokePrivilege { estate: estate.into(), privilege: privilege.into() }))
        };
        assert_eq!(grant("estate_church", "nobles_land", false), (Status::NotFound, "no estate \"estate_church\" for the player".into()));
        assert_eq!(grant("estate_nobles", "church_land", false), (Status::NotFound, "no privilege \"church_land\" for the player".into()));
        assert_eq!(grant("estate_nobles", "nobles_land", true), (Status::Rejected, "estate_nobles has the privilege nobles_land already".into()));
        assert_eq!(revoke("estate_nobles", "nobles_army", true), (Status::Rejected, "estate_nobles does not have the privilege nobles_army".into()));
        assert_eq!(revoke("estate_nobles", "nobles_land", false), (Status::Rejected, "estate_nobles does not have the privilege nobles_land".into()));
        assert!(record::posted().is_empty());
    }
}
