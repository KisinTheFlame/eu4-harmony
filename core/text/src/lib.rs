//! Game text rendering and phrasing: built-in Unicode engine (glyph pages,
//! system fonts, edit boxes, map names) and localised game wording (dates,
//! battles, names).

#[macro_use]
extern crate eu4_harmony_core_base;
#[macro_use]
extern crate eu4_harmony_core_native;

pub mod unicode;
pub mod wording;

use eu4_harmony_core_native::points::Point;

pub fn points() -> Vec<Point> {
    let mut all = unicode::points();
    all.extend(wording::points());
    all
}
