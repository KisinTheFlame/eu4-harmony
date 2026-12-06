//! Thin core-side re-export shim over [`eu4_harmony_core_repairs`], keeping
//! `crate::repairs::*` paths unchanged across the core while `core/repairs`
//! compiles as an independent workspace crate.

pub(crate) use eu4_harmony_core_repairs::{
    after_history, around_in_process_reset, configure, first_frame_after_reset, main_menu_shown, points, world_reset, Config,
};
