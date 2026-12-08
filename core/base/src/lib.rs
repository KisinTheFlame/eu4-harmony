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
pub mod power;
pub mod report;
pub mod runtime;
pub mod settings;
pub mod stack;
pub mod switches;
pub mod troubleshooting;
pub mod zip;

pub use eu4_harmony_manifest::{hosts, pdx};
pub use runtime::{
    api_version, broken_invariant, called_by_game, fatal, game_dir, game_window, guarded, is_hidden, is_sim_thread, is_world_thread, log_panics, main_thread,
    mark_bootstrap, open_fallback_log, open_logs, reopen_log, set_api_version, set_game_dir, set_game_window, set_hidden, set_panic_on_broken_invariant,
    set_session_number, set_sim_thread, set_unattended, sim_thread, since_bootstrap, swap_hidden, thread_id, unattended, Result, MAIN_THREAD, SIM_THREAD,
};

/// Lock-free registry of live framework worker-pool OS thread IDs so
/// `dev::write_watch` can leave framework workers running without depending on
/// `speed` or taking a mutex while suspending threads.
mod workers {
    use std::sync::atomic::{AtomicU32, Ordering};

    const SLOTS: usize = 64;
    static IDS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

    pub struct WorkerThreadGuard(Option<usize>);

    impl WorkerThreadGuard {
        pub fn register(tid: u32) -> Self {
            if tid == 0 {
                return Self(None);
            }
            for (index, slot) in IDS.iter().enumerate() {
                if slot.compare_exchange(0, tid, Ordering::Release, Ordering::Relaxed).is_ok() {
                    return Self(Some(index));
                }
            }
            log_once!("workers: thread registry full ({SLOTS} slots); worker tid {tid} will not be tracked");
            Self(None)
        }
    }

    impl Drop for WorkerThreadGuard {
        fn drop(&mut self) {
            if let Some(index) = self.0 {
                IDS[index].store(0, Ordering::Release);
            }
        }
    }

    pub fn is_worker_thread(tid: u32) -> bool {
        tid != 0 && IDS.iter().any(|slot| slot.load(Ordering::Acquire) == tid)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn worker_thread_guard_registers_and_clears_on_drop() {
            let sentinel = u32::MAX - 17;
            assert!(!is_worker_thread(sentinel));
            {
                let _guard = WorkerThreadGuard::register(sentinel);
                assert!(is_worker_thread(sentinel));
            }
            assert!(!is_worker_thread(sentinel));
        }
    }
}

pub use workers::{is_worker_thread, WorkerThreadGuard};
