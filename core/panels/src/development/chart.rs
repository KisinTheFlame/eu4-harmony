//! The line chart copies the value and RGB channels from each sample.
//! Its scale is twice the peak, with a minimum range of two.
use super::{GameFunction, Point, Result, WidgetPass};

const GRAPH: usize = 0x360;
const SCALE: usize = 0x1f0;
const UPDATE: GameFunction<2> = GameFunction::at(0x158d830);
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xec09edusize, "ff 92 60 03 00 00", "Get the inflation chart from an icon").uses(&[GRAPH]),
        Point::keep(0x158da20usize, "f3 0f 11 89 f0 01 00 00 c3", "Inflation chart value range").uses(&[SCALE]),
        Point::keep(UPDATE, "48 89 5c 24 18 55 41 54 41 55 41 56 41 57 48 81 ec 80 00 00 00", "Copy chart samples"),
        Point::keep(0x158d92ausize, "48 63 0c 1f", "Read a fixed-point chart sample"),
        Point::keep(0x158d8edusize, "f3 0f 10 7c 1f 18 0f 28 c8 f3 44 0f 10 44 1f 1c f3 44 0f 10 4c 1f 20", "Chart sample RGB channels"),
        Point::keep(0x158d964usize, "48 83 c7 30", "Chart sample stride"),
    ]
}

#[repr(C)]
struct Sample {
    value: i32,
    unused: [u8; 20],
    rgb: [f32; 3],
    tail: [u8; 12],
}
const _: () = assert!(size_of::<Sample>() == 0x30 && std::mem::offset_of!(Sample, rgb) == 0x18);
fn scale(history: &[i32]) -> f32 {
    history.iter().copied().max().unwrap_or(0).max(1000) as f32 / 1000.0 * 2.0
}
pub(super) fn show(w: &WidgetPass, object: usize, history: &[i32]) -> Result<()> {
    let chart = w.call(object, GRAPH, &[object])?;
    if chart == 0 {
        return Ok(());
    }
    let values = history.iter().map(|&value| Sample { value, unused: [0; 20], rgb: [1., 0., 0.], tail: [0; 12] }).collect::<Vec<_>>();
    let span = values.as_ptr_range();
    let vector = [span.start, span.end, span.end];
    w.m.write(chart + SCALE, &scale(history).to_ne_bytes())?;
    UPDATE.call(w.m, [chart, vector.as_ptr() as usize])?;
    w.changed.set(true);
    w.check()
}
#[test]
fn range_matches_the_native_scale_floor() {
    assert_eq!(scale(&[]), 2.);
    assert_eq!(scale(&[-1000, 400, 1000]), 2.);
    assert_eq!(scale(&[3250, 1234]), 6.5);
}
