//! Player-facing release notes (`core/release_notes.json`) and persistent
//! once-per-update modal state (`eu4-harmony/state.txt` in the user folder).
//!
//! Releases after `1.0.1` ship localized highlights in `core/release_notes.json`
//! as a newest-first `releases` list whose first entry matches `Cargo.toml`'s
//! version. Builds without notes for the current version (including `1.0.1`)
//! hide the modal and the About-page entry while still recording the seen
//! version so the next release detects the upgrade cleanly.
//!
//! Fresh installations record the current version without interrupting the
//! player. Upgrading from an earlier Harmony version (including pre-state
//! installs that already have `eu4-harmony/settings.txt`) queues a one-time
//! modal for the main menu showing every release newer than `last_seen_version`
//! (capped at [`MAX_RECENT_RELEASES`]), unless the player disabled automatic
//! update notes. Opening the modal manually from Settings → About displays all
//! recent bundled releases up to the running version. The seen version is
//! persisted only when the modal actually appears on the main menu so an
//! interrupted startup or proxy auto-restart never swallows it.
use eu4_harmony_loc::Language;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock};

/// The last version released without in-game update notes (`1.0.1`); every
/// subsequent version must provide localized notes in `core/release_notes.json`.
#[cfg(test)]
pub const BASELINE_WITHOUT_NOTES: (u64, u64, u64) = (1, 0, 1);

/// Maximum number of recent releases shown together in the update notes modal.
pub const MAX_RECENT_RELEASES: usize = 5;

/// One player-facing highlight entry inside the update notes modal.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Highlight {
    pub title: String,
    pub detail: String,
}

/// One language's localized release notes for a version.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LocalizedNotes {
    pub summary: String,
    pub highlights: Vec<Highlight>,
}

/// One version's localized release notes inside `core/release_notes.json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReleaseEntry {
    pub version: String,
    #[serde(default)]
    pub languages: BTreeMap<String, LocalizedNotes>,
}

/// Compiled-in recent release notes from `core/release_notes.json` (newest first).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ReleaseNotes {
    #[serde(default)]
    pub releases: Vec<ReleaseEntry>,
}

/// One localized release ready to render in the update notes modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionNotes {
    pub version: String,
    pub notes: LocalizedNotes,
}

/// Pending automatic update-notes display captured when upgrading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingUpdateNotes {
    /// Last version the player had already seen (`None` for pre-state installs).
    pub previous_seen: Option<String>,
}

impl ReleaseEntry {
    fn localized(&self, language: Language) -> Option<&LocalizedNotes> {
        let localized = self.languages.get(language.id()).or_else(|| self.languages.get(Language::English.id()))?;
        (!localized.summary.trim().is_empty() && !localized.highlights.is_empty()).then_some(localized)
    }
}

impl ReleaseNotes {
    /// Whether this file's newest entry carries valid notes for `current_version`.
    pub fn has_for_version(&self, current_version: &str) -> bool {
        self.releases.first().is_some_and(|entry| entry.version == current_version && entry.localized(Language::English).is_some())
    }

    /// Recent localized releases for `current_version` in `language` (falling
    /// back to English per entry), newest first, capped at [`MAX_RECENT_RELEASES`].
    ///
    /// When `since` is `Some(previous_seen)`, only releases strictly newer than
    /// `previous_seen` (and at most `current_version`) are returned so players
    /// upgrading across multiple releases see everything they missed without
    /// repeating versions they already saw. When `since` is `None`, all recent
    /// releases up to `current_version` are returned.
    pub fn recent_for(&self, current_version: &str, language: Language, since: Option<&str>) -> Vec<VersionNotes> {
        if !self.has_for_version(current_version) {
            return Vec::new();
        }
        let Some(current) = parse_version(current_version) else {
            return Vec::new();
        };
        let since_ver = since.and_then(parse_version);
        let mut out = Vec::new();
        for entry in &self.releases {
            let Some(ver) = parse_version(&entry.version) else { continue };
            if ver > current {
                continue;
            }
            if let Some(prev) = since_ver {
                if ver <= prev {
                    continue;
                }
            }
            if let Some(notes) = entry.localized(language) {
                out.push(VersionNotes { version: entry.version.clone(), notes: notes.clone() });
                if out.len() >= MAX_RECENT_RELEASES {
                    break;
                }
            }
        }
        out
    }
}

static NOTES: LazyLock<ReleaseNotes> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../release_notes.json")).expect("core/release_notes.json parses"));

/// Compiled-in release notes file for this build.
pub fn notes() -> &'static ReleaseNotes {
    &NOTES
}

/// Whether this build has release notes matching its own package version.
pub fn has_current_notes() -> bool {
    notes().has_for_version(env!("CARGO_PKG_VERSION"))
}

/// Recent localized releases for the running build in `language`, optionally
/// filtered to versions strictly newer than `since`.
pub fn notes_for(language: Language, since: Option<&str>) -> Vec<VersionNotes> {
    notes().recent_for(env!("CARGO_PKG_VERSION"), language, since)
}

/// Parses a canonical three-part `X.Y.Z` version number for upgrade comparisons.
pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let mut parts = text.trim().split('.');
    let parse_part = |part: &str| {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) || (part.len() > 1 && part.starts_with('0')) {
            return None;
        }
        part.parse::<u64>().ok()
    };
    let major = parse_part(parts.next()?)?;
    let minor = parse_part(parts.next()?)?;
    let patch = parse_part(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Whether `version` is after [`BASELINE_WITHOUT_NOTES`] and therefore must ship
/// player-facing release notes in `core/release_notes.json`.
#[cfg(test)]
pub fn requires_notes(version: &str) -> bool {
    parse_version(version).is_some_and(|v| v > BASELINE_WITHOUT_NOTES)
}

/// Persistent update-notes state stored in `<user_dir>/eu4-harmony/state.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub last_seen_version: Option<String>,
    pub auto_show: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { last_seen_version: None, auto_show: true }
    }
}

impl State {
    pub fn parse(text: &str) -> Self {
        let mut state = Self::default();
        for (key, value) in eu4_harmony_manifest::line_entries(text) {
            match key {
                "last_seen_version" if parse_version(value).is_some() => {
                    state.last_seen_version = Some(value.to_string());
                }
                "auto_show_update_notes" => match value {
                    "yes" => state.auto_show = true,
                    "no" => state.auto_show = false,
                    _ => {}
                },
                _ => {}
            }
        }
        state
    }

    pub fn render(&self) -> String {
        let mut out = String::new();
        if let Some(version) = &self.last_seen_version {
            out.push_str(&format!("last_seen_version=\"{version}\"\n"));
        }
        out.push_str(&format!("auto_show_update_notes={}\n", if self.auto_show { "yes" } else { "no" }));
        out
    }
}

/// Decision computed at startup for the running build's version.
#[derive(Clone, Debug, PartialEq, Eq)]
struct StartupDecision {
    state: State,
    pending_auto_show: bool,
    write_now: bool,
}

fn decide_startup(stored: Option<State>, had_prior_install: bool, current_version: &str, has_notes: bool) -> StartupDecision {
    let Some(current) = parse_version(current_version) else {
        return StartupDecision { state: stored.unwrap_or_default(), pending_auto_show: false, write_now: false };
    };
    match stored {
        None => {
            let show = has_notes && had_prior_install;
            let state = State { last_seen_version: (!show).then(|| current_version.to_string()), auto_show: true };
            StartupDecision { state, pending_auto_show: show, write_now: !show }
        }
        Some(mut state) => {
            let upgraded = match state.last_seen_version.as_deref().and_then(parse_version) {
                Some(previous) => current > previous,
                None => had_prior_install,
            };
            if upgraded {
                if has_notes && state.auto_show {
                    StartupDecision { state, pending_auto_show: true, write_now: false }
                } else {
                    state.last_seen_version = Some(current_version.to_string());
                    StartupDecision { state, pending_auto_show: false, write_now: true }
                }
            } else if state.last_seen_version.is_none() {
                state.last_seen_version = Some(current_version.to_string());
                StartupDecision { state, pending_auto_show: false, write_now: true }
            } else {
                StartupDecision { state, pending_auto_show: false, write_now: false }
            }
        }
    }
}

struct Store {
    path: PathBuf,
    current_version: String,
    state: State,
    pending_auto_show: bool,
}

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();

fn store() -> Option<std::sync::MutexGuard<'static, Store>> {
    STORE.get().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()))
}

fn path(user_dir: &Path) -> PathBuf {
    user_dir.join("eu4-harmony").join("state.txt")
}

fn read_state(path: &Path) -> Option<State> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(State::parse(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            log!("update notes: cannot read {}: {e}", path.display());
            None
        }
    }
}

fn write_state(path: &Path, state: &State) -> eu4_harmony_core_base::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let new = path.with_extension("txt.new");
    let written = std::fs::write(&new, state.render()).map_err(|e| format!("{}: {e}", new.display()));
    let replaced = written.and_then(|()| std::fs::rename(&new, path).map_err(|e| format!("{}: {e}", path.display())));
    if replaced.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    replaced
}

/// Initializes update-notes tracking at startup. `had_prior_install` must be
/// checked before `settings::load` creates `eu4-harmony/settings.txt`.
pub fn load(user_dir: &Path, had_prior_install: bool) {
    let file = path(user_dir);
    let stored = read_state(&file);
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    // Unattended test games pre-create `eu4-harmony/settings.txt` before launch,
    // so only treat an explicit `state.txt` with an older version as an upgrade.
    let had_prior_install = had_prior_install && !eu4_harmony_core_base::unattended();
    let decision = decide_startup(stored, had_prior_install, &current_version, has_current_notes());
    if decision.write_now {
        if let Err(e) = write_state(&file, &decision.state) {
            log!("update notes: could not save {}: {e}", file.display());
        }
    }
    if decision.pending_auto_show {
        log!("update notes: queued automatic display for v{current_version}");
    }
    let _ = STORE.set(Mutex::new(Store { path: file, current_version, state: decision.state, pending_auto_show: decision.pending_auto_show }));
}

/// Whether the player enabled automatic display of update notes after updates.
pub fn auto_show() -> bool {
    store().is_none_or(|s| s.state.auto_show)
}

/// Updates and persists whether update notes appear automatically after updates.
pub fn set_auto_show(enabled: bool) -> eu4_harmony_core_base::Result<()> {
    let mut s = store().ok_or("update notes state not loaded")?;
    if s.state.auto_show == enabled {
        return Ok(());
    }
    s.state.auto_show = enabled;
    write_state(&s.path, &s.state)
}

/// Consumes a pending automatic update-notes popup when the main menu is ready,
/// returning the previous seen version and persisting the current version as
/// seen so it only appears once per update.
pub fn take_pending_auto_show() -> Option<PendingUpdateNotes> {
    let mut s = store()?;
    if !s.pending_auto_show {
        return None;
    }
    let previous_seen = s.state.last_seen_version.clone();
    s.pending_auto_show = false;
    s.state.last_seen_version = Some(s.current_version.clone());
    if let Err(e) = write_state(&s.path, &s.state) {
        log!("update notes: could not record seen version: {e}");
    }
    Some(PendingUpdateNotes { previous_seen })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn validate_notes_for(all: &ReleaseNotes, version: &str) {
        let first = all.releases.first().expect("core/release_notes.json must contain at least one release");
        assert_eq!(first.version, version, "core/release_notes.json newest release must match Cargo.toml ({version})");
        let expected_langs: BTreeSet<&str> = [
            Language::English,
            Language::French,
            Language::German,
            Language::Spanish,
            Language::SimpChinese,
            Language::TradChinese,
            Language::Japanese,
            Language::Korean,
        ]
        .into_iter()
        .map(Language::id)
        .collect();

        let mut previous: Option<(u64, u64, u64)> = None;
        for entry in &all.releases {
            let parsed = parse_version(&entry.version).unwrap_or_else(|| panic!("invalid release_notes version {:?}", entry.version));
            if let Some(prev) = previous {
                assert!(prev > parsed, "core/release_notes.json releases must be strictly descending (found {} after {:?})", entry.version, prev);
            }
            previous = Some(parsed);

            let actual_langs: BTreeSet<&str> = entry.languages.keys().map(String::as_str).collect();
            assert_eq!(actual_langs, expected_langs, "release notes languages for {} must match the 8 framework UI languages", entry.version);

            for (lang_id, localized) in &entry.languages {
                assert!(!localized.summary.trim().is_empty(), "{} {lang_id} summary is empty", entry.version);
                assert!(!localized.highlights.is_empty(), "{} {lang_id} has no highlights", entry.version);
                for (idx, item) in localized.highlights.iter().enumerate() {
                    assert!(!item.title.trim().is_empty(), "{} {lang_id} highlight {idx} title is empty", entry.version);
                    assert!(!item.detail.trim().is_empty(), "{} {lang_id} highlight {idx} detail is empty", entry.version);
                }
                if matches!(lang_id.as_str(), "simp_chinese" | "trad_chinese") {
                    for text in
                        std::iter::once(localized.summary.as_str()).chain(localized.highlights.iter().flat_map(|h| [h.title.as_str(), h.detail.as_str()]))
                    {
                        assert!(
                            !text.chars().any(|c| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’')),
                            "{} {lang_id} uses quotes instead of corner brackets 「」/『』: {text}",
                            entry.version
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn bundled_release_notes_follow_version_policy() {
        let current = env!("CARGO_PKG_VERSION");
        let all = notes();
        if requires_notes(current) {
            validate_notes_for(all, current);
            assert!(has_current_notes());
            assert_eq!(notes_for(Language::Russian, None), notes_for(Language::English, None));
        } else {
            assert!(all.releases.is_empty(), "versions up to 1.0.1 intentionally ship without in-game update notes");
            assert!(!has_current_notes());
            assert!(notes_for(Language::English, None).is_empty());
        }
    }

    #[test]
    fn multi_version_lookup_filters_since_seen_and_caps_recent_releases() {
        let sample: ReleaseNotes = serde_json::from_str(
            r#"{
                "releases": [
                    {
                        "version": "1.1.1",
                        "languages": {
                            "english": {
                                "summary": "Deadband optical font baseline.",
                                "highlights": [{ "title": "Font baseline", "detail": "Well-proportioned fonts stay untouched." }]
                            },
                            "simp_chinese": {
                                "summary": "优化系统字体 100% 基准死区。",
                                "highlights": [{ "title": "字体基准", "detail": "比例合适的字体保持原样。" }]
                            }
                        }
                    },
                    {
                        "version": "1.1.0",
                        "languages": {
                            "english": {
                                "summary": "Font sliders and CJK surname support.",
                                "highlights": [{ "title": "Font sliders", "detail": "Adjust per-role sizes." }]
                            },
                            "simp_chinese": {
                                "summary": "字号滑块与传统中文 Mod 姓氏支持。",
                                "highlights": [{ "title": "字号滑块", "detail": "按角色调节字号。" }]
                            }
                        }
                    }
                ]
            }"#,
        )
        .unwrap();

        assert!(sample.has_for_version("1.1.1"));
        assert!(!sample.has_for_version("1.1.0"));
        assert!(sample.recent_for("1.1.0", Language::English, None).is_empty());

        // Upgrading from 1.0.1 -> 1.1.1 shows both 1.1.1 and 1.1.0 in newest-first order.
        let jumped = sample.recent_for("1.1.1", Language::SimpChinese, Some("1.0.1"));
        let jumped_versions: Vec<&str> = jumped.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(jumped_versions, vec!["1.1.1", "1.1.0"]);
        assert_eq!(jumped[0].notes.summary, "优化系统字体 100% 基准死区。");
        assert_eq!(jumped[1].notes.summary, "字号滑块与传统中文 Mod 姓氏支持。");

        // Upgrading from 1.1.0 -> 1.1.1 shows only 1.1.1.
        let single = sample.recent_for("1.1.1", Language::English, Some("1.1.0"));
        let single_versions: Vec<&str> = single.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(single_versions, vec!["1.1.1"]);

        // Manual About open (since = None) shows all recent releases and falls back to English for unsupported UI languages.
        let manual = sample.recent_for("1.1.1", Language::Russian, None);
        assert_eq!(manual, sample.recent_for("1.1.1", Language::English, None));
        assert_eq!(manual.len(), 2);

        // Cap at MAX_RECENT_RELEASES.
        let many = ReleaseNotes {
            releases: (1..=8)
                .rev()
                .map(|patch| ReleaseEntry {
                    version: format!("1.1.{patch}"),
                    languages: BTreeMap::from([(
                        "english".to_string(),
                        LocalizedNotes {
                            summary: format!("Summary {patch}."),
                            highlights: vec![Highlight { title: format!("H{patch}"), detail: "Detail.".into() }],
                        },
                    )]),
                })
                .collect(),
        };
        let capped = many.recent_for("1.1.8", Language::English, None);
        assert_eq!(capped.len(), MAX_RECENT_RELEASES);
        assert_eq!(capped.first().unwrap().version, "1.1.8");
        assert_eq!(capped.last().unwrap().version, "1.1.4");
    }

    #[test]
    fn requires_notes_starts_after_1_0_1() {
        assert!(!requires_notes("0.5.0"));
        assert!(!requires_notes("1.0.0"));
        assert!(!requires_notes("1.0.1"));
        assert!(requires_notes("1.0.2"));
        assert!(requires_notes("1.1.0"));
        assert!(requires_notes("2.0.0"));
    }

    #[test]
    fn startup_decision_handles_fresh_upgrade_downgrade_no_notes_and_disabled_auto_show() {
        // 1.0.0 without notes: never pops up, silently records current version for future upgrades.
        let baseline_fresh = decide_startup(None, false, "1.0.0", false);
        assert!(!baseline_fresh.pending_auto_show && baseline_fresh.write_now);
        assert_eq!(baseline_fresh.state.last_seen_version.as_deref(), Some("1.0.0"));

        let baseline_legacy = decide_startup(None, true, "1.0.0", false);
        assert!(!baseline_legacy.pending_auto_show && baseline_legacy.write_now);
        assert_eq!(baseline_legacy.state.last_seen_version.as_deref(), Some("1.0.0"));

        // Fresh install of 1.1.0: do not pop up; persist current version immediately.
        let fresh = decide_startup(None, false, "1.1.0", true);
        assert!(!fresh.pending_auto_show);
        assert!(fresh.write_now);
        assert_eq!(fresh.state.last_seen_version.as_deref(), Some("1.1.0"));
        assert!(fresh.state.auto_show);

        // Existing pre-state user (e.g. original 1.0.0) upgrading to 1.1.0: queue popup, wait until shown.
        let legacy = decide_startup(None, true, "1.1.0", true);
        assert!(legacy.pending_auto_show);
        assert!(!legacy.write_now);
        assert_eq!(legacy.state.last_seen_version, None);

        // Normal version upgrade with auto_show=true: queue popup, wait until shown.
        let upgrade = decide_startup(Some(State { last_seen_version: Some("1.0.0".into()), auto_show: true }), true, "1.1.0", true);
        assert!(upgrade.pending_auto_show);
        assert!(!upgrade.write_now);
        assert_eq!(upgrade.state.last_seen_version.as_deref(), Some("1.0.0"));

        // Normal version upgrade with auto_show=false: skip popup, silently advance seen version.
        let muted = decide_startup(Some(State { last_seen_version: Some("1.0.0".into()), auto_show: false }), true, "1.1.0", true);
        assert!(!muted.pending_auto_show);
        assert!(muted.write_now);
        assert_eq!(muted.state.last_seen_version.as_deref(), Some("1.1.0"));
        assert!(!muted.state.auto_show);

        // Same version: no popup, no write.
        let same = decide_startup(Some(State { last_seen_version: Some("1.1.0".into()), auto_show: true }), true, "1.1.0", true);
        assert!(!same.pending_auto_show && !same.write_now);

        // Downgrade: no popup, preserve higher seen version.
        let downgrade = decide_startup(Some(State { last_seen_version: Some("1.2.0".into()), auto_show: true }), true, "1.1.0", true);
        assert!(!downgrade.pending_auto_show && !downgrade.write_now);
        assert_eq!(downgrade.state.last_seen_version.as_deref(), Some("1.2.0"));
    }

    #[test]
    fn state_round_trips_through_text_format() {
        let original = State { last_seen_version: Some("1.0.0".into()), auto_show: false };
        let rendered = original.render();
        assert_eq!(State::parse(&rendered), original);
        assert_eq!(State::parse("last_seen_version=\"bad\"\nauto_show_update_notes=yes\n"), State { last_seen_version: None, auto_show: true });
    }
}
