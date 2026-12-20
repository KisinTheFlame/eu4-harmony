//! Concurrent speed-5 interaction, device reset and save interruptions.
use super::{game::set_setting, logs::Mark, text, visual, Build, Game, Parameter, Parameters, Played, Scenario};
use super::{
    gui_tour::{
        held_liveness,
        hosts::*,
        trace::{self, parse_drawing_window_stats, DrawingWindowStats, PublicationTrace},
        CLOSE, ECONOMY, FRANCE, MISSIONS_TAB, SHIELD,
    },
    perf::Process,
    Stop,
};
use eu4_harmony_logging::CORE;
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    input::{Button, Direction, InputRequest, Keys},
    menu::MenuRequest,
    session::Session,
    time::TimeRequest,
    ProvinceId,
};
use eu4_harmony_remote::{
    performance::{PerformanceRequest, Report},
    script::Scope,
    session::SessionRequest,
    time::Time,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

pub struct Concurrency;

impl Scenario for Concurrency {
    fn name(&self) -> &'static str {
        "concurrency"
    }

    fn about(&self) -> &'static str {
        "concurrent speed-5 off-main-thread simulation + rapid pan/zoom/hover/panel interactions and immediate load/return during active background saves"
    }

    fn mods(&self, _: &Parameters) -> Vec<std::path::PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods/qa-custom-gui")]
    }
    fn build(&self, parameters: &Parameters) -> Build {
        if parameters.text("saturate") == "true" {
            Build::Dev
        } else {
            Build::Player
        }
    }

    fn minutes(&self) -> u32 {
        7
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[
            Parameter { name: "save", default: "observer-1800.7.1", about: "late-game save used for high-load speed-5 concurrent stress" },
            Parameter {
                name: "saturate",
                default: "false",
                about: "run developer-build performance windows, simulation-hold GUI liveness, and queue saturation across device reset and in-game load",
            },
        ]
    }

    fn saves(&self, parameters: &Parameters) -> Vec<String> {
        vec![parameters.text("save")]
    }

    fn play(&self, game: &mut Game, parameters: &Parameters, record: &mut Value) -> Played<()> {
        let dev = parameters.flag("saturate")?;
        let user = game.user()?;
        let game_settings = user.path().join("settings.txt");
        let harmony_settings = user.path().join("eu4-harmony").join("settings.txt");
        let original_harmony = match fs::read_to_string(&harmony_settings) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io(e)),
        };
        let result = Self::stress(game, parameters, dev, record);

        // Restore the claim even if a check failed in windowed mode.
        game.end();
        let _ = fs::remove_file(user.path().join("pdx_settings.txt"));
        let _ = fs::remove_dir_all(user.path().join("queue-hold"));
        set_setting(&game_settings, "compress_autosave", "yes")?;
        set_setting(&game_settings, "fullScreen", "no")?;
        set_setting(&game_settings, "borderless", "yes")?;
        match original_harmony {
            Some(text) => fs::write(&harmony_settings, text).map_err(io)?,
            None => {
                let _ = fs::remove_file(&harmony_settings);
            }
        }
        result?;
        if dev {
            record["held"] = held_liveness(game)?;
        }
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### Concurrent interaction & save races".into(),
            String::new(),
            format!(
                "Speed-5 interaction burst: {} -> {} ({} days), maximum camera query {} ms, {} non-blank checks, frame diff {}.",
                text(&record["began"]),
                text(&record["after_burst"]),
                text(&record["days_advanced"]),
                text(&record["max_rpc_ms"]),
                text(&record["live_frame_checks"]),
                text(&record["visual_diff"]),
            ),
            format!(
                "Windowed unlimited burst: {} days, {} non-blank checks, {} stats window(s), max L1 fps {}, max skipped/10s {}, max held/10s {}.",
                text(&record["windowed_unlimited"]["days_advanced"]),
                text(&record["windowed_unlimited"]["live_frame_checks"]),
                text(&record["windowed_unlimited"]["stats_windows"]),
                text(&record["windowed_unlimited"]["max_l1_fps"]),
                text(&record["windowed_unlimited"]["max_skipped_per_10s"]),
                text(&record["windowed_unlimited"]["max_held_per_10s"]),
            ),
            format!("Completed days {}. First stable hover {} ms.", record["completed_days"], record["first_hover_hit_to_text_ms"]),
            format!("Snapshot capture per process {}", record["snapshot_capture"]),
            format!("Interface update age in ms {}", record["interface_update_age_ms"]),
            format!("D3D9 submissions {} (estimated from drawing windows on player builds).", record["d3d9_submissions"]),
            format!("Camera query mean {:.1} ms, p95 {:.1} ms, maximum {:.1} ms.", record["mean_rpc_ms"], record["p95_rpc_ms"], record["max_rpc_ms"]),
            format!("Background save interruption races passed: {}.", record["save_races"].as_array().map_or(0, Vec::len)),
        ]
    }
}

impl Concurrency {
    fn stress(game: &mut Game, parameters: &Parameters, dev: bool, record: &mut Value) -> Played<()> {
        let save = crate::saves::save_name(&parameters.text("save"));
        let user = game.user()?;
        let game_settings = user.path().join("settings.txt");
        let harmony_settings = user.path().join("eu4-harmony").join("settings.txt");
        *record = json!({});

        // Phase 1: default compressed autosaves + high-load speed-5 interaction burst.
        game.end();
        set_setting(&game_settings, "compress_autosave", "yes")?;
        if dev {
            let _ = fs::remove_dir_all(user.path().join("queue-hold"));
        }
        game.options(dev.then(|| "[performance]\nenabled = true\n[test-switches]\nqueue-hold = true\n".into()));
        let first = Mark::of(&user);
        game.restart()?;

        game.ask::<Session>(&MenuRequest::Load { save: save.clone() })?;
        let began = view(game)?;
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(151)), x: None, y: None, glide: Some(false) })?;
        let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
        let () = game.ask(&TimeRequest::Resume {})?;

        if dev {
            let () = game.ask(&PerformanceRequest::Begin { seconds: 15, input_probe: Some(true) })?;
        }
        let hover_ms = first_hover(game)?;
        game.observe_with_no_country()?;
        let frame_start = visual::capture(game, Some(25))?;
        frame_start.assert_not_blank(game, "concurrency speed-5 initial frame")?;

        let mut times = vec![];
        let mut live_checks = 0u32;
        let key_f1 = Keys::parse("f1").expect("f1");
        let key_esc = Keys::parse("escape").expect("escape");
        let key_space = Keys::parse("space").expect("space");

        for step in 0..24u32 {
            let x = 300 + ((step * 197) % 1300);
            let y = 180 + ((step * 131) % 720);
            let dir = if step % 2 == 0 { Direction::Up } else { Direction::Down };

            let () = game.ask_within(&InputRequest::Move { x, y, modifiers: None, scale: None }, Duration::from_secs(20))?;
            let () = game.ask_within(&InputRequest::Scroll { x, y, direction: dir, amount: Some(2), modifiers: None, scale: None }, Duration::from_secs(20))?;
            if step % 3 == 0 {
                let () = game.ask_within(
                    &InputRequest::Drag {
                        from_x: 960,
                        from_y: 540,
                        to_x: 760 + ((step * 43) % 400),
                        to_y: 440 + ((step * 29) % 200),
                        button: Some(Button::Middle),
                        modifiers: None,
                        scale: None,
                    },
                    Duration::from_secs(20),
                )?;
            }
            if step % 4 == 0 {
                let () = game.ask_within(&InputRequest::Key { keys: key_f1.clone(), repeat: None }, Duration::from_secs(20))?;
                let () = game.ask_within(&InputRequest::Move { x: 180, y: 260, modifiers: None, scale: None }, Duration::from_secs(20))?;
                let () = game.ask_within(&InputRequest::Key { keys: key_esc.clone(), repeat: None }, Duration::from_secs(20))?;
            }
            if step % 6 == 5 {
                let () = game.ask_within(&InputRequest::Key { keys: key_space.clone(), repeat: None }, Duration::from_secs(20))?;
                std::thread::sleep(Duration::from_millis(80));
                let () = game.ask_within(&InputRequest::Key { keys: key_space.clone(), repeat: None }, Duration::from_secs(20))?;
            }
            // Measure one request per step, excluding the deliberate pause above.
            let t0 = Instant::now();
            let _: Camera = game.ask_within(&CameraRequest::Get {}, Duration::from_secs(20))?;
            times.push(t0.elapsed().as_secs_f64() * 1000.);

            if step % 8 == 7 {
                let f = visual::capture(game, Some(25))?;
                f.assert_not_blank(game, &format!("concurrency frame step {step}"))?;
                live_checks += 1;
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        let after_burst = game.session()?;
        let performance = if dev { Some(game.ask::<Report>(&PerformanceRequest::End {})?) } else { None };
        times.sort_by(f64::total_cmp);
        let mean_rpc_ms = times.iter().sum::<f64>() / times.len() as f64;
        let p95_rpc_ms = times[(times.len() * 95).div_ceil(100) - 1];
        let max_rpc_ms = times[times.len() - 1];
        let mut ages = vec![];
        if let Some(report) = &performance {
            for segment in report.segments.iter().filter(|s| s.speed == 5 && !s.paused) {
                ages.push(json!({"mean_ms":segment.interface.age.mean_ms,"p95_ms":segment.interface.age.p95_ms,"max_ms":segment.interface.age.max_ms,
                    "submissions":segment.drawing.successful_submissions,"completed_days":segment.days.completed}));
            }
            game.check(
                report.complete && report.observed.completed_days >= 5 && ages.iter().any(|v| v["p95_ms"].is_number()),
                format!("incomplete speed-5 performance window: {ages:?}, {:?}", report.warnings),
            )?;
        }
        let days_advanced = super::days_between(began.date, after_burst.date);
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(183)), x: None, y: None, glide: Some(false) })?;
        std::thread::sleep(Duration::from_millis(200));
        let frame_end = visual::capture(game, Some(25))?;
        frame_end.assert_not_blank(game, "concurrency post-burst frame")?;
        let visual_diff = visual::assert_frames_changed(game, &frame_start, &frame_end, 0.03, "concurrency post-burst rendering liveness")?;
        game.check(days_advanced >= 5, format!("speed-5 simulation stalled during concurrent interactions ({} -> {})", began.date, after_burst.date))?;

        // Phase 2: Interruption races during active speed-5 simulation &
        // background saving (compressed first, then uncompressed in true
        // windowed mode with `frame_rate_limit = unlimited` to also verify
        // windowed cursor/tooltip stability and bounded held-back pacing).
        let mut process_mark = first;
        let mut submissions = 0.;
        let mut snapshots = vec![];
        let mut race_results = Vec::new();
        let mut windowed_unlimited_stats = json!({});
        for compress in [true, false] {
            if !compress {
                game.end();
                // Remove EU4's generated `pdx_settings.txt` so its cached
                // `display_mode="borderless_fullscreen"` does not override
                // windowed `settings.txt` on restart (`0x1573c10`).
                let _ = std::fs::remove_file(user.path().join("pdx_settings.txt"));
                set_setting(&game_settings, "compress_autosave", "no")?;
                set_setting(&game_settings, "fullScreen", "no")?;
                set_setting(&game_settings, "borderless", "no")?;
                set_setting(&harmony_settings, "frame_rate_limit", "unlimited")?;
                let restart_mark = Mark::of(&user);
                process_mark = restart_mark.clone();
                game.restart()?;

                let startup_msgs = restart_mark.messages(&user.core_log(), eu4_harmony_logging::CORE);
                game.check(
                    startup_msgs.iter().any(|m| m.contains("presentation unlimited")),
                    "restarted windowed run did not activate `frame_rate_limit = unlimited`",
                )?;
                let pdx_settings = std::fs::read_to_string(user.path().join("pdx_settings.txt")).unwrap_or_default();
                game.check(!pdx_settings.contains("borderless_fullscreen"), "restarted windowed run fell back to `borderless_fullscreen` in pdx_settings.txt")?;

                let windowed_mark = Mark::of(&user);
                game.ask::<Session>(&MenuRequest::Load { save: save.clone() })?;
                let windowed_began = game.observe_with_no_country()?;
                let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(151)), x: None, y: None, glide: Some(false) })?;
                let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
                let () = game.ask(&TimeRequest::Resume {})?;

                // Hold the cursor steady over a province in true windowed mode
                // under `Unlimited` for > 10 s so `maybe_log_stats` emits a
                // window. Guards steady-state windowed `Unlimited` L1 liveness
                // and no-draw turn bounds (forced held-back transitions are
                // unit-tested directly in `drawing::pacing::tests`).
                let () = game.ask_within(&InputRequest::Move { x: 960, y: 540, modifiers: None, scale: None }, Duration::from_secs(20))?;
                let burst_start = Instant::now();
                let mut windowed_checks = 0u32;
                while burst_start.elapsed() < Duration::from_secs(11) {
                    let frame = visual::capture(game, Some(25))?;
                    frame.assert_not_blank(game, &format!("concurrency windowed unlimited check {windowed_checks}"))?;
                    windowed_checks += 1;
                    std::thread::sleep(Duration::from_secs(3));
                }
                let windowed_after = game.session()?;
                let windowed_days = super::days_between(windowed_began.date, windowed_after.date);
                game.check(
                    windowed_days >= 5,
                    format!("speed-5 simulation stalled in windowed unlimited mode ({} -> {})", windowed_began.date, windowed_after.date),
                )?;

                let msgs = windowed_mark.messages(&user.core_log(), eu4_harmony_logging::CORE);
                let windows: Vec<DrawingWindowStats> = msgs.iter().filter_map(|m| parse_drawing_window_stats(m)).collect();
                let max_l1_fps = windows.iter().map(|w| w.l1_fps).fold(0.0_f64, f64::max);
                let max_skipped = windows.iter().map(|w| w.skipped).max().unwrap_or(0);
                let max_held = windows.iter().map(|w| w.held).max().unwrap_or(0);
                game.check(!windows.is_empty(), "windowed unlimited burst did not emit a `drawing:` stats window")?;
                game.check(max_l1_fps > 0.0, format!("windowed unlimited burst recorded 0 L1 fps across {} stats window(s)", windows.len()))?;
                // At most ~240 Hz display pacing -> <= 2,400 held turns in 10 s;
                // an unpaced busy-spin under `Unlimited` hits tens of thousands.
                game.check(max_held <= 4_000, format!("windowed unlimited mode spun on held-back L1 turns: max {max_held} held turns in a 10 s window"))?;
                game.check(
                    max_skipped <= 10_000,
                    format!("windowed unlimited mode spun on skipped L1 turns: max {max_skipped} skipped turns in a 10 s window"),
                )?;
                windowed_unlimited_stats = json!({
                    "days_advanced": windowed_days,
                    "live_frame_checks": windowed_checks,
                    "stats_windows": windows.len(),
                    "max_l1_fps": (max_l1_fps * 10.0).round() / 10.0,
                    "max_skipped_per_10s": max_skipped,
                    "max_held_per_10s": max_held,
                });
            }
            let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
            let () = game.ask(&TimeRequest::Resume {})?;
            std::thread::sleep(Duration::from_millis(500));
            let session = view(game)?;
            let process = Process::find(game)?;
            let before = process.sample()?.private;
            let scope = Scope::Country(session.player.unwrap());
            let initial = variable(game, scope, CLICKS)?;
            visit(game, SHIELD)?;
            click(game, ECONOMY)?;
            let mut peak = before;
            let repeats = 8;
            for i in 0..repeats {
                move_to(game, ACTION)?;
                click(game, TOP)?;
                click(game, SLIDER)?;
                click(game, MISSIONS_TAB)?;
                move_to(game, MISSION_ACTION)?;
                click(game, ECONOMY)?;
                if i % 4 == 3 {
                    peak = peak.max(process.sample()?.private);
                }
            }
            visit(game, CLOSE)?;
            if !dev {
                device_reset(game, "after device reset")?;
            }
            expect(game, scope, CLICKS, initial + repeats as f64)?;
            fresh_click(game, scope)?;
            let completed = variable(game, scope, CLICKS)? - initial - 1.;
            game.check(completed == repeats as f64, format!("expected {repeats} clicks, got {completed}"))?;
            let running: Time = game.ask(&TimeRequest::Get {})?;
            game.check(!running.paused && running.speed == 5 && running.date.0 > session.date.0, "simulation stopped during the input burst")?;

            let loaded = if dev {
                saturate(game, scope, &save)?
            } else {
                // Interrupt the save before waiting for its file.
                game.console("autosave")?;
                game.ask::<Session>(&MenuRequest::Load { save: save.clone() })?
            };
            close_menu_after_load(game)?;
            let after_load = view(game)?;
            visual::capture(game, Some(25))?.assert_not_blank(game, "after in-game load")?;
            fresh_click(game, Scope::Country(after_load.player.unwrap()))?;
            peak = peak.max(process.sample()?.private);
            // Includes D3D9 resource recreation and the new session's heap.
            game.check(peak <= before + 1024, format!("private memory grew from {before} to {peak} MiB"))?;
            game.observe_with_no_country()?;

            // Trigger background autosave while running at speed 5 and immediately return to menu.
            let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
            let () = game.ask(&TimeRequest::Resume {})?;
            std::thread::sleep(Duration::from_millis(500));
            let expected_date = game.session()?.date;
            game.console("autosave")?;
            game.return_to_menu()?;

            // Confirm the autosave completed cleanly and loads without corruption.
            let check_loaded: Session = game.ask(&MenuRequest::Load { save: "autosave".into() })?;
            game.check(
                check_loaded.date.0 >= expected_date.0,
                format!("interrupted autosave (compress={compress}) loaded stale/corrupt date {} < {expected_date}", check_loaded.date),
            )?;
            game.return_to_menu()?;
            let messages = process_mark.messages(&user.core_log(), CORE);
            let trace = PublicationTrace::parse(&messages);
            trace.verify_no_mixed_roots().map_err(Stop::Failed)?;
            if dev {
                trace.verify_simulation_clean(&messages).map_err(Stop::Failed)?;
                game.check(trace.roots_observed > 0, "no publication roots logged")?;
                trace.verify_drain().map_err(Stop::Failed)?;
                game.check(
                    trace.capture_us.is_some() && trace.captures.is_some_and(|n| n > 0) && trace.capture_bytes.is_some_and(|n| n > 0),
                    format!("missing capture measurements: {:?} captures, {:?} us, {:?} bytes", trace.captures, trace.capture_us, trace.capture_bytes),
                )?;
            } else {
                trace::verify_messages(&messages).map_err(Stop::Failed)?;
            }
            let windows: Vec<_> = messages.iter().filter_map(|s| parse_drawing_window_stats(s)).collect();
            submissions += windows.iter().map(|w| 10. * (w.l1_fps + w.full_fps)).sum::<f64>();
            snapshots.push(json!({"capture_time_us":trace.capture_us.unwrap_or_default(),"capture_bytes":trace.capture_bytes.unwrap_or_default(),
                "captures":trace.captures,"source":if trace.capture_us.is_some()||trace.capture_bytes.is_some(){"publication"}else if dev{"not_logged"}else{"player_build"}}));
            race_results.push(json!({
                "refusals":trace.refusals,"custom_button_refusals":trace.custom_button_refusals,"invalidations":trace.invalidations,"completed_clicks":completed,"private_mib_before":before,"peak_sample_mib":peak,
                "compress_autosave": compress,
                "mid_save_load_date": loaded.date.to_string(),
                "post_return_autosave_date": check_loaded.date.to_string(),
            }));
        }

        let d3d9_submissions = performance.as_ref().map_or(submissions.round() as u64, |p| p.observed.successful_submissions);
        game.check(d3d9_submissions > 0, "no D3D9 submissions")?;
        *record = json!({
            "completed_days":days_advanced,"first_hover_hit_to_text_ms":hover_ms,"snapshot_capture":snapshots,
            "interface_update_age_ms":if dev{json!(ages)}else{json!("player_build")},
            "d3d9_submissions":d3d9_submissions,"mean_rpc_ms":mean_rpc_ms,"p95_rpc_ms":p95_rpc_ms,
            "began": began.date.to_string(),
            "after_burst": after_burst.date.to_string(),
            "days_advanced": days_advanced,
            "max_rpc_ms": max_rpc_ms,
            "live_frame_checks": live_checks,
            "visual_diff": (visual_diff * 1000.0).round() / 1000.0,
            "windowed_unlimited": windowed_unlimited_stats,
            "save_races": race_results,
        });
        Ok(())
    }
}

fn io(error: std::io::Error) -> Stop {
    Stop::Failed(error.to_string())
}

fn device_reset(game: &mut Game, label: &str) -> Played<()> {
    game.console("fullscreen")?;
    game.console("fullscreen")?;
    visual::capture(game, Some(25))?.assert_not_blank(game, label)?;
    Ok(())
}

fn key_chunks(total: u32) -> impl Iterator<Item = u32> {
    (0..total).step_by(100).map(move |start| (total - start).min(100))
}

fn send_alt_q(game: &mut Game, total: u32) -> Played<()> {
    let alt = Keys::parse("alt").map_err(Stop::Failed)?;
    let q = Keys::parse("q").map_err(Stop::Failed)?;
    let timeout = Duration::from_secs(120);
    // Hold Alt across batches so each Q tap takes only two frames.
    let () = game.ask_within(&InputRequest::KeyDown { key: alt.clone() }, timeout)?;
    let loop_res = key_chunks(total).try_for_each(|chunk| game.ask_within(&InputRequest::Key { keys: q.clone(), repeat: Some(chunk) }, timeout));
    let up_res: Played<()> = game.ask_within(&InputRequest::KeyUp { key: alt }, timeout);
    loop_res?;
    up_res?;
    // This answer follows delivery of the last queued key frame.
    let _: Time = game.ask_within(&TimeRequest::Get {}, timeout)?;
    Ok(())
}

fn with_hold<T>(marker: &Path, run: impl FnOnce() -> Played<T>) -> Played<T> {
    fs::write(marker, []).map_err(io)?;
    let result = run();
    fs::remove_file(marker).map_err(io)?;
    result
}

#[derive(Clone, Copy, Debug)]
enum HeldQueue {
    Inputs,
    Events,
}

impl HeldQueue {
    fn total(self) -> u32 {
        match self {
            Self::Inputs => 272,
            // Executed commands hold two of the 1024 event slots while up to
            // 256 queued inputs reserve one terminal slot each (max 640 admitted).
            Self::Events => 700,
        }
    }

    fn drained(self, completed: f64, refused: usize) -> bool {
        completed + refused as f64 == f64::from(self.total())
            && match self {
                // Up to four previews can share the 256 input entries.
                Self::Inputs => (252. ..=256.).contains(&completed) && refused >= 16,
                Self::Events => (500. ..=640.).contains(&completed) && refused >= 60,
            }
    }

    fn wait(self, game: &mut Game, scope: Scope, initial: f64, mark: Mark) -> Played<()> {
        let path = game.user()?.core_log();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let completed = variable(game, scope, CLICKS)? - initial;
            let burst = PublicationTrace::parse(&mark.messages(&path, CORE));
            let refused = burst.custom_button_refusals;
            if self.drained(completed, refused) {
                return fresh_click(game, scope);
            }
            game.check(Instant::now() < deadline, format!("{self:?}: {completed} clicks and {refused} full refusals for {} keys", self.total()))?;
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

fn saturate(game: &mut Game, scope: Scope, save: &str) -> Played<Session> {
    let user = game.user()?;
    let hold_dir = user.path().join("queue-hold");
    let inputs = hold_dir.join("hold_inputs");
    let events = hold_dir.join("hold_events");
    let () = game.ask(&TimeRequest::Pause {})?;
    settle();
    fs::create_dir_all(&hold_dir).map_err(io)?;
    game.check(!inputs.exists() && !events.exists(), "unexpected queue hold before saturation")?;

    let initial = variable(game, scope, CLICKS)?;
    let mark = Mark::of(&user);
    with_hold(&inputs, || {
        send_alt_q(game, HeldQueue::Inputs.total())?;
        device_reset(game, "device reset under hold_inputs")
    })?;
    let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
    let () = game.ask(&TimeRequest::Resume {})?;
    HeldQueue::Inputs.wait(game, scope, initial, mark)?;

    // A world reset must revoke the pending inputs without waiting for release.
    let () = game.ask(&TimeRequest::Pause {})?;
    settle();
    let mark = Mark::of(&user);
    let _: Session = with_hold(&inputs, || {
        send_alt_q(game, HeldQueue::Inputs.total())?;
        let burst = PublicationTrace::parse(&mark.messages(&user.core_log(), CORE));
        game.check(burst.custom_button_refusals >= 16, "input queue did not fill before in-game load")?;
        game.ask(&MenuRequest::Load { save: save.into() })
    })?;
    close_menu_after_load(game)?;
    let after_load = view(game)?;
    let after_scope = Scope::Country(after_load.player.unwrap());
    expect(game, after_scope, CLICKS, 0.)?;
    fresh_click(game, after_scope)?;
    expect(game, after_scope, CLICKS, 1.)?;

    // Let commands execute while the interface cannot collect their receipts.
    settle();
    let initial = variable(game, after_scope, CLICKS)?;
    let mark = Mark::of(&user);
    with_hold(&events, || {
        send_alt_q(game, HeldQueue::Events.total())?;
        device_reset(game, "device reset under hold_events")
    })?;
    let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
    let () = game.ask(&TimeRequest::Resume {})?;
    HeldQueue::Events.wait(game, after_scope, initial, mark)?;

    settle();
    let loaded: Session = with_hold(&events, || {
        send_alt_q(game, 80)?;
        game.console("autosave")?;
        game.ask(&MenuRequest::Load { save: save.into() })
    })?;
    let _ = fs::remove_dir_all(&hold_dir);
    Ok(loaded)
}

fn view(game: &mut Game) -> Played<Session> {
    let mut session = game.session()?;
    if session.player.is_none() {
        session = game.ask(&SessionRequest::View { country: FRANCE })?;
    }
    game.check(session.player.is_some(), "no country in view for top bar")?;
    settle();
    Ok(session)
}

fn fresh_click(game: &mut Game, scope: Scope) -> Played<()> {
    settle();
    let before = variable(game, scope, CLICKS)?;
    click(game, TOP)?;
    expect(game, scope, CLICKS, before + 1.)
}

fn first_hover(game: &mut Game) -> Played<u128> {
    let start: Time = game.ask(&TimeRequest::Get {})?;
    move_to(game, NEUTRAL)?;
    std::thread::sleep(Duration::from_millis(250));
    let baseline = visual::capture(game, None)?;
    baseline.assert_not_blank(game, "top bar before hover")?;
    let hit = Instant::now();
    move_to(game, TOP)?;
    let mut previous = None;
    loop {
        std::thread::sleep(Duration::from_millis(60));
        let frame = visual::capture(game, None)?;
        let elapsed = hit.elapsed().as_millis();
        game.check(elapsed <= 3000, "top bar tooltip starved for three seconds")?;
        let changed = baseline.region_diff_ratio(&frame, 1040, 46, 1280, 180, 75).unwrap_or_default() > 0.04;
        if changed {
            if let Some(first) = previous {
                let mut end: Time = game.ask(&TimeRequest::Get {})?;
                while end.date.0 <= start.date.0 && hit.elapsed().as_millis() <= 4000 {
                    std::thread::sleep(Duration::from_millis(80));
                    end = game.ask(&TimeRequest::Get {})?;
                }
                let still_shown = visual::capture(game, None)?;
                let sustained = baseline.region_diff_ratio(&still_shown, 1040, 46, 1280, 180, 75).unwrap_or_default() > 0.04;
                game.check(
                    sustained && !start.paused && !end.paused && start.speed == 5 && end.speed == 5 && end.date.0 > start.date.0,
                    "hover did not stay visible across running speed-5 days",
                )?;
                return Ok(first);
            }
            previous = Some(elapsed);
        } else {
            previous = None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_drawing_window_stats, DrawingWindowStats};

    #[test]
    fn player_build_is_the_default_and_the_longer_run_uses_developer_options() {
        use super::{Build, Concurrency, Parameters, Scenario};
        let mut p = Parameters::default();
        assert_eq!(Concurrency.build(&p), Build::Player);
        p.0.insert("saturate".into(), "true".into());
        assert_eq!(Concurrency.build(&p), Build::Dev);
    }

    #[test]
    fn key_batches_preserve_every_press() {
        use super::key_chunks;
        assert_eq!(key_chunks(272).collect::<Vec<_>>(), [100, 100, 72]);
        assert_eq!(key_chunks(530).collect::<Vec<_>>(), [100, 100, 100, 100, 100, 30]);
        assert_eq!(key_chunks(700).collect::<Vec<_>>(), [100; 7]);
        assert_eq!(key_chunks(80).collect::<Vec<_>>(), [80]);
        assert_eq!(key_chunks(200).collect::<Vec<_>>(), [100, 100]);
    }

    #[test]
    fn saturation_requires_full_refusals_and_exact_click_accounting() {
        use super::HeldQueue::{Events, Inputs};
        assert!(Inputs.drained(256., 16));
        assert!(Inputs.drained(252., 20));
        assert!(Events.drained(512., 188));
        assert!(Events.drained(543., 157));
        assert!(Events.drained(640., 60));
        for (completed, refused) in [(251., 21), (257., 15), (255., 16), (256., 17)] {
            assert!(!Inputs.drained(completed, refused));
        }
        for (completed, refused) in [(499., 201), (641., 59), (700., 0), (543., 156)] {
            assert!(!Events.drained(completed, refused));
        }
    }

    #[test]
    fn parses_drawing_window_stats() {
        let line = "drawing: 42.3 L1 fps + 18.0 full fps (0 inline, 127 skipped, 14 held); async saves 1; presentation wait sim 4 ms / main 1 ms; 2 crossing(s), 9 deferred, held back longest by 0x8c1430 2x 12 ms";
        assert_eq!(parse_drawing_window_stats(line), Some(DrawingWindowStats { l1_fps: 42.3, full_fps: 18., inline: 0, skipped: 127, held: 14 }));
        assert_eq!(parse_drawing_window_stats("drawing: simulation thread started (tid 123)"), None);
        assert_eq!(parse_drawing_window_stats(&line.replace("42.3", "NaN")), None);
        assert_eq!(parse_drawing_window_stats(&line.replace("127 skipped, ", "")), None);
        assert_eq!(parse_drawing_window_stats(&line.replace("full fps", "full fps + 0.0 inline fps")), parse_drawing_window_stats(line));
        assert!(super::trace::verify_messages(&[format!("{line}; L2 yields 0")]).is_err());
    }
}
