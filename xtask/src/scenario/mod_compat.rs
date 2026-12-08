//! `mod-compat`: end-to-end compatibility matrix for real-world CJK and
//! community mod patterns on the player build:
//! 1. Legacy CJK mod corpus (`qa-cjk-legacy`): 52-era three-byte legacy escapes
//!    in YAML localisation and scripts, `¿`-prefixed surnames (Han without
//!    trailing space and Manchu with trailing space), Spanish `¿Seguro?`
//!    preservation, DXT3 `Mapfont.dds` override without degrading `map_outline`,
//!    and Windows-1252 `.gui` coexistence;
//! 2. Modern UTF-8 CJK mod corpus (`qa-cjk-utf8`): UTF-8 BOM `.txt` scripts,
//!    BOM-less UTF-8 `.yml` localisation, UTF-8 token normalization (`René`),
//!    unmarked East Asian (`MNG`) and Manchu (`MJZ`) family-first name wording,
//!    and zero parse-error explosion in `logs/error.log`;
//! 3. Corrupt `dlc_load.json` startup recovery: confirms the framework still
//!    reaches the main menu and mounts Unicode system font pages when the
//!    launcher's playset file is unreadable.
use super::{game::set_setting, logs::Mark, text, visual, Build, Game, Parameter, Parameters, Played, Scenario, Stop};
use eu4_harmony_remote::{
    countries::{Country, CountryRequest},
    leaders::{Leader, LeaderRequest},
    menu::MenuRequest,
    questions::{Question, QuestionRequest},
    session::Session,
    time::TimeRequest,
    CountryTag,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct ModCompat;

const LEGACY_MOD: &str = "qa-cjk-legacy";
const UTF8_MOD: &str = "qa-cjk-utf8";

fn mod_path(name: &str) -> PathBuf {
    crate::repo().join("xtask/src/scenario/mods").join(name)
}

impl Scenario for ModCompat {
    fn name(&self) -> &'static str {
        "mod-compat"
    }

    fn about(&self) -> &'static str {
        "CJK and community mod compatibility matrix: legacy 52 escapes, ¿ surnames, DXT3 map font override, UTF-8 BOM scripts, BOM-less YAML, culture naming, and corrupt dlc_load.json recovery"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Player
    }

    fn minutes(&self) -> u32 {
        3
    }

    fn expected_log_patterns(&self) -> &'static [&'static str] {
        // Phase 3 intentionally writes corrupt JSON into `dlc_load.json` to
        // verify non-fatal startup fallback.
        &["mod discovery failed:"]
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![mod_path(LEGACY_MOD)]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let user = game.user()?;
        let harmony_settings = user.harmony().join("settings.txt");
        let mng = CountryTag(*b"MNG");
        let mjz = CountryTag(*b"MJZ");
        let fra = CountryTag(*b"FRA");
        *record = json!({});

        // Phase 1: Legacy CJK mod (52 three-byte escapes, ¿ surnames, Spanish ¿, DXT3 Mapfont.dds).
        game.end();
        let _ = fs::remove_file(&harmony_settings);
        set_setting(&harmony_settings, "language", "\"simp_chinese\"")?;
        set_setting(&harmony_settings, "map_outline", "yes")?;
        game.preserve_dlc_load(false);
        game.mods(vec![mod_path(LEGACY_MOD)]);
        let mark_legacy = Mark::of(&user);
        game.restart()?;

        let legacy_lines = mark_legacy.messages(&user.core_log(), eu4_harmony_logging::CORE);
        let legacy_unicode = find_unicode_summary(&legacy_lines).ok_or_else(|| Stop::Failed("missing `unicode:` summary line in Phase 1 core.log".into()))?;
        game.check(legacy_unicode.loc_legacy_escapes > 0, format!("qa-cjk-legacy did not decode any YAML legacy escapes: {legacy_unicode:?}"))?;
        game.check(legacy_unicode.script_legacy_escapes > 0, format!("qa-cjk-legacy did not decode any script legacy escapes: {legacy_unicode:?}"))?;
        let map_outline_preserved = legacy_lines.iter().any(|l| {
            l.contains("fill: system page ")
                && l.contains("\"tahoma_60\"")
                && l.contains("(Map)")
                && l.contains("outline 838283, 6 px")
                && !l.contains("outline none")
        });
        game.check(
            map_outline_preserved,
            format!(
                "DXT3 Mapfont.dds override degraded map_outline=yes on tahoma_60; map lines: {:?}",
                legacy_lines.iter().filter(|l| l.contains("tahoma_60")).collect::<Vec<_>>()
            ),
        )?;

        // Check ¿-prefixed Han surname ("¿朱") and legacy 52 escape title + Spanish "¿Seguro?" on MNG.
        let _: Session = game.ask(&MenuRequest::Start { country: Some(mng) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_all_questions(game)?;
        let q_han = fire_and_read_question(game, "event qa_cjk_legacy.10", "天命所归")?;
        let mng_country: Country = game.ask(&CountryRequest::Get { country: mng })?;
        let mng_ruler = mng_country.ruler.as_ref().ok_or_else(|| Stop::Failed("MNG has no ruler after qa_cjk_legacy.10".into()))?;
        let mng_leaders: Vec<Leader> = game.ask(&LeaderRequest::List {})?;
        game.check(mng_ruler.name == "元璋", format!("expected decoded legacy given name \"元璋\", got {:?}", mng_ruler.name))?;
        game.check(mng_ruler.dynasty.as_deref() == Some("朱"), format!("expected stripped Han dynasty \"朱\", got {:?}", mng_ruler.dynasty))?;
        game.check(q_han.title == "天命所归", format!("expected decoded legacy event title \"天命所归\", got {:?}", q_han.title))?;
        game.check(
            q_han.description.contains("全名:朱元璋|名:元璋|王朝:朱|西语:¿Seguro?"),
            format!("legacy ¿ Han event text mismatch (expected 朱元璋, 元璋, 朱, and preserved ¿Seguro?): {:?}", q_han.description),
        )?;
        game.check(
            mng_leaders.iter().any(|l| l.name == "朱元璋"),
            format!("expected define_ruler_to_general full_name \"朱元璋\" in leader.list, got {:?}", mng_leaders.iter().map(|l| &l.name).collect::<Vec<_>>()),
        )?;
        answer_all_questions(game)?;

        // Check ¿-prefixed Manchu surname with trailing space ("¿爱新觉罗 ") on MJZ.
        game.return_to_menu()?;
        let _: Session = game.ask(&MenuRequest::Start { country: Some(mjz) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_all_questions(game)?;
        let q_manchu = fire_and_read_question(game, "event qa_cjk_legacy.11", "天命所归")?;
        let mjz_country: Country = game.ask(&CountryRequest::Get { country: mjz })?;
        let mjz_ruler = mjz_country.ruler.as_ref().ok_or_else(|| Stop::Failed("MJZ has no ruler after qa_cjk_legacy.11".into()))?;
        let mjz_leaders: Vec<Leader> = game.ask(&LeaderRequest::List {})?;
        game.check(
            mjz_ruler.dynasty.as_deref() == Some("爱新觉罗"),
            format!("expected stripped/trimmed Manchu dynasty \"爱新觉罗\", got {:?}", mjz_ruler.dynasty),
        )?;
        game.check(
            q_manchu.description.contains("全名:爱新觉罗 充善|名:充善|王朝:爱新觉罗 |西语:¿Seguro?")
                || q_manchu.description.contains("全名:爱新觉罗 充善|名:充善|王朝:爱新觉罗|西语:¿Seguro?"),
            format!("legacy ¿ Manchu event text mismatch: {:?}", q_manchu.description),
        )?;
        game.check(
            mjz_leaders.iter().any(|l| l.name == "爱新觉罗 充善"),
            format!(
                "expected define_ruler_to_general full_name \"爱新觉罗 充善\" in leader.list, got {:?}",
                mjz_leaders.iter().map(|l| &l.name).collect::<Vec<_>>()
            ),
        )?;
        answer_all_questions(game)?;
        let legacy_frame = visual::capture(game, Some(25))?;
        legacy_frame.assert_not_blank(game, "qa-cjk-legacy MJZ frame")?;
        let legacy_err_issues = find_mod_error_log_issues(&user, &[LEGACY_MOD, "qa_cjk_legacy", "qa_legacy", "mapfont"]);
        game.check(legacy_err_issues.is_empty(), format!("qa-cjk-legacy produced EU4 error.log entries: {legacy_err_issues:?}"))?;
        game.return_to_menu()?;

        // Phase 2: Modern UTF-8 CJK mod (UTF-8 BOM scripts, BOM-less UTF-8 YAML,
        // UTF-8 token normalization, unmarked East Asian / Manchu culture names).
        game.end();
        let _ = fs::remove_file(&harmony_settings);
        set_setting(&harmony_settings, "language", "\"simp_chinese\"")?;
        game.mods(vec![mod_path(UTF8_MOD)]);
        let mark_utf8 = Mark::of(&user);
        game.restart()?;

        let utf8_lines = mark_utf8.messages(&user.core_log(), eu4_harmony_logging::CORE);
        let utf8_unicode = find_unicode_summary(&utf8_lines).ok_or_else(|| Stop::Failed("missing `unicode:` summary line in Phase 2 core.log".into()))?;
        game.check(utf8_unicode.bomless_loc_files > 0, format!("qa-cjk-utf8 did not wrap any BOM-less UTF-8 .yml file: {utf8_unicode:?}"))?;
        game.check(utf8_unicode.script_boms_skipped >= 2, format!("qa-cjk-utf8 expected >=2 script UTF-8 BOMs skipped: {utf8_unicode:?}"))?;
        game.check(utf8_unicode.script_utf8_normalized > 0, format!("qa-cjk-utf8 did not normalize any UTF-8 script token: {utf8_unicode:?}"))?;

        let _: Session = game.ask(&MenuRequest::Start { country: Some(mng) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_all_questions(game)?;
        let q_utf8_han = fire_and_read_question(game, "event qa_cjk_utf8.10", "无BOM本地化生效")?;
        let utf8_mng_leaders: Vec<Leader> = game.ask(&LeaderRequest::List {})?;
        game.check(q_utf8_han.title == "无BOM本地化生效", format!("BOM-less UTF-8 .yml title mismatch: {:?}", q_utf8_han.title))?;
        game.check(q_utf8_han.description.contains("君主:祁镇|王朝:朱"), format!("unmarked Han event text mismatch: {:?}", q_utf8_han.description))?;
        game.check(
            utf8_mng_leaders.iter().any(|l| l.name == "朱祁镇"),
            format!(
                "unmarked Han culture family-first full_name mismatch (expected 朱祁镇 in leader.list): {:?}",
                utf8_mng_leaders.iter().map(|l| &l.name).collect::<Vec<_>>()
            ),
        )?;
        answer_all_questions(game)?;

        game.return_to_menu()?;
        let _: Session = game.ask(&MenuRequest::Start { country: Some(mjz) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_all_questions(game)?;
        let q_utf8_manchu = fire_and_read_question(game, "event qa_cjk_utf8.11", "无BOM本地化生效")?;
        let utf8_mjz_leaders: Vec<Leader> = game.ask(&LeaderRequest::List {})?;
        game.check(
            q_utf8_manchu.description.contains("君主:充善|王朝:爱新觉罗"),
            format!("unmarked Manchu event text mismatch: {:?}", q_utf8_manchu.description),
        )?;
        game.check(
            utf8_mjz_leaders.iter().any(|l| l.name == "爱新觉罗 充善"),
            format!(
                "unmarked Manchu culture family-first spaced full_name mismatch (expected 爱新觉罗 充善 in leader.list): {:?}",
                utf8_mjz_leaders.iter().map(|l| &l.name).collect::<Vec<_>>()
            ),
        )?;
        answer_all_questions(game)?;

        game.return_to_menu()?;
        let _: Session = game.ask(&MenuRequest::Start { country: Some(fra) })?;
        let () = game.ask(&TimeRequest::Pause {})?;
        answer_all_questions(game)?;
        let q_utf8_fra = fire_and_read_question(game, "event qa_cjk_utf8.12", "无BOM本地化生效")?;
        let utf8_fra_leaders: Vec<Leader> = game.ask(&LeaderRequest::List {})?;
        game.check(
            q_utf8_fra.description.contains("君主:René|王朝:Valois"),
            format!("UTF-8 Win-1252 normalized script token event text mismatch: {:?}", q_utf8_fra.description),
        )?;
        game.check(
            utf8_fra_leaders.iter().any(|l| l.name == "René Valois"),
            format!(
                "UTF-8 Win-1252 normalized script token full_name mismatch (expected René Valois in leader.list): {:?}",
                utf8_fra_leaders.iter().map(|l| &l.name).collect::<Vec<_>>()
            ),
        )?;
        answer_all_questions(game)?;

        let utf8_err_issues = find_mod_error_log_issues(&user, &[UTF8_MOD, "qa_cjk_utf8", "qa_utf8_bom", "qa_bomless"]);
        game.check(utf8_err_issues.is_empty(), format!("qa-cjk-utf8 produced EU4 error.log entries: {utf8_err_issues:?}"))?;
        let utf8_err_lines = fs::read_to_string(user.path().join("logs").join("error.log")).unwrap_or_default().lines().count();
        game.check(utf8_err_lines < 200, format!("qa-cjk-utf8 exploded EU4 error.log to {utf8_err_lines} lines"))?;
        game.return_to_menu()?;

        // Phase 3: Corrupt `dlc_load.json` must fall back cleanly without
        // skipping `unicode::plan` or crashing startup.
        game.end();
        let dlc_load = user.path().join("dlc_load.json");
        let _restore_dlc_load = RestoreFileOnDrop { path: dlc_load.clone(), original: fs::read(&dlc_load).ok() };
        fs::write(&dlc_load, "{not valid json").map_err(|e| Stop::Failed(format!("write corrupt {}: {e}", dlc_load.display())))?;
        game.mods(Vec::new());
        game.preserve_dlc_load(true);
        let mark_corrupt = Mark::of(&user);
        game.restart()?;

        let corrupt_lines = mark_corrupt.messages(&user.core_log(), eu4_harmony_logging::CORE);
        let corrupt_logged = corrupt_lines.iter().any(|l| l.contains("mod discovery failed:"));
        let corrupt_unicode_planned = find_unicode_summary(&corrupt_lines).is_some();
        let corrupt_pages = corrupt_lines.iter().filter(|l| l.contains("fill: system page ")).count();
        game.check(corrupt_logged, "corrupt dlc_load.json did not log expected fallback warning")?;
        game.check(corrupt_unicode_planned, "corrupt dlc_load.json skipped unicode::plan summary")?;
        game.check(corrupt_pages > 0, "corrupt dlc_load.json skipped Unicode system font pages")?;
        let menu_frame = visual::capture(game, Some(25))?;
        menu_frame.assert_not_blank(game, "corrupt dlc_load.json main menu frame")?;
        game.end();
        drop(_restore_dlc_load);

        *record = json!({
            "legacy": {
                "loc_legacy_escapes": legacy_unicode.loc_legacy_escapes,
                "script_legacy_escapes": legacy_unicode.script_legacy_escapes,
                "map_outline_preserved_under_dxt3": map_outline_preserved,
                "mng_title": q_han.title,
                "mng_body": q_han.description,
                "mjz_body": q_manchu.description,
            },
            "utf8": {
                "bomless_loc_files": utf8_unicode.bomless_loc_files,
                "script_boms_skipped": utf8_unicode.script_boms_skipped,
                "script_utf8_normalized": utf8_unicode.script_utf8_normalized,
                "mng_body": q_utf8_han.description,
                "mjz_body": q_utf8_manchu.description,
                "fra_body": q_utf8_fra.description,
                "error_log_lines": utf8_err_lines,
            },
            "corrupt_dlc_load": {
                "fallback_logged": corrupt_logged,
                "system_pages": corrupt_pages,
            },
        });
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        vec![
            "### CJK and community mod compatibility matrix".into(),
            String::new(),
            format!(
                "Legacy mod: {} YAML legacy escapes, {} script legacy escapes, DXT3 map_outline preserved: {}.",
                text(&record["legacy"]["loc_legacy_escapes"]),
                text(&record["legacy"]["script_legacy_escapes"]),
                text(&record["legacy"]["map_outline_preserved_under_dxt3"]),
            ),
            format!(
                "UTF-8 mod: {} BOM-less .yml wrapped, {} script UTF-8 BOMs skipped, {} UTF-8 tokens normalized, {} error.log lines.",
                text(&record["utf8"]["bomless_loc_files"]),
                text(&record["utf8"]["script_boms_skipped"]),
                text(&record["utf8"]["script_utf8_normalized"]),
                text(&record["utf8"]["error_log_lines"]),
            ),
            format!(
                "Corrupt dlc_load.json recovery: fallback logged {}, system font pages {}.",
                text(&record["corrupt_dlc_load"]["fallback_logged"]),
                text(&record["corrupt_dlc_load"]["system_pages"]),
            ),
        ]
    }
}

struct RestoreFileOnDrop {
    path: PathBuf,
    original: Option<Vec<u8>>,
}

impl Drop for RestoreFileOnDrop {
    fn drop(&mut self) {
        match &self.original {
            Some(bytes) => {
                let _ = fs::write(&self.path, bytes);
            }
            None => {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UnicodeSummary {
    loc_kept: u64,
    loc_legacy_escapes: u64,
    bomless_loc_files: u64,
    script_boms_skipped: u64,
    script_legacy_escapes: u64,
    script_utf8_normalized: u64,
}

fn parse_unicode_summary(line: &str) -> Option<UnicodeSummary> {
    let rest = line.strip_prefix("unicode: ")?;
    Some(UnicodeSummary {
        loc_kept: extract_count_before(rest, " localisation entries kept")?,
        loc_legacy_escapes: extract_count_before(rest, " with legacy escapes")?,
        bomless_loc_files: extract_count_before(rest, " BOM-less UTF-8 files")?,
        script_boms_skipped: extract_count_before(rest, " script UTF-8 BOMs skipped")?,
        script_legacy_escapes: extract_count_before(rest, " tokens with legacy escapes")?,
        script_utf8_normalized: extract_count_before(rest, " UTF-8 tokens normalized")?,
    })
}

fn extract_count_before(haystack: &str, suffix: &str) -> Option<u64> {
    let idx = haystack.find(suffix)?;
    let prefix = haystack[..idx].trim_end();
    let digits = prefix.rsplit(|c: char| !c.is_ascii_digit()).next()?;
    digits.parse().ok()
}

fn find_unicode_summary(lines: &[String]) -> Option<UnicodeSummary> {
    lines.iter().rev().find_map(|l| parse_unicode_summary(l))
}

fn answer_all_questions(game: &mut Game) -> Played<()> {
    let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
    for q in questions {
        if let Some(first) = q.options.first() {
            let () = game.ask(&QuestionRequest::Answer { question: q.id, option: first.option })?;
        }
    }
    Ok(())
}

fn fire_and_read_question(game: &mut Game, command: &str, expected_title: &str) -> Played<Question> {
    game.console(command)?;
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
        if let Some(found) = questions.iter().find(|q| q.title == expected_title).cloned() {
            return Ok(found);
        }
        if let Some(any) = questions.into_iter().last() {
            if Instant::now() >= deadline {
                return Ok(any);
            }
        } else if Instant::now() >= deadline {
            return Err(Stop::Failed(format!("command {command:?} produced no event question within 15 s")));
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn find_mod_error_log_issues(user: &eu4_harmony_folders::UserFolder, needles: &[&str]) -> Vec<String> {
    let text = fs::read_to_string(user.path().join("logs").join("error.log")).unwrap_or_default();
    let lowers: Vec<String> = needles.iter().map(|n| n.to_ascii_lowercase()).collect();
    text.lines()
        .map(str::trim)
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            !line.is_empty() && lowers.iter().any(|n| lower.contains(n))
        })
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_unicode_startup_summary_line() {
        let line = "unicode: 126772 localisation entries kept (124399 with legacy escapes, 2 BOM-less UTF-8 files, 0 left to the game); 300 font glyphs above 0xFF (12 duplicates), kept as 4 shared sets of 288 in all; 5756 script UTF-8 BOMs skipped, 229713 tokens with legacy escapes, 2364 UTF-8 tokens normalized";
        assert_eq!(
            parse_unicode_summary(line),
            Some(UnicodeSummary {
                loc_kept: 126772,
                loc_legacy_escapes: 124399,
                bomless_loc_files: 2,
                script_boms_skipped: 5756,
                script_legacy_escapes: 229713,
                script_utf8_normalized: 2364,
            })
        );
        assert_eq!(parse_unicode_summary("unrelated log line"), None);
    }
}
