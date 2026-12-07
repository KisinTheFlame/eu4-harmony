//! Thin core-side re-export shim over [`eu4_harmony_core_world`], keeping
//! `crate::world::*` paths unchanged across the core while `core/world`
//! compiles as an independent workspace crate.

pub(crate) use eu4_harmony_core_world::*;
