//! Top-level application orchestration, wiring, and process bootstrap.
//!
//! `app` is the root node of the core DAG: it depends on all other submodules
//! to assemble dependency points, register cross-node callbacks, drive startup,
//! and coordinate safe points. No other production submodule may depend on `app`.
#[cfg(test)]
mod dag_test;
#[cfg(test)]
mod points_audit_test;
mod proxy;
mod safe_point;
mod speed_registry;
mod startup;
mod startup_failure;
pub(crate) mod this_build;

use crate::{
    base::{self, heap, icu, lang, log, notice, paths, report, settings},
    capabilities, dev, framework_ui, interface, lua,
    native::{self, baseline, memory, points},
    remote, render, repairs, session, speed, text, tweaks,
};
use std::sync::{atomic::Ordering, OnceLock};
use windows_sys::Win32::System::{
    LibraryLoader::GetModuleHandleW,
    Threading::{GetCurrentProcess, TerminateProcess},
};

/// What startup installed, for the report.
static STARTUP: OnceLock<String> = OnceLock::new();

/// Wires every cross-module runtime hook once at bootstrap, grouped by role:
/// 1. Process/diagnostics providers and settings listeners.
/// 2. Game-hook entrypoints (IoC): native hook sites hand control up to `app`
///    and sibling domains (invoked outside the caller's internal locks).
/// 3. Lifecycle broadcasts and leaf-only invalidation callbacks: `sessions`
///    notifies outside its state lock; `on_texture_replaced` only evicts a
///    leaf cache entry before the old D3D9 texture is dropped.
fn wire_all() {
    // 1. Diagnostics, logging, report providers, and settings listeners.
    dev::install_probes();
    log::set_maintenance(lua::maintain_logs);
    report::set_providers(lua::timing_lines, native::speed_up::check_lines);
    settings::set_listener(|listener, current| match listener {
        settings::Listener::GameSpeed => tweaks::game_speed::configure(current.game_speeds()),
        settings::Listener::Achievements => tweaks::achievements::follow(current),
        settings::Listener::Sound => tweaks::sound::choose(current),
        settings::Listener::Drawing => render::drawing::set(current.frame_rate_limit),
        settings::Listener::CameraZoom => {
            tweaks::camera_zoom::configure(current.zoom_smoothing, current.zoom_step, current.zoom_in_center, current.zoom_out_center)
        }
    });

    // 2. Game-hook entrypoints (IoC): startup, frame presentation, window input,
    //    safe frames, main menu, and host queries.
    native::physfs::set_init_hook(deferred_init);
    render::hidden::set_early_sync(proxy::sync_once);
    render::set_frame_hooks(render::FrameHooks {
        grow_font_pages: || base::guarded("font pages", text::unicode::grow_pages),
        main_frame_done: || {
            base::guarded("safe point", safe_point::presented);
            base::guarded("text costs", text::unicode::log_costs_when_due);
        },
        overlay_before_present: before_any_present,
        discard_late: interface::tooltips::discard_late,
        prepare_scene: interface::window_ordering::prepare_scene,
        prepare_scene_for_wheel: interface::window_ordering::prepare_scene_for_wheel,
        hit_list_top_owner: interface::window_ordering::hit_list_top_owner,
        before_reset: || {
            interface::tooltips::clear();
            framework_ui::device_reset();
            speed::loading::flag_atlas::on_device_reset();
        },
    });
    render::window_input::set_hooks(render::window_input::InputHooks {
        is_modal: framework_ui::modal,
        on_event: framework_ui::handle_input,
        on_wheel: tweaks::camera_zoom::before_sdl_wheel,
    });
    render::drawing::set_poll_save_data(session::saves::poll_live);
    framework_ui::set_hooks(framework_ui::FrameworkUiHooks { request_restart: session::transition::request_restart });
    speed::loading_times::set_before_main_menu(|| base::guarded("font pages", text::unicode::drain_pending_own_pages));
    interface::set_hooks(interface::InterfaceHooks {
        mod_id: lua::mod_id,
        on_main_menu_frame: |frontend, show_corner| {
            base::guarded("font pages", text::unicode::grow_pages);
            text::unicode::log_once();
            safe_point::main_menu_frame(frontend);
            speed::loading_times::log_main_menu();
            if show_corner {
                framework_ui::main_menu_frame();
            }
        },
        framework_tooltip_at: framework_ui::tooltip_at,
        edit_box_tooltip: text::unicode::edit_box_view::merged_tooltip,
    });
    capabilities::set_hooks(capabilities::CapabilityHooks {
        on_safe_frame: safe_point::game_frame,
        reload_extension: |caller, args| {
            let r = lua::reload(caller, args)?;
            Ok(eu4_harmony_remote::extensions::Reloaded { session: r.session, lost: r.lost })
        },
        #[cfg(feature = "dev")]
        answer_memory: dev::answer_memory,
        #[cfg(feature = "dev")]
        answer_performance: dev::answer_performance,
        #[cfg(feature = "dev")]
        answer_framework_ui: framework_ui::answer_debug,
    });

    // 3. Leaf-only invalidation and lock-free lifecycle broadcasts.
    text::unicode::set_on_texture_replaced(render::drawing::evict_texture_desc);
    session::sessions::set_listener(|happening| {
        use session::sessions::Happening;
        match happening {
            Happening::Forgotten(_) => {
                speed::on_world_reset();
                capabilities::game::session_forgotten();
                capabilities::game::signals::session_forgotten();
                capabilities::game::map::reset_session();
            }
            Happening::Began(_) => render::input::session_began(),
            Happening::Ended(session, end) => {
                log!("session {session} ending ({end:?})");
                capabilities::game::signal_costs::log_session();
                safe_point::session_ended(end);
                session::saves::clear_session();
                base::report::write();
                base::log::checkpoint();
            }
            Happening::CampaignChanges => {
                render::drawing::pause_for_main_draw();
                speed::on_world_reset();
                capabilities::game::signals::load_begin();
                capabilities::game::orders::world_replaced();
                remote::campaign_changes();
            }
            Happening::WorldReset(world_ptr) => {
                session::saves::clear_session();
                render::drawing::pause_for_main_draw();
                speed::on_world_reset();
                repairs::world_reset(&native::hooked_memory(), world_ptr);
                dev::world_reset();
            }
            Happening::FirstFrameAfterReset => {
                repairs::first_frame_after_reset(&native::hooked_memory());
                base::report::write();
            }
            Happening::ResetWithHistory => {
                speed::on_world_reset();
                capabilities::game::signals::world_reset();
                capabilities::game::orders::world_replaced();
                repairs::after_history(&native::hooked_memory());
            }
            Happening::Restarting => {
                render::drawing::pause_for_main_draw();
                speed::saving::background::wait();
                remote::restarting();
            }
        }
    });
    session::saves::set_hooks(session::saves::SaveHooks {
        collect_save_data: lua::collect_save_data,
        join_parallel_save: speed::saving::parallel::join,
        wait_background_save: speed::saving::background::wait,
    });
    session::day::set_hooks(session::day::DayHooks {
        on_begin: || {
            capabilities::game::signals::day_begins();
            render::drawing::day_begins();
        },
        on_end: |call| {
            session::transition::day_ran();
            if !call.faulted() {
                capabilities::game::time::day_passed(&call.memory(), render::drawing::cross_presentation_for_sim);
            }
            render::drawing::day_ends();
        },
    });
    session::transition::set_hooks(session::transition::TransitionHooks {
        ui_still: |key| {
            render::drawing::pause_for_main_draw();
            framework_ui::still(key);
        },
        hold_present: render::present::hold,
        release_present: render::present::let_go,
        around_in_process_reset: repairs::around_in_process_reset,
        mode_before_load: capabilities::game::map::mode_before_load,
        restore_after_load: capabilities::game::map::restore_after_load,
    });
}

unsafe fn before_any_present(renderer: usize, device: Option<*mut std::ffi::c_void>) {
    base::guarded("framework UI frame", || {
        if let Some(device) = device {
            // The framework UI is as large as the game's own, whatever its scale.
            let mem = native::memory();
            let scale = mem.and_then(native::objects::gui_scale).map_or(1.0, |(across, _)| across.clamp(0.5, 4.0));
            let in_game_menu = mem.is_some_and(session::sessions::in_game_menu_open);
            unsafe { framework_ui::frame(device, scale, in_game_menu) }
        }
    });
    base::guarded("native tooltip over framework UI", || interface::tooltips::draw_late(renderer));
}

fn start(m: memory::Memory) -> std::result::Result<String, Failure> {
    let baseline = baseline::recognize(&m).map_err(|reason| Failure::mismatch(reason, startup_failure::FailureStage::Baseline))?;
    icu::load()?;
    dev::load(&paths::core_dir()?)?;
    if dev::fail_startup() {
        return Err("fail-startup is on in dev.toml's [test-switches]".to_string().into());
    }
    let switches = dev::repair_switches();
    repairs::configure(repairs::Config {
        log_stats: switches.log_stats,
        check_repairs: switches.check_repairs,
        game_ends_dependencies: switches.game_ends_dependencies,
        game_shares_ai_draws: switches.game_shares_ai_draws,
    });
    let (game_paths, checked) = dev::speed_switches();
    speed_registry::init(game_paths, checked)?;
    points::register_checked(&this_build::declared());
    let installed = points::install(m, &this_build::installed(m)).map_err(|reason| Failure::mismatch(reason, startup_failure::FailureStage::Points))?;
    dev::after_install();
    Ok(format!("baseline {baseline}: {} dependency points match; {} hooks, {} writes", installed.checked, installed.hooks, installed.writes))
}

/// Why the startup failed, for the report, and what the player is told.
struct Failure {
    reason: String,
    /// The notice, when it is not the startup failure notice with the reason.
    notice: Option<notice::Message>,
    /// Startup failed because the game folder's `version.dll` is older than
    /// `proxy::OLDEST`.
    outdated_proxy: bool,
    /// Which binary check failed, for cold-path triage on the failure thread.
    triage: Option<startup_failure::FailureStage>,
}

impl Failure {
    fn mismatch(reason: String, stage: startup_failure::FailureStage) -> Self {
        Self { reason, notice: None, outdated_proxy: false, triage: Some(stage) }
    }
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self { reason, notice: None, outdated_proxy: false, triage: None }
    }
}

fn bootstrap() -> std::result::Result<(), Failure> {
    base::init_runtime();
    base::mark_bootstrap();
    base::log_panics();
    wire_all();
    base::MAIN_THREAD.store(base::thread_id(), Ordering::Relaxed);
    let game_dir = paths::game_dir()?;
    // The log stays buffered until the user directory is known (deferred_init).
    log!("eu4-harmony core {}{} bootstrap in {}", paths::version_identity(), build(), game_dir.display());
    base::switches::read(cfg!(feature = "dev-test-games"));
    let found = proxy::interface(&game_dir);
    base::set_game_dir(game_dir);
    log!("proxy interface: {}", found.map_or_else(|| "no proxy in the game folder".to_string(), |i| i.to_string()));
    proxy::check(found).map_err(|reason| Failure {
        reason,
        notice: Some(notice::Message::new("EU4HARMONY_PROXY_OUTDATED")),
        outdated_proxy: true,
        triage: None,
    })?;
    let m = memory::Memory { base: unsafe { GetModuleHandleW(std::ptr::null()) } as usize };
    native::set_memory(m);
    let summary = start(m)?;
    base::power::opt_out_of_throttling();
    log!("startup: {summary}");
    log!("memory at startup: {}", heap::summary());
    let _ = STARTUP.set(summary);
    Ok(())
}

/// What this core is, after its version: its api, channel when known, and in a
/// developer build or test-games build what it is.
fn build() -> String {
    let mut parts = vec![format!("api {}", eu4_harmony_remote::API_VERSION)];
    if let Some(channel) = paths::channel_tag(paths::install_channel()) {
        parts.push(channel.to_string());
    }
    let meta = format!(" ({})", parts.join(", "));
    match base::build_label() {
        Some(label) => format!("{meta}, {label}"),
        None => meta,
    }
}

/// The report's first lines: this core, and the game folder when it is known;
/// in a developer build, its tools' options.
fn report_header(game_dir: Option<&std::path::Path>) {
    report::line(format!("Harmony {}{}, started {}", paths::version_identity(), build(), log::now()));
    report::line(format!("run: {}, process {}", eu4_harmony_logging::run_id(), std::process::id()));
    if let Ok(path) = paths::core_file() {
        let metadata = path.metadata().ok();
        let bytes = metadata.as_ref().map_or(0, |m| m.len());
        let modified = metadata.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis());
        let identity = eu4_harmony_logging::redact(&format!("core image on disk: {} (bytes={bytes}, modified_unix_ms={modified})", path.display()));
        log::event(format_args!("{identity}"));
        report::line(identity);
    }
    if let Some(dir) = game_dir {
        report::line(format!("game: {}", dir.display()));
    }
    for line in dev::report_lines() {
        report::line(line);
    }
    for line in native::speed_up::report_lines() {
        report::line(line);
    }
}

/// Startup failed and nothing was hooked: writes the log and report and tells
/// the player, from a thread of its own since the loader lock is held here.
/// A hidden start ends the game instead: without the framework it could be
/// neither used nor hidden.
fn fail_startup(reason: String, mut told: Option<notice::Message>, outdated_proxy: bool, triage: Option<startup_failure::FailureStage>) {
    let game_dir = base::game_dir().map(std::path::Path::to_path_buf);
    std::thread::spawn(move || {
        let (user_dir, user_dir_err) = match game_dir.as_deref() {
            Some(d) => match paths::user_dir(d) {
                Ok(dir) => (Some(dir), None),
                Err(e) => (None, Some(e)),
            },
            None => (None, None),
        };
        match &user_dir {
            Some(dir) => {
                base::open_logs(dir);
            }
            None => {
                base::open_fallback_log();
                if let Some(e) = user_dir_err {
                    log!("startup failure: user folder unavailable ({e}); using fallback log");
                }
            }
        }
        if let Some(dir) = &user_dir {
            lang::decide(dir, settings::read(dir).language);
        }
        if outdated_proxy {
            if let Some(dir) = game_dir.as_deref() {
                if proxy::sync_and_restart(dir, user_dir.as_deref()) == proxy::Outcome::UpdatedRestartFailed {
                    told = Some(notice::Message::new("EU4HARMONY_PROXY_UPDATED_RESTART"));
                }
            }
        }
        let diagnosis = if told.is_none() { triage.zip(game_dir.as_deref()).and_then(|(stage, dir)| startup_failure::diagnose(dir, stage)) } else { None };
        if let Some(d) = &diagnosis {
            log!("startup diagnosis: {}", d.summary());
            told = Some(d.notice());
        }
        report_header(game_dir.as_deref());
        if let Some(d) = &diagnosis {
            report::line(format!("diagnosis: {}", d.summary()));
        }
        report::line(format!("startup FAILED; nothing was hooked and no extension runs:\n{reason}"));
        report::write();
        if base::switches::unattended() {
            log!("startup failed in an unattended run, ending the game: {}", reason.replace('\n', "; "));
            unsafe { TerminateProcess(GetCurrentProcess(), 3) };
        }
        // A changed game can fail every point; the report keeps the full list.
        const SHOWN: usize = 8;
        let lines: Vec<&str> = reason.lines().collect();
        let detail = match lines.len().checked_sub(SHOWN) {
            Some(more) if more > 0 => format!("{}\n… ({more} more in eu4-harmony/logs/report.txt)", lines[..SHOWN].join("\n")),
            _ => reason.clone(),
        };
        notice::tell_and_wait(&told.unwrap_or_else(|| notice::Message::new("EU4HARMONY_STARTUP_FAILED").arg("DETAIL", detail)));
    });
}

/// Runs once, on the game thread, from the first PhysFS call: discovers mods,
/// loads extensions (declaring window sprites and images), sets the splice
/// plan (`startup`), and hands the framework's in-memory files to PhysFS so
/// every successful `PHYSFS_init` mounts the same archive.
fn deferred_init() {
    startup::run(base::game_dir().map(std::path::Path::to_path_buf).unwrap_or_default(), STARTUP.get().map_or("?", String::as_str));
    let mut all = text::unicode::files();
    all.extend(interface::windows::files());
    native::physfs::set_framework_files(&all);
}

/// Entry point invoked by `eu4_harmony_bootstrap`. Returns 0 on success.
pub(crate) fn bootstrap_entry() -> u32 {
    match std::panic::catch_unwind(bootstrap) {
        Ok(Ok(())) => 0,
        Ok(Err(Failure { reason, notice, outdated_proxy, triage })) => {
            log!("startup failed: {reason}");
            fail_startup(reason, notice, outdated_proxy, triage);
            1
        }
        Err(_) => {
            log!("startup failed: panic");
            fail_startup("panic during startup".into(), None, false, None);
            2
        }
    }
}
