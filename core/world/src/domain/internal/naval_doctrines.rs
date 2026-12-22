use crate::{
    commands::{write, Block},
    GResult, Tag,
};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// The naval doctrines' database: its getter, which makes it on first use;
/// a game array of the doctrines.
pub const DOCTRINES: GameFunction<0> = GameFunction::at(0x918190);
/// `(doctrine, tag, reasons or null) -> bool`: whether the country of the
/// tag may select the doctrine, its `can_select`, writing the failing lines
/// into the `std::string` reasons when not null.
pub const CAN_SELECT: GameFunction<3> = GameFunction::at(0x9192c0);
/// `(country, out, doctrine) -> out`: what selecting the doctrine costs the
/// country, i32 thousandths of a ducat: its `cost` for each sailor of the
/// country's navy.
pub const COST: GameFunction<3> = GameFunction::at(0x409c70);
/// `(country, out, null) -> out`: the country's naval force limit, i32
/// thousandths.
pub const FORCE_LIMIT: GameFunction<3> = GameFunction::at(0x348000);
/// The least naval force limit the view opens the list at, a define, i32
/// (`NAVAL_DOCTRINE_MIN_FORCE_LIMIT`).
pub const LEAST_FORCE_LIMIT: usize = 0x233db0c;
/// A doctrine's content key, a `std::string`, which is also its name's
/// localisation key.
pub const KEY: usize = 0x278;
/// A doctrine's cost for each sailor, i32 thousandths of a ducat.
pub const SAILOR_COST: usize = 0x29c;
/// The country's doctrine, a pointer; null while it has none.
pub const DOCTRINE: usize = 0x9a60;
pub const MOST: usize = 1_000;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(DOCTRINES, "48 83 ec 28 48 8b 05 c5 3b b1 01", "naval doctrines database"),
        // The database's lookup by key compares each doctrine's key.
        Point::keep(0x918246usize, "48 8d 8e 78 02 00 00", "naval doctrine key").uses(&[KEY]),
        Point::keep(CAN_SELECT, "48 8b c4 48 89 58 08 48 89 70 18 55 57 41 56 48 8d 68 88 48 81 ec 60 01 00 00", "naval doctrine can_select"),
        Point::keep(COST, "48 89 5c 24 10 48 89 7c 24 18 4c 89 74 24 20 41 57 48 83 ec 20", "naval doctrine cost"),
        Point::keep(0x409d03usize, "49 63 8f 9c 02 00 00", "naval doctrine sailor cost").uses(&[SAILOR_COST]),
        // The command's check: the doctrine is not the country's own.
        Point::keep(0xc5f9dusize, "49 8b 89 60 9a 00 00", "country's naval doctrine").uses(&[DOCTRINE]),
        Point::keep(FORCE_LIMIT, "48 89 5c 24 08 57 48 83 ec 20 49 8b d8 48 8b fa 48 81 c1 c0 28 00 00", "naval force limit"),
        // The view opens the list at the least force limit, rounded.
        Point::keep(0xfb1c82usize, "e8 79 63 39 ff 48 8b c8 e8 d1 0b 76 00 3b 05 77 be 38 01", "naval doctrine least force limit").uses(&[LEAST_FORCE_LIMIT]),
        // The command's data, written as members: the key, then the tag.
        Point::keep(0xc5f63usize, "48 8b 5f 70", "naval doctrine command's country"),
        Point::keep(0xc15e9usize, "ba a9 2a 00 00", "naval doctrine command's members"),
    ]
}

/// The doctrines of the game's database, in its order.
pub fn doctrines(m: &Memory) -> GResult<Vec<usize>> {
    Ok(containers::array(m, DOCTRINES.call(m, [])?, MOST)?)
}

/// An i32 a function of the game's writes into the place it is given.
pub fn written(m: &Memory, function: GameFunction<3>, country_at: usize, it: usize) -> GResult<i32> {
    let mut out = 0i32;
    function.call(m, [country_at, &mut out as *mut i32 as usize, it])?;
    Ok(out)
}

/// The force limit as the view rounds it, to the nearest whole ship.
pub fn whole(thousandths: i32) -> i32 {
    if thousandths < 0 {
        (thousandths - 500) / 1000
    } else {
        (thousandths + 500) / 1000
    }
}

/// The command choosing a doctrine: the country and the doctrine's key, as
/// the members of a tuple, written last first.
pub fn command(player: Tag, key: &str) -> String {
    write("naval_doctrine", Block::new().block("members", Block::new().tag("dummy", player.letters()).quoted("dummy", key)))
}
