//! Naming a colony, subject, colonial region or heir from a message window.
//! Only the simulation thread resolves the target and builds the command.
use super::{Country, GResult, GameText, Memory, NativeCommand, Point, Tag, World};
use crate::{commands::names, domain::ProvinceId};
use eu4_harmony_core_native::{game_string, objects::Person, points::GameFunction};

pub(in crate::domain) const INTERREGNUM: GameFunction<1> = GameFunction::at(0xa4f1e0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x8d193b, "4c 8b b9 98 12 00 00", "current heir for a name change").uses(&[Country::HEIR]),
        Point::keep(0x8d19f2, "49 8d 57 28", "heir name in the message window").uses(&[Person::GIVEN_NAME]),
        Point::keep(0x8d19ce, "49 83 7f 38 00", "use the interregnum text for an empty heir name").uses(&[Person::GIVEN_NAME + game_string::SIZE]),
        Point::keep(INTERREGNUM, "40 53 48 83 ec 20 48 8b d9 48 8b 01 ff 50 60", "test for an interregnum"),
    ]
}

/// The same name initializes the edit box and decides whether closing it
/// needs a command. A missing heir no longer accepts a change.
pub fn heir_name(m: &Memory, country: Country) -> GResult<Vec<u8>> {
    let Some(heir) = country.heir(m)? else {
        return crate::fail(crate::Status::NotFound, "no current heir");
    };
    let name = heir.given_name().read(m)?;
    if name.is_empty() && INTERREGNUM.call(m, [heir.addr()])? as u8 != 0 {
        return Ok(game_string::localized(m, c"INTERREGNUM".as_ptr() as usize)?);
    }
    Ok(name)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Rename {
    Colony { province: ProvinceId, name: GameText },
    Subject { subject: Tag, name: GameText },
    Region { subject: Tag, name: GameText },
    Heir { name: GameText },
}

impl Rename {
    pub fn valid(&self) -> bool {
        let name = match self {
            Self::Colony { name, .. } | Self::Heir { name } => name,
            Self::Subject { subject, name } | Self::Region { subject, name } => {
                if !subject.valid() {
                    return false;
                }
                name
            }
        };
        !name.is_empty() && !name.as_bytes().contains(&0)
    }

    pub(super) fn build<'m>(&self, m: &'m Memory, ctx: &World, actor: Tag) -> Option<NativeCommand<'m>> {
        if !self.valid() {
            return None;
        }
        match self {
            Self::Colony { province, name } => {
                let p = crate::province_array(m, ctx.world).ok()?.get(province.get() as usize)?;
                // The high byte of the owner tag is the game's validity test.
                if p.owner(m).ok()? != actor || !actor.valid() {
                    return None;
                }
                names::colony(m, p, name.as_bytes()).ok()
            }
            Self::Subject { subject, name } => {
                let country = crate::country(m, ctx, *subject).ok()?;
                names::subject(m, country, *subject, name.as_bytes()).ok()
            }
            Self::Region { subject, name } => {
                crate::country(m, ctx, *subject).ok()?;
                names::region(m, *subject, name.as_bytes()).ok()
            }
            Self::Heir { name } => {
                let current = heir_name(m, crate::country(m, ctx, actor).ok()?).ok()?;
                if current == name.as_bytes() {
                    return None;
                }
                names::heir(m, actor, name.as_bytes()).ok()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_names_and_valid_subjects_reach_construction() {
        let province = ProvinceId::new(183).unwrap();
        let subject = Tag(0x0100_0001_0041_5246);
        for (bytes, valid) in [(b"" as &[u8], false), (b"A\0B", false), (b"New France", true), (b"\xc9mile", true)] {
            let name = GameText::from_bytes(bytes).unwrap();
            assert_eq!(Rename::Colony { province, name: name.clone() }.valid(), valid);
            assert_eq!(Rename::Subject { subject, name: name.clone() }.valid(), valid);
            assert_eq!(Rename::Region { subject, name: name.clone() }.valid(), valid);
            assert!(!Rename::Subject { subject: Tag::default(), name: name.clone() }.valid());
            assert!(!Rename::Region { subject: Tag::default(), name: name.clone() }.valid());
            assert_eq!(Rename::Heir { name }.valid(), valid);
        }
    }
}
