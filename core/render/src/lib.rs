//! Presentation and rendering infrastructure: Direct3D 9 device primitives,
//! the separate drawing thread (presentation lock, crossings, deferred calls),
//! `Present`/`Reset` orchestration, hidden-window visibility control, virtual
//! input playback, GPU screenshot readback, and the Win32 `WndProc` hook.

#[macro_use]
extern crate eu4_harmony_core_base;
#[macro_use]
extern crate eu4_harmony_core_native;

pub mod d3d9;
pub mod drawing;
pub mod hidden;
pub mod input;
pub mod present;
pub mod screenshot;
pub mod window_input;

pub use present::{set_hooks as set_frame_hooks, FrameHooks};

use eu4_harmony_core_native::points::Point;

pub fn points() -> Vec<Point> {
    let mut all = present::points();
    all.extend(input::points());
    all.extend(hidden::points());
    all
}
