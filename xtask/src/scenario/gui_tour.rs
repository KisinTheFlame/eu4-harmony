//! Compare native and held navigation on previously visited country pages.
pub(super) mod hosts;
#[cfg(test)]
pub(super) mod test_mod;
pub(super) mod trace;
use super::{
    camera_tour,
    command_log::{self, Log, Mode},
    days_between,
    logs::Mark,
    visual::{read_table, screenshot, Frame},
    Build, Game, Parameter, Parameters, Played, Stop, TypedScenario,
};
use eu4_harmony_logging::CORE;
use eu4_harmony_remote::{
    economy::{EconomyAction, EconomyOption, EconomyRequest},
    input::{InputRequest, Keys},
    menu::MenuRequest,
    questions::{Question, QuestionRequest},
    screenshot::{Screenshot, ScreenshotRequest},
    script::{Scope, ScriptRequest},
    session::Session,
    time::TimeRequest,
    CountryTag, Date,
};
use hosts::{move_to, settle, visit, NEUTRAL, SLIDER};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use trace::PublicationTrace;

pub struct GuiTour;

#[derive(Clone, Copy)]
pub(super) struct Click {
    pub(super) x: u32,
    pub(super) y: u32,
}

// Vanilla countryview_tabs at the test game's default UI scale. The
// country window takes 300 ms to slide in from the left.
pub(super) const SHIELD: Click = Click { x: 51, y: 53 };
pub(super) const ECONOMY: Click = Click { x: 140, y: 190 };
pub(super) const MISSIONS_TAB: Click = Click { x: 292, y: 190 };
const PREVIEW_BRANCH_1: Click = Click { x: 566, y: 283 };
pub(super) const CLOSE: Click = Click { x: 532, y: 157 };
pub(super) const RAISE: Click = Click { x: 68, y: 660 };
const DURING_SAVE: &[Option<Click>] = &[None, Some(RAISE), None];
const ROUTE: &[Option<Click>] = &[None, Some(SHIELD), Some(ECONOMY), Some(MISSIONS_TAB), Some(PREVIEW_BRANCH_1), Some(ECONOMY), Some(RAISE), Some(CLOSE)];
const SETTLE_MS: u64 = 450;
const WAIT_FRAMES: u64 = 2;
pub(super) const FRANCE: CountryTag = CountryTag(*b"FRA");
pub(super) const MAINTENANCE: [&str; 4] = ["change_colonial_maintenance", "root_out_corruption_command", "change_missionary_maintenance", "change_maintenance"];
pub(super) const TAX: &str = "raise_war_taxes";

fn options(mode: Mode, route: &[Option<Click>]) -> String {
    let mut settings = trace::options(mode, &[]) + "fixed-rng-seed = 111444\n";
    if matches!(mode, Mode::Simulation) {
        let stops = route
            .iter()
            .map(|click| {
                let input = click.map_or_else(String::new, |Click { x, y }| format!(", input={{click={{x={x},y={y}}}}}"));
                format!("{{frames={WAIT_FRAMES}, ms={SETTLE_MS}{input}}}")
            })
            .collect::<Vec<_>>();
        settings.push_str(&format!("gui-tour = [{}]\n", stops.join(", ")));
    }
    settings
}

// Leaving Economy submits all four maintenance settings even without
// moving a slider. The first exit switches tabs, the second closes the
// panel. A later batch can allocate different command IDs in between.
fn french_commands(log: &Log) -> Played<Vec<String>> {
    let mut kinds = vec![];
    let mut orders = vec![];
    for c in &log.commands {
        let kind = c.kind.as_str();
        if !MAINTENANCE.contains(&kind) && kind != TAX && kind != "click_custom_button" {
            continue;
        }
        if !c.text.contains("\"FRA\"") {
            continue;
        }
        let Some(payload) = c.text.strip_prefix("sender=").or_else(|| c.text.split_once(" sender=").map(|(_, p)| p)) else {
            return Err(Stop::Failed(format!("unexpected French command: {}", c.text)));
        };
        if !trace::player_command(&c.text, "FRA")
            || c.tid != log.owner
            || kind == TAX && !c.text.contains("members={ dummy=\"FRA\" dummy=yes }")
            || kind == "click_custom_button" && !trace::country_button(&c.text, "FRA", "preview_branch_batch_1_missions_1", "FRA")
        {
            return Err(Stop::Failed(format!("unexpected French command: {}", c.text)));
        }
        kinds.push(kind);
        orders.push(format!("{kind} sender={payload}"));
    }
    if kinds != [MAINTENANCE.as_slice(), &["click_custom_button", TAX], &MAINTENANCE].concat() {
        return Err(Stop::Failed(format!("expected maintenance, mission preview, war taxes, maintenance, got {kinds:?}")));
    }
    Ok(orders)
}

fn england(game: &mut Game) -> Played<f64> {
    let log = game.user()?.game_logs().join("game.log");
    let offset = fs::metadata(&log).map_or(0, |m| m.len() as usize);
    game.console("economy ENG")?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let bytes = fs::read(&log).map_err(io)?;
        if let Some(value) = bytes.get(offset..).and_then(|b| trace::parse_latest_country_expenses(&String::from_utf8_lossy(b), "England")) {
            return Ok(value);
        }
        game.check(Instant::now() < deadline, "missing fresh English expense statistics")?;
        std::thread::sleep(Duration::from_millis(80));
    }
}

use std::collections::BTreeMap;
#[derive(Serialize, Deserialize)]
struct Pixels {
    reference: usize,
    held: usize,
}
#[derive(Serialize, Deserialize)]
struct Run {
    date: Date,
    owner: u32,
    expenses: Expenses,
    commands: usize,
}
#[derive(PartialEq, Serialize, Deserialize)]
struct Expenses {
    economy_open: f64,
    missions_tab: f64,
}

fn prepare(game: &mut Game) -> Played<Expenses> {
    let () = game.ask_as_game(&ScriptRequest::FireEvent { scope: Scope::Country(FRANCE), id: "qa_custom_gui.1".into() })?;
    visit(game, SHIELD)?;
    visit(game, ECONOMY)?;
    visit(game, SLIDER)?;
    let economy_open = england(game)?;
    visit(game, Click { x: 492, y: 506 })?;
    visit(game, MISSIONS_TAB)?;
    let missions_tab = england(game)?;
    game.check((economy_open - missions_tab).abs() > 0.01, format!("England's expenses did not change: {economy_open}, {missions_tab}"))?;
    visit(game, CLOSE)?;
    move_to(game, NEUTRAL)?;
    settle();
    Ok(Expenses { economy_open, missions_tab })
}

fn begin(game: &mut Game, settings: String) -> Played<Date> {
    game.options(Some(settings));
    game.restart()?;
    let session: Session = game.ask(&MenuRequest::Start { country: Some(FRANCE) })?;
    game.check(!session.observing && session.player == Some(FRANCE), format!("expected France, got {session:?}"))?;
    let () = game.ask(&TimeRequest::Pause {})?;
    let () = game.ask(&TimeRequest::SetSpeed { speed: 5 })?;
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

pub(super) fn check_taxes(game: &mut Game, raised: bool) -> Played<()> {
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
    if let Some(point) = click {
        hosts::click(game, point)?;
    }
    std::thread::sleep(Duration::from_millis(SETTLE_MS));
    let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: None })?;
    fs::write(path, shot.image.bytes).map_err(io)
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Record {
    #[serde(skip_serializing_if = "Option::is_none")]
    main: Option<Run>,
    #[serde(skip_serializing_if = "Option::is_none")]
    simulation: Option<Run>,
    #[serde(skip_serializing_if = "Option::is_none")]
    date: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    after: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    save_bytes: Option<u64>,
    frames: Vec<Submission>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    camera: Vec<camera_tour::Submission>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    differences: BTreeMap<String, BTreeMap<String, f64>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    preview_pixels: BTreeMap<String, Pixels>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    check_pixels: BTreeMap<String, Pixels>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    closed: BTreeMap<String, Closure>,
}

impl TypedScenario for GuiTour {
    type Record = Record;
    fn name(&self) -> &'static str {
        "gui-tour"
    }

    fn about(&self) -> &'static str {
        "compare Economy, Missions and custom controls across held navigation and changes of scope"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn mods(&self, _: &Parameters) -> Vec<PathBuf> {
        vec![crate::repo().join("xtask/src/scenario/mods/qa-custom-gui")]
    }

    fn minutes(&self) -> u32 {
        4
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[Parameter {
            name: "handoff",
            default: "false",
            about: "raise war taxes during an autosave and cross the seam on the same world in the next command batch",
        }]
    }

    fn play_record(&self, game: &mut Game, parameters: &Parameters, record: &mut Record) -> Played<()> {
        if parameters.flag("handoff")? {
            return handoff(game, record);
        }
        let user = game.user()?;
        let out = user.logs().join("gui-tour");
        let reference = out.join("reference");
        let held = out.join("held");
        let _ = fs::remove_dir_all(&out);
        let _ = fs::remove_dir_all(user.path().join("gui-tour"));
        fs::create_dir_all(&reference).map_err(io)?;
        let mut native = vec![];
        for mode in [Mode::Main, Mode::Simulation] {
            let mark = Mark::of(&user);
            let date = begin(game, options(mode, ROUTE))?;
            let expenses = prepare(game)?;
            // Command numbering and the owner announcement belong to the process.
            let prefix = mode.read(&mark.since(&user.core_log()))?.commands.len();
            let tour_mark = Mark::of(&user);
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
            settle();
            let events = tour_mark.messages(&user.core_log(), CORE);
            let mut log = mode.read(&mark.since(&user.core_log()))?;
            game.check(log.commands.len() >= prefix, "command log lost its initial entries")?;
            log.commands.drain(..prefix);
            let orders = french_commands(&log)?;
            let commands = trace::stream(&log, 1)?;
            let slot = match mode {
                Mode::Main => &mut record.main,
                Mode::Simulation => &mut record.simulation,
            };
            *slot = Some(Run { date: now, owner: log.owner, expenses, commands: commands.len() });
            visit(game, SHIELD)?;
            capture(game, Some(ECONOMY), &path.join("reopened.png"))?;
            check_taxes(game, true)?;
            hosts::verify_custom_gui_hosts(game, mode, path)?;
            game.return_to_menu()?;
            game.end();
            let messages = mark.messages(&user.core_log(), CORE);
            // Nine commands during the hold, then six button commands and
            // one more on the newly selected province in simulation mode.
            PublicationTrace::parse(&messages).audit(mode, &messages, 9 + 6 + usize::from(matches!(mode, Mode::Simulation))).map_err(Stop::Failed)?;
            match mode {
                Mode::Main => native = orders,
                Mode::Simulation => {
                    game.check(
                        record.main.as_ref().zip(record.simulation.as_ref()).is_some_and(|(a, b)| a.expenses == b.expenses),
                        "English expense amounts differ",
                    )?;
                    command_log::compare(&native, &orders)?;
                    let frames: Vec<Submission> = read_table(&held.join("frames.tsv"))?;
                    record.frames = frames;
                    let frames = &record.frames;
                    verify_stops(frames, ROUTE).map_err(Stop::Failed)?;
                    verify_hold(&events, "batch", frames[0].batch, frames.len(), 9).map_err(Stop::Failed)?;
                    compare(&reference, &held, record)?;
                }
            }
        }
        Ok(())
    }

    fn report_record(&self, record: &Record) -> Vec<String> {
        record
            .frames
            .iter()
            .map(|row| {
                format!(
                    "- Stop {} on publication {}, batch {}, frame {}. Input {} handled at {} us, captured at {} us.",
                    row.index, row.sequence, row.batch, row.submitted, row.input, row.handled_us, row.captured_us
                )
            })
            .collect()
    }
}

fn handoff(game: &mut Game, record: &mut Record) -> Played<()> {
    let user = game.user()?;
    let mark = Mark::of(&user);
    let settings = options(Mode::Simulation, DURING_SAVE) + "gui-during-save = true\n" + &camera_tour::after_save_settings();
    let out = user.logs().join("gui-tour");
    let _ = fs::remove_dir_all(&out);
    let _ = fs::remove_dir_all(user.path().join("gui-tour"));
    let _ = fs::remove_dir_all(user.path().join("camera-tour"));
    let date = begin(game, settings)?;
    fs::create_dir_all(&out).map_err(io)?;
    let () = game.ask(&TimeRequest::SetSpeed { speed: 1 })?;
    camera_tour::start_at_paris(game)?;
    capture(game, Some(SHIELD), &out.join("court.png"))?;
    capture(game, Some(ECONOMY), &out.join("economy.png"))?;
    let hold_mark = Mark::of(&user);
    let gui = user.path().join("gui-tour");
    let camera = user.path().join("camera-tour");
    for folder in [&gui, &camera] {
        fs::create_dir_all(folder).map_err(io)?;
        fs::write(folder.join("start"), []).map_err(io)?;
    }
    let () = game.ask(&TimeRequest::Resume {})?;
    game.console("autosave")?;
    // No remote world request during either hold.
    let deadline = Instant::now() + Duration::from_secs(70);
    loop {
        let messages = mark.messages(&user.core_log(), CORE);
        if let Some(error) = messages.iter().find(|s| s.starts_with("gui tour: failed") || s.starts_with("camera tour: failed")) {
            return Err(Stop::Failed(error.clone()));
        }
        if messages.iter().any(|s| s.starts_with("camera tour: completed")) {
            break;
        }
        if Instant::now() > deadline {
            return Err(Stop::Failed("no command batch after the autosave".into()));
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    let () = game.ask(&TimeRequest::Pause {})?;
    check_taxes(game, true)?;
    let saved = user.save_games().join("autosave.eu4").metadata().map_err(io)?.len();
    let after = game.session()?.date;
    settle();
    let events = hold_mark.messages(&user.core_log(), CORE);
    game.return_to_menu()?;
    game.end();
    fs::rename(gui, out.join("save")).map_err(io)?;
    fs::rename(camera, out.join("camera")).map_err(io)?;
    let frames: Vec<Submission> = read_table(&out.join("save/frames.tsv"))?;
    record.frames = frames;
    record.date = Some(date);
    record.after = Some(after);
    record.save_bytes = Some(saved);
    let frames = &record.frames;
    let crossing = camera_tour::after_save(&out.join("camera"), &mut record.camera)?;
    let log = Mode::Simulation.read(&mark.since(&user.core_log()))?;
    let french: Vec<_> = log.commands.iter().filter(|c| c.kind == TAX && c.text.contains("\"FRA\"")).collect();
    game.check(
        saved > 0 && matches!(french.as_slice(), [c] if c.kind == TAX && c.tid == log.owner && c.text.contains("sender=1 members={ dummy=\"FRA\" dummy=yes }")),
        "expected one French war tax command on the simulation thread and a written save",
    )?;
    let messages = mark.messages(&user.core_log(), CORE);
    PublicationTrace::parse(&messages).audit(Mode::Simulation, &messages, 1).map_err(Stop::Failed)?;
    verify_handoff(frames, &crossing, &events).map_err(Stop::Failed)
}

fn verify_hold(events: &[String], kind: &str, id: u64, count: usize, min: usize) -> Result<usize, String> {
    let unique = |target: String| {
        let mut hits = events.iter().enumerate().filter(|(_, s)| **s == target);
        let first = hits.next().ok_or_else(|| format!("missing {target}"))?.0;
        if hits.next().is_some() {
            return Err(format!("duplicate {target}"));
        }
        Ok(first)
    };
    let held = unique(format!("gui tour: held {kind} {id}"))?;
    let captured = unique(format!("gui tour: captured {count} stops on {kind} {id}"))?;
    let resumed = unique(format!("gui tour: resumed {kind} {id}"))?;
    if !(held < captured && captured < resumed) || events[held..resumed].iter().any(|s| s.starts_with("command #")) {
        return Err(format!("interrupted {kind} hold {id}"));
    }
    let trace = PublicationTrace::parse(events);
    trace.verify_hold(held, resumed, min)?;
    Ok(resumed)
}

fn verify_handoff(frames: &[Submission], crossing: &camera_tour::Crossing, events: &[String]) -> Result<(), String> {
    verify_stops(frames, DURING_SAVE)?;
    let save = frames[0].batch;
    let resumed = verify_hold(events, "save", save, frames.len(), 1)?;
    let done = events.iter().position(|s| s == &format!("camera tour: completed {} stops", crossing.stops));
    let tax = events.iter().position(|s| s.starts_with("command #") && s.contains("raise_war_taxes:"));
    if crossing.batch <= save
        || crossing.sequence < frames[0].sequence
        || crossing.first_submission <= frames.last().unwrap().submitted
        || !matches!((done,tax),(Some(d),Some(t)) if resumed<d && d<t)
    {
        return Err("expected camera submissions after the save and before war taxes".into());
    }
    Ok(())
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

fn verify_stops(frames: &[Submission], route: &[Option<Click>]) -> Result<(), String> {
    if frames.len() != route.len() {
        return Err(format!("expected {} GUI stops, got {}", route.len(), frames.len()));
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
            || if route[index].is_some() { f.input <= previous_input } else { f.input != 0 }
        {
            return Err(format!("stop {index} changed generation, missed input or captured too early: {f:?}"));
        }
        previous_time = f.captured_us;
        previous_frame = f.submitted;
        previous_input = f.input;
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

const ECONOMY_FIELDS: &[Region] = &[
    region("income", 207, 518, 246, 537),
    region("expenses", 451, 542, 489, 560),
    region("balance", 412, 588, 484, 618),
    region("loan amount", 339, 650, 370, 669),
];
const MISSIONS: &[Region] = &[region("mission previews", 545, 220, 588, 350), region("qa missions custom gui", 600, 220, 672, 296)];
const MISSIONS_AFTER_PREVIEW: &[Region] = &[region("unselected mission preview", 545, 308, 588, 350), region("qa missions custom gui", 600, 220, 672, 296)];
const PREVIEW_CHECK: Region = region("mission preview highlight", 545, 220, 588, 305);
const ECONOMY_BUTTONS: &[Region] = &[
    region("take loan", 286, 641, 337, 678),
    region("repay loan", 399, 641, 436, 678),
    region("repay all", 445, 641, 482, 678),
    region("bankruptcy", 491, 641, 528, 678),
];
const CHECK: Region = region("war tax check mark", 60, 659, 85, 680);
const BODY: Region = region("panel", 12, 305, 538, 700);
const TABS: Region = region("tabs", 282, 176, 527, 214);

#[derive(Serialize, Deserialize)]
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

fn compare(reference: &Path, held: &Path, record: &mut Record) -> Played<()> {
    let mut failures = vec![];
    let economy = [ECONOMY_FIELDS, ECONOMY_BUTTONS, &[region("qa custom gui", 552, 220, 668, 256)]].concat();
    for (name, fields) in [
        ("1", MISSIONS),
        ("2", &economy),
        ("3", MISSIONS),
        ("4", MISSIONS_AFTER_PREVIEW),
        ("5", &economy),
        ("6", &economy),
        ("reopened", &economy),
        ("frame_one", &[hosts::BUTTON]),
        ("frame_two", &[hosts::BUTTON]),
        ("hover_main", &[hosts::HOVER_MAIN]),
        ("hover_delayed", &[hosts::HOVER_DELAYED]),
        ("shortcut", &[hosts::SHORTCUT]),
    ] {
        let file = format!("{name}.png");
        let expected = screenshot(&reference.join(&file))?;
        let actual = screenshot(&held.join(&file))?;
        // A missing value is a small fraction of a window. Test each
        // field separately, clear of tab tooltips and animated controls.
        for field in fields {
            let diff = field.difference(&expected, &actual);
            record.differences.entry(name.into()).or_default().insert(field.name.into(), diff);
            if diff > 0.035 {
                failures.push(format!("{name} {} differs by {diff:.3}", field.name));
            }
        }
        if matches!(name, "3" | "4") {
            let native = PREVIEW_CHECK.green(&expected);
            let shown = PREVIEW_CHECK.green(&actual);
            record.preview_pixels.insert(name.into(), Pixels { reference: native, held: shown });
            // The live game selects the mission preview branch immediately,
            // whereas the held batch cannot execute click_custom_button until
            // the simulation resumes.
            if (native >= 200) != (name == "4") || shown >= 60 {
                failures.push(format!("{name} mission preview highlight: reference={native}, held={shown}"));
            }
        }
        if matches!(name, "5" | "6" | "reopened") {
            let native = CHECK.green(&expected);
            let shown = CHECK.green(&actual);
            record.check_pixels.insert(name.into(), Pixels { reference: native, held: shown });
            // The live game raises taxes immediately. The other game
            // cannot execute this command until the simulation resumes.
            if (native >= 60) != (name != "5") || (shown >= 60) != (name == "reopened") {
                failures.push(format!("{name} war tax check mark: reference={native}, held={shown}"));
            }
        }
    }
    // Compare the exposed map to each process's own starting view so
    // animation or map drawing differences cannot stand in for closing.
    for (name, dir) in [("reference", reference), ("held", held)] {
        let start = screenshot(&dir.join("0.png"))?;
        let end = screenshot(&dir.join("7.png"))?;
        let closure = Closure::measure(&start, &screenshot(&dir.join("6.png"))?, &end);
        if !closure.closed() {
            failures.push(format!("{name}: the map did not return after closing ({})", json!(closure)));
        }
        record.closed.insert(name.into(), closure);
        let mut previous = start;
        for index in 1..=5 {
            let panel = screenshot(&dir.join(format!("{index}.png")))?;
            if index != 4 && BODY.difference(&previous, &panel) < 0.2 {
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

pub(super) fn held_liveness(game: &mut Game) -> Played<Value> {
    use eu4_harmony_remote::performance::{PerformanceRequest, Report};
    let user = game.user()?;
    let mark = Mark::of(&user);
    let settings = options(Mode::Simulation, ROUTE) + "[performance]\nenabled = true\n";
    let folder = user.path().join("gui-tour");
    let archived = user.logs().join("gui-tour-liveness");
    let _ = fs::remove_dir_all(&folder);
    let _ = fs::remove_dir_all(&archived);
    begin(game, settings)?;
    prepare(game)?;
    fs::create_dir_all(&folder).map_err(io)?;
    let () = game.ask(&PerformanceRequest::Begin { seconds: 15, input_probe: None })?;
    let hold = Mark::of(&user);
    fs::write(folder.join("start"), []).map_err(io)?;
    game.advance(1)?;
    fs::rename(&folder, &archived).map_err(io)?;
    let report: Report = game.ask(&PerformanceRequest::End {})?;
    let frames: Vec<Submission> = read_table(&archived.join("frames.tsv"))?;
    verify_stops(&frames, ROUTE).map_err(Stop::Failed)?;
    verify_hold(&hold.messages(&user.core_log(), CORE), "batch", frames[0].batch, frames.len(), 9).map_err(Stop::Failed)?;
    let mut rates = vec![];
    for frame in &frames {
        let us = frame.captured_us - frame.started_us;
        game.check(us <= 1_500_000, format!("stalled held submission: {frame:?}"))?;
        rates.push((frame.submitted - frame.handled_frame) as f64 * 1e6 / us as f64);
    }
    game.check(report.observed.successful_submissions >= frames.len() as u64 && rates.iter().all(|v| *v > 0.), "missing held submissions")?;
    trace::finish(game, Mode::Simulation, mark, 9)?;
    Ok(json!({"frames":frames,"gui_fps":rates,"submissions":report.observed.successful_submissions}))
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
    fn hold_requires_unique_receipts_after_release_and_no_intervening_execution() {
        let mut frames = samples();
        verify_stops(&frames, ROUTE).unwrap();
        frames[4].sequence += 1;
        assert!(verify_stops(&frames, ROUTE).is_err());
        frames = samples();
        frames.truncate(3);
        frames[2].input = 0;
        let crossing = |batch| camera_tour::Crossing { batch, sequence: 44, first_submission: 377, stops: 5 };
        let events = [
            "gui tour: held save 7",
            "publication: order=1 status=queued orig=1",
            "gui tour: captured 3 stops on save 7",
            "gui tour: resumed save 7",
            "camera tour: completed 5 stops",
            "command #0 id 26 raise_war_taxes: ...",
            "tracking: order=1 incoming=2 exec=3 status=executed destroyed=1",
        ]
        .map(eu4_harmony_logging::redact);
        for batch in [8, 10] {
            verify_handoff(&frames, &crossing(batch), &events).unwrap();
        }
        assert!(verify_handoff(&frames, &crossing(7), &events).is_err());
        for (a, b) in [(1, 4), (2, 3), (4, 5), (2, 6)] {
            let mut bad = events.clone();
            bad.swap(a, b);
            assert!(verify_handoff(&frames, &crossing(10), &bad).is_err());
        }
        let mut bad = events.to_vec();
        bad.insert(2, events[5].clone());
        assert!(verify_handoff(&frames, &crossing(10), &bad).is_err());
    }

    #[test]
    fn preview_and_tax_must_separate_the_two_maintenance_groups() {
        let make = |kind: &str| command_log::Command { tid: 7, kind: kind.into(), text: "sender=1 country=\"FRA\"".into() };
        let mut commands = Vec::from(MAINTENANCE.map(make));
        let mut preview = make("click_custom_button");
        preview.text = r#"sender=1 members={ dummy="FRA" dummy="preview_branch_batch_1_missions_1" dummy="FRA" dummy=-1 }"#.into();
        commands.push(preview);
        commands.push(command_log::Command { tid: 7, kind: TAX.into(), text: "sender=1 members={ dummy=\"FRA\" dummy=yes }".into() });
        commands.extend(MAINTENANCE.map(make));
        let mut log = Log { owner: 7, commands };
        french_commands(&log).unwrap();
        for i in [3, 5, 8] {
            log.commands.swap(i, 4);
            assert!(french_commands(&log).is_err());
            log.commands.swap(i, 4);
        }
        log.commands[4].text = log.commands[4].text.replace("missions_1", "missions_12");
        assert!(french_commands(&log).is_err());
        log.commands[4].text = log.commands[4].text.replace("missions_12", "missions_1");
        log.commands[4].text = log.commands[4].text.replace("sender=1", "sender=11");
        assert!(french_commands(&log).is_err());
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
        paint(&mut wrong_page, ECONOMY_FIELDS[1]);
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
