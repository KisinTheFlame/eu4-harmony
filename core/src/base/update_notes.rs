//! Player-facing release notes (`core/release_notes.json`) and persistent
//! once-per-update modal state (`eu4-harmony/state.txt` in the user folder).
//!
//! Releases after `1.0.1` ship localized highlights in `core/release_notes.json`
//! matching `Cargo.toml`'s version. Builds without notes for the current version
//! (including `1.0.1`) hide the modal and the About-page entry while still
//! recording the seen version so the next release detects the upgrade cleanly.
//!
//! Fresh installations record the current version without interrupting the
//! player. Upgrading from an earlier Harmony version (including pre-state
//! installs that already have `eu4-harmony/settings.txt`) queues a one-time
//! modal for the main menu, unless the player disabled automatic update notes.
//! The seen version is persisted only when the modal actually appears on the
//! main menu so an interrupted startup or proxy auto-restart never swallows it.
use eu4_harmony_loc::Language;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, OnceLock};

/// The last version released without in-game update notes (`1.0.1`); every
/// subsequent version must provide localized notes in `core/release_notes.json`.
#[cfg(test)]
pub const BASELINE_WITHOUT_NOTES: (u64, u64, u64) = (1, 0, 1);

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

/// Compiled-in release notes from `core/release_notes.json`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReleaseNotes {
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub languages: BTreeMap<String, LocalizedNotes>,
}

impl ReleaseNotes {
    /// Localized notes for `language`, falling back to English, when this file
    /// carries non-empty notes for `current_version`.
    pub fn for_version(&self, current_version: &str, language: Language) -> Option<&LocalizedNotes> {
        if self.version.as_deref() != Some(current_version) {
            return None;
        }
        let localized = self.languages.get(language.id()).or_else(|| self.languages.get(Language::English.id()))?;
        (!localized.summary.trim().is_empty() && !localized.highlights.is_empty()).then_some(localized)
    }

    /// Whether this file carries valid notes for `current_version`.
    pub fn has_for_version(&self, current_version: &str) -> bool {
        self.for_version(current_version, Language::English).is_some()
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

/// Localized notes for the running build in `language`, falling back to English,
/// or `None` when this build ships no release notes (such as `1.0.1`).
pub fn notes_for(language: Language) -> Option<&'static LocalizedNotes> {
    notes().for_version(env!("CARGO_PKG_VERSION"), language)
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

fn write_state(path: &Path, state: &State) -> crate::base::Result<()> {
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
    let had_prior_install = had_prior_install && !crate::base::unattended();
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
pub fn set_auto_show(enabled: bool) -> crate::base::Result<()> {
    let mut s = store().ok_or("update notes state not loaded")?;
    if s.state.auto_show == enabled {
        return Ok(());
    }
    s.state.auto_show = enabled;
    write_state(&s.path, &s.state)
}

/// Consumes a pending automatic update-notes popup when the main menu is ready,
/// persisting the current version as seen so it only appears once per update.
pub fn take_pending_auto_show() -> bool {
    let Some(mut s) = store() else { return false };
    if !s.pending_auto_show {
        return false;
    }
    s.pending_auto_show = false;
    s.state.last_seen_version = Some(s.current_version.clone());
    if let Err(e) = write_state(&s.path, &s.state) {
        log!("update notes: could not record seen version: {e}");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn validate_notes_for(all: &ReleaseNotes, version: &str) {
        assert_eq!(all.version.as_deref(), Some(version), "core/release_notes.json version must match Cargo.toml ({version})");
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
        let actual_langs: BTreeSet<&str> = all.languages.keys().map(String::as_str).collect();
        assert_eq!(actual_langs, expected_langs, "release notes languages must match the 8 framework UI languages");

        for (lang_id, localized) in &all.languages {
            assert!(!localized.summary.trim().is_empty(), "{lang_id} summary is empty");
            assert!(!localized.highlights.is_empty(), "{lang_id} has no highlights");
            for (idx, item) in localized.highlights.iter().enumerate() {
                assert!(!item.title.trim().is_empty(), "{lang_id} highlight {idx} title is empty");
                assert!(!item.detail.trim().is_empty(), "{lang_id} highlight {idx} detail is empty");
            }
            if matches!(lang_id.as_str(), "simp_chinese" | "trad_chinese") {
                for text in std::iter::once(localized.summary.as_str()).chain(localized.highlights.iter().flat_map(|h| [h.title.as_str(), h.detail.as_str()])) {
                    assert!(
                        !text.chars().any(|c| matches!(c, '"' | '\'' | '“' | '”' | '‘' | '’')),
                        "{lang_id} uses quotes instead of corner brackets 「」/『』: {text}"
                    );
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
            assert_eq!(notes_for(Language::Russian), notes_for(Language::English));
        } else {
            assert_eq!(all.version, None, "versions up to 1.0.1 intentionally ship without in-game update notes");
            assert!(all.languages.is_empty());
            assert!(!has_current_notes());
            assert_eq!(notes_for(Language::English), None);
        }
    }

    #[test]
    fn release_notes_lookup_matches_version_and_falls_back_to_english() {
        let sample: ReleaseNotes = serde_json::from_str(
            r#"{
                "version": "1.1.0",
                "languages": {
                    "english": {
                        "summary": "Faster saves and smoother camera.",
                        "highlights": [{ "title": "Faster saves", "detail": "Saves finish quicker." }]
                    },
                    "simp_chinese": {
                        "summary": "更快的存档与更顺滑的镜头。",
                        "highlights": [{ "title": "存档更快", "detail": "存档保存耗时显著降低。" }]
                    }
                }
            }"#,
        )
        .unwrap();
        assert!(sample.has_for_version("1.1.0"));
        assert!(!sample.has_for_version("1.0.0"));
        assert_eq!(sample.for_version("1.0.0", Language::English), None);
        assert_eq!(sample.for_version("1.1.0", Language::SimpChinese).unwrap().summary, "更快的存档与更顺滑的镜头。");
        assert_eq!(sample.for_version("1.1.0", Language::Russian), sample.for_version("1.1.0", Language::English));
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
