//! Anti-drift coverage registry tests.
//!
//! Ensures that whenever a framework setting, checkable speed-up, native
//! repair, or remote capability group is added to the repository, `cargo test`
//! fails until it is explicitly mapped to a `release` scenario (or an audited
//! exemption with a documented reason).
#[cfg(test)]
mod tests {
    use crate::scenario::{expanded, find};

    /// Scenarios planned for the `release` set in `docs/plans/release-qa.md`
    /// that are not yet wired into `SETS["release"]`. All planned scenarios
    /// are active.
    const PENDING_SCENARIOS: &[&str] = &[];

    #[derive(Clone, Copy)]
    enum Target {
        /// Covered by this scenario in the `release` set.
        Scenario(&'static str),
        /// Intentionally covered outside automated hidden `release` scenarios.
        Exempt(&'static str),
    }

    fn assert_valid_target(item: &str, target: Target, release: &[String]) {
        match target {
            Target::Scenario(name) => {
                let in_release = release.iter().any(|s| s == name);
                let pending = PENDING_SCENARIOS.contains(&name);
                assert!(in_release || pending, "{item} targets scenario {name:?}, which is neither in `release` ({release:?}) nor in PENDING_SCENARIOS");
                if in_release {
                    assert!(find(name).is_some(), "release scenario {name:?} is not registered in all()");
                }
            }
            Target::Exempt(reason) => {
                assert!(!reason.trim().is_empty(), "{item} exemption must state a reason");
            }
        }
    }

    /// Collects every persisted setting key from `eu4_harmony_core_base::settings::Settings`
    /// and `SETTINGS` with compile-time exhaustive destructuring so adding or
    /// removing a field on `Settings` fails to compile until mapped here.
    fn declared_settings() -> Vec<&'static str> {
        use eu4_harmony_core_base::settings::{Settings, SETTINGS};

        // Compile-time guard: adding/removing/renaming any field on `Settings`
        // fails compilation here and forces updating the list & REGISTRY below.
        let Settings {
            language: _,
            body_font: _,
            heading_font: _,
            map_font: _,
            console_font: _,
            body_size: _,
            heading_size: _,
            map_size: _,
            console_size: _,
            map_outline: _,
            return_without_restart: _,
            save_ironman_before_load: _,
            game_speed_1: _,
            game_speed_2: _,
            game_speed_3: _,
            game_speed_4: _,
            game_speed_5: _,
            achievements_outside_ironman: _,
            achievements_with_changed_checksum: _,
            frame_rate_limit: _,
            zoom_smoothing: _,
            zoom_step: _,
            zoom_in_center: _,
            zoom_out_center: _,
            music_loudness: _,
            music_leveling: _,
            remote_control: _,
        } = Settings::default();

        let mut keys = vec![
            "language",
            "body_font",
            "heading_font",
            "map_font",
            "console_font",
            "body_size",
            "heading_size",
            "map_size",
            "console_size",
            "map_outline",
            "return_without_restart",
            "save_ironman_before_load",
            "game_speed_1",
            "game_speed_2",
            "game_speed_3",
            "game_speed_4",
            "game_speed_5",
            "achievements_outside_ironman",
            "achievements_with_changed_checksum",
            "frame_rate_limit",
            "zoom_smoothing",
            "zoom_step",
            "zoom_in_center",
            "zoom_out_center",
            "music_loudness",
            "music_leveling",
            "remote_control",
        ];
        for s in &SETTINGS {
            if !keys.contains(&s.key) {
                keys.push(s.key);
            }
        }
        keys
    }

    /// Extracts every `mod <name>;` listed in `core/repairs/src/lib.rs` `REPAIRS`.
    fn declared_repairs() -> Vec<String> {
        let src = include_str!("../../../core/repairs/src/lib.rs");
        let start = src.find("const REPAIRS:").expect("REPAIRS table in core/repairs/src/lib.rs");
        let table = &src[start..];
        let end = table.find("];").expect("end of REPAIRS table");
        table[..end]
            .lines()
            .filter_map(|line| {
                let trimmed = line.trim();
                let name = trimmed.strip_suffix("::REPAIR,")?;
                Some(name.to_string())
            })
            .collect()
    }

    /// Extracts every checkable speed-up name from `core/src/app/speed_registry.rs`.
    fn declared_checkable_speedups() -> Vec<String> {
        let src = include_str!("../../../core/src/app/speed_registry.rs").replace("\r\n", "\n");
        let start = src.find("fn only_what_can_be_checked_is_and_the_game_s_path_comes_first").expect("checkable speed-up test in speed_registry.rs");
        let body = &src[start..];
        let arr_start = body.find("[\n").expect("checkable array start");
        let arr_end = body[arr_start..].find("]").expect("checkable array end");
        body[arr_start..arr_start + arr_end]
            .lines()
            .filter_map(|line| {
                let trimmed = line.trim();
                let inner = trimmed.strip_prefix('"')?.split('"').next()?;
                Some(inner.to_string())
            })
            .collect()
    }

    #[test]
    fn every_framework_setting_is_mapped_in_release_coverage() {
        const REGISTRY: &[(&str, Target)] = &[
            ("language", Target::Scenario("text")),
            ("body_font", Target::Scenario("text")),
            ("heading_font", Target::Scenario("text")),
            ("map_font", Target::Scenario("text")),
            ("console_font", Target::Scenario("text")),
            ("body_size", Target::Scenario("text")),
            ("heading_size", Target::Scenario("text")),
            ("map_size", Target::Scenario("text")),
            ("console_size", Target::Scenario("text")),
            ("map_outline", Target::Scenario("text")),
            ("return_without_restart", Target::Scenario("sessions")),
            ("save_ironman_before_load", Target::Scenario("sessions")),
            ("game_speed_1", Target::Scenario("features")),
            ("game_speed_2", Target::Scenario("features")),
            ("game_speed_3", Target::Scenario("features")),
            ("game_speed_4", Target::Scenario("features")),
            ("game_speed_5", Target::Scenario("features")),
            ("achievements_outside_ironman", Target::Scenario("achievements")),
            ("achievements_with_changed_checksum", Target::Scenario("achievements")),
            ("frame_rate_limit", Target::Scenario("features")),
            ("zoom_smoothing", Target::Scenario("features")),
            ("zoom_step", Target::Scenario("features")),
            ("zoom_in_center", Target::Scenario("features")),
            ("zoom_out_center", Target::Scenario("features")),
            ("music_loudness", Target::Scenario("features")),
            ("music_leveling", Target::Scenario("features")),
            ("remote_control", Target::Scenario("framework-ui")),
        ];
        let release = expanded(&["release".into()]);
        let declared = declared_settings();
        assert!(declared.len() >= 20, "failed to parse SETTINGS: {declared:?}");
        for key in &declared {
            let entry = REGISTRY.iter().find(|(k, _)| k == key);
            let Some((_, target)) = entry else {
                panic!("framework setting {key:?} is not mapped in coverage::REGISTRY; assign a release scenario or exemption");
            };
            assert_valid_target(key, *target, &release);
        }
        for (key, _) in REGISTRY {
            assert!(declared.iter().any(|d| d == key), "stale setting {key:?} in coverage::REGISTRY");
        }
    }

    #[test]
    fn every_native_repair_is_mapped_in_release_coverage() {
        const REGISTRY: &[(&str, Target)] = &[
            ("save_checksum", Target::Scenario("achievements")),
            ("canal_text", Target::Scenario("repairs")),
            ("masks", Target::Scenario("quarantine")),
            ("coalitions", Target::Scenario("quarantine")),
            (
                "threat_balance",
                Target::Exempt(
                    "zero-divisor branch requires a mod lowering NDefines.NAI.ACCEPTABLE_BALANCE_THREAT_WEIGHT below 1.0; both branches are unit-tested directly on the stub and the nonzero path runs in `long-1800`",
                ),
            ),
            (
                "ruler_personalities",
                Target::Exempt(
                    "null personality entry requires opening the Nation Designer with a random personality slot and hovering the lobby ruler tooltip; both null and non-null branches of the stub are unit-tested directly and the non-null path runs whenever ruler tooltips open",
                ),
            ),
            ("ai_draws", Target::Scenario("long-1800")),
            ("names", Target::Scenario("campaign")),
            ("supporters", Target::Scenario("repairs")),
            ("reformation_centers", Target::Scenario("repairs")),
            ("reset_leaks", Target::Scenario("quarantine")),
            ("modifiers", Target::Scenario("quarantine")),
            ("histories", Target::Scenario("quarantine")),
            ("history_lists", Target::Scenario("quarantine")),
            ("session_interface", Target::Scenario("quarantine")),
            ("interface_parts", Target::Scenario("quarantine")),
            ("panels", Target::Scenario("quarantine")),
            ("text_boxes", Target::Scenario("quarantine")),
            ("sprite_types", Target::Scenario("sessions")),
            ("trade_nodes", Target::Scenario("quarantine")),
            ("estates", Target::Scenario("quarantine")),
            ("list_entries", Target::Scenario("quarantine")),
            ("new_start", Target::Scenario("sessions")),
            ("pages", Target::Scenario("sessions")),
            ("timeline", Target::Scenario("repairs")),
        ];
        let release = expanded(&["release".into()]);
        let declared = declared_repairs();
        assert!(declared.len() >= 20, "failed to parse REPAIRS: {declared:?}");
        for repair in &declared {
            let entry = REGISTRY.iter().find(|(r, _)| r == &repair.as_str());
            let Some((_, target)) = entry else {
                panic!("native repair {repair:?} is not mapped in coverage::REGISTRY; assign a release scenario or exemption");
            };
            assert_valid_target(repair, *target, &release);
        }
        for (repair, _) in REGISTRY {
            assert!(declared.iter().any(|d| d == repair), "stale repair {repair:?} in coverage::REGISTRY");
        }
    }

    #[test]
    fn every_checkable_speedup_is_mapped_to_checked_in_release() {
        let release = expanded(&["release".into()]);
        assert!(release.iter().any(|s| s == "checked"), "`checked` must be in `release`");
        let declared = declared_checkable_speedups();
        assert_eq!(declared.len(), 20, "expected 20 checkable speed-ups, parsed {declared:?}");
        for name in &declared {
            assert!(!name.is_empty());
        }
    }

    #[test]
    fn every_remote_capability_group_is_mapped_in_release_coverage() {
        let release = expanded(&["release".into()]);
        let mut groups: Vec<&'static str> = eu4_harmony_remote::capabilities().into_iter().map(|c| c.group).collect();
        groups.sort_unstable();
        groups.dedup();
        assert!(groups.len() >= 40, "expected full capability catalogue, got {}", groups.len());
        for group in groups {
            let target = match group {
                "memory" => Target::Scenario("quarantine"),
                "performance" => Target::Exempt("dev-only benchmark window covered by standalone `perf` scenario set"),
                "framework_ui" => Target::Scenario("framework-ui"),
                "desktop" => Target::Exempt("showing the window on desktop is excluded from hidden unattended `release` runs"),
                "input" => Target::Scenario("features"),
                "menu" => Target::Scenario("sessions"),
                _ => Target::Scenario("sweep"),
            };
            assert_valid_target(group, target, &release);
        }
    }
}
