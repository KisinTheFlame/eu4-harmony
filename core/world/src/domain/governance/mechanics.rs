use crate::commands::{write, Block};
use crate::{conditions, Country, GResult, Tag};
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};

/// The government's mechanics, a `std::vector` of their states: each the
/// mechanic's definition and the country it is of.
pub const STATES: usize = 0x20;
pub mod state {
    pub const DEFINITION: usize = 0x10;
}
/// A mechanic's definition: its token and key, its powers and its
/// interactions, the game's arrays of pointers to them.
pub mod definition {
    pub const TOKEN: usize = 0x8;
    pub const KEY: usize = 0x10;
    pub const POWERS: usize = 0xc0;
    pub const INTERACTIONS: usize = 0xd8;
}
/// A power's definition: its token and key, its bounds in thousandths, and
/// its scaled modifiers and its reverse scaled ones, the game's arrays of
/// [`ENTRY`]-byte entries; a range modifier is a scaled one marked so.
pub mod power {
    pub const TOKEN: usize = 0x8;
    pub const KEY: usize = 0x10;
    pub const GUI: usize = 0x30;
    pub const BEFORE: usize = 0x112;
    pub const MIN: usize = 0x58;
    pub const MAX: usize = 0x5c;
    pub const SCALED: usize = 0x70;
    pub const REVERSE: usize = 0x88;
}
/// A scaled modifier: its conditions, a content trigger at its start; its
/// modifiers, a set of (modifier, thousandths) pairs; where it starts and
/// ends applying, in thousandths of the power; whether it applies whole
/// outside them; whether it is a range modifier.
pub mod entry {
    pub const STRIDE: usize = 0x280;
    pub const MODIFIERS: usize = 0x78;
    pub const PAIRS: usize = 0x58;
    pub const PAIR_COUNT: usize = 0x64;
    pub const START: usize = 0x270;
    pub const END: usize = 0x274;
    pub const EXTEND: usize = 0x278;
    pub const RANGE: usize = 0x279;
}
/// An interaction: its token and key, the power its cost is paid in (its
/// token, 0 for none) and the cost in thousandths, its conditions for being
/// used and for being offered, and the token its cooldown is kept under (0:
/// its own).
pub mod interaction {
    pub const TOKEN: usize = 0x8;
    pub const KEY: usize = 0x30;
    pub const CENTER: usize = 0x90;
    pub const COST_POWER: usize = 0x94;
    pub const COST: usize = 0x98;
    pub const TRIGGER: usize = 0xa0;
    pub const POTENTIAL: usize = 0x108;
    pub const COOLDOWN: usize = 0x1ac;
}
/// The country's cooldowns, a `std::vector` of (token, date) pairs.
pub const COOLDOWNS: usize = 0xeb8;
/// `(state, power token)`: the state's entry of the power, its value in
/// thousandths at [`VALUE`]; null when it has none.
pub const POWER: GameFunction<2> = GameFunction::at(0x7bc0c0);
pub const VALUE: usize = 0x20;
/// `(interaction, state, reasons or null) -> bool`: whether the country may
/// use the interaction now, writing the government view's reasons why not:
/// its conditions for being offered, its cost, its cooldown, its trigger.
pub const MAY_USE: GameFunction<3> = GameFunction::at(0x7b6ab0);
/// `(interaction, out, country) -> out` and `(power, out, country) -> out`:
/// the name the government view gives it.
pub const INTERACTION_NAME: GameFunction<3> = GameFunction::at(0x7b5df0);
pub const POWER_NAME: GameFunction<3> = GameFunction::at(0x7b4b00);
pub const COST: GameFunction<3> = GameFunction::at(0x7b6430);
pub const EFFECT: GameFunction<3> = GameFunction::at(0x7b6670);
pub const BUTTON_TIP: GameFunction<3> = GameFunction::at(0x7b67c0);
pub const POWER_TIP: GameFunction<2> = GameFunction::at(0x7baa50);
/// How many mechanics, powers, entries and pairs are read at most.
pub const MOST: usize = 1_000;

pub fn points() -> Vec<Point> {
    vec![
        // The interaction command's check finds the mechanic's state among
        // the government's and the interaction among the definition's.
        Point::keep(0x2bfdadusize, "48 8b 88 20 14 00 00 4c 8b 41 28 48 8b 51 20", "government mechanic states").uses(&[Country::GOVERNMENT, STATES]),
        Point::keep(0x2bfdc5usize, "4c 8b 12 41 8b 41 58 49 8b 4a 10 39 41 08", "mechanic definition token").uses(&[state::DEFINITION, definition::TOKEN]),
        Point::keep(0x2bfddbusize, "48 8b 81 e0 00 00 00 48 63 89 ec 00 00 00", "mechanic interactions")
            .uses(&[definition::INTERACTIONS + containers::ARRAY_DATA, definition::INTERACTIONS + containers::ARRAY_COUNT]),
        Point::keep(0x7bbab0usize, "49 8b 46 10 48 8b 88 c8 00 00 00 48 63 80 d4 00 00 00", "mechanic powers")
            .uses(&[definition::POWERS + containers::ARRAY_DATA, definition::POWERS + containers::ARRAY_COUNT]),
        // The interaction's constructor copies the mechanic's key and its own.
        Point::keep(0x7b5930usize, "49 8d 50 10", "mechanic key").uses(&[definition::KEY]),
        Point::keep(0x7b599fusize, "48 8d 4f 30", "interaction key").uses(&[interaction::KEY]),
        Point::keep(0x13b41f3usize, "80 be 90 00 00 00 00", "interaction button centering").uses(&[interaction::CENTER]),
        // The interaction check: its offer, cooldown, cost and trigger.
        Point::keep(0x7b6afausize, "48 8d 8b 08 01 00 00", "interaction potential").uses(&[interaction::POTENTIAL]),
        Point::keep(0x7b6b34usize, "44 8b 83 ac 01 00 00", "interaction cooldown token").uses(&[interaction::COOLDOWN]),
        Point::keep(0x7b6b6busize, "4c 8b 89 c0 0e 00 00 48 8b 89 b8 0e 00 00", "country cooldowns").uses(&[COOLDOWNS]),
        Point::keep(0x7b6e8eusize, "48 8b 83 a0 00 00 00", "interaction trigger").uses(&[interaction::TRIGGER]),
        Point::keep(0x7b6f7ausize, "8b 91 94 00 00 00", "interaction cost power").uses(&[interaction::COST_POWER]),
        Point::keep(0x7b6f9cusize, "8b 58 20 3b 9e 98 00 00 00", "power value and interaction cost").uses(&[VALUE, interaction::COST]),
        // The power's reader: its bounds; its constructor: its key.
        Point::keep(0x7b3f8cusize, "48 8d 51 58", "power min").uses(&[power::MIN]),
        Point::keep(0x7b3f77usize, "48 8d 51 5c", "power max").uses(&[power::MAX]),
        Point::keep(0x7b79b9usize, "48 8d 4f 10 e8", "power key").uses(&[power::KEY]),
        // The powers' scaled modifiers, as the mechanic adds them up.
        Point::keep(0x7b9bb4usize, "48 8b 77 78 48 89 74 24 28 48 63 87 84 00 00 00", "power scaled modifiers")
            .uses(&[power::SCALED + containers::ARRAY_DATA, power::SCALED + containers::ARRAY_COUNT]),
        Point::keep(0x7ba2c5usize, "4c 8b b7 90 00 00 00 48 63 87 9c 00 00 00", "power reverse scaled modifiers")
            .uses(&[power::REVERSE + containers::ARRAY_DATA, power::REVERSE + containers::ARRAY_COUNT]),
        Point::keep(0x7b9c2busize, "4c 8d 6e 78", "scaled modifier set").uses(&[entry::MODIFIERS]),
        Point::keep(0x7b9d93usize, "41 39 7d 64", "scaled modifier pair count").uses(&[entry::PAIR_COUNT]),
        Point::keep(0x7b9db0usize, "49 8b 7d 58", "scaled modifier pairs").uses(&[entry::PAIRS]),
        Point::keep(0x7b9e87usize, "80 be 79 02 00 00 00", "range modifier").uses(&[entry::RANGE]),
        Point::keep(0x7b9e94usize, "8b 96 74 02 00 00 44 8b 86 70 02 00 00", "scaled modifier span").uses(&[entry::START, entry::END]),
        Point::keep(0x7ba01dusize, "0f b6 86 78 02 00 00", "scaled modifier beyond its span").uses(&[entry::EXTEND]),
        Point::keep(POWER, "89 54 24 10 53 48 83 ec 20 44 8b d2 4c 8d 4c 24 30 48 8b d9", "mechanic power"),
        Point::keep(MAY_USE, "48 89 5c 24 10 48 89 74 24 18 55 57 41 54 41 56 41 57 48 8d ac 24 20 fe", "may use an interaction"),
        Point::keep(INTERACTION_NAME, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 48 8d ac 24 b0 fc ff ff", "interaction name"),
        Point::keep(0x13b631d, "41 0f b6 83 12 01 00 00", "power before interaction groups").uses(&[power::BEFORE]),
        Point::keep(0x13b4c77, "48 83 c2 30", "power window template").uses(&[power::GUI]),
        Point::keep(COST, "48 89 5c 24 08 48 89 74 24 18 48 89 54 24 10", "interaction cost text"),
        Point::keep(EFFECT, "48 89 5c 24 18 48 89 74 24 20 48 89 54 24 10", "interaction effect text"),
        Point::keep(BUTTON_TIP, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20", "interaction tooltip"),
        Point::keep(POWER_TIP, "48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57", "mechanic power tooltip"),
        Point::keep(POWER_NAME, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55 48 8d ac 24 b0 fc ff ff", "power name"),
    ]
}

/// The states of the player's government's mechanics.
pub fn states(m: &Memory, country: Country) -> GResult<Vec<usize>> {
    let government = country.government(m)?;
    if government == 0 {
        return Ok(Vec::new());
    }
    Ok(containers::pointers(m, government + STATES, MOST)?)
}

/// The interactions the mechanic of `definition` offers the player: those
/// whose conditions for being offered hold.
pub fn interactions(m: &Memory, player: Tag, definition: usize) -> GResult<Vec<usize>> {
    let mut offered = Vec::new();
    for at in containers::array(m, definition + self::definition::INTERACTIONS, MOST)? {
        if conditions::holds(m, at + interaction::POTENTIAL, player, 0)? {
            offered.push(at);
        }
    }
    Ok(offered)
}

/// The interaction command, the mechanic and the interaction by their keys.
pub fn written(country: Tag, mechanic: &str, interaction: &str) -> String {
    write("government_interaction_command", Block::new().tag("country", country.letters()).word("parent", mechanic).word("index", interaction))
}
