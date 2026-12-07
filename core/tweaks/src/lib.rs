//! Standalone vanilla behavior tweaks: achievement rules, customizable game
//! speeds, music loudness and volume curve, and smooth camera zoom.

#[macro_use]
extern crate eu4_harmony_core_base;
#[macro_use]
extern crate eu4_harmony_core_native;

pub mod achievements;
pub mod camera_zoom;
pub mod game_speed;
mod main_thread;
pub mod sound;

use eu4_harmony_core_native::points::Point;

pub fn points() -> Vec<Point> {
    let mut all = achievements::points();
    all.extend(game_speed::points());
    all.extend(sound::points());
    all.extend(camera_zoom::points());
    all.extend(main_thread::points());
    all
}
