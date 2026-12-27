//! Exercise real hit lists during day updates. The ordinary windows course
//! also passes when all pointer input waits for the next native frame.
use super::{
    extension_failures, mod_path, open_pointer_windows, press_key, visual, wait_for_log, window_scale, Build, Game, Mark, Parameter, Parameters, Played, Stop,
    ORDERING_MOD,
};
use crate::scenario::TypedScenario;
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    input::{Button, Direction, InputRequest},
    menu::MenuRequest,
    performance::{PerformanceRequest, Report},
    session::Session,
    time::TimeRequest,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{path::PathBuf, time::Duration};

pub struct Interaction;

// A busy simulation with no player events interposing a modal dialog.
const SAVE: &str = "observer-1780.7.1";

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Record {
    #[serde(flatten)]
    plain: ListRecord,
    flags: ListRecord,
    #[serde(skip_serializing_if = "Option::is_none")]
    moved: Option<f64>,
}

impl TypedScenario for Interaction {
    type Record = Record;
    fn name(&self) -> &'static str {
        "gui-interaction"
    }

    fn about(&self) -> &'static str {
        "scroll plain and flag buttons, hover and drag overlapping windows during speed-5 updates, checking actual submissions and camera isolation"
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
        Some("[thread-boundary]\nenabled = true\n[performance]\nenabled = true\n".into())
    }

    fn saves(&self, _: &Parameters) -> Vec<String> {
        vec![SAVE.into()]
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![mod_path(ORDERING_MOD)]
    }

    fn play_record(&self, game: &mut Game, _: &Parameters, record: &mut Record) -> Played<()> {
        let session: Session = game.ask(&MenuRequest::Load { save: SAVE.into() })?;
        game.check(session.observing, "the window course needs an observer save")?;
        let () = game.ask(&TimeRequest::Pause {})?;
        let mark = open_pointer_windows(game)?;
        let scale = window_scale(game)?;
        let px = |gui: u32| (f64::from(gui) * scale).round() as u32;
        let user = game.user()?;
        let _: Camera = game.ask(&CameraRequest::Zoom { height: 550 })?;
        let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
        let () = game.ask(&TimeRequest::Resume {})?;
        let camera: Camera = game.ask(&CameraRequest::Get {})?;

        // Separate measurements so neither list can satisfy the other's
        // presentation check. Only the second list uses inline flags.
        let core = Mark::of(&user);
        let () = game.ask(&PerformanceRequest::Begin { seconds: 120, input_probe: None })?;
        List::Flags.exercise(game, scale, &camera, &mut record.flags)?;
        List::Flags.collect(game, &core, &mut record.flags)?;

        let core = Mark::of(&user);
        let () = game.ask(&PerformanceRequest::Begin { seconds: 120, input_probe: None })?;
        let top = List::Plain.exercise(game, scale, &camera, &mut record.plain)?;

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
        let () = game.ask(&InputRequest::Click { x: px(358), y: px(245), button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
        wait_for_log(game, &mark, ORDERING_MOD, "qa-ordering-pointer first action once", Duration::from_secs(10))?;
        let moved = ORIGINAL_BUTTON.difference(&top, &visual::capture(game, Some(50))?, scale)?;
        record.moved = Some(moved);
        game.check(moved > 0.05, format!("the original button remained visible after dragging ({moved})"))?;
        press_key(game, "escape")?;
        wait_for_log(game, &mark, ORDERING_MOD, "qa-ordering-pointer passed", Duration::from_secs(10))?;
        check_camera(game, &camera)?;
        List::Plain.collect(game, &core, &mut record.plain)?;
        let () = game.ask(&TimeRequest::Pause {})?;
        let lines = mark.extension_messages(&user, ORDERING_MOD);
        let failures = extension_failures(&lines);
        let rows: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("qa-ordering-row ")).collect();
        let flags: Vec<_> = lines.iter().filter_map(|line| line.strip_prefix("qa-ordering-flag ")).collect();
        record.plain.rows = rows.iter().map(|s| s.to_string()).collect();
        record.flags.rows = flags.iter().map(|s| s.to_string()).collect();
        game.check(failures.is_empty(), format!("ordering errors: {failures:?}"))?;
        // Exactly three 40-unit rows fit. At the bottom row 14 occupies
        // the slot held by row 1 at the top, even after surplus notches.
        game.check(rows == ["1", "14", "1"], format!("unexpected Pick actions: {rows:?}"))?;
        game.check(flags == ["ptr_second.england 1", "ptr_second.france 14", "ptr_second.england 1"], format!("unexpected flag actions: {flags:?}"))?;
        game.return_to_menu()?;
        let session_log = mark.messages(&user.core_log(), eu4_harmony_logging::CORE);
        if let Some(line) = session_log.iter().find(|line| line.contains("thread-boundary: violation")) {
            return Err(Stop::Failed(line.clone()));
        }
        Ok(())
    }

    fn report_record(&self, record: &Record) -> Vec<String> {
        [
            ("scroll", record.plain.counts.get("scroll")),
            ("drag", record.plain.counts.get("drag")),
            ("flag scroll", record.flags.counts.get("scroll")),
            ("tooltip", record.flags.counts.get("tooltip")),
        ]
        .into_iter()
        .filter_map(|(name, counts)| counts.map(|c| (name, c)))
        .map(|(kind, counts)| {
            format!(
                "{kind}: {} local changes during simulation, {} presented, {} presented within the same update.",
                counts.during_day, counts.presented, counts.same_day
            )
        })
        .collect()
    }
}

#[derive(Default, Serialize, Deserialize)]
struct ListRecord {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    rows: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    contrast: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    changed: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    restored: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    caption_restored: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    observed: Option<eu4_harmony_remote::performance::Observed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    composed_sample: Option<u64>,

    #[serde(flatten)]
    counts: BTreeMap<String, Counts>,
}
#[derive(Debug, Serialize, Deserialize)]
struct Counts {
    handled: u64,
    during_day: u64,
    sealed: u64,
    presented: u64,
    same_day: u64,
}
enum List {
    Plain,
    Flags,
}

impl List {
    fn exercise(&self, game: &mut Game, scale: f64, camera: &Camera, record: &mut ListRecord) -> Played<visual::Frame> {
        // The two lists start at (280 + 154 or 344, 140 + 66).
        // The gap between each 79-wide button and its number takes the wheel.
        let first = match self {
            Self::Plain => 434,
            Self::Flags => FLAG_LEFT,
        };
        let last = match self {
            Self::Plain => first,
            Self::Flags => first + FLAG_STEP,
        };
        let px = |gui: u32| (f64::from(gui) * scale).round() as u32;
        let move_to = |game: &mut Game, x, y| -> Played<()> { game.ask(&InputRequest::Move { x: px(x), y: px(y), modifiers: None, scale: None }) };
        let capture = |game: &mut Game, button: u32| {
            let () =
                game.ask(&InputRequest::Click { x: px(button + 39), y: px(221), button: Some(Button::Left), count: None, modifiers: None, scale: None })?;
            // Keep hover tint and tooltips out of both comparisons.
            move_to(game, last + 90, 221)?;
            visual::capture(game, Some(50))
        };
        let scroll = |game: &mut Game, direction| -> Played<()> {
            let () = game.ask(&InputRequest::Scroll { x: px(last + 90), y: px(221), direction, amount: Some(16), modifiers: None, scale: None })?;
            check_camera(game, camera)
        };
        let top = capture(game, first)?;
        // Exercise both limits, including notches that cannot change the row.
        // Checking only at the very end would miss opposite camera zooms.
        scroll(game, Direction::Down)?;
        let bottom = capture(game, last)?;
        scroll(game, Direction::Up)?;
        // Only a tooltip transition during a day can count as a local
        // presentation. Sample more than two visits to each flag.
        let repeats = if matches!(self, Self::Flags) { 5 } else { 2 };
        for _ in 0..repeats {
            if matches!(self, Self::Flags) {
                // Replace England's tooltip with France's and leave both.
                // Allow the native quarter-second fade to finish.
                for x in [first + 39, last + 39, last + 90] {
                    move_to(game, x, 221)?;
                    std::thread::sleep(Duration::from_millis(350));
                }
            }
            scroll(game, Direction::Down)?;
            scroll(game, Direction::Up)?;
        }
        let restored = capture(game, first)?;
        check_camera(game, camera)?;
        let numbers = GuiRect { left: f64::from(last + 100), top: 206.0, right: f64::from(last + 140), bottom: 326.0 };
        let changed = numbers.difference(&top, &bottom, scale)?;
        let returned = numbers.difference(&top, &restored, scale)?;
        record.changed = Some(changed);
        record.restored = Some(returned);
        game.check(changed > 0.005, format!("row numbers did not change after scrolling ({changed})"))?;
        game.check(returned < 0.005, format!("row numbers did not return to the top ({returned})"))?;
        if matches!(self, Self::Flags) {
            for (name, frame) in [("top", &top), ("bottom", &bottom), ("restored", &restored)] {
                let contrast = flag_contrast(frame, scale)?;
                record.contrast.insert(name.into(), contrast);
                game.check(contrast > 0.005, format!("England and France flags indistinguishable at {name} ({contrast})"))?;
            }
            let difference = FLAG_CAPTIONS.difference(&top, &restored, scale)?;
            record.caption_restored = Some(difference);
            game.check(difference < 0.005, format!("flag captions did not return to the top ({difference})"))?;
        }
        Ok(top)
    }

    fn collect(&self, game: &mut Game, core: &Mark, record: &mut ListRecord) -> Played<()> {
        let report: Report = game.ask(&PerformanceRequest::End {})?;
        record.observed = Some(report.observed.clone());
        game.check(
            report.complete && report.observed.completed_days > 0 && report.observed.failed_submissions == 0,
            format!("incomplete measurement: {:?}", report.observed),
        )?;
        let log = core.messages(&game.user()?.core_log(), eu4_harmony_logging::CORE);
        if let Some(line) = log.iter().find(|line| line.contains("thread-boundary: violation")) {
            return Err(Stop::Failed(line.clone()));
        }
        let other = match self {
            Self::Plain => "drag",
            Self::Flags => "tooltip",
        };
        for kind in ["wheel", "scroll", "pointer", other] {
            record.counts.insert(kind.into(), local_counts(&log, kind)?);
        }
        if matches!(self, Self::Flags) {
            let composed = flag_sample(&log);
            record.composed_sample = Some(composed);
            game.check(composed > 0, "no inline flag was composed from an interaction snapshot while scrolling")?;
        }
        for kind in ["scroll", other] {
            game.check(record.counts[kind].presented != 0, format!("no independent {kind} reached the screen: {:?}", record.counts[kind]))?;
        }
        Ok(())
    }
}

// Only the font's actual caption lookup counts. A draw of an existing
// texture or a lookup on a world-owned frame cannot satisfy this check.
fn flag_sample(log: &[String]) -> u64 {
    log.iter().filter_map(|line| line.strip_prefix("drawing: GUI flags Interaction Composed count=")?.parse().ok()).max().unwrap_or(0)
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

const FLAG_LEFT: u32 = 624;
const FLAG_STEP: u32 = 90;
const FLAG_CAPTIONS: GuiRect = GuiRect { left: 630.0, top: 210.0, right: 788.0, bottom: 234.0 };
const ORIGINAL_BUTTON: GuiRect = GuiRect { left: 124.0, top: 230.0, right: 233.0, bottom: 261.0 };

// Require the red of England and the blue of France at matching positions
// in the two buttons. A large difference alone also accepts one flag
// beside an empty caption or a tag drawn in white.
fn flag_contrast(frame: &visual::Frame, scale: f64) -> Played<f64> {
    let x = |g: u32| (f64::from(g) * scale * f64::from(frame.width) / f64::from(frame.frame_width)).round() as usize;
    let y = |g: f64| (g * scale * f64::from(frame.height) / f64::from(frame.frame_height)).round() as usize;
    let start = x(FLAG_LEFT + 6);
    let end = x(FLAG_LEFT + 74);
    let step = x(FLAG_STEP);
    if start >= end || end + step > frame.width as usize || y(FLAG_CAPTIONS.bottom) > frame.height as usize {
        return Err(Stop::Failed("flag captions outside capture".into()));
    }
    let balance = |bgr: &[u8]| i16::from(bgr[2]) - i16::from(bgr[0]);
    let mut total = 0;
    let mut distinct = 0;
    for row in y(FLAG_CAPTIONS.top)..y(FLAG_CAPTIONS.bottom) {
        let base = row * frame.width as usize;
        for col in start..end {
            let pixel = |x| frame.bgr.get((base + x) * 3..(base + x) * 3 + 3).ok_or_else(|| Stop::Failed("flag caption outside capture".into()));
            if balance(pixel(col)?) >= 36 && balance(pixel(col + step)?) <= -36 {
                distinct += 1;
            }
            total += 1;
        }
    }
    Ok(f64::from(distinct) / f64::from(total.max(1)))
}

impl GuiRect {
    fn difference(&self, first: &visual::Frame, other: &visual::Frame, scale: f64) -> Played<f64> {
        let x = |g: f64| (g * scale * f64::from(first.width) / f64::from(first.frame_width)).round() as u32;
        let y = |g: f64| (g * scale * f64::from(first.height) / f64::from(first.frame_height)).round() as u32;
        first
            .region_diff_ratio(other, x(self.left), y(self.top), x(self.right), y(self.bottom), 72)
            .ok_or_else(|| Stop::Failed(format!("incompatible captures for {self:?}")))
    }
}

fn local_counts(log: &[String], kind: &str) -> Played<Counts> {
    let needle = format!(": local GUI {kind} ");
    let line = log
        .iter()
        .find_map(|line| line.strip_prefix("performance window ")?.split_once(&needle).map(|(_, fields)| fields))
        .ok_or_else(|| Stop::Failed(format!("no local GUI {kind} measurement")))?;
    let read = |name: &str| {
        line.split_whitespace()
            .filter_map(|v| v.split_once('='))
            .find(|(key, _)| *key == name)
            .and_then(|(_, count)| count.parse::<u64>().ok())
            .ok_or_else(|| Stop::Failed(format!("invalid {kind} measurement: {line}")))
    };
    Ok(Counts {
        handled: read("handled")?,
        during_day: read("during_day")?,
        sealed: read("sealed")?,
        presented: read("presented")?,
        same_day: read("same_day")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_list_measurements_round_trip_without_mixing_the_two_lists() {
        let counts = |presented| serde_json::json!({"handled":5,"during_day":4,"sealed":3,"presented":presented,"same_day":1});
        let sample = serde_json::json!({"scroll":counts(2),"flags":{"scroll":counts(3),"rows":["14"]}});
        let record: Record = serde_json::from_value(sample.clone()).unwrap();
        assert_eq!(record.plain.counts["scroll"].presented, 2);
        assert_eq!(record.flags.counts["scroll"].presented, 3);
        assert_eq!(serde_json::to_value(&record).unwrap(), sample);
    }

    #[test]
    fn flag_contrast_requires_color_in_the_expected_order() {
        let mut frame = visual::Frame { width: 400, height: 120, frame_width: 800, frame_height: 240, bgr: vec![0; 400 * 120 * 3] };
        let mut paint = |english: [u8; 3], french: [u8; 3]| {
            for (x, color) in [(320, english), (365, french)] {
                for pixel in frame.bgr[(110 * 400 + x) * 3..].chunks_exact_mut(3).take(8) {
                    pixel.copy_from_slice(&color);
                }
            }
            flag_contrast(&frame, 1.0).unwrap()
        };
        assert_eq!(paint([255; 3], [0; 3]), 0.0);
        assert_eq!(paint([255, 0, 0], [0, 0, 255]), 0.0);
        assert_eq!(paint([0, 0, 255], [128; 3]), 0.0);
        assert_eq!(paint([128; 3], [255, 0, 0]), 0.0);
        assert!(paint([0, 0, 255], [255, 0, 0]) > 0.005);
    }

    #[test]
    fn only_interaction_caption_lookups_count_for_flag_buttons() {
        let mut log = vec![
            "drawing: GUI flags Inline Composed count=4".into(),
            "drawing: GUI flags Interaction Direct count=8".into(),
            "drawing: GUI flags Interaction Composed count=?".into(),
        ];
        assert_eq!(flag_sample(&log), 0);
        log.push("drawing: GUI flags Interaction Composed count=2".into());
        assert_eq!(flag_sample(&log), 2);
    }

    #[test]
    fn a_wheel_notch_or_sealed_frame_does_not_count_as_a_presented_scroll() {
        let log = [
            "performance window 1: local GUI wheel handled=10 during_day=8 sealed=6 presented=5 same_day=4".into(),
            "performance window 1: local GUI scroll handled=8 during_day=6 sealed=3 presented=0 same_day=0".into(),
            "performance window 1: local GUI drag handled=6 during_day=4 sealed=3 presented=2 same_day=1".into(),
        ];
        assert_eq!(local_counts(&log, "scroll").unwrap().presented, 0);
        assert_eq!(local_counts(&log, "drag").unwrap().presented, 2);
        assert!(local_counts(&log[..1], "scroll").is_err());
        assert!(local_counts(&["performance window 1: local GUI drag handled=5 during_day=3 sealed=1".into()], "drag").is_err());
    }
}
