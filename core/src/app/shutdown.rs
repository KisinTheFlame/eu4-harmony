//! Coordinated shutdown cleanup and phase timing across `eu4.exe`'s teardown.
//!
//! After `CApplication::Run` (`0x14c2d00`) returns, `eu4.exe`'s `main`
//! (`0x8757e0`) clears the active idler (`0x20f9d0`), nulls its
//! `unique_ptr<CEU4Application>` (`[rsp+0x60] = 0` at `0x87823d`, deliberately
//! skipping `CEU4Application::~CEU4Application` / `GfxReleaseDevice` /
//! `CApplication::~CApplication` on normal exit), and then tears down the
//! remaining runtime subsystems in order:
//!
//! 1. `EOS_Shutdown` wrapper (`0x169a270`);
//! 2. `CContextOwner::~CContextOwner` (`0x1565270`, `SDL_CloseAudioDevice` and
//!    `POPS_Shutdown`);
//! 3. `SteamAPI_Shutdown()`, token table teardown (`0x170d910`), and
//!    `PHYSFS_deinit` wrapper (`0x1714a60`).
//!
//! Observing these three milestones ensures:
//! - `drawing::stop()` ensures the simulation thread has exited even if
//!   `CApplication::Run` returned outside `app_frame_after`;
//! - every Direct3D 9 COM object held by Harmony (`framework_ui`, `screenshot`
//!   including its cached system-memory staging surface, `flag_atlas`, and any
//!   remaining `text::unicode` pages) is released on the main thread right
//!   before `EOS_Shutdown` instead of being left alive into `ExitProcess`
//!   (avoiding D3D9 / Steam Overlay teardown under the Windows loader lock);
//! - `window_input`'s subclass switches to passthrough (and restores
//!   `GWLP_WNDPROC` when topmost) before `SDL_DestroyWindow` (on restart) and
//!   before `EOS_Shutdown` / `ExitProcess` (on normal exit);
//! - background threads (`music` PhysFS reads, `ui-tex` preload workers,
//!   `eu4-harmony saves` compression, `harmony-trigger-free`, and
//!   `harmony-dir-watch`) drain cleanly before `PHYSFS_deinit` and
//!   `ExitProcess`;
//! - each teardown stage's wall time is logged to `core.log` so future shutdown
//!   stalls pinpoint the exact phase immediately.
use eu4_harmony_core_native::hooks::Call;
use eu4_harmony_core_native::points::Point;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// `eu4.exe`'s `EOS_Shutdown` wrapper (`0x169a270`, 0 args).
const EOS_SHUTDOWN: usize = 0x169a270;
/// `CContextOwner::~CContextOwner` (`0x1565270`, 1 arg: context owner), which
/// closes SDL audio and runs `POPS_Shutdown`.
const CONTEXT_OWNER_DESTROY: usize = 0x1565270;
/// `PHYSFS_deinit` wrapper (`0x1714a60`, 0 args), called after
/// `SteamAPI_Shutdown` and token teardown.
const PHYSFS_DEINIT: usize = 0x1714a60;

/// Maximum time shutdown waits for an in-flight screenshot pixel copyout
/// before leaving the locked surface intact.
const SCREENSHOT_DRAIN_LIMIT: Duration = Duration::from_secs(2);
/// Maximum time shutdown waits for in-flight music PhysFS reads before
/// `PHYSFS_deinit`.
const SOUND_DRAIN_LIMIT: Duration = Duration::from_secs(2);
/// Maximum time shutdown waits for in-flight UI texture preload workers before
/// `PHYSFS_deinit`.
const UI_TEXTURE_DRAIN_LIMIT: Duration = Duration::from_secs(2);
/// Maximum time shutdown waits for an in-flight background save compression
/// (such as an ironman exit save) before `ExitProcess`.
const SAVE_DRAIN_LIMIT: Duration = Duration::from_secs(15);

#[derive(Default)]
struct PhaseClock {
    shutdown_started: Option<Instant>,
    eos_started: Option<Instant>,
    context_started: Option<Instant>,
    context_finished: Option<Instant>,
    physfs_started: Option<Instant>,
}

impl PhaseClock {
    fn mark_started(&mut self, now: Instant) {
        self.shutdown_started.get_or_insert(now);
    }

    fn begin_eos(&mut self, now: Instant) {
        self.mark_started(now);
        self.eos_started = Some(now);
    }

    fn finish_eos(&mut self, now: Instant) -> Option<Duration> {
        self.eos_started.take().map(|t| now.saturating_duration_since(t))
    }

    fn begin_context(&mut self, now: Instant) {
        self.mark_started(now);
        self.context_started = Some(now);
    }

    fn finish_context(&mut self, now: Instant) -> Option<Duration> {
        self.context_finished = Some(now);
        self.context_started.take().map(|t| now.saturating_duration_since(t))
    }

    fn take_steam_gap(&mut self, now: Instant) -> Option<Duration> {
        self.mark_started(now);
        self.context_finished.take().map(|t| now.saturating_duration_since(t))
    }

    fn begin_physfs(&mut self, now: Instant) {
        self.mark_started(now);
        self.physfs_started = Some(now);
    }

    fn finish_physfs(&mut self, now: Instant) -> (Option<Duration>, Option<Duration>) {
        let physfs = self.physfs_started.take().map(|t| now.saturating_duration_since(t));
        let total = self.shutdown_started.map(|t| now.saturating_duration_since(t));
        (physfs, total)
    }
}

static CLOCK: Mutex<PhaseClock> =
    Mutex::new(PhaseClock { shutdown_started: None, eos_started: None, context_started: None, context_finished: None, physfs_started: None });

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn eos_before(_: &mut Call) {
    eu4_harmony_core_base::guarded("shutdown: eos before", || {
        let cleanup_started = Instant::now();
        CLOCK.lock().unwrap_or_else(|e| e.into_inner()).mark_started(cleanup_started);

        eu4_harmony_core_render::drawing::stop();
        eu4_harmony_core_tweaks::sound::begin_shutdown();
        eu4_harmony_core_speed::loading::ui_textures::begin_shutdown();

        eu4_harmony_core_interface::tooltips::clear();
        eu4_harmony_core_framework_ui::device_reset();
        if !eu4_harmony_core_render::screenshot::shutdown(SCREENSHOT_DRAIN_LIMIT) {
            log!("shutdown: in-flight screenshot copyout did not finish within {:.0} ms; leaving locked surface intact", ms(SCREENSHOT_DRAIN_LIMIT));
        }
        eu4_harmony_core_render::d3d9::clear_device();
        eu4_harmony_core_speed::loading::flag_atlas::on_device_reset();
        let leftover_pages = eu4_harmony_core_text::unicode::release_d3d9();
        let _ = eu4_harmony_core_render::window_input::detach();

        if leftover_pages > 0 {
            log!("shutdown: released framework D3D9 resources and {leftover_pages} font page(s) in {:.1} ms", ms(cleanup_started.elapsed()));
        } else {
            log!("shutdown: released framework D3D9 resources in {:.1} ms", ms(cleanup_started.elapsed()));
        }

        CLOCK.lock().unwrap_or_else(|e| e.into_inner()).begin_eos(Instant::now());
    });
}

fn eos_after(_: &mut Call) {
    eu4_harmony_core_base::guarded("shutdown: eos after", || {
        if let Some(d) = CLOCK.lock().unwrap_or_else(|e| e.into_inner()).finish_eos(Instant::now()) {
            log!("shutdown: EOS_Shutdown finished in {:.1} ms", ms(d));
        }
    });
}

fn context_owner_before(_: &mut Call) {
    eu4_harmony_core_base::guarded("shutdown: context owner before", || {
        CLOCK.lock().unwrap_or_else(|e| e.into_inner()).begin_context(Instant::now());
        eu4_harmony_core_tweaks::sound::begin_shutdown();
    });
}

fn context_owner_after(_: &mut Call) {
    eu4_harmony_core_base::guarded("shutdown: context owner after", || {
        if let Some(d) = CLOCK.lock().unwrap_or_else(|e| e.into_inner()).finish_context(Instant::now()) {
            log!("shutdown: CContextOwner::~CContextOwner (audio + POPS) finished in {:.1} ms", ms(d));
        }
    });
}

fn physfs_deinit_before(_: &mut Call) {
    eu4_harmony_core_base::guarded("shutdown: drain background work before PHYSFS_deinit", || {
        let now = Instant::now();
        let steam_gap = CLOCK.lock().unwrap_or_else(|e| e.into_inner()).take_steam_gap(now);
        if let Some(d) = steam_gap {
            log!("shutdown: SteamAPI_Shutdown + token teardown finished in {:.1} ms", ms(d));
        }
        let drain_started = Instant::now();
        let sound_drained = eu4_harmony_core_tweaks::sound::shutdown(SOUND_DRAIN_LIMIT);
        if !sound_drained {
            log!("shutdown: music PhysFS analysis did not finish within {:.0} ms; continuing to PHYSFS_deinit", ms(SOUND_DRAIN_LIMIT));
        }
        let ui_tex_drained = eu4_harmony_core_speed::loading::ui_textures::shutdown(UI_TEXTURE_DRAIN_LIMIT);
        if !ui_tex_drained {
            log!("shutdown: UI texture preload did not finish within {:.0} ms; continuing to PHYSFS_deinit", ms(UI_TEXTURE_DRAIN_LIMIT));
        }
        if !eu4_harmony_core_speed::saving::background::wait_within(SAVE_DRAIN_LIMIT) {
            log!("shutdown: background save compression did not finish within {:.0} ms; continuing to PHYSFS_deinit", ms(SAVE_DRAIN_LIMIT));
        }
        eu4_harmony_core_speed::loading::trigger_profile::join_background_free();
        let watchers_stopped = eu4_harmony_core_speed::loading::listed::stop();
        log!("shutdown: drained framework background threads in {:.1} ms ({watchers_stopped} directory watcher(s) stopped)", ms(drain_started.elapsed()));
        CLOCK.lock().unwrap_or_else(|e| e.into_inner()).begin_physfs(Instant::now());
    });
}

fn physfs_deinit_after(_: &mut Call) {
    eu4_harmony_core_base::guarded("shutdown: physfs deinit after", || {
        let (physfs, total) = CLOCK.lock().unwrap_or_else(|e| e.into_inner()).finish_physfs(Instant::now());
        match (physfs, total) {
            (Some(p), Some(t)) => log!("shutdown: PHYSFS_deinit finished in {:.1} ms (total shutdown {:.1} ms)", ms(p), ms(t)),
            (Some(p), None) => log!("shutdown: PHYSFS_deinit finished in {:.1} ms", ms(p)),
            _ => {}
        }
        eu4_harmony_core_base::log::checkpoint_for_shutdown();
    });
}

pub(crate) fn points() -> Vec<Point> {
    vec![
        Point::observe(EOS_SHUTDOWN, "40 53 48 83 ec 20 48 8b 0d 2b 9c d9 00 48 85 c9", "EOS shutdown", 0, Some(eos_before), Some(eos_after)),
        Point::observe(
            CONTEXT_OWNER_DESTROY,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57",
            "context owner destructor",
            1,
            Some(context_owner_before),
            Some(context_owner_after),
        ),
        Point::observe(
            PHYSFS_DEINIT,
            "48 83 ec 28 48 8b 0d cd 30 c4 00 48 85 c9 74 10",
            "PhysFS deinit",
            0,
            Some(physfs_deinit_before),
            Some(physfs_deinit_after),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_clock_tracks_each_shutdown_stage_and_total() {
        let mut clock = PhaseClock::default();
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_millis(5);
        let t2 = t1 + Duration::from_millis(10);
        let t3 = t2 + Duration::from_millis(20);
        let t4 = t3 + Duration::from_millis(120);
        let t5 = t4 + Duration::from_millis(35);
        let t6 = t5 + Duration::from_millis(4);
        let t7 = t6 + Duration::from_millis(15);

        clock.mark_started(t0);
        clock.begin_eos(t1);
        assert_eq!(clock.finish_eos(t2), Some(Duration::from_millis(10)));

        clock.begin_context(t3);
        assert_eq!(clock.finish_context(t4), Some(Duration::from_millis(120)));

        assert_eq!(clock.take_steam_gap(t5), Some(Duration::from_millis(35)));
        clock.begin_physfs(t6);
        assert_eq!(clock.finish_physfs(t7), (Some(Duration::from_millis(15)), Some(Duration::from_millis(209))));
    }

    #[test]
    fn phase_clock_handles_partial_shutdown_without_eos() {
        let mut clock = PhaseClock::default();
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_millis(12);
        assert_eq!(clock.take_steam_gap(t0), None);
        clock.begin_physfs(t0);
        assert_eq!(clock.finish_physfs(t1), (Some(Duration::from_millis(12)), Some(Duration::from_millis(12))));
    }
}
