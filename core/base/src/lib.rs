//! Process-level foundation for `eu4-harmony-core` with zero dependencies on
//! game-specific modules or `eu4-harmony-remote`: logging, paths, settings
//! persistence, localisation, mod discovery, notices, troubleshooting archive
//! collection, zip utilities, and core runtime primitives.

#[macro_use]
pub mod log;
pub mod cost;
pub mod heap;
pub mod icu;
pub mod lang;
pub mod loc;
pub mod mods;
pub mod notice;
pub mod paths;
pub mod report;
pub mod runtime;
pub mod settings;
pub mod stack;
pub mod troubleshooting;
pub mod zip;

pub use eu4_harmony_manifest::{hosts, pdx};
pub use runtime::{
    api_version, broken_invariant, called_by_game, fatal, game_dir, game_window, guarded, is_hidden, is_sim_thread, is_world_thread, log_panics, main_thread,
    mark_bootstrap, open_fallback_log, open_logs, reopen_log, set_api_version, set_game_dir, set_game_window, set_hidden, set_panic_on_broken_invariant,
    set_session_number, set_sim_thread, set_unattended, sim_thread, since_bootstrap, swap_hidden, thread_id, unattended, Result, MAIN_THREAD, SIM_THREAD,
};
