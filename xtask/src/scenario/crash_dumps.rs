//! `crash-dumps`: end-to-end verification of Harmony's fault, crash, panic,
//! startup-failure and non-fatal recovery paths on the `dev` build:
//! 1. Controlled access violation (`[test-switches] crash = true`):
//!    non-zero crash exit code, `crash:` exception line (`0xc0000005`),
//!    `crashes\*\minidump.dmp`, and `dbgeng` readable stack.
//! 2. Controlled Rust panic (`[test-switches] panic = true`):
//!    guarded panic log (`fatal error, ending the game:`) and exit code 3.
//! 3. Controlled startup failure (`[test-switches] fail-startup = true`):
//!    unattended clean exit with code 3 and `report.txt` recording
//!    `startup FAILED; nothing was hooked and no extension runs:`.
//! 4. Non-fatal startup recovery: missing configured font (`body_font`),
//!    incompatible extension manifest (`api_version = "99.99"`), and
//!    `[test-switches] test-notice = true` all reach the main menu cleanly
//!    with framework notices posted and no crash.
use super::{game::set_setting, logs::Mark, text, Build, Game, Parameter, Parameters, Played, Scenario, Stop, CRASH_HANDLER, READING_A_DUMP};
use eu4_harmony_remote::{
    framework_ui::{FrameworkUiRequest, UiState},
    menu::MenuRequest,
    session::Session,
    CountryTag,
};
use serde_json::{json, Value};
use std::{
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};

pub struct CrashDumps;

impl Scenario for CrashDumps {
    fn name(&self) -> &'static str {
        "crash-dumps"
    }

    fn about(&self) -> &'static str {
        "controlled crash dump, guarded panic, fail-startup report, and non-fatal recovery (missing font, bad mod manifest, test notices)"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn options(&self, _: &Parameters) -> Option<String> {
        Some("[test-switches]\ncrash = true\n".into())
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn expects_crash(&self) -> bool {
        true
    }

    fn expected_log_patterns(&self) -> &'static [&'static str] {
        &[
            "test switch crash:",
            "crash:",
            "test switch panic:",
            "panic on thread of the game's",
            "fatal error, ending the game:",
            "the test switch panic is on",
            "startup failed in an unattended run",
            "fail-startup",
            "Nonexistent QA Font 12345",
            "qa-bad-manifest",
            "api_version",
            "not loaded:",
            "EU4HARMONY_TEST_NOTICE",
        ]
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let user = game.user()?;
        let crashes_before = user.crash_folders().unwrap_or_default();
        let log_mark = Mark::of(&user);

        // Phase 1: controlled access violation (`crash = true`).
        match game.try_ask::<Session>(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) }, Duration::from_secs(120)) {
            Err(Stop::Crashed(_)) => {}
            Ok(_) => {
                game.wait_gone(CRASH_HANDLER);
            }
            Err(other) => return Err(other),
        }
        game.wait_gone(CRASH_HANDLER);
        let ended = game.ended();
        game.end();

        let crash_folder = user.new_crash_folders(&crashes_before).pop();
        let dump = crash_folder.as_ref().map(|folder| folder.join("minidump.dmp")).filter(|path| path.is_file());
        let dump_bytes = dump.as_ref().and_then(|p| fs::metadata(p).ok()).map(|m| m.len()).unwrap_or(0);
        let crash_lines: Vec<String> = log_mark.since(&user.core_log()).into_iter().filter(|l| l.contains("crash:")).collect();

        let symbols: Vec<_> = game.build_dir().map(|p| vec![p.to_path_buf()]).unwrap_or_default();
        let stack = dump
            .as_deref()
            .map(|dump_path| {
                crate::crash_dump::read_tail(dump_path, &user.logs().join("crash-dumps-check.log"), &symbols, &[".ecxr", "kn 20"], READING_A_DUMP, 24)
            })
            .unwrap_or_default();

        let has_exception_log = crash_lines.iter().any(|l| l.contains("0xc0000005"));
        let stack_readable = stack.iter().any(|l| l.contains("eu4_harmony_core") || l.contains("eu4+"));
        game.check(ended.as_ref().is_some_and(|e| e.code != 0), format!("expected non-zero crash exit code, saw {ended:?}"))?;
        game.check(has_exception_log, format!("core.log missing 0xc0000005 crash record: {crash_lines:?}"))?;
        game.check(dump.is_some() && dump_bytes > 0, "no game minidump.dmp written in crashes\\")?;
        game.check(stack_readable, format!("minidump stack was not readable: {stack:?}"))?;

        // Phase 2: controlled Rust panic (`panic = true`) -> guarded fatal exit code 3.
        let panic_mark = Mark::of(&user);
        game.options(Some("[test-switches]\npanic = true\n".into()));
        game.restart()?;
        match game.try_ask::<Session>(&MenuRequest::Start { country: Some(CountryTag(*b"FRA")) }, Duration::from_secs(120)) {
            Err(Stop::Crashed(_)) => {}
            Ok(_) => {
                game.wait_gone(CRASH_HANDLER);
            }
            Err(other) => return Err(other),
        }
        game.wait_gone(CRASH_HANDLER);
        let panic_ended = game.ended();
        game.end();
        let panic_lines = panic_mark.since(&user.core_log());
        let saw_fatal_log = panic_lines.iter().any(|l| l.contains("fatal error, ending the game:") && l.contains("the test switch panic is on"));
        game.check(panic_ended.as_ref().is_some_and(|e| e.code == 3), format!("expected panic exit code 3, saw {panic_ended:?}"))?;
        game.check(saw_fatal_log, "core.log missing guarded panic fatal line")?;

        // Phase 3: controlled startup failure (`fail-startup = true`) -> unattended exit 3 + report.txt.
        let report_path = user.logs().join("report.txt");
        let _ = fs::remove_file(&report_path);
        game.options(Some("[test-switches]\nfail-startup = true\n".into()));
        match game.restart() {
            Err(Stop::Crashed(_)) => {}
            Ok(_) => return Err(Stop::Failed("fail-startup = true unexpectedly reached the main menu".into())),
            Err(other) => return Err(other),
        }
        game.wait_gone(CRASH_HANDLER);
        let fail_ended = game.ended();
        game.end();
        let report_txt = fs::read_to_string(&report_path).unwrap_or_default();
        let report_recorded = report_txt.contains("startup FAILED; nothing was hooked and no extension runs:");
        game.check(fail_ended.as_ref().is_some_and(|e| e.code == 3), format!("expected fail-startup exit code 3, saw {fail_ended:?}"))?;
        game.check(report_recorded, format!("report.txt did not record startup failure: {report_txt:?}"))?;

        // Phase 4: non-fatal startup recovery (missing font + incompatible mod manifest + test-notice).
        let bad_mod = std::env::temp_dir().join(format!("eu4h-bad-manifest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&bad_mod);
        fs::create_dir_all(bad_mod.join("eu4-harmony")).map_err(|e| Stop::Failed(format!("create bad mod dir: {e}")))?;
        fs::write(bad_mod.join("descriptor.mod"), "name=\"QA Bad Manifest\"\nsupported_version=\"1.37.*\"\n").map_err(|e| Stop::Failed(e.to_string()))?;
        fs::write(bad_mod.join("eu4-harmony").join("manifest.toml"), "id = \"qa-bad-manifest\"\napi_version = \"99.99\"\n")
            .map_err(|e| Stop::Failed(e.to_string()))?;
        let _cleanup_mod = RemoveDirOnDrop(bad_mod.clone());

        let harmony_settings = user.harmony().join("settings.txt");
        set_setting(&harmony_settings, "body_font", "\"Nonexistent QA Font 12345\"")?;
        let recovery_mark = Mark::of(&user);
        game.mods(vec![bad_mod]);
        game.options(Some("[test-switches]\ntest-notice = true\n".into()));
        game.restart()?;

        // Wait briefly for framework UI to display the notice window at the main menu.
        let deadline = Instant::now() + Duration::from_secs(20);
        let notice_shown = loop {
            if let Ok(state) = game.try_ask::<UiState>(&FrameworkUiRequest::State {}, Duration::from_secs(15))? {
                if state.notice_visible {
                    break true;
                }
            }
            if Instant::now() >= deadline {
                break false;
            }
            std::thread::sleep(Duration::from_millis(120));
        };
        let recovery_msgs = recovery_mark.messages(&user.core_log(), eu4_harmony_logging::CORE);
        let skipped_bad_mod = recovery_msgs.iter().any(|m| m.contains("qa-bad-manifest") || m.contains("api_version") || m.contains("not loaded:"));
        game.check(notice_shown, "framework UI did not display notice window during non-fatal recovery")?;
        game.check(skipped_bad_mod, "core.log did not record skipping incompatible qa-bad-manifest mod")?;
        game.end();

        *record = json!({
            "ended": ended.as_ref().map(|e| json!({ "exit_code": format!("0x{:x}", e.code), "said": e.describe() })).unwrap_or(Value::Null),
            "crash_folder": crash_folder.as_ref().map(|p| p.display().to_string()),
            "minidump": dump.as_ref().map(|p| p.display().to_string()),
            "dump_bytes": dump_bytes,
            "crash_log_lines": crash_lines,
            "stack": stack,
            "stack_readable": stack_readable,
            "panic": {
                "exit_code": panic_ended.as_ref().map(|e| e.code),
                "fatal_logged": saw_fatal_log,
            },
            "fail_startup": {
                "exit_code": fail_ended.as_ref().map(|e| e.code),
                "report_recorded": report_recorded,
            },
            "recovery": {
                "notice_shown": notice_shown,
                "bad_mod_skipped": skipped_bad_mod,
            },
        });
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        let mut md = vec![
            "### Controlled crash, panic, startup failure and recovery".into(),
            String::new(),
            format!("SEH crash end: {}.", text(&record["ended"]["said"])),
            format!(
                "Crash minidump: `{}` ({} bytes). Stack readable by dbgeng: {}.",
                text(&record["minidump"]),
                text(&record["dump_bytes"]),
                text(&record["stack_readable"])
            ),
            format!(
                "Guarded panic: exit code {}, fatal logged {}. Fail-startup: exit code {}, report.txt recorded {}.",
                text(&record["panic"]["exit_code"]),
                text(&record["panic"]["fatal_logged"]),
                text(&record["fail_startup"]["exit_code"]),
                text(&record["fail_startup"]["report_recorded"]),
            ),
            format!(
                "Non-fatal recovery (missing font + bad manifest + test-notice): notice shown {}, bad mod skipped {}.",
                text(&record["recovery"]["notice_shown"]),
                text(&record["recovery"]["bad_mod_skipped"]),
            ),
        ];
        let lines: Vec<String> = record["crash_log_lines"].as_array().into_iter().flatten().map(text).collect();
        if !lines.is_empty() {
            md.extend([String::new(), "Crash log records:".into(), String::new(), "```text".into()]);
            md.extend(lines);
            md.push("```".into());
        }
        md
    }
}

struct RemoveDirOnDrop(PathBuf);

impl Drop for RemoveDirOnDrop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
