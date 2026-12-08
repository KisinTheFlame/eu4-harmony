//! The lines a test game's logs gained while a scenario played, delegating
//! segment order, header recognition, source filtering and trouble matching to
//! `eu4_harmony_logging`, plus global health auditing across `core`,
//! `core-emergency`, `proxy` and the game's own `logs/error.log`.
use eu4_harmony_folders::UserFolder;
use eu4_harmony_logging::{extension_source, is_header, is_trouble_line, kind, split_record, Artifact, Kind, SourceMark, CORE, CORE_EMERGENCY, PROXY};
use std::path::Path;

/// Audited global allowlist for genuinely harmless log lines.
///
/// Every entry MUST document its exact source and why it is benign. Never add
/// a real framework defect here.
const GLOBAL_LOG_ALLOWLIST: &[&str] = &[];

/// Silent-degradation indicators in framework logs that `Kind::Error` alone
/// does not classify.
const DEGRADATION_MARKERS: &[&str] = &["keeps its size:", "fell back to", "skipping missing-font", "startup failed"];

/// Result of auditing framework logs and the game's `logs/error.log` after a
/// scenario finishes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HealthAudit {
    /// Unexpected `Critical`, `Error`, or degradation lines in `core`,
    /// `core-emergency`, or `proxy` logs.
    pub framework_issues: Vec<String>,
    /// Unexpected framework/font/test-mod entries added to EU4's `logs/error.log`.
    pub game_error_issues: Vec<String>,
}

/// Where a log stood at a moment, across its segments, fallback stems, proxy
/// journal and EU4's own `logs/error.log`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    source: SourceMark,
    emergency: Option<SourceMark>,
    proxy: Option<SourceMark>,
    game_error_log_len: usize,
    game_error_log_head: Vec<u8>,
}

impl Mark {
    /// Where the framework's core, emergency and proxy logs and EU4's
    /// `logs/error.log` of `user` stand now.
    pub fn of(user: &UserFolder) -> Self {
        let dir = user.logs();
        let bytes = std::fs::read(user.path().join("logs").join("error.log")).unwrap_or_default();
        let game_error_log_len = bytes.len();
        let game_error_log_head = bytes[..bytes.len().min(256)].to_vec();
        Self {
            source: SourceMark::of(&dir, CORE),
            emergency: Some(SourceMark::of(&dir, CORE_EMERGENCY)),
            proxy: Some(SourceMark::of(&dir, PROXY)),
            game_error_log_len,
            game_error_log_head,
        }
    }

    /// Where the extension `id`'s journal in `user` stands now.
    pub fn of_extension(user: &UserFolder, id: &str) -> Self {
        Self {
            source: SourceMark::of(&user.logs(), &extension_source(id)),
            emergency: None,
            proxy: None,
            game_error_log_len: 0,
            game_error_log_head: Vec::new(),
        }
    }

    /// The lines of the framework's core and emergency logs since the mark that
    /// tell of a panic, a fatal error, or a `crash:` record.
    #[cfg(test)]
    pub fn troubles(&self, user: &UserFolder) -> Vec<String> {
        let empty = SourceMark::default();
        eu4_harmony_logging::troubles_since(&user.logs(), &self.source, self.emergency.as_ref().unwrap_or(&empty))
    }

    /// Full global health audit across `core`, `core-emergency`, `proxy` and
    /// EU4's `logs/error.log`, filtering only [`GLOBAL_LOG_ALLOWLIST`] and the
    /// scenario's `expected_framework_patterns`.
    pub fn audit(&self, user: &UserFolder, expected_framework_patterns: &[&str], loaded_mods: &[String]) -> HealthAudit {
        let dir = user.logs();
        let empty = SourceMark::default();
        let raw_framework = self
            .source
            .lines_since(&dir, CORE)
            .into_iter()
            .chain(self.emergency.as_ref().unwrap_or(&empty).lines_since(&dir, CORE_EMERGENCY))
            .chain(self.proxy.as_ref().unwrap_or(&empty).lines_since(&dir, PROXY));

        let mut framework_issues = Vec::new();
        for line in raw_framework {
            if is_header(&line) || !is_framework_issue(&line) {
                continue;
            }
            if GLOBAL_LOG_ALLOWLIST.iter().any(|pat| line.contains(pat)) || expected_framework_patterns.iter().any(|pat| line.contains(pat)) {
                continue;
            }
            if !framework_issues.contains(&line) {
                framework_issues.push(line);
            }
        }

        let game_error_issues =
            audit_game_error_log(&user.path().join("logs").join("error.log"), self.game_error_log_len, &self.game_error_log_head, loaded_mods);
        HealthAudit { framework_issues, game_error_issues }
    }

    /// Messages written by extension `id` in `user` since the mark, without
    /// timestamps or headers.
    pub fn extension_messages(&self, user: &UserFolder, id: &str) -> Vec<String> {
        self.source.messages_since(&user.logs(), &extension_source(id))
    }

    /// Messages from `source` in `path`'s folder since the mark.
    pub fn messages(&self, path: &Path, source: &str) -> Vec<String> {
        match path.parent() {
            Some(dir) => self.mark_for(source).messages_since(dir, source),
            None => Vec::new(),
        }
    }

    /// Raw lines added to `path`'s journal stem since the mark.
    pub fn since(&self, path: &Path) -> Vec<String> {
        let Some(dir) = path.parent() else { return Vec::new() };
        let stem = match path.file_name().and_then(|n| n.to_str()).map(eu4_harmony_logging::classify_file) {
            Some(Artifact::Segment { stem, .. }) => stem,
            _ => CORE,
        };
        self.mark_for(stem).lines_since(dir, stem)
    }

    fn mark_for(&self, stem: &str) -> &SourceMark {
        match stem {
            PROXY => self.proxy.as_ref().unwrap_or(&self.source),
            CORE_EMERGENCY => self.emergency.as_ref().unwrap_or(&self.source),
            _ => &self.source,
        }
    }
}

/// Whether `line` indicates a framework panic, crash, fatal error, `Kind::Error`,
/// or silent degradation.
pub fn is_framework_issue(line: &str) -> bool {
    if is_trouble_line(line) {
        return true;
    }
    let message = split_record(line).map_or(line.trim(), |(_, msg)| msg);
    if matches!(kind(message), Kind::Error | Kind::Critical) {
        return true;
    }
    let lower = message.to_ascii_lowercase();
    DEGRADATION_MARKERS.iter().any(|m| lower.contains(m))
}

/// Inspects lines added to EU4's `logs/error.log` since `offset` (or the whole
/// file if recreated/truncated across a restart) and returns entries
/// implicating Harmony, bundled default fonts, or any loaded test mod.
pub fn audit_game_error_log(path: &Path, offset: usize, head: &[u8], loaded_mods: &[String]) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else { return Vec::new() };
    let slice = if bytes.len() >= offset && bytes.starts_with(head) { &bytes[offset..] } else { &bytes[..] };
    let text = String::from_utf8_lossy(slice);
    let mod_needles: Vec<String> = loaded_mods.iter().map(|m| m.to_ascii_lowercase()).collect();
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let framework_related = lower.contains("eu4harmony")
            || lower.contains("eu4-harmony")
            || lower.contains("eu4_harmony")
            || lower.contains("simp_chinese_default_")
            || lower.contains("japanese_default_")
            || lower.contains("korean_default_")
            || mod_needles.iter().any(|m| !m.is_empty() && lower.contains(m));
        if framework_related && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_logging::{Journal, Kind};
    use std::path::PathBuf;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("eu4-harmony-logs-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("eu4-harmony\\logs")).unwrap();
            std::fs::create_dir_all(dir.join("logs")).unwrap();
            Self(dir)
        }

        fn log(&self, name: &str, text: &str) {
            std::fs::write(self.0.join("eu4-harmony\\logs").join(name), text).unwrap();
        }

        fn game_error_log(&self, text: &str) {
            std::fs::write(self.0.join("logs").join("error.log"), text).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_lines_since_a_mark_are_found_in_the_same_start_s_log() {
        let s = Scratch::new("same");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "10:00 start\n10:01 panic on thread main (1): before\n");
        let mark = Mark::of(&user);
        s.log("core.log", "10:00 start\n10:01 panic on thread main (1): before\n10:02 a line\n10:03 fatal error, ending the game: boom\n");
        assert_eq!(mark.since(&user.core_log()), ["10:02 a line", "10:03 fatal error, ending the game: boom"]);
        assert_eq!(mark.troubles(&user), ["10:03 fatal error, ending the game: boom"]);
    }

    #[test]
    fn a_start_since_the_mark_keeps_the_earlier_log_s_lines_after_it_and_all_its_own() {
        let s = Scratch::new("restart");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "10:00 start\n10:01 old\n");
        let mark = Mark::of(&user);
        s.log("core.prev.log", "10:00 start\n10:01 old\n10:02 new in the first\n");
        s.log("core.log", "11:00 start again\n11:01 panic on thread main (1): a panic\n");
        assert_eq!(mark.since(&user.core_log()), ["10:02 new in the first", "11:00 start again", "11:01 panic on thread main (1): a panic"]);
        assert_eq!(mark.troubles(&user).len(), 1);
    }

    #[test]
    fn a_new_emergency_panic_or_crash_is_found_but_an_old_one_is_not_reported_again() {
        let s = Scratch::new("emergency");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "start\n");
        s.log("core-emergency.log", "emergency start\nold panic on thread (1): before\n");
        let mark = Mark::of(&user);
        s.log("core-emergency.log", "emergency start\nold panic on thread (1): before\nnew panic on thread (2): after\n2026 run=1 pid=1 tid=1 up_ms=1 source=core-emergency crash: 0xc0000005\n");
        assert_eq!(mark.troubles(&user), ["new panic on thread (2): after", "2026 run=1 pid=1 tid=1 up_ms=1 source=core-emergency crash: 0xc0000005"]);
    }

    #[test]
    fn a_size_rollover_follows_the_mark_through_multiple_older_segments() {
        let s = Scratch::new("segments");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "segment one\nold\n");
        let mark = Mark::of(&user);
        s.log("core.2.log", "segment one\nold\nnew before rotation\n");
        s.log("core.prev.log", "segment two\nnext\n");
        s.log("core.log", "segment three\nlast\n");
        assert_eq!(mark.since(&user.core_log()), ["new before rotation", "segment two", "next", "segment three", "last"]);
    }

    #[test]
    fn an_evicted_mark_still_checks_all_retained_segments_for_failures() {
        let s = Scratch::new("evicted-mark");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "evicted segment\n");
        let mark = Mark::of(&user);
        s.log("core.3.log", "oldest retained\n1 panic on thread main (1): retained\n");
        s.log("core.2.log", "next retained\n2 fatal error, ending the game: retained\n");
        s.log("core.prev.log", "previous retained\n");
        s.log("core.log", "current retained\n");
        assert_eq!(mark.troubles(&user), ["1 panic on thread main (1): retained", "2 fatal error, ending the game: retained"]);
        assert_eq!(mark.since(&user.core_log()).last().unwrap(), "current retained");
    }

    #[test]
    fn real_extension_journals_round_trip_across_rotation_and_ignore_other_sources() {
        let s = Scratch::new("messages");
        let user = UserFolder::new(&s.0);
        let dir = user.logs();
        {
            let mut first = Journal::open(&dir, &extension_source("qa-windows")).unwrap();
            first.write(Kind::Event, "before").unwrap();
        }
        let mark = Mark::of_extension(&user, "qa-windows");
        {
            let mut second = Journal::open(&dir, &extension_source("qa-windows")).unwrap();
            second.write(Kind::Event, "qa-windows completed 1").unwrap();
            let mut other = Journal::open(&dir, &extension_source("qa-windows-extra")).unwrap();
            other.write(Kind::Event, "wrong source").unwrap();
        }
        {
            let mut third = Journal::open(&dir, &extension_source("qa-windows")).unwrap();
            third.write(Kind::Event, "qa-windows completed 2").unwrap();
        }
        assert_eq!(mark.extension_messages(&user, "qa-windows"), ["qa-windows completed 1", "qa-windows completed 2"]);
    }

    #[test]
    fn a_log_that_was_not_there_counts_from_its_start() {
        let s = Scratch::new("none");
        let user = UserFolder::new(&s.0);
        let mark = Mark::of(&user);
        s.log("core.log", "10:00 start\n");
        assert_eq!(mark.since(&user.core_log()), ["10:00 start"]);
        assert!(mark.troubles(&user).is_empty());
    }

    #[test]
    fn global_audit_catches_errors_degradations_proxy_errors_and_game_error_log_delta() {
        let s = Scratch::new("audit");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "2026 run=1 pid=1 tid=1 up_ms=1 source=core startup ok\n");
        s.log("proxy.log", "2026 run=1 pid=1 tid=1 up_ms=1 source=proxy loaded core\n");
        s.game_error_log("[graphics.cpp:1]: old eu4harmony line before mark\n");
        let mark = Mark::of(&user);

        s.log(
            "core.log",
            "2026 run=1 pid=1 tid=1 up_ms=1 source=core startup ok\n\
             2026 run=1 pid=1 tid=1 up_ms=2 source=core normal note\n\
             2026 run=1 pid=1 tid=1 up_ms=3 source=core cannot load bundled font\n\
             2026 run=1 pid=1 tid=1 up_ms=4 source=core fill: the page of font \"vic_18\" keeps its size: OOM\n\
             2026 run=1 pid=1 tid=1 up_ms=5 source=core crash: 0xc0000005\n",
        );
        s.log(
            "proxy.log",
            "2026 run=1 pid=1 tid=1 up_ms=1 source=proxy loaded core\n\
             2026 run=1 pid=1 tid=1 up_ms=6 source=proxy failed to copy version.dll\n",
        );
        s.game_error_log(
            "[graphics.cpp:1]: old eu4harmony line before mark\n\
             [vanilla.cpp:2]: unrelated vanilla warning\n\
             [gui.cpp:3]: Could not open file: interface/eu4harmony_windows.gui\n\
             [mod.cpp:4]: Broken sprite in qa-complex-mod\n",
        );

        let audit = mark.audit(&user, &["crash:"], &["qa-complex-mod".into()]);
        assert_eq!(audit.framework_issues.len(), 3, "{:?}", audit.framework_issues);
        assert!(audit.framework_issues.iter().any(|l| l.contains("cannot load bundled font")));
        assert!(audit.framework_issues.iter().any(|l| l.contains("keeps its size:")));
        assert!(audit.framework_issues.iter().any(|l| l.contains("failed to copy version.dll")));
        assert_eq!(audit.game_error_issues.len(), 2, "{:?}", audit.game_error_issues);
        assert!(audit.game_error_issues[0].contains("eu4harmony_windows.gui"));
        assert!(audit.game_error_issues[1].contains("qa-complex-mod"));

        // Truncated/recreated error.log is scanned from start.
        s.game_error_log("[font.cpp:9]: failed simp_chinese_default_body.ttf\n");
        let after_restart = mark.audit(&user, &["crash:"], &[]);
        assert_eq!(after_restart.game_error_issues.len(), 1);
        assert!(after_restart.game_error_issues[0].contains("simp_chinese_default_body.ttf"));
    }

    #[test]
    fn proxy_and_emergency_since_use_their_own_source_marks() {
        let s = Scratch::new("proxy-mark");
        let user = UserFolder::new(&s.0);
        s.log("core.log", "2026 run=1 pid=1 tid=1 up_ms=1 source=core startup ok\n");
        s.log("proxy.log", "2026 run=1 pid=1 tid=1 up_ms=1 source=proxy failed to load old.dll\n");
        s.log("core-emergency.log", "2026 run=1 pid=1 tid=1 up_ms=1 source=core-emergency old panic\n");
        let mark = Mark::of(&user);

        assert!(mark.since(&user.logs().join("proxy.log")).is_empty());
        assert!(mark.since(&user.logs().join("core-emergency.log")).is_empty());

        s.log(
            "proxy.log",
            "2026 run=1 pid=1 tid=1 up_ms=1 source=proxy failed to load old.dll\n\
             2026 run=2 pid=2 tid=2 up_ms=2 source=proxy failed to load corrupt_eu4_harmony_core.dll\n",
        );
        let new_proxy = mark.since(&user.logs().join("proxy.log"));
        assert_eq!(new_proxy.len(), 1, "{new_proxy:?}");
        assert!(new_proxy[0].contains("corrupt_eu4_harmony_core.dll"));
        assert!(!new_proxy[0].contains("old.dll"));
    }
}
