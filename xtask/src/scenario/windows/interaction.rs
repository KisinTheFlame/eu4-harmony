//! Exercise real hit lists during day updates. The ordinary windows course
//! also passes when all pointer input waits for the next world loan.
use super::{
    extension_failures, mod_path, open_pointer_windows, press_key, visual, wait_for_log, window_scale, Build, Game, Mark, Parameter, Parameters, Played,
    Scenario, Stop, ORDERING_MOD,
};
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    input::{Button, Direction, InputRequest},
    menu::MenuRequest,
    performance::{PerformanceRequest, Report},
    session::Session,
    time::TimeRequest,
};
use serde_json::{json, Value};
use std::{path::PathBuf, time::Duration};

pub struct Interaction;

// A busy simulation with no player events interposing a modal dialog.
const SAVE: &str = "observer-1780.7.1";

impl Scenario for Interaction {
    fn name(&self) -> &'static str {
        "gui-interaction"
    }

    fn about(&self) -> &'static str {
        "scroll, drag and hit-test overlapping windows during speed-5 updates, checking actual submissions and camera isolation"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn minutes(&self) -> u32 {
        2
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[]
    }

    fn options(&self, _: &Parameters) -> Option<String> {
        Some("[performance]\nenabled = true\n".into())
    }

    fn saves(&self, _: &Parameters) -> Vec<String> {
        vec![SAVE.into()]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![mod_path(ORDERING_MOD)]
    }

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let session: Session = game.ask(&MenuRequest::Load { save: SAVE.into() })?;
        game.check(session.observing, "the window course needs an observer save")?;
        let () = game.ask(&TimeRequest::Pause {})?;
        let mark = open_pointer_windows(game)?;
        let scale = window_scale(game)?;
        let px = |gui: u32| (f64::from(gui) * scale).round() as u32;
        let user = game.user()?;
        let core = Mark::of(&user);
        let _: Camera = game.ask(&CameraRequest::Zoom { height: 550 })?;
        let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
        let () = game.ask(&TimeRequest::Resume {})?;
        let () = game.ask(&PerformanceRequest::Begin { seconds: 120, input_probe: None })?;

        // ptr_second.choices starts at (280 + 154, 140 + 66). Its first
        // visible row's Pick button occupies x=434..513, its number x=534..574.
        let click = |game: &mut Game, x, y| -> Played<()> {
            game.ask(&InputRequest::Click { x: px(x), y: px(y), button: Some(Button::Left), count: None, modifiers: None, scale: None })
        };
        let scroll = |game: &mut Game, direction| -> Played<()> {
            game.ask(&InputRequest::Scroll { x: px(524), y: px(221), direction, amount: Some(16), modifiers: None, scale: None })
        };
        click(game, 473, 221)?;
        let top = visual::capture(game, Some(50))?;
        let camera: Camera = game.ask(&CameraRequest::Get {})?;
        // Exercise both limits, including notches that cannot change the row.
        // Checking only at the very end would miss opposite camera zooms.
        for cycle in 0..3 {
            scroll(game, Direction::Down)?;
            if cycle == 0 {
                click(game, 473, 221)?;
                let changed = ROW_NUMBERS.difference(&top, &visual::capture(game, Some(50))?, scale)?;
                record["changed"] = json!(changed);
                game.check(changed > 0.005, format!("row numbers did not change after scrolling ({changed})"))?;
            }
            check_camera(game, &camera)?;
            scroll(game, Direction::Up)?;
            check_camera(game, &camera)?;
        }
        click(game, 473, 221)?;
        let restored = ROW_NUMBERS.difference(&top, &visual::capture(game, Some(50))?, scale)?;
        record["restored"] = json!(restored);
        game.check(restored < 0.005, format!("row numbers did not return to the top ({restored})"))?;

        // Drag the exposed background of ptr_first across ptr_second and
        // back. Finish with both Activate buttons in the same place. Only
        // ptr_first may receive that click and the following Escape.
        for (from, to) in [(150, 330), (330, 150)].into_iter().cycle().take(7) {
            let () = game.ask(&InputRequest::Drag {
                from_x: px(from),
                from_y: px(300),
                to_x: px(to),
                to_y: px(300),
                button: Some(Button::Left),
                modifiers: None,
                scale: None,
            })?;
        }
        click(game, 358, 245)?;
        wait_for_log(game, &mark, ORDERING_MOD, "qa-ordering-pointer first action once", Duration::from_secs(10))?;
        let moved = ORIGINAL_BUTTON.difference(&top, &visual::capture(game, Some(50))?, scale)?;
        record["moved"] = json!(moved);
        game.check(moved > 0.05, format!("the original button remained visible after dragging ({moved})"))?;
        press_key(game, "escape")?;
        wait_for_log(game, &mark, ORDERING_MOD, "qa-ordering-pointer passed", Duration::from_secs(10))?;
        check_camera(game, &camera)?;
        let report: Report = game.ask(&PerformanceRequest::End {})?;
        let () = game.ask(&TimeRequest::Pause {})?;
        let lines = mark.extension_messages(&user, ORDERING_MOD);
        let failures = extension_failures(&lines);
        let rows: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("qa-ordering-row ")).collect();
        record["rows"] = json!(rows);
        record["observed"] = json!(report.observed);
        game.check(failures.is_empty(), format!("ordering errors: {failures:?}"))?;
        // Exactly three 40-unit rows fit. At the bottom row 14 occupies
        // the slot held by row 1 at the top, even after surplus notches.
        game.check(rows == ["1", "14", "1"], format!("unexpected Pick actions: {rows:?}"))?;
        game.check(
            report.complete && report.observed.completed_days > 0 && report.observed.failed_submissions == 0,
            format!("incomplete measurement: {:?}", report.observed),
        )?;
        let log = core.messages(&user.core_log(), eu4_harmony_logging::CORE);
        for kind in ["wheel", "scroll", "drag", "pointer"] {
            record[kind] = local_counts(&log, kind)?;
        }
        for kind in ["scroll", "drag"] {
            game.check(record[kind]["presented"] != 0, format!("no independent {kind} reached the screen: {}", record[kind]))?;
        }
        game.return_to_menu()
    }

    fn report(&self, record: &Value) -> Vec<String> {
        ["scroll", "drag"]
            .into_iter()
            .filter_map(|kind| {
                let counts = record.get(kind)?;
                Some(format!(
                    "{kind}: {} local changes during simulation, {} presented, {} presented within the same update.",
                    counts["during_day"], counts["presented"], counts["same_day"]
                ))
            })
            .collect()
    }
}

fn check_camera(game: &mut Game, before: &Camera) -> Played<()> {
    let now: Camera = game.ask(&CameraRequest::Get {})?;
    game.check((before.x, before.y, before.height) == (now.x, now.y, now.height), format!("window input moved the camera: {before:?} -> {now:?}"))
}

#[derive(Debug)]
struct GuiRect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

const ROW_NUMBERS: GuiRect = GuiRect { left: 534.0, top: 206.0, right: 574.0, bottom: 326.0 };
const ORIGINAL_BUTTON: GuiRect = GuiRect { left: 124.0, top: 230.0, right: 233.0, bottom: 261.0 };

impl GuiRect {
    fn difference(&self, first: &visual::Frame, other: &visual::Frame, scale: f64) -> Played<f64> {
        let x = |g: f64| (g * scale * f64::from(first.width) / f64::from(first.frame_width)).round() as u32;
        let y = |g: f64| (g * scale * f64::from(first.height) / f64::from(first.frame_height)).round() as u32;
        first
            .region_diff_ratio(other, x(self.left), y(self.top), x(self.right), y(self.bottom), 72)
            .ok_or_else(|| Stop::Failed(format!("incompatible captures for {self:?}")))
    }
}

fn local_counts(log: &[String], kind: &str) -> Played<Value> {
    let needle = format!(": local GUI {kind} ");
    let line = log
        .iter()
        .find_map(|line| line.strip_prefix("performance window ")?.split_once(&needle).map(|(_, fields)| fields))
        .ok_or_else(|| Stop::Failed(format!("no local GUI {kind} measurement")))?;
    let mut counts = json!({});
    for name in ["handled", "during_day", "sealed", "presented", "same_day"] {
        let value = line
            .split_whitespace()
            .filter_map(|v| v.split_once('='))
            .find(|(key, _)| *key == name)
            .and_then(|(_, count)| count.parse::<u64>().ok())
            .ok_or_else(|| Stop::Failed(format!("invalid {kind} measurement: {line}")))?;
        counts[name] = json!(value);
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wheel_notch_or_sealed_frame_does_not_count_as_a_presented_scroll() {
        let log = [
            "performance window 1: local GUI wheel handled=10 during_day=8 sealed=6 presented=5 same_day=4".into(),
            "performance window 1: local GUI scroll handled=8 during_day=6 sealed=3 presented=0 same_day=0".into(),
            "performance window 1: local GUI drag handled=6 during_day=4 sealed=3 presented=2 same_day=1".into(),
        ];
        assert_eq!(local_counts(&log, "scroll").unwrap()["presented"], 0);
        assert_eq!(local_counts(&log, "drag").unwrap()["presented"], 2);
        assert!(local_counts(&log[..1], "scroll").is_err());
        assert!(local_counts(&["performance window 1: local GUI drag handled=5 during_day=3 sealed=1".into()], "drag").is_err());
    }
}
