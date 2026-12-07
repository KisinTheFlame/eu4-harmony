//! Thin core-side re-export shim over [`eu4_harmony_core_render`], keeping
//! `crate::render::*` paths unchanged across the core while `core/render`
//! compiles as an independent workspace crate.

pub(crate) use eu4_harmony_core_render::{d3d9, drawing, hidden, input, points, present, screenshot, set_frame_hooks, window_input, FrameHooks};
