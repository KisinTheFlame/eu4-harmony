use eu4_harmony_core_native::objects::world::decision::ORDER;
use eu4_harmony_core_native::points::Point;
pub const MAJOR: usize = 0x20c;

pub fn points() -> Vec<Point> {
    vec![
        // The decisions view walks the vector, asks `potential` then `allow`
        // (each a content trigger's children, at its `+8` and `+0x14`), and
        // sorts out the major ones.
        Point::keep(0xfcb295usize, "e8 c6 ce 4b ff 48 83 c0 10", "decisions view's walk").uses(&[ORDER]),
        Point::keep(0xfcb2f6usize, "49 8b 76 38 49 63 46 44", "decisions view's potential"),
        Point::keep(0xfcb33busize, "49 8b b6 b0 00 00 00 49 63 86 bc 00 00 00", "decisions view's allow"),
        Point::keep(0xfcb376usize, "41 80 be 0c 02 00 00 00", "decisions view's major").uses(&[MAJOR]),
    ]
}
