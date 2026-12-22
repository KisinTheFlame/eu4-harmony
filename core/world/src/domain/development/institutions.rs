use crate::Country;

use eu4_harmony_core_native::points::{GameFunction, Point};

/// `(country, institution, reasons, with the cost) -> bool`: whether the
/// country may embrace the institution, writing why not into the
/// `std::string` reasons, as the institutions view and the command's check
/// ask it.
pub const CAN_EMBRACE: GameFunction<4> = GameFunction::at(0x3f6340);
/// `(country, out, institution, province or null)`: what embracing the
/// institution costs the country, i32 thousandths of a ducat into `out`.
pub const COST: GameFunction<4> = GameFunction::at(0x3f6b50);
/// `(country, out, institution, null)`: how much of the country's
/// development has the institution, i32 thousandths into `out`.
pub const SHARE: GameFunction<4> = GameFunction::at(0x3f5510);
pub const MOST: usize = 1_000;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(CAN_EMBRACE, "48 89 5c 24 08 48 89 74 24 18 48 89 7c 24 20 55", "embrace institution check"),
        Point::keep(COST, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "institution embrace cost"),
        Point::keep(SHARE, "4c 89 4c 24 20 4c 89 44 24 18 48 89 54 24 10 48 89 4c 24 08", "institution share of development"),
        // The country's save writer writes the embraced institutions.
        Point::keep(0x2dc992usize, "4d 8d 87 68 0c 00 00 ba 47 34 00 00", "embraced institutions").uses(&[Country::EMBRACED]),
    ]
}
