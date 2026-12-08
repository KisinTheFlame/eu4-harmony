//! Thin re-export of `eu4-harmony-core-dev`.

pub(crate) use eu4_harmony_core_dev::{
    after_install, fail_startup, frame_tick, install_probes, installed_points, load, new_session, points, repair_switches, report_lines, session_ended,
    speed_switches, test_notice, world_reset,
};
#[cfg(feature = "dev")]
pub(crate) use eu4_harmony_core_dev::{answer_memory, answer_performance, grow_pages, grow_pages_on_menu};
