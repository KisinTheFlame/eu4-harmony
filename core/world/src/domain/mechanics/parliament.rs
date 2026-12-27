use super::GameText;
use crate::{
    commands::{write, Block},
    GResult, Tag,
};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::game_string;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub picker_title: GameText,
    pub enacted_title: GameText,
    pub enacted_effect: GameText,
}

impl View {
    pub(super) fn bytes(&self) -> usize {
        self.picker_title.byte_len() + self.enacted_title.byte_len() + self.enacted_effect.byte_len()
    }
}

/// The country's parliament, null without one: the issues on offer, a game
/// array of i32 indices into the issues' database; the debate going on,
/// null when none is; the issue enacted last.
pub const PARLIAMENT: usize = 0x24c8;
pub const OFFER: usize = 0x20;
pub const DEBATE: usize = 0x50;
pub const ENACTED: usize = 0x58;
/// The parliament issues' database, an object of the game's at a fixed
/// place: a game array of 0xe8-byte issues, each with its key and its
/// conditions (`allow`), a pointer to a block of them.
pub const DATABASE: usize = 0x2329390;
pub const ISSUE: usize = 0xe8;
pub const ISSUE_KEY: usize = 0x10;
pub const ISSUE_ALLOW: usize = 0x48;
/// The parliament's seats, a game array of pointers; the debate's count of
/// the seats backing its issue.
pub const SEATS: usize = 0x38;
pub const DEBATE_BACKING: usize = 0x1c;
pub const DEBATE_ISSUE: usize = 0x10;
pub const DEBATE_START: usize = 0x18;
const RESET_CLASS: usize = 0x1c566d0;
/// A province's seat, null without one; a seat's province, the bribe it
/// asks for its backing (null for none), and whether it backs the issue.
pub const PROVINCE_SEAT: usize = 0x518;
pub const SEAT_PROVINCE: usize = 0x10;
pub const SEAT_BRIBE: usize = 0x18;
pub const SEAT_BACKS: usize = 0x20;
/// The parliament bribes' database, at a fixed place: a game array of
/// 0xd0-byte bribes, each with its key and a block holding its conditions
/// (`trigger`) at its start and, after them, what it costs (`effect`).
pub const BRIBES: usize = 0x23293f0;
pub const BRIBE: usize = 0xd0;
pub const BRIBE_KEY: usize = 0x10;
pub const BRIBE_SCRIPT: usize = 0xc8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x2de7a8usize, "4d 8b 87 c8 24 00 00", "country parliament").uses(&[PARLIAMENT]),
        // The parliament's writer: the issues on offer, the debate, the
        // issue enacted and its key.
        Point::keep(0x960984usize, "83 7e 34 00 7e 11 4c 8d 46 20", "parliament issues on offer").uses(&[OFFER]),
        Point::keep(0x96099busize, "48 8b 5e 50", "parliament debate").uses(&[DEBATE]),
        Point::keep(0x12c1d2e, "48 8b 48 10", "Issue of the active debate").uses(&[DEBATE_ISSUE]),
        Point::keep(0x962ef1, "41 8b 40 18 89 02", "Start date of the active debate").uses(&[DEBATE_START]),
        Point::keep(0x12c4b8d, "c7 40 44 01 3e 00 00", "Reset debate command token"),
        Point::keep(0x12c4b9c, "48 8d 05 2d 1b 99 00 48 89 03 48 89 4b 50", "Reset debate class and actor").uses(&[RESET_CLASS]),
        Point::method(RESET_CLASS, 0x10, 0x2a4d40, "Write the country resetting its debate"),
        Point::keep(0x9609bdusize, "48 8b 5e 58", "parliament issue enacted").uses(&[ENACTED]),
        Point::keep(0x9609d3usize, "48 83 7b 28 10 48 8d 53 10", "parliament issue key").uses(&[ISSUE_KEY]),
        // The issues' getter, and a walk of them.
        Point::keep(0x968900usize, "48 8d 05 89 0a 9c 01", "parliament issues").uses(&[DATABASE]),
        Point::keep(0x96694cusize, "49 81 c4 e8 00 00 00", "parliament issue size"),
        // The debate command's check: a parliament, and no debate.
        Point::keep(0x2a4c1eusize, "48 8b 88 c8 24 00 00 48 85 c9 74 0a 48 83 79 50 00", "debate check"),
        // The bribe command's check: the province's seat, asking a bribe and
        // not backing the issue yet.
        Point::keep(0x2a4899usize, "48 8b 84 0a 18 05 00 00", "province seat").uses(&[PROVINCE_SEAT]),
        Point::keep(0x2a48a6usize, "80 78 20 00 75 0a 48 83 78 18 00", "seat backs, seat bribe").uses(&[SEAT_BACKS, SEAT_BRIBE]),
        // Its execute: the bribe's script run, then the seats backing counted.
        Point::keep(0x2a4405usize, "48 8b 83 18 05 00 00 48 8b 48 18 48 8b 89 c8 00 00 00 48 83 c1 78", "bribe effect").uses(&[BRIBE_SCRIPT]),
        Point::keep(0x2a445ausize, "48 8b 50 40 48 63 40 4c", "parliament seats").uses(&[SEATS + containers::ARRAY_DATA]),
        Point::keep(0x2a448fusize, "44 89 41 1c", "debate seats backing").uses(&[DEBATE_BACKING]),
        // A seat's province, as backing the issue logs it.
        Point::keep(0x966eceusize, "4c 8b 46 10", "seat province").uses(&[SEAT_PROVINCE]),
        // The bribes' getter, a bribe's size, key and script block.
        Point::keep(0x969590usize, "48 8d 05 59 fe 9b 01", "parliament bribes").uses(&[BRIBES]),
        Point::keep(0x96a023usize, "48 69 c8 d0 00 00 00", "parliament bribe size"),
        Point::keep(0x96a219usize, "48 8d 51 10", "parliament bribe key").uses(&[BRIBE_KEY]),
        Point::keep(0x96a329usize, "48 89 9e c8 00 00 00", "parliament bribe script").uses(&[BRIBE_SCRIPT]),
    ]
}

/// The issues of the database.
pub fn issues(m: &Memory) -> GResult<Vec<usize>> {
    let database = m.at(DATABASE);
    let (data, count) = (m.ptr(database + containers::ARRAY_DATA)?, containers::bounded(m.i32(database + containers::ARRAY_COUNT)?, containers::MOST)?);
    Ok((0..count).map(|i| data + i * ISSUE).collect())
}

/// The issues the player's parliament offers.
pub fn offered(m: &Memory, parliament: usize) -> GResult<Vec<usize>> {
    let issues = issues(m)?;
    let (data, count) =
        (m.ptr(parliament + OFFER + containers::ARRAY_DATA)?, containers::bounded(m.i32(parliament + OFFER + containers::ARRAY_COUNT)?, containers::MOST)?);
    (0..count)
        .map(|i| match issues.get(m.i32(data + i * 4)? as usize) {
            Some(&issue) => Ok(issue),
            None => Err("an issue on offer not in the database".to_string().into()),
        })
        .collect()
}

/// The issue being debated: the debate keeps the issue as the parliament
/// keeps the one enacted.
pub fn debating(m: &Memory, parliament: usize) -> GResult<Option<String>> {
    let debate = m.ptr(parliament + DEBATE)?;
    if debate == 0 {
        return Ok(None);
    }
    let issue = m.ptr(debate + DEBATE_ISSUE)?;
    Ok(if issues(m)?.contains(&issue) { Some(game_string::key(m, issue + ISSUE_KEY)?) } else { None })
}

/// The bribes of the database.
pub fn bribes(m: &Memory) -> GResult<Vec<usize>> {
    let database = m.at(BRIBES);
    let (data, count) = (m.ptr(database + containers::ARRAY_DATA)?, containers::bounded(m.i32(database + containers::ARRAY_COUNT)?, containers::MOST)?);
    Ok((0..count).map(|i| data + i * BRIBE).collect())
}

/// The bribe a seat asks, 0 for none or for one not in the database.
pub fn seat_bribe(m: &Memory, seat: usize) -> GResult<usize> {
    let bribe = m.ptr(seat + SEAT_BRIBE)?;
    Ok(if bribe != 0 && bribes(m)?.contains(&bribe) { bribe } else { 0 })
}

pub fn written_debate(country: Tag, issue: &str) -> String {
    write("start_debate_command", Block::new().tag("country", country.letters()).quoted("which", issue))
}

pub fn written_bribe(country: Tag, province: u32) -> String {
    write("bribe", Block::new().tag("country", country.letters()).word("province", province))
}

pub(super) fn written_reset(country: Tag) -> String {
    write("reset_debate_command", Block::new().tag("country", country.letters()))
}
