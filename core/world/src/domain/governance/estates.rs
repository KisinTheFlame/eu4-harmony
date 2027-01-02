use crate::commands::{write, Block};
use crate::{modifiers, Country, GResult, Tag};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use eu4_harmony_core_native::{
    containers,
    objects::{map, EstateEntry},
};

/// The estates' database, a `std::vector` of pointers, its index what
/// commands name an estate by; an estate's key and its privileges, a game
/// array of pointers into the privileges' database.
pub const ESTATE_DATABASE: usize = 0x233fe58;
pub const ESTATE_KEY: usize = 0x10;
pub const ESTATE_PRIVILEGES: usize = 0x520;
/// The privileges' database, a game array of 0x888-byte entries, its index
/// what commands name a privilege by; a privilege's key and its conditions
/// for being shown (`is_valid`).
pub const PRIVILEGE_DATABASE: usize = 0x242bc10;
pub const PRIVILEGE: usize = 0x888;
pub const PRIVILEGE_KEY: usize = 0x18;
pub const IS_VALID: usize = 0x588;
/// `(entry, &tag, privilege, reasons) -> bool` and `(entry, tag, privilege,
/// 0, reasons) -> bool`: whether the country may grant and revoke the
/// privilege, writing why not into the `std::string` reasons.
pub const CAN_GRANT: GameFunction<4> = GameFunction::at(0x71edf0);
pub const CAN_REVOKE: GameFunction<5> = GameFunction::at(0x71f430);
/// `(entry, out, modifier values) -> out`: the estate's influence, in
/// thousandths, from the country's modifiers.
pub const INFLUENCE: GameFunction<3> = GameFunction::at(0x71a520);
/// The crown land's interactions: `() -> object`, whose `+0x60` is their
/// game array of 0x128-byte entries, each with its key; `(country,
/// interaction, reasons) -> bool`, whether the country may use it.
pub const CROWN_LAND: GameFunction<0> = GameFunction::at(0x728430);
pub const INTERACTIONS: usize = 0x58;
pub const INTERACTION: usize = 0x128;
pub const INTERACTION_KEY: usize = 0x18;
pub const CAN_INTERACT: GameFunction<3> = GameFunction::at(0x4128b0);
pub const MOST: usize = 10_000;
/// The agenda in progress (country `+0x21c8`, null for none): its
/// definition, the day it expires, its estate, and its own scope, which
/// keeps the provinces and countries its script picked (`agenda_province`).
pub const ACTIVE_AGENDA: usize = Country::ACTIVE_AGENDA;
pub const ACTIVE_DEFINITION: usize = 0x0;
pub const ACTIVE_EXPIRES: usize = Country::AGENDA_EXPIRES;
pub const ACTIVE_ESTATE: usize = 0x10;
pub const ACTIVE_SCOPE: usize = 0x18;
/// An agenda's key and its requirements (`task_requirements`), a block of
/// conditions.
pub const AGENDA_KEY: usize = 0x18;
pub const AGENDA_REQUIREMENTS: usize = 0x38;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(0x2ddc64usize, "49 8d 8f b0 21 00 00", "country estates").uses(&[Country::ESTATES]),
        Point::keep(0x418880usize, "48 69 c2 a8 00 00 00", "estate entry size").uses(&[EstateEntry::SIZE]),
        Point::keep(0x71b85busize, "48 8b 59 10", "estate entry's estate").uses(&[EstateEntry::ESTATE]),
        Point::keep(0x71b891usize, "8b 5e 18", "estate loyalty").uses(&[EstateEntry::LOYALTY]),
        Point::keep(0x71b8fbusize, "8b 5e 20", "estate land share").uses(&[EstateEntry::LAND]),
        Point::keep(0x71b9dbusize, "4c 8d 86 90 00 00 00", "estate privileges granted").uses(&[EstateEntry::GRANTED]),
        Point::keep(0x721f20usize, "48 8b 53 20 8b 73 28", "privilege granted node").uses(&[map::VALUE]),
        // The grant command's check: the estate by its index, the privilege
        // by its index into the database's entries.
        Point::keep(0x2c1757usize, "48 8b 05 fa e6 07 02", "estates database").uses(&[ESTATE_DATABASE]),
        Point::keep(0x2c17a0usize, "e8 ab c4 46 00 85 ff 78 12 3b 78 14 7d 0d 48 69 ff 88 08 00 00 48 03 78 08", "privileges database"),
        Point::keep(0x72dc5fusize, "48 8b 05 aa df cf 01 48 85 c0", "privileges database getter").uses(&[PRIVILEGE_DATABASE]),
        // The estate's reader: its privileges found by key and added.
        Point::keep(0x72378cusize, "4d 8d b7 20 05 00 00", "estate privileges").uses(&[ESTATE_PRIVILEGES]),
        Point::keep(CAN_GRANT, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "privilege grant check"),
        Point::keep(CAN_REVOKE, "48 89 5c 24 10", "privilege revoke check"),
        Point::keep(0x71832cusize, "e8 ef 21 00 00", "estate influence"),
        Point::keep(0x718308usize, "49 81 c5 c0 28 00 00 4c 89 ad 98 00 00 00 49 8b cd e8", "country modifiers").uses(&[Country::MODIFIERS]),
        // The interaction command's check: the interaction by its index.
        Point::keep(0xc50acusize, "e8 7f 33 66 00 85 ff 78 3a 3b 78 6c 7d 35 48 69 d7 28 01 00 00 48 03 50 60", "crown land interactions"),
        Point::keep(INFLUENCE, "48 89 5c 24 18 57 48 83 ec 20 48 8b da 48 8b f9", "estate influence getter"),
        Point::keep(CROWN_LAND, "48 89 5c 24 18 48 89 74 24 20 57 48 83 ec 20 48", "crown land getter"),
        Point::keep(CAN_INTERACT, "48 89 5c 24 18 55 56 57 41 56 41 57", "crown land interaction check"),
        // The country's writer of its agenda in progress, and the agenda
        // command's check, which refuses a country pursuing one.
        Point::keep(0x2ddca5usize, "49 8d 8f c8 21 00 00", "country agenda in progress").uses(&[ACTIVE_AGENDA]),
        Point::keep(0x2c2362usize, "48 83 b9 c8 21 00 00 00", "agenda command's check").uses(&[ACTIVE_AGENDA]),
        // The agenda in progress's writer: its agenda by key, its estate by
        // key, its scope and the day it expires.
        Point::keep(0x42061ausize, "48 83 7b 30 10 48 8d 53 18", "agenda key").uses(&[AGENDA_KEY]),
        Point::keep(0x420636usize, "48 8b 5e 10", "agenda estate").uses(&[ACTIVE_ESTATE]),
        Point::keep(0x42064cusize, "48 83 7b 28 10 48 8d 53 10", "agenda estate key").uses(&[ESTATE_KEY]),
        Point::keep(0x420675usize, "48 8b 46 18 48 8d 4e 18", "agenda scope").uses(&[ACTIVE_SCOPE]),
        Point::keep(0x420683usize, "4c 8d 46 08", "agenda expiry").uses(&[ACTIVE_EXPIRES]),
        // The agenda's constructor: its first block of conditions, which its
        // reader fills from `task_requirements` (at the block's `+0x38`).
        Point::keep(0x72509fusize, "48 8d 5f 38", "agenda requirements").uses(&[AGENDA_REQUIREMENTS]),
        Point::keep(0x7254eeusize, "48 8b 41 70 48 83 c1 70", "agenda requirements reader").uses(&[AGENDA_REQUIREMENTS + 0x38]),
    ]
}

/// The player's estates, by their entries.
pub fn entries(m: &Memory, country: Country) -> GResult<Vec<EstateEntry>> {
    Ok(country.estates().read(m, MOST)?)
}

fn privilege_database(m: &Memory) -> GResult<(usize, usize)> {
    let database = m.ptr(m.at(PRIVILEGE_DATABASE))?;
    if database == 0 {
        return Err("the privileges are not read yet".to_string().into());
    }
    Ok((m.ptr(database + containers::ARRAY_DATA)?, containers::bounded(m.i32(database + containers::ARRAY_COUNT)?, containers::MOST)?))
}

/// The index of an estate in its database, and of a privilege in its own.
pub fn estate_index(m: &Memory, estate: usize) -> GResult<usize> {
    let database = m.ptr(m.at(ESTATE_DATABASE))?;
    match containers::pointers(m, database, containers::MOST)?.iter().position(|&e| e == estate) {
        Some(i) => Ok(i),
        None => Err("an estate not in the database".to_string().into()),
    }
}

pub fn privilege_index(m: &Memory, privilege: usize) -> GResult<usize> {
    let (data, count) = privilege_database(m)?;
    match privilege.checked_sub(data).filter(|o| o % PRIVILEGE == 0).map(|o| o / PRIVILEGE) {
        Some(i) if i < count => Ok(i),
        _ => Err("a privilege not in the database".to_string().into()),
    }
}

pub fn influence(m: &Memory, country: Country, entry: EstateEntry) -> GResult<i32> {
    let values = modifiers::values(m, country.addr())?;
    let mut out = 0i32;
    INFLUENCE.call(m, [entry.addr(), &mut out as *mut i32 as usize, values])?;
    Ok(out)
}

/// The crown land's interactions, by their entries.
pub fn interactions(m: &Memory) -> GResult<Vec<usize>> {
    let crown = CROWN_LAND.call(m, [])?;
    let (data, count) =
        (m.ptr(crown + INTERACTIONS + containers::ARRAY_DATA)?, containers::bounded(m.i32(crown + INTERACTIONS + containers::ARRAY_COUNT)?, containers::MOST)?);
    Ok((0..count).map(|i| data + i * INTERACTION).collect())
}

/// The grant and revoke commands: the country, the estate and the privilege
/// by their indices.
pub fn written(command: &str, country: Tag, estate: usize, privilege: usize) -> String {
    let members = Block::new().tag("dummy", country.letters()).word("dummy", estate).word("dummy", privilege);
    write(command, Block::new().block("members", members))
}

pub fn written_interaction(country: Tag, interaction: usize) -> String {
    let members = Block::new().tag("dummy", country.letters()).word("dummy", interaction);
    write("crown_land_interaction", Block::new().block("members", members))
}
