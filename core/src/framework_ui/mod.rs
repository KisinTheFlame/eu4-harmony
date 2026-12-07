//! Thin core-side re-export shim over [`eu4_harmony_core_framework_ui`],
//! keeping `crate::framework_ui::*` paths unchanged across the core while
//! `core/framework_ui` compiles as an independent workspace crate.

#[cfg(feature = "dev")]
pub(crate) use eu4_harmony_core_framework_ui::answer_debug;
pub(crate) use eu4_harmony_core_framework_ui::{
    device_reset, frame, handle_input, main_menu_frame, modal, mods_window, set_hooks, software, still, tooltip_at, update_notes, widgets, FrameworkUiHooks,
    NOTICE_WIDTH,
};
