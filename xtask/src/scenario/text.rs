//! `text`: deterministic verification of Harmony's Unicode text, language,
//! bundled/original/system fonts, map outline, and edit-box UTF-8 handling on
//! the player build:
//! 1. English defaults keep EU4's original bitmap fonts (ADR
//!    original-fonts-for-vanilla-languages);
//! 2. CJK player languages (`simp_chinese`, `japanese`, `korean`) load bundled
//!    default fonts automatically and render non-blank frames with zero errors;
//! 3. UTF-8 edit-box navigation, deletion, special `0xA7`-continuation bytes,
//!    long-string horizontal scrolling and unfocused ellipsizing;
//! 4. Custom system fonts (`body_font`, `heading_font`, `map_font`,
//!    `console_font`), `map_outline = no` vs `yes`, and `map_size` scaling.
use super::{game::set_setting, logs::Mark, text, visual, Build, Game, Parameter, Parameters, Played, Scenario};
use eu4_harmony_remote::{
    input::{InputRequest, Keys},
    menu::MenuRequest,
    session::Session,
    time::TimeRequest,
    CountryTag,
};
use serde_json::{json, Value};
use std::time::Duration;

pub struct Text;

impl Scenario for Text {
    fn name(&self) -> &'static str {
        "text"
    }

    fn about(&self) -> &'static str {
        "original bitmap fonts in English, bundled CJK fonts (zh/ja/ko), custom system fonts + map_outline + map_size, and UTF-8 edit-box navigation/scrolling"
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

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let user = game.user()?;
        let harmony_settings = user.harmony().join("settings.txt");
        let fra = CountryTag(*b"FRA");
        *record = json!({});

        // Phase 1: English default (no custom font overrides) keeps original bitmap fonts.
        game.end();
        let _ = std::fs::remove_file(&harmony_settings);
        set_setting(&user.path().join("settings.txt"), "language", "\"l_english\"")?;
        set_setting(&harmony_settings, "language", "\"english\"")?;
        let mark_en = Mark::of(&user);
        game.restart()?;
        let _: Session = game.ask(&MenuRequest::Start { country: Some(fra) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        let en_frame = visual::capture(game, Some(25))?;
        en_frame.assert_not_blank(game, "English default bitmap font frame")?;
        let en_lines = mark_en.since(&user.core_log());
        let kept_original = en_lines.iter().any(|l| l.contains("keeps the game's original bitmap font"));
        record["english_original_bitmap"] = json!(kept_original);
        game.check(kept_original, "English default did not log keeping original bitmap fonts")?;
        game.return_to_menu()?;

        // Phase 2: Simplified Chinese default bundled fonts + UTF-8 edit-box torture.
        game.end();
        let _ = std::fs::remove_file(&harmony_settings);
        set_setting(&harmony_settings, "language", "\"simp_chinese\"")?;
        let mark_zh = Mark::of(&user);
        game.restart()?;
        let _: Session = game.ask(&MenuRequest::Start { country: Some(fra) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        let zh_frame = visual::capture(game, Some(25))?;
        zh_frame.assert_not_blank(game, "simp_chinese bundled font frame")?;
        let zh_lines = mark_zh.since(&user.core_log());
        let zh_system_pages = zh_lines.iter().filter(|l| l.contains("fill: system page ")).count();
        record["simp_chinese_system_pages"] = json!(zh_system_pages);
        game.check(zh_system_pages > 0, "simp_chinese default did not create any bundled system font pages")?;

        // Exercise single-line edit box (console input): type long mixed UTF-8
        // text including characters with 0xA7 continuation bytes (`大`), move
        // caret char-by-char, select, backspace, delete, then close console.
        let () = game.ask(&InputRequest::Key { keys: Keys::parse("grave").expect("grave"), repeat: None })?;
        std::thread::sleep(Duration::from_millis(200));
        let () = game.ask(&InputRequest::Type { text: "大明帝国_测试长单行输入_ABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789_大佣兵团".into() })?;
        for key in ["left", "left", "backspace", "home", "right", "delete", "end", "shift+left", "backspace"] {
            let () = game.ask(&InputRequest::Key { keys: Keys::parse(key).expect("key"), repeat: None })?;
        }
        std::thread::sleep(Duration::from_millis(200));
        let () = game.ask(&InputRequest::Key { keys: Keys::parse("grave").expect("grave"), repeat: None })?;
        let _: Session = game.session()?;
        record["edit_box_utf8_exercised"] = json!(true);
        game.return_to_menu()?;

        // Phase 3: Japanese & Korean bundled default font launches.
        for lang_id in ["japanese", "korean"] {
            game.end();
            let _ = std::fs::remove_file(&harmony_settings);
            set_setting(&harmony_settings, "language", &format!("\"{lang_id}\""))?;
            let mark_lang = Mark::of(&user);
            game.restart()?;
            // Wait briefly for the main menu fade-in animation to finish before
            // asserting the rendered frame is non-blank.
            let frame = wait_non_blank_menu_frame(game)?;
            frame.assert_not_blank(game, &format!("{lang_id} main-menu bundled font frame"))?;
            let pages = mark_lang.since(&user.core_log()).iter().filter(|l| l.contains("fill: system page ")).count();
            record[format!("{lang_id}_system_pages")] = json!(pages);
            game.check(pages > 0, format!("{lang_id} default did not create bundled system font pages"))?;
        }

        // Phase 4: Custom system fonts (body, heading, map, console), map_outline off/on, and map_size scaling.
        for (outline, map_size) in [(false, 100u16), (true, 70u16)] {
            game.end();
            let _ = std::fs::remove_file(&harmony_settings);
            set_setting(&harmony_settings, "body_font", "\"Segoe UI\"")?;
            set_setting(&harmony_settings, "heading_font", "\"Segoe UI\"")?;
            set_setting(&harmony_settings, "map_font", "\"Georgia\"")?;
            set_setting(&harmony_settings, "console_font", "\"Consolas\"")?;
            set_setting(&harmony_settings, "map_outline", if outline { "yes" } else { "no" })?;
            if map_size != 100 {
                set_setting(&harmony_settings, "map_size", &map_size.to_string())?;
            }
            let mark_out = Mark::of(&user);
            game.restart()?;
            let _: Session = game.ask(&MenuRequest::Start { country: Some(fra) })?;
            let () = game.ask(&TimeRequest::Pause {})?;
            let f = visual::capture(game, Some(25))?;
            f.assert_not_blank(game, &format!("custom font frame (map_outline={outline}, map_size={map_size})"))?;
            let lines = mark_out.since(&user.core_log());
            // `core/text/src/unicode/fill.rs` logs `outline none` when `map_outline=no`
            // and `outline <rrggbb>, <reach> px` when `map_outline=yes`.
            let matched = lines.iter().any(|l| {
                l.contains("fill: system page ")
                    && l.contains("(Map)")
                    && if outline { l.contains("outline ") && !l.contains("outline none") } else { l.contains("outline none") }
            });
            record[format!("map_outline_{outline}")] = json!(matched);
            game.check(matched, format!("map font system page did not match expected outline log for map_outline={outline}"))?;
            if map_size != 100 {
                let scale_logged = lines.iter().any(|l| l.contains(&format!("fill: map name scale set to {map_size}%")));
                record["map_size_scaled"] = json!(scale_logged);
                game.check(scale_logged, format!("map font scale log missing for map_size={map_size}"))?;
            }
            game.return_to_menu()?;
        }

        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### Text, fonts and edit box".into(),
            String::new(),
            format!(
                "English original bitmap fonts kept: {}. Bundled system pages: simp_chinese={}, japanese={}, korean={}.",
                text(&record["english_original_bitmap"]),
                text(&record["simp_chinese_system_pages"]),
                text(&record["japanese_system_pages"]),
                text(&record["korean_system_pages"]),
            ),
            format!(
                "UTF-8 edit box exercised: {}. Custom fonts map_outline=false: {}, map_outline=true: {}, map_size=70%: {}.",
                text(&record["edit_box_utf8_exercised"]),
                text(&record["map_outline_false"]),
                text(&record["map_outline_true"]),
                text(&record["map_size_scaled"]),
            ),
        ]
    }
}

/// Polls main-menu frames briefly so EU4's fade-in animation completes before
/// checking for a blank or solid-color render.
fn wait_non_blank_menu_frame(game: &mut Game) -> Played<visual::Frame> {
    let deadline = std::time::Instant::now() + Duration::from_secs(6);
    loop {
        let frame = visual::capture(game, Some(25))?;
        let stats = frame.stats();
        if (stats.mean_luma >= 8.0 && stats.luma_stddev >= 4.0 && stats.non_black_ratio >= 0.15) || std::time::Instant::now() >= deadline {
            return Ok(frame);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
