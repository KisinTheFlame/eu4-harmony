//! Thin core-side adapter over [`eu4_harmony_core_base`]: re-exports the
//! shared process-level foundation, keeps capability `status` (which shares
//! `eu4_harmony_remote` types) and `update_notes` (which reads
//! `core/release_notes.json` via `serde_json`) local to `core` so
//! `eu4-harmony-core-base` stays decoupled from `eu4-harmony-remote` and
//! `serde`, and registers build-specific metadata (`API_VERSION`, `dev`
//! localisation, `dev-test-games` invariant panics) at bootstrap.

pub(crate) mod status;
pub(crate) mod update_notes;

pub(crate) use eu4_harmony_core_base::{
    broken_invariant, called_by_game, cost, fatal, game_dir, game_window, guarded, heap, hosts, icu, is_hidden, is_sim_thread, is_world_thread, lang, loc, log,
    log_panics, main_thread, mark_bootstrap, mods, notice, open_fallback_log, open_logs, paths, pdx, reopen_log, report, set_api_version, set_game_dir,
    set_game_window, set_hidden, set_session_number, set_sim_thread, set_unattended, settings, sim_thread, since_bootstrap, swap_hidden, thread_id,
    troubleshooting, unattended, zip, Result, MAIN_THREAD, SIM_THREAD,
};
#[cfg(feature = "dev")]
pub(crate) use eu4_harmony_core_base::{runtime, stack};

/// What this build is, appended after the version and API version in logs and
/// the startup report; `None` for a player build.
pub(crate) fn build_label() -> Option<&'static str> {
    #[cfg(feature = "dev")]
    return Some("developer build");
    #[cfg(all(feature = "dev-test-games", not(feature = "dev")))]
    return Some("test games' pipes");
    #[cfg(not(feature = "dev-test-games"))]
    return None;
}

/// Registers core-level build metadata with [`eu4_harmony_core_base`] at the
/// start of bootstrap: API version, `dev-test-games` broken-invariant panics,
/// and developer-only localisation texts.
pub(crate) fn init_runtime() {
    set_api_version(eu4_harmony_remote::API_VERSION);
    #[cfg(feature = "dev-test-games")]
    eu4_harmony_core_base::set_panic_on_broken_invariant(true);
    init_dev_loc();
}

/// Developer-only framework localisation sources (`dev` builds only).
#[cfg(feature = "dev")]
pub(crate) fn init_dev_loc() {
    loc::register_extra_framework_sources(&[
        include_str!("../../localisation/dev/eu4harmony_dev_l_english.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_french.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_german.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_spanish.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_simp_chinese.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_trad_chinese.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_japanese.yml"),
        include_str!("../../localisation/dev/eu4harmony_dev_l_korean.yml"),
    ]);
}

#[cfg(not(feature = "dev"))]
pub(crate) fn init_dev_loc() {}

/// Lock-free registry of live framework worker-pool OS thread IDs so
/// `dev::write_watch` can leave framework workers running without depending on
/// `speed` or taking a mutex while suspending threads.
#[cfg(feature = "dev")]
mod workers {
    use std::sync::atomic::{AtomicU32, Ordering};

    const SLOTS: usize = 64;
    static IDS: [AtomicU32; SLOTS] = [const { AtomicU32::new(0) }; SLOTS];

    pub(crate) struct WorkerThreadGuard(Option<usize>);

    impl WorkerThreadGuard {
        pub(crate) fn register(tid: u32) -> Self {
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

    pub(crate) fn is_worker_thread(tid: u32) -> bool {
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

#[cfg(feature = "dev")]
pub(crate) use workers::{is_worker_thread, WorkerThreadGuard};
