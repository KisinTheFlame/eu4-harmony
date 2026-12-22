use eu4_harmony_core_native::points::Point;

/// The spending that boosts a faction: its first value the faction type's
/// index, paid in the monarch points of the faction type's kind.
pub const BOOST_FACTION: i32 = 23;
/// The country's factions, a list: each entry's faction type, its influence
/// and the next entry.
pub const FACTIONS: usize = 0x2198;
pub const ENTRY_TYPE: usize = 0x10;
pub const ENTRY_INFLUENCE: usize = 0x18;
pub const ENTRY_NEXT: usize = 0x28;
/// The most influence a faction has, i32 thousandths of a percent: the
/// spend_power command's check refuses a boost there.
pub const MOST_INFLUENCE: i32 = 100_000;
/// A faction type's content key, a `std::string`, its name's localisation
/// key too; its index, the spending's first value; its kind of monarch
/// points, 0 administrative, 1 diplomatic, 2 military.
pub const TYPE_KEY: usize = 0x10;
pub const TYPE_INDEX: usize = 0x238;
pub const TYPE_POWER: usize = 0x448;
pub const MOST: usize = 64;

pub(super) fn points() -> Vec<Point> {
    vec![
        // The spend_power command's check for a boost: the faction among
        // the country's, by its type, refused at the most influence.
        Point::keep(
            0x94f710usize,
            "48 8b 8f 98 21 00 00 48 85 c9 0f 84 e3 02 00 00 48 39 41 10 74 0e 48 8b 49 28 48 85 c9 75 f1 e9 cf 02 00 00 81 79 18 a0 86 01 00",
            "faction boost check",
        )
        .uses(&[FACTIONS, ENTRY_TYPE, ENTRY_NEXT, ENTRY_INFLUENCE, MOST_INFLUENCE as usize]),
        // The panel's button builds the spending from the faction's type:
        // its index, then its kind of points.
        Point::keep(0x10c4340usize, "48 8b 42 10 8b 88 38 02 00 00 89 4c 24 38 48 8b 42 10 4c 63 80 48 04 00 00", "faction boost spending")
            .uses(&[TYPE_INDEX, TYPE_POWER]),
        // The panel names the faction by its type's key.
        Point::keep(0x10c3c4busize, "48 8b 86 38 01 00 00 48 8b 50 10 48 83 c2 10", "faction type key").uses(&[TYPE_KEY]),
    ]
}
