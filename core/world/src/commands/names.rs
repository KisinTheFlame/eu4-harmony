//! Native constructors for naming windows and country flag previews.
use super::{tracking::CommandStorage, NativeCommand, Object, DESTROY};
use crate::{
    domain::{dialogs::customize::Flag, CheckedCall},
    Country, GResult, Province, Tag,
};
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::gui::VTABLE_COLOR,
    points::{GameFunction, Point},
};

const COLONY: GameFunction<3> = GameFunction::at(0x2a6370);
const SUBJECT: GameFunction<7> = GameFunction::at(0x2afdd0);
const HEIR: GameFunction<4> = GameFunction::at(0x2b6160);
static ASSIGN: CheckedCall<3> = CheckedCall::direct(0x8d1af3, "e8 18 36 7c ff", "assign the name in a command");
const COLONY_SIZE: usize = 0x78;
const SUBJECT_SIZE: usize = 0x100;
const HEIR_SIZE: usize = 0xe0;
const REGION_SIZE: usize = 0x78;
const COLONY_TABLE: usize = 0x1c55aa8;
const SUBJECT_TABLE: usize = 0x1c54bb8;
const HEIR_TABLE: usize = 0x1c53d08;
const REGION_TABLE: usize = 0x1c545d0;
const REGION_TYPE: usize = 0x3bb3;
const REGION_SUBJECT: usize = 0x50;
const REGION_NAME: usize = 0x58;
const HEIR_NAME: usize = 0x60;
const COUNTRY_COLORS: usize = 0x2510;
const FLAG_TABLE: usize = 0x1c48b60;
const FLAG_COLORS: usize = 0x20;
const COLOR_COUNT: usize = 3;
static UNIQUE: CheckedCall<3> = CheckedCall::direct(0xe2c5ad, "e8 9e 6f 62 ff", "check the proposed flag before naming a country");

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(COLONY, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10", "construct a colony name command"),
        Point::keep(0x8d13ea, "b9 78 00 00 00", "colony name command allocation").uses(&[COLONY_SIZE]),
        Point::keep(0x8d1352, "44 38 a0 6f 04 00 00", "require a colony owner").uses(&[Province::OWNER + 7]),
        Point::keep(0x2a6416, "48 8b cf e8 42 f2 de ff", "the colony name constructor consumes its string"),
        Point::keep(0x2a63d7, "48 8d 05 ca f6 9a 01 48 89 01", "colony name command class").uses(&[COLONY_TABLE]),
        Point::method(COLONY_TABLE, DESTROY, 0x98b90, "destroy a colony name command"),
        Point::keep(SUBJECT, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "construct a subject name command"),
        Point::keep(0x2afe33, "48 8d 0d 7e 4d 9a 01 48 89 0f", "subject name command class").uses(&[SUBJECT_TABLE]),
        Point::method(SUBJECT_TABLE, DESTROY, 0x2afd70, "destroy a subject name command"),
        Point::method(SUBJECT_TABLE, 0x48, 0x2aff50, "Execute a country name or flag change"),
        Point::keep(0x8d154b, "b9 00 01 00 00", "subject name command allocation").uses(&[SUBJECT_SIZE]),
        Point::keep(0x8d1579, "48 81 c7 10 25 00 00", "preserve subject colors").uses(&[COUNTRY_COLORS]),
        Point::keep(
            0x8d1580,
            "c7 45 ff 65 01 00 00 48 8d 05 d2 75 37 01 48 89 45 f7 48 c7 45 07 ff ff ff ff 44 89 65 0f \
            0f 57 c0 f3 0f 7f 45 17 4c 89 65 27 44 89 65 67 4c 8d 45 67 ba 03 00 00 00 48 8d 4d 17 e8 90 c2 b5 ff",
            "default flag for the subject name command",
        )
        .uses(&[0x165, FLAG_TABLE, COLOR_COUNT]),
        Point::keep(
            0x8d15c8,
            "c6 44 24 30 00 48 89 7c 24 28 48 8d 45 f7 48 89 44 24 20 4c 8d 4d d7 4c 8d 45 d7 48 8b d3 48 8b ce e8 e2 e7 9d ff",
            "use the subject name for both the noun and adjective",
        )
        .uses(const { &[SUBJECT.rva()] }),
        Point::keep(
            0x2afeac,
            "48 8b 54 24 50 8b 42 08 89 87 a0 00 00 00 48 8d 05 9f 8c 99 01 48 89 87 98 00 00 00 \
            8b 42 10 89 87 a8 00 00 00 8b 42 14 89 87 ac 00 00 00 8b 42 18 89 87 b0 00 00 00 48 8d 8f b8 00 00 00 48 83 c2 20 e8 fd ff e1 ff",
            "copy the default flag and its colors",
        )
        .uses(&[0x08, FLAG_TABLE, 0x10, 0x14, 0x18, FLAG_COLORS]),
        Point::keep(
            0x2afef3,
            "48 8b 4c 24 58 8b 41 08 89 87 d8 00 00 00 48 8d 05 98 8d 99 01 48 89 87 d0 00 00 00 \
             0f 10 41 10 0f 11 87 e0 00 00 00 0f b6 41 20 88 87 f0 00 00 00 0f b6 44 24 60 88 87 f8 00 00 00",
            "copy the original country color and the preview bit",
        )
        .uses(&[8, VTABLE_COLOR, 0x10, 0x20, 0xf8]),
        UNIQUE.point(),
        Point::keep(0x8d179b, "b9 78 00 00 00", "colonial region command allocation").uses(&[REGION_SIZE]),
        Point::keep(
            0x8d17b0,
            "c7 40 08 65 01 00 00 c6 40 10 00 4c 89 70 18 4c 89 70 28 48 c7 40 30 0f 00 00 00 c6 40 18 00 \
            89 78 38 44 89 70 3c 66 44 89 70 40 c7 40 44 b3 3b 00 00 48 c7 40 48 ff ff 00 00",
            "initialize the colonial region command",
        )
        .uses(&[0x08, 0x165, 0x10, 0x18, 0x28, 0x30, 0xf, 0x38, 0x3c, 0x40, 0x44, REGION_TYPE, 0x48, 0xffff]),
        Point::keep(0x8d17ea, "48 8d 05 df 2d 38 01 48 89 06 48 89 5e 50 48 8d 4e 58", "colonial region subject and name").uses(&[
            REGION_TABLE,
            REGION_SUBJECT,
            REGION_NAME,
        ]),
        Point::method(REGION_TABLE, DESTROY, 0x997d0, "destroy a colonial region command"),
        Point::keep(0x8d180d, "4c 89 31 4c 89 71 10 48 c7 41 18 0f 00 00 00 c6 01 00", "empty region name").uses(&[
            game_string::SIZE,
            game_string::CAPACITY,
            game_string::INLINE,
        ]),
        Point::keep(HEIR, "48 89 5c 24 10 48 89 6c 24 18 48 89 74 24 20", "construct an heir name command"),
        Point::keep(0x2b61c1, "48 8d 05 40 db 99 01 48 89 01", "heir name command class").uses(&[HEIR_TABLE]),
        Point::method(HEIR_TABLE, DESTROY, 0x2b60a0, "destroy an heir name command"),
        Point::keep(0x8d1ab5, "b9 e0 00 00 00", "heir name command allocation").uses(&[HEIR_SIZE]),
        Point::keep(0x8d1ac3, "45 33 c9 41 b0 01 48 8b d3 48 8b c8 e8 8c 46 9e ff", "name the current heir").uses(const { &[HEIR.rva()] }),
        Point::keep(0x8d1aec, "48 8d 48 60 4c 8b c7", "replace the heir name").uses(&[HEIR_NAME]),
        ASSIGN.point(),
    ]
}

fn assign(m: &Memory, at: usize, name: &[u8]) -> GResult<()> {
    ASSIGN.target().call(m, [at, name.as_ptr() as usize, name.len()])?;
    Ok(())
}

pub(crate) fn colony<'m>(m: &'m Memory, province: Province, name: &[u8]) -> GResult<NativeCommand<'m>> {
    let storage = CommandStorage::allocate(m, COLONY_SIZE)?;
    // This constructor destroys its by-value argument, including long names.
    let mut value = game_string::empty();
    let at = value.as_mut_ptr() as usize;
    if let Err(e) = assign(m, at, name) {
        game_string::destroy_checked(m, at)?;
        return Err(e);
    }
    let raw = COLONY.call(m, [storage.raw, at, province.addr()])?;
    storage.constructed(raw)
}

pub(crate) fn subject<'m>(m: &'m Memory, country: Country, tag: Tag, name: &[u8]) -> GResult<NativeCommand<'m>> {
    let storage = CommandStorage::allocate(m, SUBJECT_SIZE)?;
    // Adopt the command before the temporary string can be destroyed.
    game_string::with_string(m, name, |s| {
        let raw = SUBJECT.call(m, [storage.raw, tag.0 as usize, s, s, native_flag(m, &Flag::default()).at(), country.addr() + COUNTRY_COLORS, 0])?;
        Ok(storage.constructed(raw))
    })?
}

// The constructor and the uniqueness check both copy this borrowed vector.
// Keep the three source indices in the caller's Flag through either call.
fn native_flag(m: &Memory, design: &Flag) -> Object<0x38> {
    let first = design.colors.as_ptr() as usize;
    let end = first + size_of_val(&design.colors);
    let mut flag = Object::<0x38>::new();
    flag.set(0, &m.at(FLAG_TABLE).to_le_bytes());
    flag.set(8, &design.kind.to_le_bytes());
    flag.set(0x10, &design.map.to_le_bytes());
    flag.set(0x14, &design.pattern.to_le_bytes());
    flag.set(0x18, &design.emblem.to_le_bytes());
    flag.set(FLAG_COLORS, &first.to_le_bytes());
    flag.set(FLAG_COLORS + 8, &end.to_le_bytes());
    flag.set(FLAG_COLORS + 16, &end.to_le_bytes());
    flag
}

pub(crate) fn unique(m: &Memory, catalog: usize, tag: Tag, flag: &Flag) -> GResult<bool> {
    Ok(UNIQUE.target().call(m, [catalog, tag.0 as usize, native_flag(m, flag).at()])? as u8 != 0)
}

pub(crate) fn customize<'m>(m: &'m Memory, tag: Tag, noun: &[u8], adjective: &[u8], flag: &Flag, preview: bool) -> GResult<NativeCommand<'m>> {
    let mut color = Object::<0x28>::new();
    color.set(0, &m.at(VTABLE_COLOR).to_le_bytes());
    color.set(8, &flag.original.kind.to_le_bytes());
    for (i, channel) in flag.original.rgba.iter().enumerate() {
        color.set(0x10 + i * 4, &channel.to_le_bytes());
    }
    color.set(0x20, &[flag.original.white]);
    let storage = CommandStorage::allocate(m, SUBJECT_SIZE)?;
    game_string::with_string(m, noun, |name| {
        game_string::with_string(m, adjective, |adj| {
            let raw = SUBJECT.call(m, [storage.raw, tag.0 as usize, name, adj, native_flag(m, flag).at(), color.at(), usize::from(preview)])?;
            Ok(storage.constructed(raw))
        })
    })?
}

pub(crate) fn region<'m>(m: &'m Memory, subject: Tag, name: &[u8]) -> GResult<NativeCommand<'m>> {
    // The game constructs this command inline. Both strings start empty.
    let mut value = Object::<REGION_SIZE>::new();
    value.set(0, &m.at(REGION_TABLE).to_le_bytes());
    value.set(8, &0x165u32.to_le_bytes());
    value.set(0x30, &game_string::INLINE.to_le_bytes());
    value.set(0x38, &(-1i32).to_le_bytes());
    value.set(0x44, &(REGION_TYPE as u32).to_le_bytes());
    value.set(0x48, &0xffffu64.to_le_bytes());
    value.set(REGION_SUBJECT, &subject.0.to_le_bytes());
    value.set(REGION_NAME + game_string::CAPACITY, &game_string::INLINE.to_le_bytes());
    let storage = CommandStorage::allocate(m, REGION_SIZE)?;
    let raw = storage.raw;
    m.write(raw, &value.0)?;
    let command = storage.constructed(raw)?;
    assign(m, raw + REGION_NAME, name)?;
    Ok(command)
}

pub(crate) fn heir<'m>(m: &'m Memory, actor: Tag, name: &[u8]) -> GResult<NativeCommand<'m>> {
    let storage = CommandStorage::allocate(m, HEIR_SIZE)?;
    let raw = HEIR.call(m, [storage.raw, actor.0 as usize, 1, 0])?;
    let command = storage.constructed(raw)?;
    assign(m, raw + HEIR_NAME, name)?;
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        domain::{
            dialogs::{self, names::Rename},
            ProvinceId,
        },
        economy::GameText,
        player::Player,
        CountryTable, NativeWorld, World,
    };
    use eu4_harmony_core_native::{
        game_heap,
        objects::{campaign::globals, GameSession, Map, Person},
        test_image::{Image, Object},
    };
    use std::cell::Cell;

    thread_local! {
        static SPACE: Cell<usize> = const { Cell::new(0) };
        static SIZE: Cell<usize> = const { Cell::new(0) };
        static RELEASES: Cell<usize> = const { Cell::new(0) };
    }
    const TAG: Tag = Tag(0x0100_0001_0041_5246);
    const OWNER: Tag = Tag(0x0100_0002_0042_4148);
    const NAME: &[u8] = b"New France";

    extern "C" fn allocate(size: usize) -> usize {
        SIZE.set(size);
        SPACE.get()
    }

    extern "C" fn release(_: usize, free: usize) -> usize {
        RELEASES.set(RELEASES.get() + free);
        0
    }

    extern "C" fn copy(at: usize, bytes: *const u8, count: usize) -> usize {
        // Every test input fits the inline string supplied by the caller.
        unsafe { game_string::set_inline(at as *mut u8, std::slice::from_raw_parts(bytes, count)) };
        at
    }

    extern "C" fn make_colony(at: usize, text: usize, province: usize) -> usize {
        let m = Memory { base: 0 };
        if game_string::read(&m, text).ok().as_deref() == Some(NAME) {
            let _ = m.write(at + 8, &province.to_le_bytes());
        }
        at
    }

    extern "C" fn make_subject(at: usize, tag: u64, noun: usize, adjective: usize, flag: usize, colors: usize, mode: usize) -> usize {
        let m = Memory { base: 0 };
        if tag == TAG.0
            && noun == adjective
            && game_string::read(&m, noun).ok().as_deref() == Some(NAME)
            && m.i32(flag + 0x10) == Ok(-1)
            && m.i32(flag + 0x14) == Ok(-1)
            && mode == 0
            && m.ptr(flag + FLAG_COLORS).is_ok_and(|first| m.ptr(flag + FLAG_COLORS + 8) == Ok(first + 12) && (0..3).all(|i| m.i32(first + i * 4) == Ok(0)))
        {
            let _ = m.write(at + 8, &colors.to_le_bytes());
        }
        at
    }

    extern "C" fn make_heir(at: usize, tag: u64, heir: usize, mode: usize) -> usize {
        if heir == 1 && mode == 0 {
            let m = Memory { base: 0 };
            let _ = m.write(at + 8, &tag.to_le_bytes());
            let _ = m.write(at + HEIR_NAME + game_string::CAPACITY, &game_string::INLINE.to_le_bytes());
        }
        at
    }

    #[test]
    fn preview_can_restore_a_conflicting_flag_but_final_names_require_a_unique_design() {
        use crate::domain::dialogs::customize::{build, Change};
        use eu4_harmony_core_native::objects::campaign::functions;
        const TARGET: Tag = Tag(0x0102_0001_0031_304b);
        extern "C" fn noun(tag: usize, _: usize, _: usize, _: usize) -> usize {
            tag + 8
        }
        extern "C" fn adjective(tag: usize) -> usize {
            tag + 8 + game_string::OBJECT
        }
        extern "C" fn available(catalog: usize, tag: u64, flag: usize) -> usize {
            let m = Memory { base: 0 };
            usize::from(tag == TARGET.0 && m.i32(flag + 0x14) == Ok(9) && m.u8(catalog) == Ok(1))
        }
        extern "C" fn construct(at: usize, tag: u64, noun: usize, adj: usize, flag: usize, color: usize, preview: usize) -> usize {
            let m = Memory { base: 0 };
            let name = if preview == 1 { b"Old".as_slice() } else { b"New" };
            let adjective = if preview == 1 { b"Older".as_slice() } else { b"Newer" };
            if tag == TARGET.0
                && game_string::read(&m, noun).ok().as_deref() == Some(name)
                && game_string::read(&m, adj).ok().as_deref() == Some(adjective)
                && m.i32(flag + 0x10) == Ok(5)
                && m.i32(flag + 0x14) == Ok(9)
                && m.i32(flag + 0x18) == Ok(3)
                && m.ptr(flag + FLAG_COLORS).is_ok_and(|p| m.i32(p + 8) == Ok(7))
                && m.u32(color + 0x14) == Ok(0x3f000000)
                && m.u8(color + 0x20) == Ok(0)
            {
                let _ = m.write(at + 8, &(preview + 1).to_le_bytes());
            }
            at
        }
        let image = Image::new();
        let m = image.memory();
        let catalog = Object::new(8);
        image
            .u64(globals::FLAG_PATTERN_CATALOG, catalog.at() as u64)
            .function(functions::COUNTRY_NAME.rva(), noun as *const ())
            .function(0x289600, adjective as *const ())
            .function(UNIQUE.target().rva(), available as *const ())
            .function(game_heap::NEW.rva(), allocate as *const ())
            .function(SUBJECT.rva(), construct as *const ());
        let table = Object::new(8).u64(0, release as *const () as u64);
        let space = Object::new(SUBJECT_SIZE).u64(0, table.at() as u64);
        let subject = Object::new(Country::OVERLORD + 8)
            .u64(Country::TAG, TARGET.0)
            .u64(Country::OVERLORD, OWNER.0)
            .string(Country::TAG + 8, "Old")
            .string(Country::TAG + 8 + game_string::OBJECT, "Older");
        let countries = Object::new(24).u64(8, subject.at() as u64);
        let world = Object::new(8);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            player: Player::Plays(OWNER),
            countries: CountryTable::from_addr(countries.at()).unwrap(),
        };
        let mut flag = Flag { map: 5, pattern: 9, emblem: 3, colors: [1, 2, 7], ..Flag::default() };
        flag.original.rgba[1] = 0x3f000000;
        flag.original.white = 0;
        let mut change = Change {
            target: TARGET,
            is_new: true,
            flag,
            name: GameText::from_bytes("  New").unwrap(),
            adjective: GameText::from_bytes("Newer\t").unwrap(),
            preview_only: true,
        };
        SPACE.set(space.at());
        RELEASES.set(0);
        let preview = build(m, &ctx, OWNER, &change).unwrap();
        assert_eq!(m.ptr(preview.raw + 8), Ok(2));
        drop(preview);
        change.preview_only = false;
        assert!(build(m, &ctx, OWNER, &change).is_none());
        catalog.set(0, &[1]);
        let committed = build(m, &ctx, OWNER, &change).unwrap();
        assert_eq!(m.ptr(committed.raw + 8), Ok(1));
        drop(committed);
        change.adjective = GameText::from_bytes(" \n").unwrap();
        assert!(build(m, &ctx, OWNER, &change).is_none());
        assert_eq!(RELEASES.get(), 2);
        SPACE.set(0);
    }

    #[test]
    fn closing_a_message_constructs_four_distinct_owned_commands() {
        let image = Image::new();
        let m = image.memory();
        let table = Object::new(8).u64(0, release as *const () as u64);
        image
            .u64(REGION_TABLE, release as *const () as u64)
            .function(game_heap::NEW.rva(), allocate as *const ())
            .function(ASSIGN.target().rva(), copy as *const ())
            .function(COLONY.rva(), make_colony as *const ())
            .function(SUBJECT.rva(), make_subject as *const ())
            .function(HEIR.rva(), make_heir as *const ());
        let space = Object::new(SUBJECT_SIZE).u64(0, table.at() as u64);
        SPACE.set(space.at());
        RELEASES.set(0);
        let provinces = Object::new(2 * Province::SIZE).u64(Province::SIZE + Province::OWNER, OWNER.0);
        let map =
            Object::new(Map::PROVINCES + 16).u64(Map::PROVINCES, provinces.at() as u64).u64(Map::PROVINCES + 8, (provinces.at() + 2 * Province::SIZE) as u64);
        image.u64(globals::MAP, map.at() as u64);
        let country = Object::new(COUNTRY_COLORS + 8).u64(Country::TAG, TAG.0);
        let heir = Object::new(Person::GIVEN_NAME + game_string::OBJECT).string(Person::GIVEN_NAME, "Charles");
        let owner = Object::new(Country::HEIR + 8).u64(Country::TAG, OWNER.0).points_to(Country::HEIR, heir);
        let countries = Object::new(24).u64(8, country.at() as u64).u64(16, owner.at() as u64);
        let world = Object::new(NativeWorld::PROVINCES + 8).u64(NativeWorld::PROVINCES, provinces.at() as u64);
        let ctx = World {
            world: NativeWorld::from_addr(world.at()).unwrap(),
            date: 0,
            player: Player::Plays(OWNER),
            countries: CountryTable::from_addr(countries.at()).unwrap(),
        };
        let session = Object::new(8);
        let build = |change| dialogs::build_command(m, &ctx, GameSession::from_addr(session.at()).unwrap(), Some(OWNER), &dialogs::Command::Name(change));
        let name = GameText::from_bytes(NAME).unwrap();
        let colony = Rename::Colony { province: ProvinceId::new(1).unwrap(), name: name.clone() };
        let cmd = build(colony.clone()).unwrap();
        assert_eq!(SIZE.get(), COLONY_SIZE);
        assert_eq!(m.ptr(cmd.raw + 8).unwrap(), provinces.at() + Province::SIZE);
        drop(cmd);
        provinces.set(Province::SIZE + Province::OWNER, &0u64.to_le_bytes());
        assert!(build(colony).is_none());
        let cmd = build(Rename::Subject { subject: TAG, name: name.clone() }).unwrap();
        assert_eq!(SIZE.get(), SUBJECT_SIZE);
        assert_eq!(m.ptr(cmd.raw + 8).unwrap(), country.at() + COUNTRY_COLORS);
        drop(cmd);
        assert!(build(Rename::Heir { name: GameText::from_bytes("Charles").unwrap() }).is_none());
        let cmd = build(Rename::Heir { name: name.clone() }).unwrap();
        assert_eq!(SIZE.get(), HEIR_SIZE);
        assert_eq!(m.u64(cmd.raw + 8).unwrap(), OWNER.0);
        assert_eq!(game_string::read(m, cmd.raw + HEIR_NAME).unwrap(), NAME);
        drop(cmd);
        let cmd = build(Rename::Region { subject: TAG, name: name.clone() }).unwrap();
        assert_eq!(SIZE.get(), REGION_SIZE);
        assert_eq!(m.u32(cmd.raw + 0x44).unwrap(), REGION_TYPE as u32);
        assert_eq!(m.u64(cmd.raw + REGION_SUBJECT).unwrap(), TAG.0);
        assert_eq!(game_string::read(m, cmd.raw + REGION_NAME).unwrap(), NAME);
        drop(cmd);
        country.set(Country::TAG, &0u64.to_le_bytes());
        assert!(build(Rename::Subject { subject: TAG, name: name.clone() }).is_none());
        assert!(build(Rename::Region { subject: TAG, name }).is_none());
        assert_eq!(RELEASES.get(), 4);
        SPACE.set(0);
    }
}
