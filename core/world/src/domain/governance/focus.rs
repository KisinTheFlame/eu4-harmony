use crate::commands::{write, Block};
use eu4_harmony_core_native::points::{GameFunction, Point};

/// A country's national focus: 0 to 2 a kind of power, 3 none.
pub const FOCUS: usize = 0x2868;
pub const NONE: i32 = 3;
/// Whether the country may change its focus now: `(country, text)`, the
/// text, when not null, given the line saying when it may.
pub const MAY_CHANGE: GameFunction<2> = GameFunction::at(0x3db490);

pub fn points() -> Vec<Point> {
    vec![
        Point::keep(MAY_CHANGE, "40 55 53 56 57 41 56 48 8d 6c 24 90 48 81 ec 70 01 00 00 4c 8b f2 48 8b", "national focus may change"),
        // A focus button asks whether the focus may change, then reads the
        // focus to tell setting it from removing it.
        Point::keep(0xed663fusize, "48 8b cf e8 49 4e 50 ff 84 c0 0f 84 0a 02 00 00 8b 87 68 28 00 00", "focus button").uses(&[FOCUS]),
    ]
}

/// The focus command in its written form: the country by its tag and the
/// focus as a number, 3 for none, as the focus buttons make it.
pub fn written(country: [u8; 3], focus: i32) -> String {
    write("set_national_focus_command", Block::new().tag("country", country).word("power", focus))
}
