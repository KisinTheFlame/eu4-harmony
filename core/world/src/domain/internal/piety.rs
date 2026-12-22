use crate::{
    commands::{write, Block},
    Country, GResult, Tag,
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
/// A religion's byte that says it uses piety.
pub const RELIGION_USES_PIETY: usize = 0x114;
/// `(country, text) -> bool`: whether the country may enforce faithful
/// adherence now, its piety far enough toward Legalism and the action not
/// used in the last years, writing the view's lines into the `std::string`
/// text when it is not null (when it may, its line of what the action
/// does).
pub const MAY_ENFORCE: GameFunction<2> = GameFunction::at(0x3e5030);
/// The same for calling on religious followers, toward Mysticism.
pub const MAY_CALL: GameFunction<2> = GameFunction::at(0x3e5560);
/// How far an action moves piety toward the other end, i32 thousandths of
/// the scale's half (`PIETY_COST`).
pub const PIETY_COST: usize = 0x233dcc0;

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(
            MAY_ENFORCE,
            "48 89 5c 24 10 48 89 74 24 20 55 57 41 54 41 56 41 57 48 8d 6c 24 80 48 81 ec 80 01 00 00 48 8b f2 48 8b f9",
            "may enforce faithful adherence",
        ),
        Point::keep(
            MAY_CALL,
            "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 30 ff ff ff 48 81 ec d0 01 00 00 4c 8b f2 48 8b",
            "may call on religious followers",
        ),
        // The checks first ask the religion whether it uses piety.
        Point::keep(0x3e5596usize, "44 38 a0 14 01 00 00", "religion uses piety").uses(&[RELIGION_USES_PIETY]),
        // The view's line of what calling on followers does: the cost, in
        // percent.
        Point::keep(0x3e5c7busize, "6b 05 3e 80 f5 01 64", "piety action cost").uses(&[PIETY_COST]),
        // The commands' checks: the country by the tag their members hold.
        Point::keep(0xc1370usize, "48 89 5c 24 08 57 48 83 ec 20 48 8b 41 50 48 c1 e8 20", "use_high_piety check"),
        Point::keep(0xc1250usize, "48 83 ec 28 48 8b 41 50 33 d2 48 c1 e8 20", "use_low_piety check"),
    ]
}

/// Whether the player's religion uses piety.
pub fn uses_piety(m: &Memory, country: Country) -> GResult<bool> {
    match country.state_religion(m)? {
        None => Ok(false),
        Some(religion) => Ok(religion.read_at::<bool>(m, RELIGION_USES_PIETY)?),
    }
}

/// The command of either action: the country, as their members hold it.
pub fn text(command: &str, country: Tag) -> String {
    write(command, Block::new().block("members", Block::new().tag("dummy", country.letters())))
}
