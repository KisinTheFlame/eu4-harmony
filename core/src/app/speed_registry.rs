//! Top-level registry of every speed-up in the core, composed directly from
//! `eu4_harmony_core_speed::ALL` and `eu4_harmony_core_render::drawing::SPEED_UP`
//! so `speed` and `render` stay independent DAG nodes without duplicating the
//! speed-crate entries.
use eu4_harmony_core_native::points::Point;
use eu4_harmony_core_native::speed_up::{self, SpeedUp};

const COUNT: usize = eu4_harmony_core_speed::ALL.len() + 1;

const fn build_all() -> [&'static SpeedUp; COUNT] {
    let mut out: [&'static SpeedUp; COUNT] = [&eu4_harmony_core_render::drawing::SPEED_UP; COUNT];
    out[0] = eu4_harmony_core_speed::ALL[0];
    out[1] = &eu4_harmony_core_render::drawing::SPEED_UP;
    let mut i = 1;
    while i < eu4_harmony_core_speed::ALL.len() {
        out[i + 1] = eu4_harmony_core_speed::ALL[i];
        i += 1;
    }
    out
}

/// Every speed-up, in the order the report names them.
pub(crate) static ALL: [&SpeedUp; COUNT] = build_all();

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

    fn bit(name: &str) -> u128 {
        1u128 << ALL.iter().position(|s| s.name == name).unwrap()
    }

    fn mask_where(pred: impl Fn(&SpeedUp) -> bool) -> u128 {
        ALL.iter().enumerate().filter(|(_, s)| pred(s)).fold(0u128, |b, (i, _)| b | (1u128 << i))
    }

    #[test]
    fn every_speed_up_has_a_name_of_its_own_and_a_group() {
        assert_eq!(ALL.len(), eu4_harmony_core_speed::ALL.len() + 1);
        const { assert!(!eu4_harmony_core_render::drawing::SPEED_UP.checkable, "drawing speed-up is not checkable") };
        for (i, s) in ALL.iter().enumerate() {
            assert!(ALL[..i].iter().all(|t| t.name != s.name), "{} twice", s.name);
            assert!(ALL.iter().all(|t| t.group != s.name), "{} is a group's name too", s.name);
            assert!(["frames", "loading", "memory", "saving", "ai"].contains(&s.group), "{}'s group {}", s.name, s.group);
        }
        assert!(ALL.len() <= speed_up::MAX_SPEED_UPS);
    }

    #[test]
    fn a_speed_up_is_named_by_its_name_its_group_or_all() {
        let chosen = Chosen::of_list(&ALL, &strings(&["music", "saving"]), &[]).unwrap();
        assert_eq!(chosen.game_paths, bit("music") | mask_where(|s| s.group == "saving"));
        assert_eq!(Chosen::of_list(&ALL, &strings(&["all"]), &[]).unwrap().game_paths.count_ones() as usize, ALL.len());
        assert_eq!(Chosen::of_list(&ALL, &[], &[]).unwrap(), Chosen::default());
    }

    #[test]
    fn only_what_can_be_checked_is_and_the_game_s_path_comes_first() {
        let all = Chosen::of_list(&ALL, &[], &strings(&["all"])).unwrap();
        assert_eq!(all.checked, mask_where(|s| s.checkable));
        let both = Chosen::of_list(&ALL, &strings(&["music"]), &strings(&["loading"])).unwrap();
        assert_eq!(both.game_paths, bit("music"));
        assert_eq!(both.checked, mask_where(|s| s.group == "loading" && s.checkable && s.name != "music"));
        assert!(Chosen::of_list(&ALL, &[], &strings(&["children"])).unwrap_err().contains("cannot be checked"));
        assert!(Chosen::of_list(&ALL, &strings(&["muisc"]), &[]).unwrap_err().contains("no speed-up"));
    }

    #[test]
    fn the_report_names_what_was_chosen() {
        assert!(lines(&ALL, Chosen::default()).is_empty());
        let chosen = Chosen::of_list(&ALL, &strings(&["frames"]), &strings(&["army-checks"])).unwrap();
        let expected_frames = ALL.iter().filter(|s| s.group == "frames").map(|s| s.name).collect::<Vec<_>>().join(", ");
        assert_eq!(
            lines(&ALL, chosen),
            [format!("speed-ups left to the game: {expected_frames}"), "speed-ups checked against the game: army-checks".to_string()]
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
    fn plan_driven_validation_refuses_drawing_tools_when_drawing_is_disabled_by_name_group_or_all() {
        use eu4_harmony_core_dev::options::Options;
        use eu4_harmony_core_native::speed_up::SpeedUpPlan;
        let drawing = &eu4_harmony_core_render::drawing::SPEED_UP;
        for switch in ["drawing-thread", "frames", "all"] {
            let text = format!("[crossings]\nenabled = true\n[test-switches]\ngame-paths = [\"{switch}\"]\n");
            let opts = Options::parse(&text).unwrap();
            let plan = SpeedUpPlan::new(&ALL, &opts.test_switches.game_paths, &opts.test_switches.checked).unwrap();
            assert!(plan.is_game_path(drawing), "{switch} should disable drawing-thread");
            assert!(opts.validate_drawing_speed_up(plan.is_game_path(drawing)).is_err());
        }
        let ok_opts = Options::parse("[crossings]\nenabled = true\n[test-switches]\ngame-paths = [\"saving\"]\n").unwrap();
        let ok_plan = SpeedUpPlan::new(&ALL, &ok_opts.test_switches.game_paths, &ok_opts.test_switches.checked).unwrap();
        assert!(!ok_plan.is_game_path(drawing));
        assert!(ok_opts.validate_drawing_speed_up(ok_plan.is_game_path(drawing)).is_ok());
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
