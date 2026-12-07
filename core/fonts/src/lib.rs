//! Shared system-font rasterization, shelf-atlas packing, and text-tone curves
//! used by both game Unicode rendering (`eu4-harmony-core-text`) and the
//! framework overlay UI (`framework_ui`). Depends only on `eu4-harmony-core-base`
//! (zero `native` game hooks).

#[macro_use]
extern crate eu4_harmony_core_base;

pub mod atlas;
pub mod system_font;
pub mod tone;
