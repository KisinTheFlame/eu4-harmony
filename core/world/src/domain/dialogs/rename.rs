use super::*;
use crate::{
    commands::{self, Block},
    domain::ProvinceId,
};
use eu4_harmony_core_native::game_text;

const PROVINCE_NAME: u32 = 0x27b5;
const CAPITAL_NAME: u32 = 0x2d20;
const CITY: usize = 0x390;
const RENAME_SUBUNIT: u32 = 0x29e2;
const RENAME_UNIT: u32 = 0x29e1;
const UNIT_FIELD: u32 = 0x28a6;
const UNIT_NAME: usize = 0x148;
const SUBUNIT_FIELD: u32 = 0x29d5;
const NAME_FIELD: u32 = 0x1b;
const PROVINCE_FIELD: u32 = 0x2870;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1464fcd, "c7 47 44 e1 29 00 00", "rename army or fleet command type").uses(&[RENAME_UNIT as usize]),
        Point::keep(0xd68cb4, "ba a6 28 00 00", "army or fleet identity field").uses(&[UNIT_FIELD as usize]),
        Point::keep(0xd46e00, "48 8d 81 48 01 00 00 c3", "army and fleet name").uses(&[UNIT_NAME]),
        Point::keep(0x144c865, "c7 46 44 e2 29 00 00", "rename regiment or ship command type").uses(&[RENAME_SUBUNIT as usize]),
        Point::keep(0xd6ea3d, "ba d5 29 00 00", "regiment or ship identity field").uses(&[SUBUNIT_FIELD as usize]),
        Point::keep(0x2a63c8, "c7 41 44 b5 27 00 00", "rename province command type").uses(&[PROVINCE_NAME as usize]),
        Point::keep(0x134ab75, "c7 46 44 20 2d 00 00", "rename capital command type").uses(&[CAPITAL_NAME as usize]),
        Point::keep(0x134aa8a, "48 81 c2 90 03 00 00", "custom capital name").uses(&[CITY]),
        Point::keep(0x2a6568, "ba 1b 00 00 00", "rename command text field").uses(&[NAME_FIELD as usize]),
        Point::keep(0x2a6594, "ba 70 28 00 00", "rename command province field").uses(&[PROVINCE_FIELD as usize]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Province,
    Capital,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub province: ProvinceId,
    pub place: Place,
    pub before: GameText,
    pub after: GameText,
}

pub(in crate::domain) fn capital_name(m: &Memory, p: eu4_harmony_core_native::objects::Province, geographic: Vec<u8>) -> GResult<Vec<u8>> {
    let custom = game_string::read(m, p.addr() + CITY)?;
    Ok(if custom.is_empty() { geographic } else { custom })
}

impl Rename {
    pub const MAX_BYTES: usize = 256;
    pub fn changed(&self) -> bool {
        changed(&self.before, &self.after)
    }

    pub(super) fn build<'m>(&self, m: &'m Memory, ctx: &World, actor: Tag) -> Option<NativeCommand<'m>> {
        if !self.changed() {
            return None;
        }
        let p = crate::province_array(m, ctx.world).ok()?.get(self.province.get() as usize)?;
        let owner = p.owner(m).ok()?;
        if !owner.normal() || (actor != owner && crate::country(m, ctx, owner).ok()?.overlord(m).ok()? != actor) {
            return None;
        }
        let name = p.geometry(m).ok()??.name().read(m).ok()?;
        let previous = match self.place {
            Place::Province => name,
            Place::Capital => capital_name(m, p, name).ok()?,
        };
        if previous != self.before.as_bytes() {
            return None;
        }
        let token = match self.place {
            Place::Province => PROVINCE_NAME,
            Place::Capital => CAPITAL_NAME,
        };
        let kind = commands::type_name(m, token)?;
        let body = Block::new()
            .quoted(&commands::type_name(m, NAME_FIELD)?, game_text::to_utf8(self.after.as_bytes()))
            .word(&commands::type_name(m, PROVINCE_FIELD)?, self.province.get());
        NativeCommand::from_written(m, &commands::write(&kind, body)).ok()
    }
}

fn changed(before: &GameText, after: &GameText) -> bool {
    before != after
        && len(before) <= Rename::MAX_BYTES
        && len(after) <= Rename::MAX_BYTES
        && !after.as_bytes().iter().any(|b| b.is_ascii_control() || *b == b'"')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitChange {
    pub id: crate::domain::MapUnitId,
    pub before: GameText,
    pub after: GameText,
}

impl UnitChange {
    pub(super) fn build<'m>(&self, m: &'m Memory, ctx: &World, actor: Tag) -> Option<NativeCommand<'m>> {
        if self.after.as_bytes().is_empty() || !changed(&self.before, &self.after) {
            return None;
        }
        let owner = crate::country(m, ctx, actor).ok()?;
        for unit in owner.units().read(m, crate::MAX_UNITS).ok()? {
            if commands::movement::identity(m, unit).ok()? != Some(self.id) {
                continue;
            }
            if unit.owner(m).ok()? != actor || game_string::read(m, unit.addr() + UNIT_NAME).ok()? != self.before.as_bytes() {
                return None;
            }
            let kind = commands::type_name(m, RENAME_UNIT)?;
            let body = Block::new()
                .id(&commands::type_name(m, UNIT_FIELD)?, self.id.id)
                .quoted(&commands::type_name(m, NAME_FIELD)?, game_text::to_utf8(self.after.as_bytes()));
            return NativeCommand::from_written(m, &commands::write(&kind, body)).ok();
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subunit {
    pub unit: crate::domain::MapUnitId,
    pub id: u64,
    pub before: GameText,
    pub after: GameText,
}
impl Subunit {
    pub fn changed(&self) -> bool {
        !self.after.as_bytes().is_empty() && changed(&self.before, &self.after)
    }
    pub(super) fn build<'m>(&self, m: &'m Memory, ctx: &World, actor: Tag) -> Option<NativeCommand<'m>> {
        if !self.changed() {
            return None;
        }
        let owner = crate::country(m, ctx, actor).ok()?;
        for unit in owner.units().read(m, crate::MAX_UNITS).ok()? {
            if commands::movement::identity(m, unit).ok()? != Some(self.unit) || unit.owner(m).ok()? != actor {
                continue;
            }
            for row in unit.regiments().slots(m, crate::MAX_UNITS).ok()?.into_iter().flatten() {
                let id = u64::from(row.id(m).ok()?) | (u64::from(row.number(m).ok()?) << 32);
                if self.id != id {
                    continue;
                }
                if row.name().read(m).ok()? != self.before.as_bytes() {
                    return None;
                }
                let kind = commands::type_name(m, RENAME_SUBUNIT)?;
                let body = Block::new()
                    .id(&commands::type_name(m, SUBUNIT_FIELD)?, id)
                    .quoted(&commands::type_name(m, NAME_FIELD)?, game_text::to_utf8(self.after.as_bytes()));
                return NativeCommand::from_written(m, &commands::write(&kind, body)).ok();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_an_empty_custom_capital_uses_the_geographic_name() {
        use eu4_harmony_core_native::{objects::Province, test_image::Object};
        for (custom, expected) in [("", "Paris"), (" ", " "), ("New Town", "New Town")] {
            let data = Object::new(CITY + game_string::OBJECT).string(CITY, custom);
            let province = Province::from_addr(data.at()).unwrap();
            assert_eq!(capital_name(&Memory { base: 0 }, province, b"Paris".to_vec()).unwrap(), expected.as_bytes());
        }
    }

    #[test]
    fn unchanged_cancelled_and_unrepresentable_names_never_submit() {
        let rename = |name: &[u8]| Rename {
            province: ProvinceId::new(183).unwrap(),
            place: Place::Province,
            before: text(b"Paris".to_vec()).unwrap(),
            after: text(name.to_vec()).unwrap(),
        };
        assert!(!rename(b"Paris").changed());
        assert!(rename(b"New Paris").changed());
        assert!(!rename(b"New\nParis").changed());
        assert!(!rename(b"\"").changed());
        assert!(!rename(&[b'a'; 257]).changed());
    }
}
