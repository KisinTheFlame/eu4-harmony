//! `concurrency`: deterministic interactive concurrency stress against 0.5.0's
//! off-main-thread single-player simulation and background save compression on
//! the player build.
//!
//! 1. High-load late game (`observer-1800.7.1`) running at speed 5 while the
//!    scenario continuously injects wheel zooms, drags, cursor hover sweeps
//!    across HUD and map, native panel toggles, and pause/resume switches—
//!    asserting prompt main-thread responsiveness, live changing frames, and
//!    forward date progression.
//! 2. Interruption boundary checks: triggering in-game load and in-process
//!    return to main menu immediately after `autosave` while speed-5
//!    simulation and background saving (both compressed and uncompressed) are
//!    actively in flight, then confirming the saved file reloads cleanly.
use super::{game::set_setting, text, visual, Build, Game, Parameter, Parameters, Played, Scenario};
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    input::{Button, Direction, InputRequest, Keys},
    menu::MenuRequest,
    session::Session,
    time::TimeRequest,
    ProvinceId,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub struct Concurrency;

impl Scenario for Concurrency {
    fn name(&self) -> &'static str {
        "concurrency"
    }

    fn about(&self) -> &'static str {
        "concurrent speed-5 off-main-thread simulation + rapid pan/zoom/hover/panel interactions and immediate load/return during active background saves"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Player
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[Parameter { name: "save", default: "observer-1800.7.1", about: "late-game save used for high-load speed-5 concurrent stress" }]
    }

    fn saves(&self, parameters: &Parameters) -> Vec<String> {
        vec![parameters.text("save")]
    }

    fn play(&self, game: &mut Game, parameters: &Parameters, record: &mut Value) -> Played<()> {
        let save = crate::saves::save_name(&parameters.text("save"));
        let user = game.user()?;
        let game_settings = user.path().join("settings.txt");
        *record = json!({});

        // Phase 1: default compressed autosaves + high-load speed-5 interaction burst.
        game.end();
        set_setting(&game_settings, "compress_autosave", "yes")?;
        game.restart()?;

        game.ask::<Session>(&MenuRequest::Load { save: save.clone() })?;
        let began = game.observe_with_no_country()?;
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(151)), x: None, y: None, glide: Some(false) })?;
        let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
        let () = game.ask(&TimeRequest::Resume {})?;

        let frame_start = visual::capture(game, Some(25))?;
        frame_start.assert_not_blank(game, "concurrency speed-5 initial frame")?;

        let mut max_rpc_ms = 0u128;
        let mut live_checks = 0u32;
        let key_f1 = Keys::parse("f1").expect("f1");
        let key_esc = Keys::parse("escape").expect("escape");
        let key_space = Keys::parse("space").expect("space");

        for step in 0..24u32 {
            let x = 300 + ((step * 197) % 1300);
            let y = 180 + ((step * 131) % 720);
            let dir = if step % 2 == 0 { Direction::Up } else { Direction::Down };

            let t0 = Instant::now();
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
            let _: Camera = game.ask_within(&CameraRequest::Get {}, Duration::from_secs(20))?;
            max_rpc_ms = max_rpc_ms.max(t0.elapsed().as_millis());

            if step % 8 == 7 {
                let f = visual::capture(game, Some(25))?;
                f.assert_not_blank(game, &format!("concurrency frame step {step}"))?;
                live_checks += 1;
            }
            std::thread::sleep(Duration::from_millis(120));
        }

        let after_burst = game.session()?;
        let days_advanced = super::days_between(began.date, after_burst.date);
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(183)), x: None, y: None, glide: Some(false) })?;
        std::thread::sleep(Duration::from_millis(200));
        let frame_end = visual::capture(game, Some(25))?;
        frame_end.assert_not_blank(game, "concurrency post-burst frame")?;
        let visual_diff = visual::assert_frames_changed(game, &frame_start, &frame_end, 0.03, "concurrency post-burst rendering liveness")?;
        game.check(days_advanced >= 5, format!("speed-5 simulation stalled during concurrent interactions ({} -> {})", began.date, after_burst.date))?;

        // Phase 2: Interruption races during active speed-5 simulation &
        // background saving (compressed first, then uncompressed).
        let mut race_results = Vec::new();
        for compress in [true, false] {
            if !compress {
                game.end();
                set_setting(&game_settings, "compress_autosave", "no")?;
                game.restart()?;
                game.ask::<Session>(&MenuRequest::Load { save: save.clone() })?;
                game.observe_with_no_country()?;
            }
            let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
            let () = game.ask(&TimeRequest::Resume {})?;
            std::thread::sleep(Duration::from_millis(500));
            // Trigger background autosave and immediately issue an in-game load.
            game.console("autosave")?;
            let reloaded: Session = game.ask(&MenuRequest::Load { save: save.clone() })?;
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
            race_results.push(json!({
                "compress_autosave": compress,
                "mid_save_load_date": reloaded.date.to_string(),
                "post_return_autosave_date": check_loaded.date.to_string(),
            }));
        }

        *record = json!({
            "began": began.date.to_string(),
            "after_burst": after_burst.date.to_string(),
            "days_advanced": days_advanced,
            "max_rpc_ms": max_rpc_ms,
            "live_frame_checks": live_checks,
            "visual_diff": (visual_diff * 1000.0).round() / 1000.0,
            "save_races": race_results,
        });
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### Concurrent interaction & save races".into(),
            String::new(),
            format!(
                "Speed-5 interaction burst: {} -> {} ({} days), max batch RPC {} ms, {} non-blank checks, frame diff {}.",
                text(&record["began"]),
                text(&record["after_burst"]),
                text(&record["days_advanced"]),
                text(&record["max_rpc_ms"]),
                text(&record["live_frame_checks"]),
                text(&record["visual_diff"]),
            ),
            format!("Background save interruption races passed: {}.", record["save_races"].as_array().map_or(0, Vec::len)),
        ]
    }
}
