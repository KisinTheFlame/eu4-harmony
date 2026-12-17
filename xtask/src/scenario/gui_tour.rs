//! On one publication, open the country's panels for the first time and
//! order war taxes. Use the game's live interface in a separate process
//! for comparison. No reference click can populate the held game's panels.
use super::{
    command_log::{self, Log, Mode},
    days_between,
    logs::Mark,
    visual::{read_table, screenshot, Frame},
    Build, Game, Parameter, Parameters, Played, Scenario, Stop,
};
use eu4_harmony_logging::CORE;
use eu4_harmony_remote::{
    economy::{EconomyAction, EconomyOption, EconomyRequest},
    input::{InputRequest, Keys},
    menu::MenuRequest,
    questions::{Question, QuestionRequest},
    screenshot::{Screenshot, ScreenshotRequest},
    session::Session,
    time::TimeRequest,
    CountryTag, Date,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, path::Path, time::Duration};

pub struct GuiTour;

#[derive(Clone, Copy)]
struct Click {
    x: u32,
    y: u32,
}

// Vanilla countryview_tabs at the test game's default UI scale. The
// country window takes 300 ms to slide in from the left.
const SHIELD: Click = Click { x: 51, y: 53 };
const ECONOMY: Click = Click { x: 140, y: 190 };
const ROUTE: &[Option<Click>] = &[
    None,
    Some(SHIELD),
    Some(ECONOMY),
    Some(Click { x: 101, y: 190 }), // Diplomacy
    Some(ECONOMY),
    Some(Click { x: 68, y: 660 }),  // Raise war taxes
    Some(Click { x: 532, y: 157 }), // Close
];
const SETTLE_MS: u64 = 450;
const WAIT_FRAMES: u64 = 2;
const FRANCE: CountryTag = CountryTag(*b"FRA");
const MAINTENANCE: [&str; 4] = ["change_colonial_maintenance", "root_out_corruption_command", "change_missionary_maintenance", "change_maintenance"];
const TAX: &str = "raise_war_taxes";

fn options(mode: Mode) -> String {
    let switch = match mode {
        Mode::Main => r#"game-paths = ["drawing-thread"]"#.to_owned(),
        Mode::Simulation => {
            let stops = ROUTE
                .iter()
                .map(|click| {
                    let input = click.map_or_else(String::new, |Click { x, y }| format!(", input={{click={{x={x},y={y}}}}}"));
                    format!("{{frames={WAIT_FRAMES}, ms={SETTLE_MS}{input}}}")
                })
                .collect::<Vec<_>>();
            format!("gui-tour = [{}]", stops.join(", "))
        }
    };
    let types = [MAINTENANCE.as_slice(), &[TAX]].concat();
    format!("[command-log]\nenabled = true\ntypes = {types:?}\n[test-switches]\nfixed-rng-seed = 111444\n{switch}\n")
}

// Leaving Economy submits all four maintenance settings even without
// moving a slider. The first exit switches tabs, the second closes the
// panel. A later batch can allocate different command IDs in between.
fn french_orders(log: &Log) -> Played<Vec<String>> {
    let mut orders = vec![];
    for command in &log.commands {
        if !command.text.contains("\"FRA\"") {
            continue;
        }
        let Some((_, payload)) = command.text.split_once(" sender=") else { return Err(Stop::Failed(command.text.clone())) };
        if command.tid != log.owner || !payload.starts_with("1 ") {
            return Err(Stop::Failed(format!("wrong sender or execution thread: {}", command.text)));
        }
        orders.push(format!("{} {payload}", command.kind));
    }
    let kinds: Vec<_> = orders.iter().filter_map(|order| order.split_once(' ').map(|(kind, _)| kind)).collect();
    if kinds != [MAINTENANCE.as_slice(), &[TAX], &MAINTENANCE].concat() || !orders[4].contains("members={ dummy=\"FRA\" dummy=yes }") {
        return Err(Stop::Failed(format!("expected maintenance, war taxes, maintenance, got {orders:?}")));
    }
    Ok(orders)
}

fn begin(game: &mut Game, mode: Mode) -> Played<Date> {
    game.options(Some(options(mode)));
    game.restart()?;
    let session: Session = game.ask(&MenuRequest::Start { country: Some(FRANCE) })?;
    game.check(!session.observing && session.player == Some(FRANCE), format!("expected France, got {session:?}"))?;
    let () = game.ask(&TimeRequest::Pause {})?;
    // Dismiss the country introduction and answer the opening question
    // that would otherwise prevent time.advance from starting a batch.
    let () = game.ask(&InputRequest::Key { keys: Keys::parse("escape").map_err(Stop::Failed)?, repeat: None })?;
    let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
    for q in questions {
        if let Some(first) = q.options.first() {
            let () = game.ask(&QuestionRequest::Answer { question: q.id, option: first.option })?;
        }
    }
    let () = game.ask(&InputRequest::Move { x: 900, y: 100, modifiers: None, scale: None })?;
    check_taxes(game, false)?;
    Ok(session.date)
}

fn check_taxes(game: &mut Game, raised: bool) -> Played<()> {
    let options: Vec<EconomyOption> = game.ask(&EconomyRequest::Options {})?;
    let can = |action| options.iter().find(|o| o.action == action).map(|o| o.choice.can);
    game.check(
        can(EconomyAction::RaiseWarTaxes) == Some(!raised) && can(EconomyAction::LowerWarTaxes) == Some(raised),
        format!("expected war taxes raised={raised}, got {options:?}"),
    )
}

fn io(err: std::io::Error) -> Stop {
    Stop::Failed(format!("GUI tour: {err}"))
}

fn capture(game: &mut Game, click: Option<Click>, path: &Path) -> Played<()> {
    if let Some(Click { x, y }) = click {
        let () = game.ask(&InputRequest::Click { x, y, button: None, count: None, modifiers: None, scale: None })?;
    }
    std::thread::sleep(Duration::from_millis(SETTLE_MS));
    let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: None })?;
    fs::write(path, shot.image.bytes).map_err(io)
}

impl Scenario for GuiTour {
    fn name(&self) -> &'static str {
        "gui-tour"
    }

    fn about(&self) -> &'static str {
        "compare France's court, economy and diplomacy on one publication with the game's panels and verify one war tax order"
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

    fn play(&self, game: &mut Game, _: &Parameters, record: &mut Value) -> Played<()> {
        let user = game.user()?;
        let out = user.logs().join("gui-tour");
        let reference = out.join("reference");
        let held = out.join("held");
        fs::create_dir_all(&reference).map_err(io)?;
        let mut native = vec![];
        for mode in [Mode::Main, Mode::Simulation] {
            let mark = Mark::of(&user);
            let date = begin(game, mode)?;
            let clicks = Mark::of(&user);
            let path = match mode {
                Mode::Main => {
                    for (index, &click) in ROUTE.iter().enumerate() {
                        capture(game, click, &reference.join(format!("{index}.png")))?;
                    }
                    &reference
                }
                Mode::Simulation => {
                    let capture = user.path().join("gui-tour");
                    fs::create_dir_all(&capture).map_err(io)?;
                    fs::write(capture.join("start"), []).map_err(io)?;
                    &held
                }
            };
            let advanced = game.advance(1);
            if matches!(mode, Mode::Simulation) {
                // Preserve partial evidence even when the batch timed out.
                fs::rename(user.path().join("gui-tour"), &held).map_err(io)?;
            }
            let now = advanced?.date;
            game.check(days_between(date, now) == 1, format!("expected one day from {date}, got {now}"))?;
            capture(game, Some(SHIELD), &path.join("reopened.png"))?;
            let taxes = check_taxes(game, true);
            record[mode.name()] = json!({"date":now, "raised":taxes.is_ok()});
            game.end();
            let log = mode.read(&mark.since(&user.core_log()))?;
            record[mode.name()]["owner"] = json!(log.owner);
            record[mode.name()]["commands"] = json!(log.commands.iter().filter(|c| c.text.contains("\"FRA\"")).map(|c| &c.text).collect::<Vec<_>>());
            if matches!(mode, Mode::Simulation) {
                let events = clicks.messages(&user.core_log(), CORE);
                if let Some(reason) = events.iter().find(|line| line.starts_with("gui tour: failed")) {
                    return Err(Stop::Failed(reason.clone()));
                }
                let frames: Vec<Submission> = read_table(&held.join("frames.tsv"))?;
                record["frames"] = json!(frames);
                let images = compare(&reference, &held, record);
                verify(&frames, &events).map_err(Stop::Failed)?;
                images?;
            }
            taxes?;
            let orders = french_orders(&log)?;
            match mode {
                Mode::Main => native = orders,
                Mode::Simulation => command_log::compare(&native, &orders)?,
            }
        }
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        let Some(rows) = record["frames"].as_array() else { return vec![] };
        rows.iter()
            .map(|row| {
                format!(
                    "- Stop {} on publication {}, batch {}, frame {}. Input {} handled at {} us, captured at {} us.",
                    row["index"], row["sequence"], row["batch"], row["submitted"], row["input"], row["handled_us"], row["captured_us"]
                )
            })
            .collect()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Submission {
    index: usize,
    sequence: u64,
    batch: u64,
    submitted: u64,
    started_us: u64,
    handled_us: u64,
    captured_us: u64,
    handled_frame: u64,
    input: u64,
}

fn verify(frames: &[Submission], messages: &[String]) -> Result<(), String> {
    if frames.len() != ROUTE.len() {
        return Err(format!("expected {} GUI stops, got {}", ROUTE.len(), frames.len()));
    }
    let origin = &frames[0];
    let batch = origin.batch;
    let mut previous_time = 0;
    let mut previous_frame = 0;
    let mut previous_input = 0;
    for (index, f) in frames.iter().enumerate() {
        if f.index != index
            || f.sequence != origin.sequence
            || f.batch != batch
            || f.handled_frame < previous_frame
            || f.submitted.saturating_sub(f.handled_frame) <= WAIT_FRAMES
            || f.started_us < previous_time
            || f.handled_us < f.started_us
            || f.captured_us.saturating_sub(f.handled_us) < SETTLE_MS * 1000
            || if ROUTE[index].is_some() { f.input <= previous_input } else { f.input != 0 }
        {
            return Err(format!("stop {index} changed generation, missed input or captured too early: {f:?}"));
        }
        previous_time = f.captured_us;
        previous_frame = f.submitted;
        previous_input = f.input;
    }
    let events: Vec<_> = messages
        .iter()
        .map(String::as_str)
        .filter(|s| s.starts_with("gui tour:") || s.contains("GUI order") && s.contains("(war_taxes)") || s.starts_with("command #") && s.contains("\"FRA\""))
        .collect();
    let failed = || format!("expected one war tax order queued during the hold and executed after it, got {events:?}");
    let [held, queued, captured, resumed, after @ ..] = events.as_slice() else { return Err(failed()) };
    let ticket = queued
        .strip_prefix("drawing: queued GUI order ")
        .and_then(|s| s.strip_suffix(" (war_taxes)"))
        .and_then(|s| s.parse::<u64>().ok())
        .ok_or_else(failed)?;
    if *held != format!("gui tour: held batch {batch}")
        || *captured != format!("gui tour: captured {} stops on batch {batch}", ROUTE.len())
        || *resumed != format!("gui tour: resumed batch {batch}")
        || after.iter().filter(|s| !s.starts_with("command #")).copied().collect::<Vec<_>>() != [format!("drawing: GUI order {ticket} (war_taxes) posted")]
        || !after.iter().any(|s| s.starts_with("command #") && s.contains("dummy=\"FRA\""))
    {
        return Err(failed());
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Region {
    name: &'static str,
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

const fn region(name: &'static str, left: u32, top: u32, right: u32, bottom: u32) -> Region {
    Region { name, left, top, right, bottom }
}

impl Region {
    fn difference(self, a: &Frame, b: &Frame) -> f64 {
        a.region_diff_ratio(b, self.left, self.top, self.right, self.bottom, 75).unwrap_or(1.0)
    }

    fn count(self, frame: &Frame, color: impl Fn(&[u8]) -> bool) -> usize {
        if frame.width < self.right || frame.height < self.bottom {
            return 0;
        }
        (self.top..self.bottom).flat_map(|y| self.left_range(y, frame.width)).filter(|i| color(&frame.bgr[i * 3..][..3])).count()
    }

    fn green(self, frame: &Frame) -> usize {
        self.count(frame, |p| p[1] > 93 && p[1] > p[0].max(p[2]).saturating_add(38))
    }

    fn left_range(self, y: u32, width: u32) -> std::ops::Range<usize> {
        (y * width + self.left) as usize..(y * width + self.right) as usize
    }
}

const COURT: &[Region] = &[region("king", 33, 257, 198, 285), region("heir", 37, 324, 216, 343), region("monarch power", 402, 447, 520, 700)];
const ECONOMY_FIELDS: &[Region] = &[
    region("income", 207, 518, 246, 537),
    region("expenses", 451, 542, 489, 560),
    region("balance", 412, 588, 484, 618),
    region("loan amount", 339, 650, 370, 669),
];
const DIPLOMACY: &[Region] = &[region("ruler", 98, 313, 254, 334), region("country list", 318, 560, 438, 652), region("opinions", 447, 560, 505, 652)];
const ECONOMY_BUTTONS: &[Region] = &[
    region("take loan", 286, 641, 337, 678),
    region("repay loan", 399, 641, 436, 678),
    region("repay all", 445, 641, 482, 678),
    region("bankruptcy", 491, 641, 528, 678),
];
// All three fleurs-de-lis are inside the blue field. The glow around
// the shield changes with the pointer and is measured separately.
const ARMS: Region = region("French arms", 25, 290, 57, 324);
const SHIELD_FRAME: Region = region("shield with glow", 20, 283, 65, 338);

fn french_arms(reference: &Frame, shown: &Frame, record: &mut Value) -> bool {
    let inner = ARMS.difference(reference, shown);
    let area = |r: Region| f64::from((r.right - r.left) * (r.bottom - r.top));
    let rim = (SHIELD_FRAME.difference(reference, shown) * area(SHIELD_FRAME) - inner * area(ARMS)) / (area(SHIELD_FRAME) - area(ARMS));
    let gold = ARMS.count(shown, |p| p[2] > 130 && p[1] > 100 && p[2] > p[0].saturating_add(48));
    let blue = ARMS.count(shown, |p| p[0] > 90 && p[0] > p[2].saturating_add(45));
    record["shield"] = json!({"arms_difference":inner,"rim_difference":rim,"blue":blue,"gold":gold});
    inner <= 0.035 && gold > 100 && blue > 300
}

const CHECK: Region = region("war tax check mark", 60, 659, 85, 680);
const BODY: Region = region("panel", 12, 305, 538, 700);
// The right half stays the same on all three pages, clear of the tab
// selection, the shield tooltip and the close button.
const TABS: Region = region("tabs", 282, 176, 527, 214);

#[derive(Serialize)]
struct Closure {
    map_difference: f64,
    panel_difference: f64,
    tabs_difference: f64,
    visible: bool,
}

impl Closure {
    fn measure(start: &Frame, open: &Frame, end: &Frame) -> Self {
        // The country labels still fade out as province names fade in,
        // and cloud shadows move. Count large changes for the map only.
        let map_difference = start.region_diff_ratio(end, BODY.left, BODY.top, BODY.right, BODY.bottom, 190).unwrap_or(1.0);
        Self {
            map_difference,
            panel_difference: BODY.difference(open, end),
            tabs_difference: TABS.difference(open, end),
            visible: start.stats().is_not_blank() && end.stats().is_not_blank(),
        }
    }

    fn closed(&self) -> bool {
        self.visible && self.map_difference < 0.10 && self.panel_difference > 0.20 && self.tabs_difference > 0.12
    }
}

fn compare(reference: &Path, held: &Path, record: &mut Value) -> Played<()> {
    let mut failures = vec![];
    for (name, fields) in [("1", COURT), ("2", ECONOMY_FIELDS), ("3", DIPLOMACY), ("4", ECONOMY_FIELDS), ("5", ECONOMY_FIELDS), ("reopened", ECONOMY_FIELDS)] {
        let file = format!("{name}.png");
        let expected = screenshot(&reference.join(&file))?;
        let actual = screenshot(&held.join(&file))?;
        if name == "3" && !french_arms(&expected, &actual, record) {
            failures.push(format!("wrong French shield: {}", record["shield"]));
        }
        if matches!(name, "2" | "4" | "5" | "reopened") {
            for button in ECONOMY_BUTTONS {
                record["button_differences"][name][button.name] = json!(button.difference(&expected, &actual));
            }
        }
        // A missing value is a small fraction of a window. Test each
        // field separately, clear of tab tooltips and animated controls.
        for field in fields {
            let diff = field.difference(&expected, &actual);
            record["differences"][name][field.name] = json!(diff);
            if diff > 0.035 {
                failures.push(format!("{name} {} differs by {diff:.3}", field.name));
            }
        }
        if matches!(name, "4" | "5" | "reopened") {
            let native = CHECK.green(&expected);
            let shown = CHECK.green(&actual);
            record["check_pixels"][name] = json!({"reference":native,"held":shown});
            // The live game raises taxes immediately. The other game
            // cannot execute this order until the simulation resumes.
            if (native >= 60) != (name != "4") || (shown >= 60) != (name == "reopened") {
                failures.push(format!("{name} war tax check mark: reference={native}, held={shown}"));
            }
        }
    }
    // Compare the exposed map to each process's own starting view so
    // animation or map drawing differences cannot stand in for closing.
    for (name, dir) in [("reference", reference), ("held", held)] {
        let start = screenshot(&dir.join("0.png"))?;
        let end = screenshot(&dir.join("6.png"))?;
        let closure = Closure::measure(&start, &screenshot(&dir.join("5.png"))?, &end);
        record["closed"][name] = json!(closure);
        if !closure.closed() {
            failures.push(format!("{name}: the map did not return after closing ({})", record["closed"][name]));
        }
        let mut previous = start;
        for index in 1..=4 {
            let panel = screenshot(&dir.join(format!("{index}.png")))?;
            if BODY.difference(&previous, &panel) < 0.2 {
                failures.push(format!("{name}: click {index} did not switch panels"));
            }
            previous = panel;
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(Stop::Failed(failures.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<Submission> {
        (0..ROUTE.len())
            .map(|index| {
                let step = index as u64;
                Submission {
                    index,
                    sequence: 43,
                    batch: 7,
                    submitted: step * 100 + 90,
                    started_us: step * 1_000_000,
                    handled_us: step * 1_000_000 + 100,
                    captured_us: step * 1_000_000 + 500_000,
                    handled_frame: step * 100,
                    input: step,
                }
            })
            .collect()
    }

    #[test]
    fn one_hold_must_span_the_entire_script_and_end_before_the_order() {
        let mut messages = [
            "gui tour: held batch 7".to_string(),
            "drawing: queued GUI order 9 (war_taxes)".into(),
            format!("gui tour: captured {} stops on batch 7", ROUTE.len()),
            "gui tour: resumed batch 7".into(),
            "drawing: GUI order 9 (war_taxes) posted".into(),
            "command #0 id 30 raise_war_taxes: raise_war_taxes={ members={ dummy=\"FRA\" dummy=yes } }".into(),
        ];
        assert_eq!(verify(&samples(), &messages), Ok(()));
        let reject = |change: fn(&mut Submission)| {
            let mut frames = samples();
            change(&mut frames[3]);
            assert!(verify(&frames, &messages).is_err());
        };
        reject(|f| f.sequence += 1);
        reject(|f| f.batch += 1);
        reject(|f| f.input -= 1);
        reject(|f| f.handled_frame = f.submitted - WAIT_FRAMES);
        reject(|f| f.captured_us = f.handled_us);
        messages.swap(3, 5);
        assert!(verify(&samples(), &messages).is_err());
        messages.swap(3, 5);
        messages.swap(1, 2);
        assert!(verify(&samples(), &messages).is_err());
    }

    #[test]
    fn maintenance_must_bracket_the_single_tax_command_even_without_slider_input() {
        let change = |kind: &str| command_log::Command { tid: 7, kind: kind.into(), text: "id 1 sender=1 country=\"FRA\" slider=0.100 }".into() };
        let mut commands = Vec::from(MAINTENANCE.map(change));
        commands.push(command_log::Command { tid: 7, kind: TAX.into(), text: "id 5 sender=1 members={ dummy=\"FRA\" dummy=yes } }".into() });
        commands.extend(MAINTENANCE.map(change));
        let mut log = Log { owner: 7, commands };
        let reference = french_orders(&log).unwrap();
        log.commands[0].text = log.commands[0].text.replace("0.100", "0.500");
        assert!(command_log::compare(&reference, &french_orders(&log).unwrap()).is_err());
        log.commands.swap(3, 4);
        assert!(french_orders(&log).is_err());
        log.commands.swap(3, 4);
        log.commands.push(change(MAINTENANCE[0]));
        assert!(french_orders(&log).is_err());
        log.commands.pop();
        log.commands.pop();
        assert!(french_orders(&log).is_err());
    }

    #[test]
    fn the_glow_can_change_but_a_blank_or_different_shield_fails() {
        let blank = Frame { width: 80, height: 340, frame_width: 80, frame_height: 340, bgr: vec![0; 80 * 340 * 3] };
        let mut arms = blank.clone();
        for y in ARMS.top..ARMS.bottom {
            for (x, i) in ARMS.left_range(y, arms.width).enumerate() {
                let color = if x % 4 == 0 { [15, 140, 180] } else { [160, 80, 20] };
                arms.bgr[3 * i..][..3].copy_from_slice(&color);
            }
        }
        let mut shown = arms.clone();
        for i in SHIELD_FRAME.left_range(SHIELD_FRAME.top, shown.width) {
            shown.bgr[3 * i..][..3].fill(255);
        }
        let mut record = json!({});
        assert!(french_arms(&arms, &shown, &mut record));
        assert!(record["shield"]["rim_difference"].as_f64().unwrap() > 0.0);
        for y in ARMS.top..ARMS.bottom {
            let row = ARMS.left_range(y, shown.width);
            shown.bgr[3 * row.start..3 * row.end].rotate_left(3);
        }
        assert!(!french_arms(&arms, &shown, &mut record));
        assert!(!french_arms(&arms, &blank, &mut record));
        assert!(!french_arms(&blank, &blank, &mut record));
    }

    #[test]
    fn closing_requires_the_map_and_removes_both_the_panel_and_tabs() {
        let blank = Frame { width: 560, height: 720, frame_width: 560, frame_height: 720, bgr: vec![0; 560 * 720 * 3] };
        let mut map = blank.clone();
        for pixel in map.bgr.chunks_exact_mut(3).step_by(2) {
            pixel.fill(140);
        }
        let mut open = map.clone();
        let paint = |frame: &mut Frame, area: Region| {
            for y in area.top..area.bottom {
                for i in area.left_range(y, frame.width) {
                    frame.bgr[i * 3..][..3].fill(230);
                }
            }
        };
        paint(&mut open, BODY);
        paint(&mut open, TABS);
        assert!(Closure::measure(&map, &open, &map).closed());
        assert!(!Closure::measure(&map, &open, &blank).closed());
        assert!(!Closure::measure(&map, &open, &open).closed());
        let mut wrong_page = map.clone();
        paint(&mut wrong_page, TABS);
        paint(&mut wrong_page, DIPLOMACY[2]);
        assert!(!Closure::measure(&map, &open, &wrong_page).closed());
    }

    #[test]
    fn a_small_value_cannot_disappear_into_the_background() {
        let mut panel = Frame { width: 560, height: 720, frame_width: 560, frame_height: 720, bgr: vec![0; 560 * 720 * 3] };
        let blank = panel.clone();
        let field = ECONOMY_FIELDS[0];
        for y in 520..533 {
            for i in field.left_range(y, panel.width).step_by(4) {
                panel.bgr[3 * i + 1] = 180;
            }
        }
        assert!(BODY.difference(&panel, &blank) < 0.001);
        assert!(field.difference(&panel, &blank) > 0.035);
        assert_eq!(CHECK.green(&panel), 0);
    }
}
