//! `windows`: native extension window lifetime, virtual file mounting,
//! window activation / input ordering, and scaled UI mod compatibility:
//! 1. `qa-windows`: initial/replaced/cleared list rows, fixed panels, custom
//!    TGA panel entry, tooltip clearing, pop-up answers, reload, in-game load
//!    and session teardown, plus PhysFS virtual file mount and `error.log` checks.
//! 2. `qa-window-ordering`: keyboard reverse open-order Escape/Return dispatch,
//!    non-activating text refresh, pointer click activation without replay, and
//!    army panel (`single_unitpanel`) attached button + glow icon through 20 days.
//! 3. Synthetic 2K scaled UI mod + `qa-windows` + `qa-window-ordering`: verifies
//!    both the panel button strip (`floating_buttons`) and the army panel button
//!    area (`single_unitpanel`) adapt to a 1.2x UI overhaul and respond to clicks
//!    at their adapted 2K positions.
use super::{game::read_setting, logs::Mark, text, visual, Build, Game, Parameter, Parameters, Played, Scenario, Stop};
use eu4_harmony_manifest::pdx;
use eu4_harmony_remote::{
    armies::{Army, ArmyKind, ArmyRequest},
    camera::{Camera, CameraRequest},
    extensions::{ExtensionRequest, Reloaded},
    input::{Button, InputRequest, Keys},
    menu::MenuRequest,
    popups::{Popup, PopupRequest},
    questions::{Question, QuestionRequest},
    screenshot::{Screenshot, ScreenshotRequest},
    session::Session,
    time::TimeRequest,
    ArmyId, CountryTag, ProvinceId,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

pub struct Windows;

mod interaction;
pub use interaction::Interaction;

const LIFETIME_MOD: &str = "qa-windows";
const ORDERING_MOD: &str = "qa-window-ordering";
const CLEAN_SAVE: &str = "test-regular-1444";
const STEPS: u32 = 7;

fn mod_path(name: &str) -> PathBuf {
    crate::repo().join("xtask/src/scenario/mods").join(name)
}

impl Scenario for Windows {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn about(&self) -> &'static str {
        "native extension windows, PhysFS asset mounts, reload/session teardown, Escape/Return and pointer ordering, and army panel attached controls"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Player
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn saves(&self, _: &Parameters) -> Vec<String> {
        vec![CLEAN_SAVE.into()]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![mod_path(LIFETIME_MOD)]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let user = game.user()?;
        let core = Mark::of(&user);
        *record = json!({"courses": [], "captures": [], "native_errors": []});

        // Phase 1: native window lifetime, panel entries, reload/load/session teardown,
        // PhysFS mounts and game error.log.
        let extension = Mark::of_extension(&user, LIFETIME_MOD);
        let _: Session = game.ask(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) })?;
        let load_error = Mark::default()
            .messages(&user.core_log(), eu4_harmony_logging::CORE)
            .into_iter()
            .find(|line| line.contains(&format!("extension \"{LIFETIME_MOD}\" not loaded:")));
        game.check(load_error.is_none(), load_error.unwrap_or_default())?;
        let _: () = game.ask(&TimeRequest::Pause {})?;
        course(game, "new-game", record)?;
        let reloaded: Reloaded = game.ask(&ExtensionRequest::Reload { id: LIFETIME_MOD.into() })?;
        game.check(reloaded.session && reloaded.lost.is_none(), format!("the window probe did not reload with its saved data: {:?}", reloaded.lost))?;
        course(game, "extension-reload", record)?;
        game.autosave_and_load()?;
        let _: () = game.ask(&TimeRequest::Pause {})?;
        course(game, "in-game-load", record)?;
        // Leave a window open when the session ends; a new session must build
        // its own objects rather than keep handles from the previous world.
        game.return_to_menu()?;
        let _: Session = game.ask(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) })?;
        let _: () = game.ask(&TimeRequest::Pause {})?;
        course(game, "next-session", record)?;
        game.return_to_menu()?;

        let lines = extension.extension_messages(&user, LIFETIME_MOD);
        let completed = lines.iter().filter(|line| line.starts_with("qa-windows completed ")).count();
        let failures = extension_failures(&lines);
        let startup_lines = Mark::default().messages(&user.core_log(), eu4_harmony_logging::CORE);
        let (mount_count, framework_file_issues) = check_framework_files(&startup_lines);
        let error_log = std::fs::read_to_string(user.path().join("logs").join("error.log")).unwrap_or_default();
        let game_error_log_issues = game_error_log_issues(&error_log);
        record["completed_steps"] = json!(completed);
        record["extension_errors"] = json!(failures);
        record["mount_count"] = json!(mount_count);
        record["framework_file_issues"] = json!(framework_file_issues);
        record["game_error_log_issues"] = json!(game_error_log_issues);
        game.check(completed == (STEPS * 4) as usize, format!("the window probe completed {completed} steps, expected {}", STEPS * 4))?;
        game.check(failures.is_empty(), format!("window probe errors: {failures:?}"))?;
        game.check(framework_file_issues.is_empty(), format!("framework virtual file mount issues: {framework_file_issues:?}"))?;
        game.check(game_error_log_issues.is_empty(), format!("game error.log reported framework/extension asset errors: {game_error_log_issues:?}"))?;

        // Phase 2: combined keyboard + pointer ordering and army-panel attached controls
        // in one launch (loading a saved game avoids the new-game startup_screen dialog).
        game.mods(vec![mod_path(ORDERING_MOD)]);
        game.restart()?;
        let ui_scale = window_scale(game)?;
        let _: Session = game.ask(&MenuRequest::Load { save: CLEAN_SAVE.into() })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_questions(game)?;
        // 2a. Keyboard reverse open-order dispatch and non-activating text refresh.
        let ord_mark = open_pointer_windows(game)?;

        // 2b. Pointer click activation without replay.
        // `ptr_first` sits at top_left offset (100, 140), button `activate` at (24, 90)
        // with size (109, 31): GUI center is (178.5, 245.5), scaled by game_ui_scale.
        let click_x = (178.5 * ui_scale).round() as u32;
        let click_y = (245.5 * ui_scale).round() as u32;
        let () = game.ask(&InputRequest::Click { x: click_x, y: click_y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
        wait_for_log(game, &ord_mark, ORDERING_MOD, "qa-ordering-pointer first action once", Duration::from_secs(20))?;

        // 2b-bis. Z-order backdrop check: while `ptr_first` is open at GUI
        // `(100, 140, 340x250)` above `ptr_second`, pan the camera across
        // unit/fort-dense provinces and verify map icons never bleed through
        // the opaque interior of `ptr_first` (`[120..260] x [165..365]` GUI).
        let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(183)), x: None, y: None, glide: Some(false) })?;
        let _: Camera = game.ask(&CameraRequest::Zoom { height: 260 })?;
        std::thread::sleep(Duration::from_millis(300));
        let z_base = visual::capture(game, Some(50))?;
        let sx = ui_scale * (z_base.width as f64 / z_base.frame_width.max(1) as f64);
        let sy = ui_scale * (z_base.height as f64 / z_base.frame_height.max(1) as f64);
        let (rx0, ry0) = ((120.0 * sx).round() as u32, (165.0 * sy).round() as u32);
        let (rx1, ry1) = ((260.0 * sx).round() as u32, (365.0 * sy).round() as u32);
        let mut max_panel_bleed = 0.0f64;
        for prov in [134u32, 151u32, 236u32] {
            let _: Camera = game.ask(&CameraRequest::LookAt { province: Some(ProvinceId(prov)), x: None, y: None, glide: Some(false) })?;
            std::thread::sleep(Duration::from_millis(300));
            let panned = visual::capture(game, Some(50))?;
            visual::assert_frames_changed(game, &z_base, &panned, 0.05, &format!("camera pan to province {prov} during Z-order check"))?;
            let bleed = z_base
                .region_diff_ratio(&panned, rx0, ry0, rx1, ry1, 18)
                .ok_or_else(|| Stop::Failed(format!("invalid Z-order ROI [{rx0}..{rx1}]x[{ry0}..{ry1}] for {}x{} frame", z_base.width, z_base.height)))?;
            max_panel_bleed = max_panel_bleed.max(bleed);
        }
        game.check(
            max_panel_bleed <= 0.01,
            format!("map icons bled over open extension window `ptr_first` during camera pan (max_panel_bleed={max_panel_bleed:.4})"),
        )?;

        press_key(game, "escape")?;
        wait_for_log(game, &ord_mark, ORDERING_MOD, "qa-ordering-pointer passed", Duration::from_secs(20))?;

        // 2c. Select an army so `single_unitpanel` opens with its attached button and
        // glow icon, then sweep cursor hover across the army panel and outliner while
        // running at speed 5 (covering the derived-window hide path and 0.3.1 stale
        // scrollbar scene-list regression).
        let (selected, width, height) = select_land_army(game)?;
        let before = game.session()?.date;
        let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
        let () = game.ask(&TimeRequest::Resume {})?;
        let mut hover_moves = 0u32;
        for step in 0..12u32 {
            let (gx, gy) = if step % 2 == 0 {
                (120.0 + f64::from((step / 2) * 50), 360.0 + f64::from((step / 2) * 45))
            } else {
                ((width as f64 / ui_scale) - 120.0, 220.0 + f64::from((step / 2) * 50))
            };
            let px = (gx * ui_scale).round().clamp(0.0, width.saturating_sub(1) as f64) as u32;
            let py = (gy * ui_scale).round().clamp(0.0, height.saturating_sub(1) as f64) as u32;
            let () = game.ask(&InputRequest::Move { x: px, y: py, modifiers: None, scale: None })?;
            hover_moves += 1;
            std::thread::sleep(Duration::from_millis(80));
        }
        let () = game.ask(&TimeRequest::Pause {})?;
        let mid = game.session()?.date;
        let after = if mid.0 < before.0 + 20 { game.run((before.0 + 20 - mid.0) as u32)? } else { mid };
        game.check(after.0 > before.0, format!("time did not advance with army panel open: {before} -> {after}"))?;

        let ord_lines = ord_mark.extension_messages(&user, ORDERING_MOD);
        let ord_failures = extension_failures(&ord_lines);
        let native_errors: Vec<String> = core
            .since(&user.core_log())
            .into_iter()
            .filter(|line| {
                (line.contains(" windows:") && !line.contains("windows: reading "))
                    || line.contains("window ordering:")
                    || line.contains("window activation:")
                    || line.contains("late native tooltip:")
            })
            .collect();
        record["ordering"] = json!({
            "keyboard_passed": true,
            "pointer_passed": true,
            "max_panel_bleed": (max_panel_bleed * 10000.0).round() / 10000.0,
            "ui_scale": ui_scale,
            "click": [click_x, click_y],
            "selected_army": selected.0.to_string(),
            "hover_moves": hover_moves,
            "advanced_from": before.to_string(),
            "advanced_to": after.to_string(),
            "errors": ord_failures,
        });
        record["native_errors"] = json!(native_errors);
        game.check(ord_failures.is_empty(), format!("qa-window-ordering errors: {ord_failures:?}"))?;
        game.check(native_errors.is_empty(), format!("native window or ordering errors: {native_errors:?}"))?;
        game.return_to_menu()?;

        // Phase 3: synthetic 1.2x (2K) UI overhaul mod + `qa-windows` +
        // `qa-window-ordering`. Verifies both `floating_buttons` and
        // `single_unitpanel` adapt their geometry from the active `.gui` files
        // and respond to pointer clicks at their shifted 2K positions.
        let scaled_ui = TempScaledUiMod::create(game.game_dir()?)?;
        game.mods(vec![scaled_ui.path().to_path_buf(), mod_path(LIFETIME_MOD), mod_path(ORDERING_MOD)]);
        let scaled_core = Mark::of(&user);
        game.restart()?;
        let _: Session = game.ask(&MenuRequest::Load { save: CLEAN_SAVE.into() })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_questions(game)?;

        let scaled_win_mark = Mark::of_extension(&user, LIFETIME_MOD);
        let scaled_ord_mark = Mark::of_extension(&user, ORDERING_MOD);
        // Reload once in-session so both probes emit fresh markers after `scaled_*_mark`.
        let reloaded_win: Reloaded = game.ask(&ExtensionRequest::Reload { id: LIFETIME_MOD.into() })?;
        game.check(reloaded_win.session, "qa-windows did not reload in scaled-UI phase")?;
        let reloaded_ord: Reloaded = game.ask(&ExtensionRequest::Reload { id: ORDERING_MOD.into() })?;
        game.check(reloaded_ord.session, "qa-window-ordering did not reload in scaled-UI phase")?;

        // 3a. Click `qa-windows`'s custom TGA entry button at 2K slot 2
        // (left of Curia and HRE in England 1444): `(-432 - 54*2, -69) = (-540, -69)`,
        // scaled 1.2x (~49x48), center at `(gw - 516, gh - 45)`.
        wait_for_log(game, &scaled_win_mark, LIFETIME_MOD, "qa-windows window probe true", Duration::from_secs(30))?;
        std::thread::sleep(Duration::from_millis(500));
        let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: None })?;
        let (width, height) = png_dimensions(&shot.image.bytes).ok_or_else(|| Stop::Failed("could not read screenshot PNG dimensions".into()))?;
        let (gw, gh) = (width as f64 / ui_scale, height as f64 / ui_scale);
        let entry_x = ((gw - 516.0) * ui_scale).round().clamp(0.0, width.saturating_sub(1) as f64) as u32;
        let entry_y = ((gh - 45.0) * ui_scale).round().clamp(0.0, height.saturating_sub(1) as f64) as u32;
        let () = game.ask(&InputRequest::Click { x: entry_x, y: entry_y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
        wait_for_log(game, &scaled_win_mark, LIFETIME_MOD, "qa-windows window probe false", Duration::from_secs(20))?;

        // 3b. Select a land army (larger box-drag clears any centered pop-up)
        // and click `ordering_probe` at its 2K-adapted `single_unitpanel` slot 0:
        // panel `show_position` `(20, 260)` + adapted `slot0 (618, 96)` + half button `(24, 24)` = `(662, 380)`.
        let (scaled_army, _, _) = select_land_army(game)?;
        std::thread::sleep(Duration::from_millis(500));
        let host_x = (662.0 * ui_scale).round().clamp(0.0, width.saturating_sub(1) as f64) as u32;
        let host_y = (380.0 * ui_scale).round().clamp(0.0, height.saturating_sub(1) as f64) as u32;
        let () = game.ask(&InputRequest::Click { x: host_x, y: host_y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
        wait_for_log(game, &scaled_ord_mark, ORDERING_MOD, "qa-ordering-pointer host action 1", Duration::from_secs(20))?;

        let scaled_core_lines = scaled_core.since(&user.core_log());
        let has_strip_splice = scaled_core_lines.iter().any(|line| {
            line.contains("splice: floating_buttons layout in interface/menubar.gui: first=(-432, -69), step=(-54, 0)")
                && line.contains("image_scale=Some(1.2)")
        });
        let has_unit_splice = scaled_core_lines
            .iter()
            .any(|line| line.contains("splice: single_unitpanel button area in interface/unitpanel_main.gui: frame=(605, 83) 84x469, slot0=(618, 96)"));
        let scaled_native_errors: Vec<String> = scaled_core_lines
            .into_iter()
            .filter(|line| {
                (line.contains(" windows:") && !line.contains("windows: reading "))
                    || line.contains("window ordering:")
                    || line.contains("window activation:")
                    || line.contains("late native tooltip:")
            })
            .collect();
        record["scaled_ui"] = json!({
            "strip_adapted": has_strip_splice,
            "unitpanel_adapted": has_unit_splice,
            "entry_click": [entry_x, entry_y],
            "host_click": [host_x, host_y],
            "selected_army": scaled_army.0.to_string(),
            "native_errors": scaled_native_errors,
        });
        game.check(has_strip_splice, "scaled-UI phase did not log adapted 2K floating_buttons layout")?;
        game.check(has_unit_splice, "scaled-UI phase did not log adapted 2K single_unitpanel button area")?;
        game.check(scaled_native_errors.is_empty(), format!("scaled-UI phase native errors: {scaled_native_errors:?}"))?;
        game.return_to_menu()
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### Native window courses".into(),
            String::new(),
            format!("Courses completed: {}. Steps answered: {}.", text(&record["courses"]), text(&record["completed_steps"])),
            format!(
                "Native errors: {}. Extension errors: {}. Framework file mounts: {} (issues: {}). Game error.log issues: {}.",
                text(&record["native_errors"]),
                text(&record["extension_errors"]),
                text(&record["mount_count"]),
                text(&record["framework_file_issues"]),
                text(&record["game_error_log_issues"]),
            ),
            String::new(),
            format!(
                "Ordering: keyboard {}, pointer {} (UI scale {}, click {}), army panel attached controls held open through time advance (army {}, {} to {}).",
                text(&record["ordering"]["keyboard_passed"]),
                text(&record["ordering"]["pointer_passed"]),
                text(&record["ordering"]["ui_scale"]),
                text(&record["ordering"]["click"]),
                text(&record["ordering"]["selected_army"]),
                text(&record["ordering"]["advanced_from"]),
                text(&record["ordering"]["advanced_to"]),
            ),
            format!(
                "Scaled 2K UI: strip adapted {}, army panel adapted {}, entry click {}, army button click {} (army {}).",
                text(&record["scaled_ui"]["strip_adapted"]),
                text(&record["scaled_ui"]["unitpanel_adapted"]),
                text(&record["scaled_ui"]["entry_click"]),
                text(&record["scaled_ui"]["host_click"]),
                text(&record["scaled_ui"]["selected_army"]),
            ),
            String::new(),
            format!("Captures in the claim's retained framework logs: {}.", text(&record["captures"])),
            "Captures require visual inspection; passing this scenario alone does not prove pixel placement, hover presentation, device-loss recovery or a native failure injected during construction.".into(),
        ]
    }
}

const REQUIRED_MOUNTED_FILES: &[&str] =
    &["interface/eu4harmony_windows.gui", "interface/eu4harmony_windows.gfx", "gfx/interface/eu4harmony/qa-windows/probe_entry.tga"];

/// Verifies that the final `PHYSFS_init` mount included the framework window
/// definitions plus `qa-windows`'s entry image, and that the game actually read
/// `interface/eu4harmony_windows.gui`.
fn check_framework_files(core_messages: &[String]) -> (usize, Vec<String>) {
    let mounts: Vec<&String> = core_messages.iter().filter(|line| line.starts_with("framework files: mounted ")).collect();
    let mut issues = Vec::new();
    match mounts.last() {
        None => issues.push("core.log recorded no `framework files: mounted` line".into()),
        Some(last_mount) => {
            for file in REQUIRED_MOUNTED_FILES {
                if !last_mount.contains(file) {
                    issues.push(format!("final framework files mount omitted {file:?}: {last_mount}"));
                }
            }
        }
    }
    let served_gui = core_messages.iter().any(|line| line.contains("served \"interface/eu4harmony_windows.gui\""));
    if !served_gui {
        issues.push("core.log did not record serving `interface/eu4harmony_windows.gui`".into());
    }
    (mounts.len(), issues)
}

/// Returns any lines in EU4's `logs/error.log` referencing framework or
/// `qa-windows` assets (e.g. missing sprites or unmounted `.gui`/`.gfx` files).
fn game_error_log_issues(error_log: &str) -> Vec<String> {
    error_log
        .lines()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            lower.contains("eu4harmony") || lower.contains("qa-windows") || lower.contains("qa_entry")
        })
        .map(|line| line.trim().to_string())
        .collect()
}

fn course(game: &mut Game, name: &str, record: &mut Value) -> Played<()> {
    for step in 1..=STEPS {
        let title = format!("QA windows step {step}");
        let deadline = Instant::now() + Duration::from_secs(45);
        let popup = loop {
            let popups: Vec<Popup> = game.ask_within(&PopupRequest::List {}, Duration::from_secs(15))?;
            if let Some(popup) = popups.into_iter().find(|popup| popup.mod_id == LIFETIME_MOD && popup.title == title) {
                break popup;
            }
            game.check(Instant::now() < deadline, format!("{name}: the window probe did not reach step {step}"))?;
            std::thread::sleep(Duration::from_millis(100));
        };
        if matches!(step, 2 | 5) {
            let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: Some(50) })?;
            let file = format!("qa-windows-{name}-{step}.png");
            std::fs::write(game.user()?.logs().join(&file), &shot.image.bytes).map_err(|e| Stop::Failed(format!("write {file}: {e}")))?;
            record["captures"].as_array_mut().expect("captures declared").push(json!(file));
        }
        let _: () = game.ask(&PopupRequest::Answer { popup: popup.popup, button: 1 })?;
    }
    // The answer queues its action; another request runs at a later safe
    // point, after the final marker's action and the native synchronization.
    let _: Session = game.session()?;
    record["courses"].as_array_mut().expect("courses declared").push(json!(name));
    Ok(())
}

fn window_scale(game: &Game) -> Played<f64> {
    Ok(read_setting(&game.user()?.path().join("settings.txt"), "game_ui_scale")
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|&s| s > 0.25 && s <= 4.0)
        .unwrap_or(1.0))
}

fn open_pointer_windows(game: &mut Game) -> Played<Mark> {
    let mark = Mark::of_extension(&game.user()?, ORDERING_MOD);
    let reloaded: Reloaded = game.ask(&ExtensionRequest::Reload { id: ORDERING_MOD.into() })?;
    game.check(reloaded.session, "qa-window-ordering reloaded without an active session")?;
    wait_for_log(game, &mark, ORDERING_MOD, "qa-window-ordering text and repeated open applied", Duration::from_secs(30))?;
    press_key(game, "escape")?;
    wait_for_log(game, &mark, ORDERING_MOD, "qa-window-ordering last closed; first reopened", Duration::from_secs(20))?;
    press_key(game, "escape")?;
    wait_for_log(game, &mark, ORDERING_MOD, "qa-window-ordering reopened first closed by Escape", Duration::from_secs(20))?;
    press_key(game, "enter")?;
    wait_for_log(game, &mark, ORDERING_MOD, "qa-window-ordering keyboard passed", Duration::from_secs(20))?;
    wait_for_log(game, &mark, ORDERING_MOD, "qa-ordering-pointer ready", Duration::from_secs(20))?;
    // Opening the windows precedes building their first hit lists.
    std::thread::sleep(Duration::from_millis(500));
    let _: Session = game.session()?;
    Ok(mark)
}

fn press_key(game: &mut Game, name: &str) -> Played<()> {
    let keys = Keys::parse(name).map_err(Stop::Failed)?;
    game.ask(&InputRequest::Key { keys, repeat: None })
}

/// Answers any open country events so keyboard input reaches the fixture.
fn answer_questions(game: &mut Game) -> Played<()> {
    let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
    for q in questions {
        if let Some(first) = q.options.first() {
            let () = game.ask(&QuestionRequest::Answer { question: q.id, option: first.option })?;
        }
    }
    let _: Session = game.session()?;
    Ok(())
}

fn wait_for_log(game: &mut Game, mark: &Mark, id: &str, needle: &str, timeout: Duration) -> Played<()> {
    let user = game.user()?;
    let deadline = Instant::now() + timeout;
    loop {
        let lines = mark.extension_messages(&user, id);
        if lines.iter().any(|l| l.contains(needle)) {
            return Ok(());
        }
        let errors = extension_failures(&lines);
        if !errors.is_empty() {
            return Err(Stop::Failed(format!("{id} failed while waiting for {needle:?}: {errors:?}")));
        }
        if Instant::now() >= deadline {
            if let Ok(shot) = game.ask::<Screenshot>(&ScreenshotRequest::Take { scale: Some(50) }) {
                let _ = std::fs::write(user.logs().join(format!("{id}-timeout.png")), &shot.image.bytes);
            }
            let popups: Vec<Popup> = game.ask(&PopupRequest::List {}).unwrap_or_default();
            let questions: Vec<Question> = game.ask(&QuestionRequest::List {}).unwrap_or_default();
            return Err(Stop::Failed(format!(
                "{id} did not log {needle:?} within {} s; popups={:?}; questions={:?}; last lines: {:?}",
                timeout.as_secs(),
                popups.iter().map(|p| (&p.mod_id, &p.title)).collect::<Vec<_>>(),
                questions.iter().map(|q| (&q.id, &q.title)).collect::<Vec<_>>(),
                lines.iter().rev().take(5).collect::<Vec<_>>()
            )));
        }
        let _: Session = game.session()?;
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn extension_failures(lines: &[String]) -> Vec<String> {
    lines.iter().filter(|l| l.contains("error:") || l.starts_with("stopped:") || l.contains("assertion failed")).cloned().collect()
}

/// Centers the camera on one of the player's land armies and box-selects it
/// around the viewport center, confirming selection through `army.selected`, and
/// returns the selected army along with the viewport dimensions in pixels.
fn select_land_army(game: &mut Game) -> Played<(ArmyId, u32, u32)> {
    let armies: Vec<Army> = game.ask(&ArmyRequest::List {})?;
    let land: Vec<&Army> = armies.iter().filter(|a| a.kind == ArmyKind::Army).collect();
    game.check(!land.is_empty(), "the country has no land army to select")?;
    let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: None })?;
    let (width, height) = png_dimensions(&shot.image.bytes).ok_or_else(|| Stop::Failed("could not read screenshot PNG dimensions".into()))?;
    let (cx, cy) = (width / 2, height / 2);

    for army in land.iter().filter(|a| a.province.is_some()).take(3) {
        let _: Camera = game.ask(&CameraRequest::LookAt { province: army.province, x: None, y: None, glide: Some(false) })?;
        let _: Camera = game.ask(&CameraRequest::Zoom { height: 220 })?;
        std::thread::sleep(Duration::from_millis(300));
        let _: Session = game.session()?;
        for half in [120u32, 240u32, 360u32] {
            let () = game.ask(&InputRequest::Drag {
                from_x: cx.saturating_sub(half),
                from_y: cy.saturating_sub(half),
                to_x: (cx + half).min(width.saturating_sub(1)),
                to_y: (cy + half).min(height.saturating_sub(1)),
                button: Some(Button::Left),
                modifiers: None,
                scale: None,
            })?;
            std::thread::sleep(Duration::from_millis(250));
            if let Ok(selected) = game.try_ask::<ArmyId>(&ArmyRequest::Selected {}, Duration::from_secs(15))? {
                return Ok((selected, width, height));
            }
        }
    }
    Err(Stop::Failed("could not select a land army to open single_unitpanel".into()))
}

/// Reads width and height from a PNG's IHDR chunk (bytes 16..24).
fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[0..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

/// Temporary synthetic 1.2x (2K) UI mod generated from the installed game's
/// vanilla `menubar.gui` and `unitpanel_main.gui`, cleaned up on drop.
struct TempScaledUiMod {
    path: PathBuf,
}

impl TempScaledUiMod {
    fn create(game_dir: &Path) -> Played<Self> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let id = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("eu4-harmony-qa-scaled-ui-{}-{id}", std::process::id()));
        if path.exists() {
            fs::remove_dir_all(&path).map_err(|e| Stop::Failed(format!("clean {}: {e}", path.display())))?;
        }
        let iface = path.join("interface");
        fs::create_dir_all(&iface).map_err(|e| Stop::Failed(format!("mkdir {}: {e}", iface.display())))?;
        fs::write(path.join("descriptor.mod"), "name=\"QA Scaled 2K UI\"\nversion=\"1.0\"\nsupported_version=\"1.37.*\"\n")
            .map_err(|e| Stop::Failed(format!("write descriptor.mod: {e}")))?;

        let menubar_bytes = fs::read(game_dir.join("interface").join("menubar.gui")).map_err(|e| Stop::Failed(format!("read vanilla menubar.gui: {e}")))?;
        let (menubar_text, menubar_raw) = decode_latin1(menubar_bytes);
        let scaled_menubar = scale_menubar_2k(&menubar_text).map_err(Stop::Failed)?;
        fs::write(iface.join("menubar.gui"), encode_latin1(scaled_menubar, menubar_raw)).map_err(|e| Stop::Failed(format!("write scaled menubar.gui: {e}")))?;

        let unitpanel_bytes =
            fs::read(game_dir.join("interface").join("unitpanel_main.gui")).map_err(|e| Stop::Failed(format!("read vanilla unitpanel_main.gui: {e}")))?;
        let (unitpanel_text, unitpanel_raw) = decode_latin1(unitpanel_bytes);
        let scaled_unitpanel = scale_unitpanel_2k(&unitpanel_text).map_err(Stop::Failed)?;
        fs::write(iface.join("unitpanel_main.gui"), encode_latin1(scaled_unitpanel, unitpanel_raw))
            .map_err(|e| Stop::Failed(format!("write scaled unitpanel_main.gui: {e}")))?;

        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempScaledUiMod {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

const RAW_BYTE_BASE: u32 = 0xE000;

fn decode_latin1(data: Vec<u8>) -> (String, bool) {
    match String::from_utf8(data) {
        Ok(text) => (text, false),
        Err(err) => {
            let raw = err.into_bytes();
            let mut text = String::with_capacity(raw.len());
            for b in raw {
                if b < 0x80 {
                    text.push(b as char);
                } else {
                    text.push(char::from_u32(RAW_BYTE_BASE + u32::from(b)).expect("valid PUA scalar"));
                }
            }
            (text, true)
        }
    }
}

fn encode_latin1(text: String, had_raw: bool) -> Vec<u8> {
    if !had_raw {
        return text.into_bytes();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut buf = [0u8; 4];
    for ch in text.chars() {
        let cp = ch as u32;
        if (RAW_BYTE_BASE + 0x80..=RAW_BYTE_BASE + 0xFF).contains(&cp) {
            out.push((cp - RAW_BYTE_BASE) as u8);
        } else {
            out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    out
}

struct ChildUpdate<'a> {
    kind: &'a str,
    name: &'a str,
    position: (i32, i32),
    scalars: &'a [(&'a str, &'a str)],
}

/// Replaces `position = { ... }` inside a named child block of `parent`, and
/// optionally replaces scalar `key = value` fields inside that child block.
fn rewrite_child_positions(text: &str, window_name: &str, updates: &[ChildUpdate<'_>]) -> Result<String, String> {
    let tokens = pdx::tokenize(text);
    let window = pdx::find_window(text, &tokens, window_name).ok_or_else(|| format!("window {window_name:?} not found"))?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for update in updates {
        let child = pdx::find_named_child(text, &tokens, window, Some(update.kind), update.name)
            .ok_or_else(|| format!("child {} {:?} not found in {window_name:?}", update.kind, update.name))?;
        let pos_block = pdx::child_blocks(&tokens, child.open + 1, child.close)
            .into_iter()
            .find(|b| text[tokens[b.key].start..tokens[b.key].end].eq_ignore_ascii_case("position"))
            .ok_or_else(|| format!("position block not found in {:?}", update.name))?;
        let (x, y) = update.position;
        edits.push((tokens[pos_block.key].start, tokens[pos_block.close].end, format!("position = {{ x = {x} y = {y} }}")));
        for &(key, value) in update.scalars {
            let mut i = child.open + 1;
            while i + 2 < child.close {
                if tokens[i].kind == pdx::Kind::Ident && text[tokens[i].start..tokens[i].end].eq_ignore_ascii_case(key) && tokens[i + 1].kind == pdx::Kind::Eq {
                    edits.push((tokens[i + 2].start, tokens[i + 2].end, value.to_string()));
                    break;
                }
                i += 1;
            }
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = text.to_string();
    for (start, end, replacement) in edits {
        out.replace_range(start..end, &replacement);
    }
    Ok(out)
}

fn scale_menubar_2k(vanilla: &str) -> Result<String, String> {
    let names: Vec<(String, String, String)> =
        (1..=8).map(|idx| (format!("f_button_{idx}"), format!("menubar_floating_bg_{idx}"), format!("floating_number_{idx}"))).collect();
    let mut updates = Vec::with_capacity(24);
    for (k, (btn, bg, num)) in names.iter().enumerate() {
        let k = k as i32;
        updates.push(ChildUpdate { kind: "guiButtonType", name: btn, position: (-432 - 54 * k, -69), scalars: &[] });
        updates.push(ChildUpdate { kind: "iconType", name: bg, position: (-435 - 54 * k, -43), scalars: &[] });
        let scalars: &[(&str, &str)] = if k == 0 { &[("maxWidth", "60"), ("maxHeight", "39")] } else { &[] };
        updates.push(ChildUpdate { kind: "instantTextBoxType", name: num, position: (-437 - 54 * k, -21), scalars });
    }
    rewrite_child_positions(vanilla, "floating_buttons", &updates)
}

fn scale_unitpanel_2k(vanilla: &str) -> Result<String, String> {
    let updates = [
        ChildUpdate { kind: "guiButtonType", name: "allow_attach", position: (453, 83), scalars: &[] },
        ChildUpdate { kind: "guiButtonType", name: "goto_siege_button", position: (505, 83), scalars: &[] },
        ChildUpdate { kind: "guiButtonType", name: "detach_unit_button", position: (453, 135), scalars: &[] },
        ChildUpdate { kind: "guiButtonType", name: "reorganize_units_button", position: (505, 135), scalars: &[] },
        ChildUpdate { kind: "guiButtonType", name: "army_drill_button", position: (453, 495), scalars: &[] },
        ChildUpdate { kind: "guiButtonType", name: "enable_carpet_siege", position: (505, 495), scalars: &[] },
        ChildUpdate { kind: "windowType", name: "attach_unit_window", position: (588, 60), scalars: &[] },
    ];
    rewrite_child_positions(vanilla, "single_unitpanel", &updates)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framework_file_check_requires_complete_final_mount_and_gui_read() {
        let ok = vec![
            "framework files: mounted 4096 bytes: [\"interface/eu4harmony_windows.gui\", \"interface/eu4harmony_windows.gfx\", \"gfx/interface/eu4harmony/qa-windows/probe_entry.tga\"]".to_string(),
            "framework files: mounted 4096 bytes: [\"interface/eu4harmony_windows.gui\", \"interface/eu4harmony_windows.gfx\", \"gfx/interface/eu4harmony/qa-windows/probe_entry.tga\"]".to_string(),
            "served \"interface/eu4harmony_windows.gui\": 2458 bytes".to_string(),
        ];
        assert_eq!(check_framework_files(&ok), (2, Vec::new()));

        let missing_icon = vec![
            "framework files: mounted 1024 bytes: [\"interface/eu4harmony_windows.gui\", \"interface/eu4harmony_windows.gfx\"]".to_string(),
            "served \"interface/eu4harmony_windows.gui\": 2458 bytes".to_string(),
        ];
        let (mounts, issues) = check_framework_files(&missing_icon);
        assert_eq!(mounts, 1);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].contains("probe_entry.tga"), "{issues:?}");

        let never_served = vec![
            "framework files: mounted 4096 bytes: [\"interface/eu4harmony_windows.gui\", \"interface/eu4harmony_windows.gfx\", \"gfx/interface/eu4harmony/qa-windows/probe_entry.tga\"]".to_string(),
        ];
        let (_, issues) = check_framework_files(&never_served);
        assert_eq!(issues.len(), 1);
        assert!(issues[0].contains("interface/eu4harmony_windows.gui"), "{issues:?}");
    }

    #[test]
    fn game_error_log_flags_missing_framework_sprites_and_gui_files() {
        let log = "\
[graphics.cpp:123]: Unrelated vanilla warning\n\
[gui.cpp:45]: Could not open file: interface/eu4harmony_windows.gui, error: not found\n\
[sprite.cpp:88]: Could not find sprite type [GFX_eu4harmony_qa-windows_qa_entry]\n";
        let issues = game_error_log_issues(log);
        assert_eq!(issues.len(), 2);
        assert!(issues[0].contains("eu4harmony_windows.gui"));
        assert!(issues[1].contains("qa-windows"));
    }

    #[test]
    fn png_dimensions_reads_ihdr_width_and_height() {
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&3840u32.to_be_bytes());
        png.extend_from_slice(&2160u32.to_be_bytes());
        assert_eq!(png_dimensions(&png), Some((3840, 2160)));
        assert_eq!(png_dimensions(b"not a png"), None);
    }

    #[test]
    fn synthetic_2k_gui_rewriters_produce_expected_anchor_geometry() {
        let mut menubar = String::from("guiTypes = { windowType = { name = \"floating_buttons\"\n");
        for k in 1..=8 {
            menubar.push_str(&format!(
                "iconType = {{ name = \"menubar_floating_bg_{k}\" position = {{ x = {} y = -36 }} Orientation = \"LOWER_RIGHT\" }}\n\
                 instantTextBoxType = {{ name = \"floating_number_{k}\" position = {{ x = {} y = -18 }} maxWidth = 50 maxHeight = 32 Orientation = \"LOWER_RIGHT\" }}\n\
                 guiButtonType = {{ name = \"f_button_{k}\" position = {{ x = {} y = -58 }} Orientation = \"LOWER_RIGHT\" }}\n",
                -362 - 45 * (k - 1),
                -364 - 45 * (k - 1),
                -360 - 45 * (k - 1)
            ));
        }
        menubar.push_str("} }\n");
        let scaled_menu = scale_menubar_2k(&menubar).unwrap();
        assert!(scaled_menu.contains("name = \"f_button_1\" position = { x = -432 y = -69 }"), "{scaled_menu}");
        assert!(scaled_menu.contains("name = \"f_button_2\" position = { x = -486 y = -69 }"), "{scaled_menu}");
        assert!(scaled_menu.contains("name = \"menubar_floating_bg_1\" position = { x = -435 y = -43 }"), "{scaled_menu}");
        assert!(scaled_menu.contains("name = \"floating_number_1\" position = { x = -437 y = -21 } maxWidth = 60 maxHeight = 39"), "{scaled_menu}");

        let unitpanel = r#"guiTypes = { windowType = { name = "single_unitpanel"
            guiButtonType = { name = "allow_attach" position = { x = 378 y = 69 } }
            guiButtonType = { name = "goto_siege_button" position = { x = 421 y = 69 } }
            guiButtonType = { name = "detach_unit_button" position = { x = 378 y = 113 } }
            guiButtonType = { name = "reorganize_units_button" position = { x = 421 y = 113 } }
            guiButtonType = { name = "army_drill_button" position = { x = 378 y = 413 } }
            guiButtonType = { name = "enable_carpet_siege" position = { x = 421 y = 413 } }
            windowType = { name = "attach_unit_window" position = { x = 490 y = 50 } }
        } }"#;
        let scaled_unit = scale_unitpanel_2k(unitpanel).unwrap();
        let tokens = pdx::tokenize(&scaled_unit);
        let block = pdx::find_window(&scaled_unit, &tokens, "single_unitpanel").unwrap();
        let fallback = eu4_harmony_manifest::hosts::window("single_unitpanel").unwrap().buttons.unwrap();
        let adapted = eu4_harmony_manifest::hosts::adapt_button_area(eu4_harmony_manifest::hosts::Host::ArmyPanel, &scaled_unit, &tokens, block, fallback);
        assert_eq!(adapted.area.frame(1), ((605, 83), (84, 469)));
        assert_eq!(adapted.area.slot(0), (618, 96));
    }
}
