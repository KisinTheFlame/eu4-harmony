//! Thin core-side re-export shim over [`eu4_harmony_core_fonts`], keeping
//! `crate::fonts::*` paths uniform with the other extracted core crates.

pub(crate) use eu4_harmony_core_fonts::{atlas, system_font, tone};
