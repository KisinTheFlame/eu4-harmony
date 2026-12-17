//! Only owned values cross from the world reader to the row calculation.
mod capture;
mod native;
mod rows;

use super::{Page, Tag};
use eu4_harmony_core_native::points::Point;
pub(super) use rows::{Request, Selection};

pub(super) fn points() -> Vec<Point> {
    let mut points = native::points();
    points.extend(capture::points());
    points
}
