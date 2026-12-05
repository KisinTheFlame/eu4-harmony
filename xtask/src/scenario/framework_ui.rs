//! `framework-ui`: end-to-end verification of the framework's own UI on the
//! `dev` build using the read-only `framework_ui` layout probe and real mouse
//! and keyboard input (`input.click`, `input.key`).
//!
//! Covers:
//! 1. Main-menu corner bar (`Harmony` version badge, `Mods`, `Settings`),
//!    opening and closing the Mods window;
//! 2. Settings window at `game_ui_scale = 1.0` across all 8 pages
//!    (`LanguageFonts`, `Sessions`, `GameSpeed`, `Achievements`, `Display`,
//!    `Sound`, `Advanced`, `About`) with viewport fit assertions;
//! 3. Immediate setting toggle (`save_ironman_before_load`), next-start toggle
//!    (`remote_control`) with `restart_prompt` (`restart_later`), and
//!    persistence in `eu4-harmony/settings.txt`;
//! 4. UI language hot-switch preview without restart + `discard_prompt`
//!    (`discard_confirm`);
//! 5. About page troubleshooting ZIP export: archive structure, no `.eu4`
//!    saves, user-profile redaction, and cleanup of the exported file;
//! 6. In-game pause menu corner bar and settings locking
//!    (`LanguageFonts`/`Achievements`/`Advanced` disabled; `Sessions`,
//!    `GameSpeed`, `Display`, `Sound` editable);
//! 7. HiDPI / scaled layout (`game_ui_scale = 1.5`) verifying corner bar and
//!    settings windows stay inside the viewport.
use super::{
    game::{read_setting, set_setting},
    logs::Mark,
    text, Build, Game, Parameter, Parameters, Played, Scenario, Stop,
};
use eu4_harmony_remote::{
    framework_ui::{Control, FrameworkUiRequest, UiState},
    input::{Button, InputRequest, Keys},
    menu::MenuRequest,
    session::Session,
    time::TimeRequest,
    CountryTag,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct FrameworkUi;

const PAGES: [&str; 8] = ["language_fonts", "sessions", "game_speed", "achievements", "display", "sound", "advanced", "about"];

impl Scenario for FrameworkUi {
    fn name(&self) -> &'static str {
        "framework-ui"
    }

    fn about(&self) -> &'static str {
        "framework UI corner bar, Mods and 8-page Settings flow, immediate/next-start persistence, language hot-switch, troubleshooting ZIP, in-game locking and 1.5x scale"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let user = game.user()?;
        let game_settings = user.path().join("settings.txt");
        let harmony_settings = user.harmony().join("settings.txt");
        game.end();
        set_graphics_game_ui_scale(&game_settings, "1.000")?;
        set_setting(&harmony_settings, "save_ironman_before_load", "no")?;
        set_setting(&harmony_settings, "remote_control", "no")?;
        game.restart()?;

        // 1. Main-menu corner bar and Mods window.
        let main = wait_state(game, Duration::from_secs(20), "main menu corner bar", |s| {
            s.corner_context == "main_menu" && s.corner_items.len() == 3 && s.active_modal == "none"
        })?;
        let brand = find_control(&main.corner_items, "about")?;
        game.check(brand.label.contains("Harmony"), format!("corner brand badge missing Harmony: {:?}", brand.label))?;
        assert_controls_fit(game, &main, &main.corner_items, "main menu corner bar (1.0x)")?;

        click_control(game, find_control(&main.corner_items, "mods")?)?;
        let mods_open = wait_state(game, Duration::from_secs(10), "mods window open", |s| s.active_modal == "mods")?;
        assert_window_fits(game, &mods_open, "mods window (1.0x)")?;
        click_control(game, find_control(&mods_open.controls, "close")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "mods window closed", |s| s.active_modal == "none")?;

        // 2. Open Settings and visit all 8 sidebar pages.
        let before_settings = wait_state(game, Duration::from_secs(10), "main menu before settings", |s| s.corner_items.len() == 3)?;
        click_control(game, find_control(&before_settings.corner_items, "settings")?)?;
        let mut state = wait_state(game, Duration::from_secs(10), "settings window open", |s| s.active_modal == "settings")?;
        assert_window_fits(game, &state, "settings initial (1.0x)")?;

        let mut visited_pages = Vec::new();
        for (idx, expected_page) in PAGES.iter().enumerate() {
            let side_id = format!("side:{idx}");
            let side = find_control(&state.controls, &side_id)?;
            click_control(game, side)?;
            state =
                wait_state(game, Duration::from_secs(10), &format!("settings page {expected_page}"), |s| s.settings_page.as_deref() == Some(*expected_page))?;
            assert_window_fits(game, &state, &format!("settings page {expected_page} (1.0x)"))?;
            visited_pages.push((*expected_page).to_string());
        }

        // 3a. Immediate setting persistence (`save_ironman_before_load` on Sessions page).
        click_control(game, find_control(&state.controls, "side:1")?)?;
        let sessions_page = wait_state(game, Duration::from_secs(10), "sessions page", |s| s.settings_page.as_deref() == Some("sessions"))?;
        let ironman_toggle = find_control(&sessions_page.controls, "save_ironman_before_load")?;
        game.check(ironman_toggle.enabled && ironman_toggle.selected == Some(false), format!("expected save_ironman_before_load off: {ironman_toggle:?}"))?;
        click_control(game, ironman_toggle)?;
        let toggled = wait_state(game, Duration::from_secs(10), "save_ironman_before_load toggled", |s| {
            s.controls.iter().any(|c| c.id == "save_ironman_before_load" && c.selected == Some(true))
        })?;
        click_control(game, find_control(&toggled.controls, "save")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "settings closed after immediate save", |s| s.active_modal == "none")?;
        game.check(
            read_setting(&harmony_settings, "save_ironman_before_load").as_deref() == Some("yes"),
            "save_ironman_before_load=yes was not persisted to eu4-harmony/settings.txt",
        )?;

        // 3b. Next-start setting (`remote_control` on Advanced page) -> `restart_prompt` -> `restart_later`.
        let ready = wait_state(game, Duration::from_secs(10), "main menu before advanced settings", |s| s.corner_items.len() == 3)?;
        click_control(game, find_control(&ready.corner_items, "settings")?)?;
        let open_adv = wait_state(game, Duration::from_secs(10), "settings reopened", |s| s.active_modal == "settings")?;
        click_control(game, find_control(&open_adv.controls, "side:6")?)?;
        let adv_page = wait_state(game, Duration::from_secs(10), "advanced page", |s| s.settings_page.as_deref() == Some("advanced"))?;
        let rc_toggle = find_control(&adv_page.controls, "remote_control")?;
        game.check(rc_toggle.enabled && rc_toggle.selected == Some(false), format!("expected remote_control off: {rc_toggle:?}"))?;
        click_control(game, rc_toggle)?;
        let adv_toggled = wait_state(game, Duration::from_secs(10), "remote_control toggled", |s| {
            s.controls.iter().any(|c| c.id == "remote_control" && c.selected == Some(true))
        })?;
        click_control(game, find_control(&adv_toggled.controls, "save")?)?;
        let restart_prompt = wait_state(game, Duration::from_secs(10), "restart_prompt shown", |s| s.active_modal == "restart_prompt")?;
        assert_window_fits(game, &restart_prompt, "restart_prompt (1.0x)")?;
        click_control(game, find_control(&restart_prompt.controls, "restart_later")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "restart_prompt dismissed", |s| s.active_modal == "none")?;
        game.check(
            read_setting(&harmony_settings, "remote_control").as_deref() == Some("yes"),
            "remote_control=yes was not persisted to eu4-harmony/settings.txt",
        )?;

        // 4. UI language hot-switch preview without restart + discard prompt.
        let ready = wait_state(game, Duration::from_secs(10), "main menu before language switch", |s| s.corner_items.len() == 3)?;
        click_control(game, find_control(&ready.corner_items, "settings")?)?;
        let lang_page = wait_state(game, Duration::from_secs(10), "language_fonts page", |s| {
            s.active_modal == "settings" && s.settings_page.as_deref() == Some("language_fonts")
        })?;
        let initial_lang = lang_page.language.clone();
        let initial_save_label = find_control(&lang_page.controls, "save")?.label.clone();
        click_control(game, find_control(&lang_page.controls, "language")?)?;
        let dropdown_open = wait_state(game, Duration::from_secs(10), "language dropdown open", |s| {
            s.controls.iter().any(|c| c.kind == "dropdown_option" && c.id.starts_with("language:"))
        })?;
        let target_opt = dropdown_open
            .controls
            .iter()
            .find(|c| c.kind == "dropdown_option" && c.id.starts_with("language:") && c.selected != Some(true))
            .ok_or_else(|| Stop::Failed("no alternate language option visible in dropdown".into()))?
            .clone();
        click_control(game, &target_opt)?;
        let switched = wait_state(game, Duration::from_secs(10), "language hot-switched", |s| s.language != initial_lang)?;
        let switched_save_label = find_control(&switched.controls, "save")?.label.clone();
        game.check(
            switched_save_label != initial_save_label,
            format!("save button label did not update on language hot-switch ({initial_lang} -> {}): {initial_save_label:?}", switched.language),
        )?;
        click_control(game, find_control(&switched.controls, "cancel")?)?;
        let discard = wait_state(game, Duration::from_secs(10), "discard_prompt shown", |s| s.active_modal == "discard_prompt")?;
        click_control(game, find_control(&discard.controls, "discard_confirm")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "discarded settings closed", |s| s.active_modal == "none")?;

        // 5. About page update notes (when shipped for this version) and troubleshooting ZIP export.
        let ready = wait_state(game, Duration::from_secs(10), "main menu before about export", |s| s.corner_items.len() == 3)?;
        click_control(game, find_control(&ready.corner_items, "about")?)?;
        let about =
            wait_state(game, Duration::from_secs(10), "about page open", |s| s.active_modal == "settings" && s.settings_page.as_deref() == Some("about"))?;
        if let Some(view_notes) = about.controls.iter().find(|c| c.id == "view_update_notes") {
            click_control(game, view_notes)?;
            let notes_modal = wait_state(game, Duration::from_secs(10), "update_notes modal open", |s| s.active_modal == "update_notes")?;
            assert_window_fits(game, &notes_modal, "update_notes modal (1.0x)")?;
            let auto_toggle = find_control(&notes_modal.controls, "auto_show_update_notes")?;
            let initial_auto = auto_toggle.selected.unwrap_or(true);
            click_control(game, auto_toggle)?;
            let toggled = wait_state(game, Duration::from_secs(10), "auto_show_update_notes toggled", |s| {
                s.controls.iter().any(|c| c.id == "auto_show_update_notes" && c.selected == Some(!initial_auto))
            })?;
            click_control(game, find_control(&toggled.controls, "auto_show_update_notes")?)?;
            let restored = wait_state(game, Duration::from_secs(10), "auto_show_update_notes restored", |s| {
                s.controls.iter().any(|c| c.id == "auto_show_update_notes" && c.selected == Some(initial_auto))
            })?;
            click_control(game, find_control(&restored.controls, "update_notes_close")?)?;
            let _ = wait_state(game, Duration::from_secs(10), "returned to about page after update_notes", |s| {
                s.active_modal == "settings" && s.settings_page.as_deref() == Some("about")
            })?;
        }
        let log_mark = Mark::of(&user);
        click_control(game, find_control(&about.controls, "troubleshooting")?)?;
        let zip_path = wait_troubleshooting_zip(game, &user, &log_mark, Duration::from_secs(30))?;
        let _cleanup = RemoveOnDrop(zip_path.clone());
        let zip_summary = inspect_troubleshooting_zip(game, &zip_path)?;
        click_control(game, find_control(&about.controls, "cancel")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "about closed", |s| s.active_modal == "none")?;

        // 6. In-game pause menu corner bar and settings page locking.
        let _: Session = game.ask(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        // New games open the country startup_screen dialog; the first Escape
        // closes it, and the next Escape opens the in-game pause menu.
        let mut in_game_bar = None;
        for _ in 0..4 {
            press_key(game, "escape")?;
            std::thread::sleep(Duration::from_millis(500));
            if let Ok(state) = game.try_ask::<UiState>(&FrameworkUiRequest::State {}, Duration::from_secs(15))? {
                if state.corner_context == "in_game_menu" && state.corner_items.len() == 3 {
                    in_game_bar = Some(state);
                    break;
                }
            }
        }
        let in_game_bar = match in_game_bar {
            Some(s) => s,
            None => {
                wait_state(game, Duration::from_secs(10), "in-game pause menu corner bar", |s| s.corner_context == "in_game_menu" && s.corner_items.len() == 3)?
            }
        };
        click_control(game, find_control(&in_game_bar.corner_items, "settings")?)?;
        let mut ig = wait_state(game, Duration::from_secs(10), "in-game settings open", |s| s.active_modal == "settings")?;

        // Main-menu-only pages: LanguageFonts (0), Achievements (3), Advanced (6).
        for (idx, page, expect_disabled) in [
            (0usize, "language_fonts", true),
            (1, "sessions", false),
            (2, "game_speed", false),
            (3, "achievements", true),
            (4, "display", false),
            (5, "sound", false),
            (6, "advanced", true),
        ] {
            click_control(game, find_control(&ig.controls, &format!("side:{idx}"))?)?;
            ig = wait_state(game, Duration::from_secs(10), &format!("in-game page {page}"), |s| s.settings_page.as_deref() == Some(page))?;
            let page_controls: Vec<&Control> = ig
                .controls
                .iter()
                .filter(|c| {
                    !matches!(c.kind.as_str(), "side" | "close" | "corner")
                        && !matches!(c.id.as_str(), "reset_page" | "save" | "cancel" | "open_logs" | "enable_windows_dumps" | "disable_windows_dumps")
                })
                .collect();
            game.check(!page_controls.is_empty(), format!("in-game page {page} had no controls"))?;
            if expect_disabled {
                game.check(
                    page_controls.iter().all(|c| !c.enabled),
                    format!(
                        "in-game main-menu-only page {page} had enabled controls: {:?}",
                        page_controls.iter().filter(|c| c.enabled).map(|c| &c.id).collect::<Vec<_>>()
                    ),
                )?;
            } else {
                game.check(page_controls.iter().any(|c| c.enabled), format!("in-game editable page {page} had no enabled controls"))?;
            }
        }
        click_control(game, find_control(&ig.controls, "cancel")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "in-game settings closed", |s| s.active_modal == "none")?;
        press_key(game, "escape")?;
        game.return_to_menu()?;

        // 7. HiDPI / scaled layout (`graphics { game_ui_scale = 1.500 }`).
        game.end();
        set_graphics_game_ui_scale(&game_settings, "1.500")?;
        game.restart()?;
        let scaled_main =
            wait_state(game, Duration::from_secs(20), "main menu corner bar (1.5x)", |s| s.corner_context == "main_menu" && s.corner_items.len() == 3)?;
        game.check((scaled_main.scale - 1.5).abs() < 0.05, format!("expected scale ~1.5, got {}", scaled_main.scale))?;
        assert_controls_fit(game, &scaled_main, &scaled_main.corner_items, "main menu corner bar (1.5x)")?;
        click_control(game, find_control(&scaled_main.corner_items, "settings")?)?;
        let mut scaled = wait_state(game, Duration::from_secs(10), "settings at 1.5x", |s| s.active_modal == "settings")?;
        for (idx, page) in [(0usize, "language_fonts"), (4, "display"), (7, "about")] {
            click_control(game, find_control(&scaled.controls, &format!("side:{idx}"))?)?;
            scaled = wait_state(game, Duration::from_secs(10), &format!("settings {page} (1.5x)"), |s| s.settings_page.as_deref() == Some(page))?;
            assert_window_fits(game, &scaled, &format!("settings {page} (1.5x)"))?;
        }
        click_control(game, find_control(&scaled.controls, "cancel")?)?;
        let _ = wait_state(game, Duration::from_secs(10), "settings closed (1.5x)", |s| s.active_modal == "none")?;

        *record = json!({
            "brand": brand.label,
            "visited_pages": visited_pages,
            "language_switch": { "from": initial_lang, "to": switched.language },
            "troubleshooting_zip": zip_summary,
            "in_game_locking_verified": true,
            "scaled_ui_scale": scaled_main.scale,
        });
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### Framework UI".into(),
            String::new(),
            format!("Brand badge: {}. Visited settings pages: {}.", text(&record["brand"]), text(&record["visited_pages"])),
            format!(
                "Hot language preview switch: {} -> {}. In-game locking verified: {}. HiDPI scale verified: {}x.",
                text(&record["language_switch"]["from"]),
                text(&record["language_switch"]["to"]),
                text(&record["in_game_locking_verified"]),
                text(&record["scaled_ui_scale"]),
            ),
            format!(
                "Troubleshooting ZIP: {} entries, {} bytes, no saves: {}, profile redacted: {}.",
                text(&record["troubleshooting_zip"]["entries"]),
                text(&record["troubleshooting_zip"]["bytes"]),
                text(&record["troubleshooting_zip"]["no_saves"]),
                text(&record["troubleshooting_zip"]["redacted"]),
            ),
        ]
    }
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Sets `game_ui_scale=<value>` inside EU4's `graphics={ ... }` block in
/// `settings.txt` (token `0x3e3`; legacy `gui_scale` is ignored by EU4 1.37.5).
fn set_graphics_game_ui_scale(path: &Path, value: &str) -> Played<()> {
    let text = fs::read_to_string(path).unwrap_or_default();
    let updated = with_graphics_game_ui_scale(&text, value);
    fs::write(path, updated).map_err(|e| Stop::Failed(format!("write {}: {e}", path.display())))
}

fn with_graphics_game_ui_scale(text: &str, value: &str) -> String {
    let mut out = Vec::new();
    let mut in_graphics = false;
    let mut depth = 0usize;
    let mut wrote = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if !in_graphics && trimmed.starts_with("graphics={") {
            in_graphics = true;
            depth = 1;
            out.push(line.to_string());
            continue;
        }
        if in_graphics {
            let opens = trimmed.chars().filter(|&c| c == '{').count();
            let closes = trimmed.chars().filter(|&c| c == '}').count();
            if depth == 1 && trimmed.starts_with("game_ui_scale=") {
                out.push(format!("\tgame_ui_scale={value}"));
                wrote = true;
                continue;
            }
            let next_depth = depth + opens;
            if next_depth <= closes {
                if !wrote {
                    out.push(format!("\tgame_ui_scale={value}"));
                    wrote = true;
                }
                in_graphics = false;
                depth = 0;
                out.push(line.to_string());
                continue;
            }
            depth = next_depth - closes;
            out.push(line.to_string());
            continue;
        }
        if trimmed.starts_with("game_ui_scale=") {
            continue;
        }
        out.push(line.to_string());
    }
    if !wrote {
        out.push(format!("graphics={{\n\tgame_ui_scale={value}\n}}"));
    }
    let mut joined = out.join("\n");
    joined.push('\n');
    joined
}

fn wait_state(game: &mut Game, timeout: Duration, what: &str, pred: impl Fn(&UiState) -> bool) -> Played<UiState> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(state) = game.try_ask::<UiState>(&FrameworkUiRequest::State {}, Duration::from_secs(15))? {
            if pred(&state) {
                return Ok(state);
            }
            if Instant::now() >= deadline {
                return Err(Stop::Failed(format!(
                    "framework UI did not reach {what:?} within {} s (corner={}, modal={}, page={:?}, lang={})",
                    timeout.as_secs(),
                    state.corner_context,
                    state.active_modal,
                    state.settings_page,
                    state.language
                )));
            }
        } else if Instant::now() >= deadline {
            return Err(Stop::Failed(format!("framework UI not ready while waiting for {what:?}")));
        }
        std::thread::sleep(Duration::from_millis(80));
    }
}

fn find_control<'a>(controls: &'a [Control], id: &str) -> Played<&'a Control> {
    controls
        .iter()
        .find(|c| c.id == id)
        .ok_or_else(|| Stop::Failed(format!("control {id:?} not found; available: {:?}", controls.iter().map(|c| &c.id).collect::<Vec<_>>())))
}

fn click_control(game: &mut Game, control: &Control) -> Played<()> {
    let x = (control.rect.x + control.rect.w * 0.5).round().max(0.0) as u32;
    let y = (control.rect.y + control.rect.h * 0.5).round().max(0.0) as u32;
    let () = game.ask(&InputRequest::Click { x, y, button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
    std::thread::sleep(Duration::from_millis(120));
    Ok(())
}

fn press_key(game: &mut Game, name: &str) -> Played<()> {
    let keys = Keys::parse(name).map_err(Stop::Failed)?;
    game.ask(&InputRequest::Key { keys, repeat: None })
}

fn assert_window_fits(game: &Game, state: &UiState, what: &str) -> Played<()> {
    let w = state.window.ok_or_else(|| Stop::Failed(format!("{what}: no active window bounds reported")))?;
    let ok = w.x >= -1.0 && w.y >= -1.0 && w.x + w.w <= state.width + 1.0 && w.y + w.h <= state.height + 1.0 && w.w > 40.0 && w.h > 40.0;
    game.check(ok, format!("{what}: window rect {w:?} exceeds viewport {}x{}", state.width, state.height))
}

fn assert_controls_fit(game: &Game, state: &UiState, controls: &[Control], what: &str) -> Played<()> {
    for c in controls {
        let r = c.rect;
        let ok = r.x >= -1.0 && r.y >= -1.0 && r.x + r.w <= state.width + 1.0 && r.y + r.h <= state.height + 1.0;
        game.check(ok, format!("{what}: control {:?} rect {r:?} exceeds viewport {}x{}", c.id, state.width, state.height))?;
    }
    Ok(())
}

fn wait_troubleshooting_zip(game: &mut Game, user: &eu4_harmony_folders::UserFolder, mark: &Mark, timeout: Duration) -> Played<PathBuf> {
    let deadline = Instant::now() + timeout;
    loop {
        let msgs = mark.messages(&user.core_log(), eu4_harmony_logging::CORE);
        if let Some(err) = msgs.iter().find(|m| m.contains("troubleshooting files not saved:")) {
            return Err(Stop::Failed(format!("troubleshooting export failed: {err}")));
        }
        if let Some(saved) = msgs.iter().find_map(|m| parse_saved_zip_path(m)) {
            if saved.is_file() {
                return Ok(saved);
            }
        }
        if Instant::now() >= deadline {
            return Err(Stop::Failed("troubleshooting ZIP was not written within 30 s".into()));
        }
        let _: UiState = game.ask(&FrameworkUiRequest::State {})?;
        std::thread::sleep(Duration::from_millis(150));
    }
}

fn parse_saved_zip_path(line: &str) -> Option<PathBuf> {
    let rest = line.split_once("troubleshooting files saved to ")?.1;
    let path = rest.rsplit_once(" (")?.0.trim();
    (!path.is_empty()).then(|| PathBuf::from(path))
}

fn inspect_troubleshooting_zip(game: &Game, path: &Path) -> Played<Value> {
    let bytes = fs::read(path).map_err(|e| Stop::Failed(format!("read troubleshooting zip {}: {e}", path.display())))?;
    let entries = read_zip_entries(&bytes).map_err(|e| Stop::Failed(format!("parse troubleshooting zip {}: {e}", path.display())))?;
    let names: Vec<&str> = entries.iter().map(|(n, _)| n.as_str()).collect();
    let has_about = names.contains(&"about.txt");
    let has_log = names.iter().any(|n| n.ends_with("core.log") || n.ends_with("report.txt"));
    let has_settings = names.iter().any(|n| n.ends_with("settings.txt"));
    let no_saves = !names.iter().any(|n| Path::new(n).extension().is_some_and(|e| e.eq_ignore_ascii_case("eu4")));
    game.check(has_about && has_log && has_settings, format!("troubleshooting zip missing expected entries: {names:?}"))?;
    game.check(no_saves, format!("troubleshooting zip must not contain .eu4 saves: {names:?}"))?;

    let profile = std::env::var("USERPROFILE").ok().filter(|p| p.len() > 6);
    let mut leaked = Vec::new();
    if let Some(profile) = profile.as_deref() {
        let lower_profile = profile.to_ascii_lowercase();
        let slash_profile = lower_profile.replace('\\', "/");
        for (name, data) in &entries {
            if Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("txt") || e.eq_ignore_ascii_case("log") || e.eq_ignore_ascii_case("json")) {
                let text = String::from_utf8_lossy(data).to_ascii_lowercase();
                if text.contains(&lower_profile) || text.contains(&slash_profile) {
                    leaked.push(name.clone());
                }
            }
        }
    }
    game.check(leaked.is_empty(), format!("troubleshooting zip leaked unredacted USERPROFILE in {leaked:?}"))?;
    Ok(json!({
        "entries": entries.len(),
        "bytes": bytes.len(),
        "no_saves": no_saves,
        "redacted": leaked.is_empty(),
    }))
}

/// Minimal ZIP central-directory reader supporting stored (0), deflate (8),
/// and ZIP64 extra fields (written by `core/base/src/zip/stream.rs`) via `miniz_oxide`.
fn read_zip_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let eocd = bytes.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or_else(|| "missing ZIP end-of-central-directory signature".to_string())?;
    if eocd + 22 > bytes.len() {
        return Err("truncated EOCD record".into());
    }
    let mut count = u64::from(u16::from_le_bytes(bytes[eocd + 10..eocd + 12].try_into().unwrap()));
    let mut cd_offset = u64::from(u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()));
    if count == u64::from(u16::MAX) || cd_offset == u64::from(u32::MAX) {
        let loc = eocd.checked_sub(20).ok_or("missing ZIP64 locator")?;
        if &bytes[loc..loc + 4] != b"PK\x06\x07" {
            return Err("bad ZIP64 locator".into());
        }
        let rec = u64::from_le_bytes(bytes[loc + 8..loc + 16].try_into().unwrap()) as usize;
        if rec + 56 > bytes.len() || &bytes[rec..rec + 4] != b"PK\x06\x06" {
            return Err("bad ZIP64 end record".into());
        }
        count = u64::from_le_bytes(bytes[rec + 32..rec + 40].try_into().unwrap());
        cd_offset = u64::from_le_bytes(bytes[rec + 48..rec + 56].try_into().unwrap());
    }
    let mut pos = cd_offset as usize;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        if pos + 46 > bytes.len() || &bytes[pos..pos + 4] != b"PK\x01\x02" {
            return Err("invalid central directory header".into());
        }
        let method = u16::from_le_bytes(bytes[pos + 10..pos + 12].try_into().unwrap());
        let mut comp_size = u64::from(u32::from_le_bytes(bytes[pos + 20..pos + 24].try_into().unwrap()));
        let mut uncomp_size = u64::from(u32::from_le_bytes(bytes[pos + 24..pos + 28].try_into().unwrap()));
        let name_len = u16::from_le_bytes(bytes[pos + 28..pos + 30].try_into().unwrap()) as usize;
        let extra_len = u16::from_le_bytes(bytes[pos + 30..pos + 32].try_into().unwrap()) as usize;
        let comment_len = u16::from_le_bytes(bytes[pos + 32..pos + 34].try_into().unwrap()) as usize;
        let mut local_offset = u64::from(u32::from_le_bytes(bytes[pos + 42..pos + 46].try_into().unwrap()));
        let name_end = pos + 46 + name_len;
        let extra_end = name_end + extra_len;
        if extra_end + comment_len > bytes.len() {
            return Err("truncated central directory entry".into());
        }
        let name = String::from_utf8_lossy(&bytes[pos + 46..name_end]).into_owned();
        let extra = &bytes[name_end..extra_end];
        if [comp_size, uncomp_size, local_offset].contains(&u64::from(u32::MAX)) {
            let mut f = 0usize;
            while f + 4 <= extra.len() {
                let id = u16::from_le_bytes(extra[f..f + 2].try_into().unwrap());
                let len = u16::from_le_bytes(extra[f + 2..f + 4].try_into().unwrap()) as usize;
                let Some(val) = extra.get(f + 4..f + 4 + len) else { break };
                if id == 1 {
                    let mut cur = 0usize;
                    for slot in [&mut uncomp_size, &mut comp_size, &mut local_offset] {
                        if *slot == u64::from(u32::MAX) && cur + 8 <= val.len() {
                            *slot = u64::from_le_bytes(val[cur..cur + 8].try_into().unwrap());
                            cur += 8;
                        }
                    }
                    break;
                }
                f += 4 + len;
            }
        }
        pos = extra_end + comment_len;

        let local = local_offset as usize;
        if local + 30 > bytes.len() || &bytes[local..local + 4] != b"PK\x03\x04" {
            return Err(format!("invalid local file header for {name}"));
        }
        let l_name_len = u16::from_le_bytes(bytes[local + 26..local + 28].try_into().unwrap()) as usize;
        let l_extra_len = u16::from_le_bytes(bytes[local + 28..local + 30].try_into().unwrap()) as usize;
        let data_start = local + 30 + l_name_len + l_extra_len;
        let data_end = data_start.checked_add(comp_size as usize).filter(|&e| e <= bytes.len()).ok_or_else(|| format!("truncated entry {name}"))?;
        let raw = &bytes[data_start..data_end];
        let content = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(raw).map_err(|e| format!("inflate {name}: {e:?}"))?,
            other => return Err(format!("unsupported ZIP method {other} for {name}")),
        };
        out.push((name, content));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_troubleshooting_saved_path() {
        let line = r"troubleshooting files saved to C:\Users\Test\Desktop\eu4-harmony-2026-12-03.zip (12345 bytes)";
        assert_eq!(parse_saved_zip_path(line), Some(PathBuf::from(r"C:\Users\Test\Desktop\eu4-harmony-2026-12-03.zip")));
        assert_eq!(parse_saved_zip_path("unrelated"), None);
    }

    #[test]
    fn updates_game_ui_scale_inside_graphics_block() {
        let input = "language=\"l_english\"\ngraphics={\n\tsize={\n\t\tx=1920\n\t\ty=1080\n\t}\n\tborderless=yes\n}\n";
        let added = with_graphics_game_ui_scale(input, "1.500");
        assert!(added.contains("\tborderless=yes\n\tgame_ui_scale=1.500\n}\n"));
        let replaced = with_graphics_game_ui_scale(&added, "1.000");
        assert!(replaced.contains("\tgame_ui_scale=1.000\n"));
        assert!(!replaced.contains("1.500"));
    }
}
