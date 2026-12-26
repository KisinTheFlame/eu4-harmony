//! Diplomatic slot counts and the trade league field.
use super::{text, GameText};
use crate::GResult;
use eu4_harmony_core_native::points::Point;

pub(in crate::domain) const LEAGUE: usize = 0x1948;
pub(super) fn points() -> Vec<Point> {
    vec![Point::keep(0x36aa2a, "4d 8b a5 48 19 00 00 49 8b 44 24 28 49 2b 44 24 20", "trade league membership range").uses(&[LEAGUE])]
}

pub(super) fn slots(used: i32, limit: i32) -> GResult<GameText> {
    text(format!("{used}/{limit}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supported_count_can_exceed_the_limit() {
        for (used, limit, expected) in [(0, 0, "0/0"), (1, 4, "1/4"), (7, 4, "7/4")] {
            assert_eq!(slots(used, limit).unwrap().as_bytes(), expected.as_bytes());
        }
    }
}
