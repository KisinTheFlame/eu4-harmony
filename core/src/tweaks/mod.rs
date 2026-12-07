//! Thin core-side re-export shim over [`eu4_harmony_core_tweaks`], keeping
//! `crate::tweaks::*` paths unchanged across the core while `core/tweaks`
//! compiles as an independent workspace crate.

pub(crate) use eu4_harmony_core_tweaks::{achievements, camera_zoom, game_speed, points, sound};
