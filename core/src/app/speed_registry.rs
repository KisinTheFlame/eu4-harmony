//! Top-level registry of every speed-up in the core (assembled here so
//! `speed` and `render` stay independent DAG nodes).
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::{self, SpeedUp};

/// Every speed-up, in the order the report names them.
pub(crate) static ALL: [&SpeedUp; 62] = [
    &eu4_harmony_core_speed::pops::SPEED_UP,
    &eu4_harmony_core_render::drawing::SPEED_UP,
    &eu4_harmony_core_speed::loading::music::SPEED_UP,
    &eu4_harmony_core_speed::loading::lookups::SPEED_UP,
    &eu4_harmony_core_speed::loading::children::SPEED_UP,
    &eu4_harmony_core_speed::loading::province_shapes::SPEED_UP,
    &eu4_harmony_core_speed::loading::country_distances::SPEED_UP,
    &eu4_harmony_core_speed::loading::discovery_spread::SPEED_UP,
    &eu4_harmony_core_speed::loading::province_modifiers::SPEED_UP,
    &eu4_harmony_core_speed::loading::ui_textures::SPEED_UP,
    &eu4_harmony_core_speed::loading::flag_atlas::SPEED_UP,
    &eu4_harmony_core_speed::loading::token_lookup::SPEED_UP,
    &eu4_harmony_core_speed::loading::opens::SPEED_UP,
    &eu4_harmony_core_speed::loading::listed::SPEED_UP,
    &eu4_harmony_core_speed::loading::transfer::SPEED_UP,
    &eu4_harmony_core_speed::loading::save_input::SPEED_UP,
    &eu4_harmony_core_speed::loading::save_list::SPEED_UP,
    &eu4_harmony_core_speed::loading::stack_walks::SPEED_UP,
    &eu4_harmony_core_speed::loading::naval_supply::SPEED_UP,
    &eu4_harmony_core_speed::loading::save_switch_reset::SPEED_UP,
    &eu4_harmony_core_speed::loading::save_parse::SPEED_UP,
    &eu4_harmony_core_speed::loading::distance_scratch::SPEED_UP,
    &eu4_harmony_core_speed::loading::parameters::SPEED_UP,
    &eu4_harmony_core_speed::loading::localisation::SPEED_UP,
    &eu4_harmony_core_speed::loading::trigger_profile::SPEED_UP,
    &eu4_harmony_core_speed::loading::loading_screen::SPEED_UP,
    &eu4_harmony_core_speed::loading::dlc_verify::SPEED_UP,
    &eu4_harmony_core_speed::loading::if_else_chain::SPEED_UP,
    &eu4_harmony_core_speed::loading::font_parse::SPEED_UP,
    &eu4_harmony_core_speed::loading::loc_lookup::SPEED_UP,
    &eu4_harmony_core_speed::loading::picture_check_wait::SPEED_UP,
    &eu4_harmony_core_speed::loading::zip_extract::SPEED_UP,
    &eu4_harmony_core_speed::loading::diplomacy_slots::SPEED_UP,
    &eu4_harmony_core_speed::loading::neighbor_paths::SPEED_UP,
    &eu4_harmony_core_speed::loading::fast_lexer::SPEED_UP,
    &eu4_harmony_core_speed::memory::scope_names::SPEED_UP,
    &eu4_harmony_core_speed::memory::trigger_switch::SPEED_UP,
    &eu4_harmony_core_speed::memory::scratch_buffer::SPEED_UP,
    &eu4_harmony_core_speed::saving::background::SPEED_UP,
    &eu4_harmony_core_speed::saving::stored::SPEED_UP,
    &eu4_harmony_core_speed::saving::parallel::SPEED_UP,
    &eu4_harmony_core_speed::saving::sum::SPEED_UP,
    &eu4_harmony_core_speed::saving::update_thread::SPEED_UP,
    &eu4_harmony_core_speed::ai_strategy::SPEED_UP,
    &eu4_harmony_core_speed::army_checks::SPEED_UP,
    &eu4_harmony_core_speed::support_checks::SPEED_UP,
    &eu4_harmony_core_speed::settlement_growth::SPEED_UP,
    &eu4_harmony_core_speed::threat_queries::SPEED_UP,
    &eu4_harmony_core_speed::modifier_sums::SPEED_UP,
    &eu4_harmony_core_speed::regiment_upkeep::SPEED_UP,
    &eu4_harmony_core_speed::daily_strength::SPEED_UP,
    &eu4_harmony_core_speed::country_knowledge::SPEED_UP,
    &eu4_harmony_core_speed::opinion_cache::SPEED_UP,
    &eu4_harmony_core_speed::trade_range::SPEED_UP,
    &eu4_harmony_core_speed::mercenary_checks::SPEED_UP,
    &eu4_harmony_core_speed::country_modifier_reset::SPEED_UP,
    &eu4_harmony_core_speed::trade_node_presence::SPEED_UP,
    &eu4_harmony_core_speed::nationalism_timeout::SPEED_UP,
    &eu4_harmony_core_speed::relation_monthly_fast::SPEED_UP,
    &eu4_harmony_core_speed::army_upkeep_cache::SPEED_UP,
    &eu4_harmony_core_speed::core_loss_history::SPEED_UP,
    &eu4_harmony_core_speed::war_declare_batch::SPEED_UP,
];

/// Every speed-up's points: what the offline checks check and the framework
/// may use, whether startup installs them or not.
pub(crate) fn points() -> Vec<Point> {
    speed_up::declared_points(&ALL)
}

/// The points startup installs: those of the speed-ups not left to the game.
pub(crate) fn installed() -> Vec<Point> {
    speed_up::installed_points(&ALL)
}

/// Validates `dev.toml`'s speed-up switches and installs the plan once.
pub(crate) fn init(game_paths: &[String], checked: &[String]) -> eu4_harmony_core_base::Result<()> {
    speed_up::init(&ALL, game_paths, checked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::speed_up::{lines, Chosen};

    fn strings(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn bit(name: &str) -> u64 {
        1u64 << ALL.iter().position(|s| s.name == name).unwrap()
    }

    #[test]
    fn every_speed_up_has_a_name_of_its_own_and_a_group() {
        assert_eq!(ALL.len(), eu4_harmony_core_speed::ALL.len() + 1, "speed_registry::ALL must include every speed crate item plus drawing");
        const { assert!(!eu4_harmony_core_render::drawing::SPEED_UP.checkable, "drawing speed-up is not checkable") };
        assert_eq!(
            ALL.iter().filter(|s| s.checkable).count(),
            eu4_harmony_core_speed::ALL.iter().filter(|s| s.checkable).count(),
            "every checkable speed-up must live in eu4_harmony_core_speed::ALL"
        );
        for s in eu4_harmony_core_speed::ALL {
            assert!(ALL.iter().any(|r| r.name == s.name), "{} missing from speed_registry::ALL", s.name);
        }
        for (i, s) in ALL.iter().enumerate() {
            assert!(ALL[..i].iter().all(|t| t.name != s.name), "{} twice", s.name);
            assert!(ALL.iter().all(|t| t.group != s.name), "{} is a group's name too", s.name);
            assert!(["frames", "loading", "memory", "saving", "ai"].contains(&s.group), "{}'s group {}", s.name, s.group);
        }
        assert!(ALL.len() <= 64);
    }

    #[test]
    fn a_speed_up_is_named_by_its_name_its_group_or_all() {
        let chosen = Chosen::of_list(&ALL, &strings(&["music", "saving"]), &[]).unwrap();
        let saving = ["background-compression", "stored-copy", "parallel-saves", "save-sum", "update-thread"].iter().fold(0, |b, n| b | bit(n));
        assert_eq!(chosen.game_paths, bit("music") | saving);
        assert_eq!(Chosen::of_list(&ALL, &strings(&["all"]), &[]).unwrap().game_paths.count_ones() as usize, ALL.len());
        assert_eq!(Chosen::of_list(&ALL, &[], &[]).unwrap(), Chosen::default());
    }

    #[test]
    fn only_what_can_be_checked_is_and_the_game_s_path_comes_first() {
        let all = Chosen::of_list(&ALL, &[], &strings(&["all"])).unwrap();
        assert_eq!(
            all.checked,
            [
                "music",
                "lookups",
                "country-distances",
                "discovery-spread",
                "flag-atlas",
                "token-lookup",
                "listed-folders",
                "script-parameters",
                "localisation",
                "trigger-profile",
                "dlc-verify",
                "if-else-chain",
                "font-parse",
                "loc-lookup",
                "neighbor-paths",
                "fast-lexer",
                "save-list-sort",
                "naval-supply",
                "save-parse",
                "parallel-saves",
                "army-checks",
                "support-checks",
                "settlement-growth",
                "threat-queries",
                "modifier-sums",
                "regiment-upkeep",
                "daily-strength",
                "country-knowledge",
                "opinion-cache",
                "trade-range",
                "mercenary-checks",
                "country-modifier-reset",
                "trade-node-presence",
                "nationalism-timeout",
                "relation-monthly-fast",
                "army-upkeep-cache",
                "core-loss-history"
            ]
            .iter()
            .fold(0, |b, n| b | bit(n))
        );
        let both = Chosen::of_list(&ALL, &strings(&["music"]), &strings(&["loading"])).unwrap();
        assert_eq!(
            (both.game_paths, both.checked),
            (
                bit("music"),
                bit("lookups")
                    | bit("country-distances")
                    | bit("discovery-spread")
                    | bit("flag-atlas")
                    | bit("token-lookup")
                    | bit("listed-folders")
                    | bit("script-parameters")
                    | bit("localisation")
                    | bit("trigger-profile")
                    | bit("dlc-verify")
                    | bit("if-else-chain")
                    | bit("font-parse")
                    | bit("loc-lookup")
                    | bit("neighbor-paths")
                    | bit("fast-lexer")
                    | bit("save-list-sort")
                    | bit("naval-supply")
                    | bit("save-parse")
            )
        );
        assert!(Chosen::of_list(&ALL, &[], &strings(&["children"])).unwrap_err().contains("cannot be checked"));
        assert!(Chosen::of_list(&ALL, &strings(&["muisc"]), &[]).unwrap_err().contains("no speed-up"));
    }

    #[test]
    fn the_report_names_what_was_chosen() {
        assert!(lines(&ALL, Chosen::default()).is_empty());
        let chosen = Chosen::of_list(&ALL, &strings(&["frames"]), &strings(&["army-checks"])).unwrap();
        assert_eq!(
            lines(&ALL, chosen),
            [
                "speed-ups left to the game: pops-polling, drawing-thread, modifier-sums, regiment-upkeep, daily-strength, country-knowledge, opinion-cache, trade-range, mercenary-checks, country-modifier-reset, trade-node-presence, nationalism-timeout, relation-monthly-fast, army-upkeep-cache, core-loss-history, war-declare-batch",
                "speed-ups checked against the game: army-checks"
            ]
        );
    }

    #[test]
    fn the_example_dev_toml_names_every_speed_up_and_group() {
        let example = include_str!("../../dev.toml.example");
        for s in ALL {
            assert!(example.contains(s.name), "{}", s.name);
            assert!(example.contains(&format!("(group \"{}\")", s.group)) || example.contains(&format!("(\"{}\")", s.group)), "{}", s.group);
        }
    }

    #[cfg(feature = "dev")]
    #[test]
    fn a_comparison_is_counted_and_a_difference_too() {
        use eu4_harmony_core_native::speed_up::{compared, differences};
        let _ = speed_up::init(&ALL, &[], &[]);
        let speed_up = &eu4_harmony_core_speed::saving::sum::SPEED_UP;
        let (checked, differed) = differences(speed_up);
        compared(speed_up, true, || unreachable!("an agreement says nothing"));
        compared(speed_up, false, || "the sum".into());
        assert_eq!(differences(speed_up), (checked + 2, differed + 1));
    }
}
