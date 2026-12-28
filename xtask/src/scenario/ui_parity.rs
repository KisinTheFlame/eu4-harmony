//! Play one paused route in two fresh processes. Only the starting options
//! change. Keep the observations outside report.json so the runner can
//! render its short report without decoding two entire campaigns of UI.
use super::{logs::Mark, Build, Game, Parameter, Parameters, Played, Stop, TypedScenario};
use eu4_harmony_logging::CORE;
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    console::ConsoleRequest,
    input::{Button, Direction, InputRequest, Keys},
    menu::MenuRequest,
    native_ui::{
        GuiPoint, NativeElementSnapshot, NativeTooltipSnapshot, NativeUiRequest, NativeUiTree, NativeWindowEntry, ScreenRect, UnboundControlViolation,
    },
    questions::{Question, QuestionRequest},
    session::Session,
    time::{Time, TimeRequest},
    CountryTag, Date, ProvinceId,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

mod matrix;

pub struct UiParity;

const VANILLA: &str = "[test-switches]\ngame-paths = [\"drawing-thread\"]\nfixed-rng-seed = 111444\n";
const THREE_THREAD: &str = "[thread-boundary]\nenabled = true\n[test-switches]\nfixed-rng-seed = 111444\n";
const EARLY: &str = "test-regular-1444";
const MIDDLE: &str = "observer-1600.1.1";
const LATE: &str = "observer-1800.7.1";
const UI_STEP: Duration = Duration::from_secs(15);

#[derive(Default, Serialize, Deserialize)]
pub struct Record {
    vanilla_stops: usize,
    three_thread_stops: usize,
    discrepancies: usize,
    by_category: BTreeMap<String, usize>,
    timeouts: usize,
    hangs: usize,
    violations: usize,
    projection_failures: usize,
    unbound: usize,
    ledger: String,
}

impl TypedScenario for UiParity {
    type Record = Record;

    fn name(&self) -> &'static str {
        "ui-parity"
    }
    fn about(&self) -> &'static str {
        "compare open windows, controls, containers, and tooltips across the whole UI between vanilla single-thread and the three-thread architecture"
    }
    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }
    fn minutes(&self) -> u32 {
        45
    }
    fn saves(&self, _: &Parameters) -> Vec<String> {
        vec![EARLY.into(), MIDDLE.into(), LATE.into()]
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[
            Parameter {
                name: "enforce",
                default: "true",
                about: "fail when any UI window, container, control, or tooltip discrepancy is found between vanilla and three-thread mode",
            },
            Parameter { name: "max_hovers", default: "10", about: "maximum visible controls hovered per stop for tooltip comparison" },
            Parameter { name: "sessions", default: "all", about: "comma-separated session labels to run, or all" },
        ]
    }

    fn play_record(&self, game: &mut Game, parameters: &Parameters, record: &mut Record) -> Played<()> {
        let user = game.user()?;
        let sessions = parameters.text("sessions");
        let mut ledger = Ledger {
            game_dir: game.game_dir().ok().map(Path::to_path_buf),
            enforce: parameters.flag("enforce")?,
            max_hovers: parameters.number("max_hovers")? as usize,
            ..Default::default()
        };
        let mut result = play_run(game, ("vanilla", VANILLA, &sessions), ledger.max_hovers, &mut ledger.vanilla, &mut ledger.failures, None);
        if result.is_ok() {
            let mark = Mark::of(&user);
            result = play_run(
                game,
                ("three_thread", THREE_THREAD, &sessions),
                ledger.max_hovers,
                &mut ledger.three_thread,
                &mut ledger.failures,
                Some(&ledger.vanilla),
            );
            ledger.audit(mark.messages(&user.core_log(), CORE));
        }
        ledger.interrupted_run = result.as_ref().err().map(|why| format!("{why:?}"));
        ledger.discrepancies = diff_runs(&ledger.vanilla, &ledger.three_thread);
        let latest = crate::repo().join("target").join("scenarios").join("ui-parity-latest");
        *record = ledger.summary(&latest);
        // Try both destinations even if one cannot be written, before enforcing either gate.
        let kept = ledger.write(&user.logs());
        let stable = ledger.write(&latest);
        kept.and(stable)?;
        result?;
        ledger.check(record)
    }

    fn report_record(&self, r: &Record) -> Vec<String> {
        vec![
            format!(
                "Vanilla stops {}. Three-thread stops {}. Discrepancies {}. Settlement timeouts {}.",
                r.vanilla_stops, r.three_thread_stops, r.discrepancies, r.timeouts
            ),
            format!(
                "Process hangs {}. Thread boundary violations {}. Projection failures {}. Unbound controls {}.",
                r.hangs, r.violations, r.projection_failures, r.unbound
            ),
            format!("Full ledger in {}", r.ledger),
        ]
    }
}

type Run = BTreeMap<String, Capture>;

#[derive(Serialize)]
struct Capture {
    player: Option<CountryTag>,
    date: Date,
    navigation: Vec<Note>,
    settled_timed_out: bool,
    tree: NativeUiTree,
    tooltips: Vec<TooltipSample>,
}

#[derive(Serialize)]
struct Note {
    action: String,
    reason: String,
}

#[derive(Clone, Serialize)]
struct TooltipSample {
    window_path: String,
    control_name: String,
    control_kind: String,
    #[serde(flatten)]
    tip: NativeTooltipSnapshot,
}

impl TooltipSample {
    fn key(&self) -> (&str, &str, &str) {
        (&self.window_path, &self.control_name, &self.control_kind)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct HangRecord {
    mode: &'static str,
    save: &'static str,
    stop_id: String,
    reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct UnboundAtStop {
    stop_id: String,
    #[serde(flatten)]
    violation: UnboundControlViolation,
}

#[derive(Default, Serialize)]
struct Failures {
    process_hangs: Vec<HangRecord>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    unsettled_stops: BTreeSet<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    static_unbound: BTreeSet<UnboundAtStop>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rejected_tree: Option<NativeUiTree>,
}

#[derive(Default, Serialize)]
struct Ledger {
    #[serde(skip)]
    game_dir: Option<PathBuf>,
    enforce: bool,
    max_hovers: usize,
    interrupted_run: Option<String>,
    vanilla: Run,
    three_thread: Run,
    discrepancies: Vec<Difference>,
    #[serde(flatten)]
    failures: Failures,
    thread_boundary_violations: Vec<String>,
    projection_failures: Vec<String>,
    unbound_buttons: BTreeSet<String>,
}

const EXCLUDED_GUI_FILES: &[&str] = &[
    "backend.gui",
    "chat.gui",
    "contentview.gui",
    "credits.gui",
    "dlc_browser.gui",
    "eu3dialog.gui",
    "frontend.gui",
    "hotjoin.gui",
    "ingame_accountbadge.gui",
    "ingamelobby.gui",
    "language_selection.gui",
    "load_screen.gui",
    "matchmaking.gui",
    "matchmaking_chat.gui",
    "metaserver.gui",
    "nationdesignersave.gui",
    "nationdesignerview.gui",
    "news_banner.gui",
    "nudge.gui",
    "online_accountcreate_simple.gui",
    "options.gui",
    "playeraiprefs.gui",
    "pops_login.gui",
    "settings.gui",
    "social_view.gui",
    "startgamedialog.gui",
    "subscription_banner_view.gui",
    "subscription_message_view.gui",
    "tutorial.gui",
];

fn window_names(text: &str) -> Vec<&str> {
    use eu4_harmony_manifest::pdx::{child_blocks, direct_value, tokenize};
    let tokens = tokenize(text);
    let mut ranges = vec![(0, tokens.len())];
    let mut names = Vec::new();
    while let Some((start, end)) = ranges.pop() {
        for block in child_blocks(&tokens, start, end) {
            let key = tokens[block.key];
            if text[key.start..key.end].eq_ignore_ascii_case("windowType") {
                if let Some(name) = direct_value(text, &tokens, block, "name") {
                    names.push(name);
                }
            }
            ranges.push((block.open + 1, block.close));
        }
    }
    names
}

impl Ledger {
    fn write_window_coverage(&self, md: &mut impl Write, interface: &Path) -> io::Result<()> {
        let observed: BTreeSet<_> =
            self.vanilla.values().chain(self.three_thread.values()).flat_map(|stop| &stop.tree.windows).filter(|w| w.open).map(|w| w.name.as_str()).collect();
        let mut files = 0;
        let mut excluded = 0;
        let mut definitions = 0;
        let mut visited = 0;
        let mut missing = BTreeMap::<String, BTreeSet<String>>::new();
        for entry in fs::read_dir(interface)? {
            let path = entry?.path();
            if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("gui")) || !path.is_file() {
                continue;
            }
            let file = path.file_name().unwrap().to_string_lossy();
            if EXCLUDED_GUI_FILES.iter().any(|name| file.eq_ignore_ascii_case(name)) {
                excluded += 1;
                continue;
            }
            files += 1;
            let bytes = fs::read(path.as_path())?;
            for name in window_names(&String::from_utf8_lossy(&bytes)) {
                definitions += 1;
                if observed.contains(name) {
                    visited += 1;
                } else {
                    missing.entry(name.to_owned()).or_default().insert(file.to_string());
                }
            }
        }
        writeln!(md, "\n## Window coverage\n")?;
        writeln!(md, "Observed open by name in either run: {visited} of {definitions} shipped in-game `windowType` definitions across {files} `interface/*.gui` files. Excluded {excluded} front-end, lobby and menu files. Definitions sharing a name count together.\n")?;
        writeln!(md, "### Unvisited window names ({})\n", missing.len())?;
        if missing.is_empty() {
            writeln!(md, "None.")?;
        }
        for (name, files) in missing {
            let files = files.into_iter().collect::<Vec<_>>().join("`, `");
            writeln!(md, "- `{name}` (`{files}`)")?;
        }
        Ok(())
    }

    fn audit(&mut self, messages: Vec<String>) {
        for message in messages {
            if message.contains("thread-boundary: violation") {
                self.thread_boundary_violations.push(message);
            } else if message.contains("thread-boundary: unbound button activated") {
                self.unbound_buttons.insert(message);
            } else if message.contains("projection failed:")
                || (message.contains("drawing: isolated ") && message.contains(" projection failure"))
                || message.contains("cannot prepare published frame:")
            {
                self.projection_failures.push(message);
            }
        }
    }

    fn summary(&self, dir: &Path) -> Record {
        let mut by_category = BTreeMap::new();
        for d in &self.discrepancies {
            *by_category.entry(d.category.into()).or_default() += 1;
        }
        let tree_timeouts = if !self.failures.unsettled_stops.is_empty() {
            self.failures.unsettled_stops.len()
        } else {
            self.vanilla.values().chain(self.three_thread.values()).filter(|s| s.settled_timed_out).count()
                + usize::from(self.failures.rejected_tree.as_ref().is_some_and(|tree| !tree.settled || !animations_settled(tree)))
        };
        let tooltip_timeouts =
            self.vanilla.values().chain(self.three_thread.values()).map(|s| s.tooltips.iter().filter(|t| !t.tip.settled).count()).sum::<usize>();
        let timeouts = tree_timeouts + tooltip_timeouts;
        let static_unbound = if !self.failures.static_unbound.is_empty() {
            self.failures.static_unbound.len()
        } else {
            self.failures.rejected_tree.as_ref().map_or(0, |t| t.unbound_controls.len())
        };
        Record {
            vanilla_stops: self.vanilla.len(),
            three_thread_stops: self.three_thread.len(),
            discrepancies: self.discrepancies.len(),
            by_category,
            timeouts,
            hangs: self.failures.process_hangs.len(),
            violations: self.thread_boundary_violations.len(),
            projection_failures: self.projection_failures.len(),
            unbound: self.unbound_buttons.len() + static_unbound,
            ledger: dir.join("ui-parity-ledger.md").display().to_string(),
        }
    }

    fn check(&self, record: &Record) -> Played<()> {
        if let Some(first) = self.failures.process_hangs.first() {
            return Err(Stop::Failed(format!("{} hung at {}: {}. See {}", first.mode, first.stop_id, first.reason, record.ledger)));
        }
        if let Some(first) = self.thread_boundary_violations.first() {
            return Err(Stop::Failed(format!("{first}. See {}", record.ledger)));
        }
        if let Some(first) = self.projection_failures.first() {
            return Err(Stop::Failed(format!("{first}. See {}", record.ledger)));
        }
        if record.unbound != 0 || (self.enforce && (record.discrepancies != 0 || record.timeouts != 0)) {
            return Err(Stop::Failed(format!(
                "{} UI discrepancies, {} settlement timeouts, {} unbound controls. See {}",
                record.discrepancies, record.timeouts, record.unbound, record.ledger
            )));
        }
        Ok(())
    }

    fn write(&self, dir: &Path) -> Played<()> {
        self.write_files(dir).map_err(|e| Stop::Failed(format!("writing UI parity ledger in {} failed with {e}", dir.display())))
    }

    fn write_files(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let mut data = BufWriter::new(File::create(dir.join("ui-parity-ledger.json"))?);
        serde_json::to_writer(&mut data, self)?;
        data.flush()?;
        let mut md = BufWriter::new(File::create(dir.join("ui-parity-ledger.md"))?);
        let summary = self.summary(dir);
        writeln!(
            md,
            "# UI parity\n\n{} discrepancies, {} process hangs, and {} settlement timeouts. Enforcement is {}. Hover limit {} per stop, 24 on the opening HUD.\n",
            summary.discrepancies, summary.hangs, summary.timeouts, self.enforce, self.max_hovers
        )?;
        if let Some(reason) = &self.interrupted_run {
            writeln!(md, "Incomplete run\n\n    {reason:?}\n")?;
        }
        for (name, count) in summary.by_category {
            writeln!(md, "- {name} ({count})")?;
        }
        writeln!(md, "\n## Process hangs ({})\n", summary.hangs)?;
        for hang in &self.failures.process_hangs {
            writeln!(md, "    {}", json!(hang))?;
        }
        writeln!(md, "\n## Thread boundary violations ({})\n", summary.violations)?;
        for line in &self.thread_boundary_violations {
            writeln!(md, "    {line}")?;
        }
        writeln!(md, "\n## Projection failures ({})\n", summary.projection_failures)?;
        for line in &self.projection_failures {
            writeln!(md, "    {line}")?;
        }
        writeln!(md, "\n## Unbound controls ({})\n", summary.unbound)?;
        if !self.failures.static_unbound.is_empty() {
            for record in &self.failures.static_unbound {
                writeln!(md, "    {}", json!(record))?;
            }
        } else if let Some(tree) = &self.failures.rejected_tree {
            for violation in &tree.unbound_controls {
                writeln!(md, "    {}", json!(violation))?;
            }
        }
        for line in &self.unbound_buttons {
            writeln!(md, "    {line}")?;
        }
        if let Some(interface) = self.game_dir.as_ref().map(|dir| dir.join("interface")).filter(|path| path.is_dir()) {
            self.write_window_coverage(&mut md, &interface)?;
        }
        writeln!(md, "\n## Stops\n\n| Stop | Run | Player | Windows | Hovers | Tree timed out | Tooltip timeouts | Navigation notes |\n|---|---|---|---:|---:|---|---:|---:|")?;
        for (mode, run) in [("vanilla", &self.vanilla), ("three_thread", &self.three_thread)] {
            for (id, s) in run {
                writeln!(
                    md,
                    "| {id} | {mode} | {} | {} | {} | {} | {} | {} |",
                    s.player.map_or("observer".into(), |t| t.to_string()),
                    s.tree.windows.len(),
                    s.tooltips.len(),
                    s.settled_timed_out,
                    s.tooltips.iter().filter(|t| !t.tip.settled).count(),
                    s.navigation.len()
                )?;
            }
        }
        writeln!(md, "\n## Navigation and unsettled tooltips\n")?;
        for (mode, run) in [("vanilla", &self.vanilla), ("three_thread", &self.three_thread)] {
            for (id, s) in run {
                for note in &s.navigation {
                    writeln!(md, "    {mode} {id} {}", json!(note))?;
                }
                for t in s.tooltips.iter().filter(|t| !t.tip.settled) {
                    writeln!(md, "    {mode} {id} {}", json!(t))?;
                }
            }
        }
        writeln!(md, "\n## Discrepancies\n\nEach record preserves the original values as JSON. Occurrences start at zero. The companion JSON contains both full trees and every hover at each stop.")?;
        let mut last = "";
        for d in &self.discrepancies {
            if last != d.stop_id {
                last = &d.stop_id;
                writeln!(md, "\n### {last}\n")?;
            }
            writeln!(md, "    {}", json!(d))?;
        }
        md.flush()
    }
}

#[derive(Debug, Serialize)]
struct Difference {
    stop_id: String,
    category: &'static str,
    window_path: String,
    window_occurrence: usize,
    #[serde(flatten)]
    detail: Value,
}

// Number equal keys in traversal order before sorting. This also preserves
// repeated anonymous roots and repeated containers within one window.
fn pairs<'a, K: Ord + Copy, T>(a: &'a [T], b: &'a [T], key: impl Fn(&'a T) -> K) -> impl Iterator<Item = ((K, usize), [Option<&'a T>; 2])> {
    let mut rows = BTreeMap::new();
    for (side, values) in [a, b].into_iter().enumerate() {
        let mut counts = BTreeMap::new();
        for item in values {
            let k = key(item);
            let nth = counts.entry(k).or_insert(0);
            rows.entry((k, *nth)).or_insert([None, None])[side] = Some(item);
            *nth += 1;
        }
    }
    rows.into_iter()
}

fn presence(in_vanilla: bool) -> &'static str {
    if in_vanilla {
        "missing_in_three_thread"
    } else {
        "extra_in_three_thread"
    }
}

// Vanilla 0x128cd30 -> 0x1290ce0 breaks equal-strength ties among Armies and
// Navies by raw CUnit* heap address, which Windows LFH randomizes across two
// separate eu4.exe processes. Canonicalize only contiguous outliner_unit_entry
// runs that share the exact same displayed numeric strength, keeping strength
// order, category headers, and every other list strict.
fn unit_strength_key(w: &NativeWindowEntry) -> Option<&str> {
    if w.name != "outliner_unit_entry" || !w.path.starts_with("outliner/outliner_list[") {
        return None;
    }
    let info = w.controls.iter().find(|c| c.name == "info_text")?.text.as_deref()?;
    let rest = info.strip_prefix("§R").unwrap_or(info);
    let len = rest.bytes().take_while(|b| b.is_ascii_digit() || *b == b',').count();
    (len > 0).then_some(&rest[..len])
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct UnitTieKey {
    entry_text: Option<String>,
    info_text: Option<String>,
    action_visible: Option<bool>,
    action_frame: Option<i32>,
}

fn unit_tie_order_key(w: &NativeWindowEntry) -> UnitTieKey {
    let text = |name| w.controls.iter().find(|c| c.name == name).and_then(|c| c.text.clone());
    let action = w.controls.iter().find(|c| c.name == "action");
    UnitTieKey {
        entry_text: text("entry_text"),
        info_text: text("info_text"),
        action_visible: action.map(|c| c.visible),
        action_frame: action.and_then(|c| c.frame),
    }
}

fn canonicalize_equal_strength_outliner_units(capture: &Capture) -> (Vec<NativeWindowEntry>, Vec<TooltipSample>) {
    let mut windows = capture.tree.windows.clone();
    let mut remapped = BTreeMap::new();
    let mut i = 0;
    while i < windows.len() {
        let Some(strength) = unit_strength_key(&windows[i]).map(str::to_owned) else {
            i += 1;
            continue;
        };
        let mut end = i + 1;
        while end < windows.len() && unit_strength_key(&windows[end]) == Some(strength.as_str()) {
            end += 1;
        }
        if end - i > 1 {
            let slots: Vec<_> = windows[i..end].iter().map(|w| (w.path.clone(), w.position)).collect();
            windows[i..end].sort_by_key(unit_tie_order_key);
            for (row, (slot_path, to)) in windows[i..end].iter_mut().zip(slots) {
                let from = row.position;
                if from != to {
                    let dx = to.x - from.x;
                    let dy = to.y - from.y;
                    row.position = to;
                    for rect in row.controls.iter_mut().filter_map(|c| c.screen_rect.as_mut()) {
                        rect.x += dx;
                        rect.y += dy;
                    }
                }
                if row.path != slot_path {
                    remapped.insert(std::mem::replace(&mut row.path, slot_path.clone()), slot_path);
                }
            }
        }
        i = end;
    }
    let mut tooltips = capture.tooltips.clone();
    if !remapped.is_empty() {
        for sample in &mut tooltips {
            if let Some(next) = remapped.get(&sample.window_path) {
                sample.window_path = next.clone();
            }
        }
    }
    (windows, tooltips)
}

fn is_mapicon_window(w: &NativeWindowEntry) -> bool {
    w.name.ends_with("_mapicon") || w.path.split('/').next().is_some_and(|root| root.ends_with("_mapicon"))
}

fn point_matches(a: GuiPoint, b: GuiPoint, mapicon: bool) -> bool {
    if !mapicon {
        a == b
    } else {
        (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 2
    }
}

fn rect_matches(a: Option<ScreenRect>, b: Option<ScreenRect>, mapicon: bool) -> bool {
    if !mapicon {
        return a == b;
    }
    match (a, b) {
        (None, None) => true,
        (Some(ra), Some(rb)) => (ra.x - rb.x).abs() <= 2 && (ra.y - rb.y).abs() <= 2 && (ra.w - rb.w).abs() <= 2 && (ra.h - rb.h).abs() <= 2,
        _ => false,
    }
}

fn wall_clock_pulsing_alpha_bounds(
    a_tree: &NativeUiTree,
    b_tree: &NativeUiTree,
    window: &NativeWindowEntry,
    control_name: &str,
) -> Option<(&'static str, std::ops::RangeInclusive<u16>)> {
    if window.name == "minimap_panel"
        && control_name == "custom_mapmode_overlay"
        && a_tree.windows.iter().any(|w| w.path == "minimap_panel/mapmode_list_window" && w.open)
        && b_tree.windows.iter().any(|w| w.path == "minimap_panel/mapmode_list_window" && w.open)
    {
        return Some(("minimap_panel/custom_mapmode_overlay", 0..=1000));
    }
    if window.name == "topbar" && control_name == "player_shield_glow" {
        return Some(("topbar/player_shield_glow", 0..=1000));
    }
    if window.name == "countrydiplomacyview" && control_name == "countryshield_glow" {
        return Some(("countrydiplomacyview/countryshield_glow", 0..=1000));
    }
    if window.path == "provinceview/province_window" && control_name == "bad_religion_icon" {
        return Some(("provinceview/bad_religion_icon", 200..=1000));
    }
    if (window.path == "single_unitpanel/actual" || (window.path.starts_with("multi_unitpanel/unitlist[") && window.path.ends_with("]/actual")))
        && control_name == "no_leader_glow_button"
    {
        return Some(("unitpanel/no_leader_glow_button", 200..=1000));
    }
    if window.path.starts_with("provinceview/buildings_window/general_buildings_window/") && control_name == "building_canbuild" {
        let slot = window.path.rsplit('/').next().unwrap_or_default();
        return if slot.starts_with("empty") || slot.starts_with("locked") {
            Some(("provinceview/building_canbuild_slot", 200..=1000))
        } else {
            Some(("provinceview/building_canbuild_upgrade", 550..=1000))
        };
    }
    None
}

#[derive(Default)]
struct PulseSamples {
    first_stop: String,
    first_path: String,
    vanilla_values: Vec<u16>,
    three_thread_values: Vec<u16>,
}

fn diff_runs(vanilla: &Run, three_thread: &Run) -> Vec<Difference> {
    let mut out = Vec::new();
    let mut pulse_samples: BTreeMap<&'static str, PulseSamples> = BTreeMap::new();
    for id in vanilla.keys().chain(three_thread.keys()).collect::<BTreeSet<_>>() {
        let sides = [vanilla.get(id), three_thread.get(id)];
        let mut add = |category, path: &str, nth, detail| {
            out.push(Difference { stop_id: id.clone(), category, window_path: path.into(), window_occurrence: nth, detail })
        };
        let [Some(a), Some(b)] = sides else {
            add("open_window", "", 0, json!({"scope":"stop","change":presence(sides[0].is_some())}));
            continue;
        };
        let extra_closed_draws: Vec<_> = b.tree.closed_window_draws.iter().filter(|w| !a.tree.closed_window_draws.contains(w)).cloned().collect();
        if !extra_closed_draws.is_empty() {
            add(
                "closed_window_draw",
                "",
                0,
                json!({"extra_in_three_thread":extra_closed_draws,"vanilla":a.tree.closed_window_draws,"three_thread":b.tree.closed_window_draws}),
            );
        }
        if a.tree.cursor_index != b.tree.cursor_index {
            add("cursor", "", 0, json!({"vanilla":a.tree.cursor_index,"three_thread":b.tree.cursor_index}));
        }
        let (a_windows, a_tooltips) = canonicalize_equal_strength_outliner_units(a);
        let (b_windows, b_tooltips) = canonicalize_equal_strength_outliner_units(b);
        for ((path, nth), windows) in pairs(&a_windows, &b_windows, |w| w.path.as_str()) {
            let [Some(wa), Some(wb)] = windows else {
                add("open_window", path, nth, json!({"change":presence(windows[0].is_some())}));
                continue;
            };
            let mapicon = is_mapicon_window(wa);
            if wa.open && wb.open && !point_matches(wa.position, wb.position, mapicon) {
                add("window_position", path, nth, json!({"vanilla":wa.position,"three_thread":wb.position}));
            }
            for (((name, kind), occurrence), [left, right]) in pairs(&wa.containers, &wb.containers, |c| (&c.name, &c.kind)) {
                if left != right {
                    let change = if left.is_some() && right.is_some() { "different" } else { presence(left.is_some()) };
                    add("container", path, nth, json!({"name":name,"kind":kind,"occurrence":occurrence,"change":change,"vanilla":left,"three_thread":right}));
                }
            }
            for (((name, kind), occurrence), controls) in pairs(&wa.controls, &wb.controls, |c| (&c.name, &c.kind)) {
                let [Some(x), Some(y)] = controls else {
                    add(
                        "control_presence",
                        path,
                        nth,
                        json!({"name":name,"kind":kind,"occurrence":occurrence,"change":presence(controls[0].is_some()),
                        "vanilla":controls[0],"three_thread":controls[1]}),
                    );
                    continue;
                };
                let mut field = |category, left: Value, right: Value| {
                    add(category, path, nth, json!({"name":name,"kind":kind,"occurrence":occurrence,"vanilla":left,"three_thread":right}));
                };
                if x.visible != y.visible {
                    field("control_visible", json!(x.visible), json!(y.visible));
                }
                if x.disabled != y.disabled {
                    field("control_disabled", json!(x.disabled), json!(y.disabled));
                }
                // Pooled *_mapicon windows intentionally leave hidden labels untouched
                // when recycled across provinces (frame-lifecycle.md, 0x132e0c0), so two
                // runs whose camera glide transiently visited one extra border province
                // can retain different stale strings on a label that is hidden in both.
                if (x.visible || y.visible || !mapicon) && x.text != y.text {
                    field("control_text", json!(x.text), json!(y.text));
                }
                if x.visible && y.visible && (x.frame != y.frame || x.index != y.index) {
                    field("control_frame_or_index", json!({"frame":x.frame,"index":x.index}), json!({"frame":y.frame,"index":y.index}));
                }
                if x.visible && y.visible {
                    if let Some((pulse_key, bounds)) = wall_clock_pulsing_alpha_bounds(&a.tree, &b.tree, wa, name) {
                        let valid = x.alpha_permille.is_some_and(|v| bounds.contains(&v)) && y.alpha_permille.is_some_and(|v| bounds.contains(&v));
                        if !valid {
                            field("control_alpha", json!(x.alpha_permille), json!(y.alpha_permille));
                        } else if let (Some(va), Some(vb)) = (x.alpha_permille, y.alpha_permille) {
                            let entry = pulse_samples.entry(pulse_key).or_insert_with(|| PulseSamples {
                                first_stop: id.clone(),
                                first_path: path.into(),
                                ..Default::default()
                            });
                            entry.vanilla_values.push(va);
                            entry.three_thread_values.push(vb);
                        }
                    } else if x.alpha_permille != y.alpha_permille {
                        field("control_alpha", json!(x.alpha_permille), json!(y.alpha_permille));
                    }
                }
                if x.visible && y.visible && !rect_matches(x.screen_rect, y.screen_rect, mapicon) {
                    field("control_rect", json!(x.screen_rect), json!(y.screen_rect));
                }
            }
        }
        for (((path, name, kind), _), samples) in pairs(&a_tooltips, &b_tooltips, TooltipSample::key) {
            let [Some(left), Some(right)] = samples else {
                add(
                    "tooltip",
                    path,
                    0,
                    json!({"control_name":name,"control_kind":kind,"tags":[presence(samples[0].is_some())],
                    "vanilla":samples[0],"three_thread":samples[1]}),
                );
                continue;
            };
            let (x, y) = (&left.tip, &right.tip);
            if x.visible == y.visible && x.main == y.main && x.delayed == y.delayed {
                continue;
            }
            let mut tags = Vec::new();
            if x.visible && !y.visible || !x.main.is_empty() && y.main.is_empty() {
                tags.push("missing_in_three_thread");
            }
            if !x.visible && y.visible {
                tags.push("extra_in_three_thread");
            }
            if x.main != y.main || x.delayed != y.delayed {
                tags.push("simplified_or_different_text");
            }
            if !x.delayed.is_empty() && y.delayed.is_empty() {
                tags.push("missing_delayed");
            }
            if y.main.contains(['[', ']']) || y.delayed.contains(['[', ']']) {
                tags.push("unexpanded_brackets");
            }
            add(
                "tooltip",
                path,
                0,
                json!({
                    "control_name":name, "control_kind":kind, "tags":tags,
                    "vanilla_visible":x.visible, "three_thread_visible":y.visible,
                    "vanilla_main":x.main, "three_thread_main":y.main,
                    "vanilla_delayed":x.delayed, "three_thread_delayed":y.delayed,
                    "vanilla_hit_element":x.hit_element, "three_thread_hit_element":y.hit_element,
                    "vanilla_displayed":x.displayed, "three_thread_displayed":y.displayed,
                }),
            );
        }
    }
    for (pulse_key, sample) in pulse_samples {
        if sample.three_thread_values.len() >= 3 && sample.vanilla_values.iter().any(|&v| v < 1000) && sample.three_thread_values.iter().all(|&v| v == 1000) {
            out.push(Difference {
                stop_id: sample.first_stop,
                category: "control_alpha",
                window_path: sample.first_path,
                window_occurrence: 0,
                detail: json!({
                    "pulse_control": pulse_key,
                    "frozen_at_1000": true,
                    "samples": sample.three_thread_values.len(),
                    "vanilla_sample": sample.vanilla_values,
                    "three_thread_sample": sample.three_thread_values,
                }),
            });
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    x: u32,
    y: u32,
}

fn client_bounds(tree: &NativeUiTree) -> (u32, u32) {
    match tree.client_size {
        Some(size) if size.x > 0 && size.y > 0 => (size.x as u32, size.y as u32),
        _ => (1920, 1080),
    }
}

fn map_center(tree: &NativeUiTree) -> Point {
    let (w, h) = client_bounds(tree);
    Point { x: w / 2, y: h / 2 }
}

fn map_terrain_candidates(tree: &NativeUiTree) -> Vec<Point> {
    let (cw, ch) = client_bounds(tree);
    let center = map_center(tree);
    let pad = (ch as i32 / 120).max(10);
    let top = (ch as i32 / 20).max(54);
    let mut blocked = Vec::new();
    for w in tree.windows.iter().filter(|w| w.open) {
        let mapicon = is_mapicon_window(w);
        for r in w.controls.iter().filter(|c| c.visible).filter_map(|c| c.screen_rect).filter(|r| r.w > 0 && r.h > 0) {
            if mapicon {
                blocked.push((r.x - pad, r.y - top, r.x + r.w + pad, r.y + r.h + pad));
            } else {
                blocked.push((r.x, r.y, r.x + r.w, r.y + r.h));
            }
        }
    }
    let dx = (cw as i32 / 48).max(28);
    let dy = (ch as i32 / 28).max(28);
    let mut clear = Vec::new();
    let mut fallback = Vec::new();
    for (ox, oy) in [
        (0, 0),
        (0, dy),
        (dx, dy / 2),
        (-dx, dy / 2),
        (dx, 0),
        (-dx, 0),
        (0, -dy),
        (dx, -dy),
        (-dx, -dy),
        (0, 2 * dy),
        (dx, 2 * dy),
        (-dx, 2 * dy),
        (2 * dx, 0),
        (-2 * dx, 0),
    ] {
        let x = center.x as i32 + ox;
        let y = center.y as i32 + oy;
        if x < 16 || y < 64 || x >= cw as i32 - 16 || y >= ch as i32 - 16 {
            continue;
        }
        let p = Point { x: x as u32, y: y as u32 };
        if blocked.iter().any(|&(x0, y0, x1, y1)| x >= x0 && x < x1 && y >= y0 && y < y1) {
            fallback.push(p);
        } else {
            clear.push(p);
        }
    }
    clear.extend(fallback);
    clear
}

fn neutral_point(tree: &NativeUiTree) -> Point {
    let (w, h) = client_bounds(tree);
    Point { x: w / 2, y: 48.min(h / 2) }
}

fn center(r: ScreenRect, (cw, ch): (u32, u32)) -> Option<Point> {
    if r.w <= 0 || r.h <= 0 || r.x.saturating_add(r.w) <= 0 || r.y.saturating_add(r.h) <= 0 {
        return None;
    }
    let x = r.x.saturating_add(r.w / 2).max(0) as u32;
    let y = r.y.saturating_add(r.h / 2).max(0) as u32;
    (x < cw && y < ch).then_some(Point { x, y })
}

fn ask_ui<T: serde::de::DeserializeOwned>(game: &mut Game, request: &impl eu4_harmony_remote::GroupRequest) -> Played<T> {
    game.ask_within(request, UI_STEP)
}

fn move_to(game: &mut Game, Point { x, y }: Point) -> Played<()> {
    ask_ui(game, &InputRequest::Move { x, y, modifiers: None, scale: None })
}

fn animations_settled(tree: &NativeUiTree) -> bool {
    !tree.windows.iter().any(|w| w.open && w.slide_state != 0)
}

fn positions_settled(first: &NativeUiTree, second: &NativeUiTree) -> bool {
    first.windows.iter().filter(|w| w.open).map(|w| (&w.name, &w.path, w.position)).eq(second
        .windows
        .iter()
        .filter(|w| w.open)
        .map(|w| (&w.name, &w.path, w.position)))
}

#[cfg(test)]
fn checked_tree(tree: NativeUiTree) -> Played<NativeUiTree> {
    if !tree.unbound_controls.is_empty() {
        return Err(Stop::Failed(format!("{} unbound controls: {:?}", tree.unbound_controls.len(), tree.unbound_controls)));
    }
    if !tree.settled || !animations_settled(&tree) {
        let sliding = tree.windows.iter().filter(|w| w.open && w.slide_state != 0).map(|w| (&w.path, w.slide_state)).collect::<Vec<_>>();
        return Err(Stop::Failed(format!("UI did not settle, sliding windows {sliding:?}")));
    }
    Ok(tree)
}

fn capture_settled_tree(game: &mut Game, mode: &'static str, stop_id: &str, failures: &mut Failures) -> Played<NativeUiTree> {
    let request = NativeUiRequest::Tree { window: None, open_only: Some(true) };
    let preview: NativeUiTree = ask_ui(game, &request)?;
    move_to(game, neutral_point(&preview))?;
    let end = Instant::now() + Duration::from_secs(4);
    let settled_tree = loop {
        let tree: NativeUiTree = ask_ui(game, &request)?;
        if tree.settled && animations_settled(&tree) {
            sleep(Duration::from_millis(40));
            let second: NativeUiTree = ask_ui(game, &request)?;
            if second.settled && animations_settled(&second) && positions_settled(&tree, &second) {
                break second;
            }
        }
        if Instant::now() >= end {
            let last: NativeUiTree = ask_ui(game, &request)?;
            if !last.settled || !animations_settled(&last) {
                failures.unsettled_stops.insert(format!("{mode}:{stop_id}"));
                failures.rejected_tree.get_or_insert_with(|| last.clone());
            }
            break last;
        }
        sleep(Duration::from_millis(30));
    };
    if !settled_tree.unbound_controls.is_empty() {
        failures.rejected_tree.get_or_insert_with(|| settled_tree.clone());
        for violation in &settled_tree.unbound_controls {
            failures.static_unbound.insert(UnboundAtStop { stop_id: stop_id.into(), violation: violation.clone() });
        }
    }
    Ok(settled_tree)
}

const HUD: &[&str] = &["topbar", "speed_controls", "menubar", "floating_buttons", "outliner", "minimap_panel", "mapmodes"];
const HUD_FOCUS: &[&str] = &["topbar", "speed_controls", "menubar", "floating_buttons", "outliner", "alerts"];
const STRIP: &[&str] = &["floating_buttons", "menubar"];
const TABS: &[&str] = &["countryview_tabs", "countryview"];
const DIPLO: &[&str] = &["countrydiplomacyview"];
const PROVINCE: &[&str] = &["provinceview", "province_window", "top_section_window"];
const UNIT: &[&str] = &["single_unitpanel", "unitpanel", "actual"];
const MACRO: &[&str] = &["macro_build_interface"];

fn matches_window(w: &NativeWindowEntry, filters: &[&str]) -> bool {
    filters.is_empty()
        || filters
            .iter()
            .any(|f| w.path == *f || (!f.is_empty() && (w.name == *f || w.path.starts_with(f) || w.path.split('/').any(|part| part.starts_with(f)))))
}

fn controls<'a>(tree: &'a NativeUiTree, filters: &'a [&str]) -> impl Iterator<Item = (&'a NativeWindowEntry, &'a NativeElementSnapshot)> {
    tree.windows.iter().filter(move |w| matches_window(w, filters)).flat_map(|w| w.controls.iter().map(move |c| (w, c)))
}

fn click_control(tree: &NativeUiTree, windows: &[&str], names: &[&str]) -> Result<Point, &'static str> {
    let bounds = client_bounds(tree);
    let mut reason = "missing";
    for name in names {
        for (_, c) in controls(tree, windows).filter(|(_, c)| c.name == *name && matches!(c.kind.as_str(), "button" | "checkbox")) {
            if !c.visible {
                if reason == "missing" {
                    reason = "hidden";
                }
            } else if c.disabled == Some(true) {
                reason = "disabled";
            } else if let Some(point) = c.screen_rect.and_then(|r| center(r, bounds)) {
                return Ok(point);
            } else {
                reason = "off_screen";
            }
        }
    }
    Err(reason)
}

struct Target<'a> {
    path: &'a str,
    name: &'a str,
    kind: &'a str,
    point: Point,
}

fn hover_targets<'a>(tree: &'a NativeUiTree, focus_prefixes: &'a [&str], max: usize) -> Vec<Target<'a>> {
    // Reserve room for first rows even on pages with many direct controls.
    const HIGHLIGHTS: &[&str] = &[
        "observer_select_country",
        "observer_unselect",
        "observer_bg",
        "icon_meritocracy",
        "icon_gold",
        "icon_manpower",
        "icon_sailors",
        "icon_stability",
        "icon_corruption",
        "icon_prestige",
        "icon_leg",
        "icon_powerprojection",
        "icon_ADM",
        "icon_DIP",
        "icon_MIL",
        "icon_merchant",
        "icon_settler",
        "icon_diplomat",
        "icon_missionary",
        "current_age_button",
        "mission_entry_button",
        "mission_entry_conditions_button",
        "button_createvassals",
        "take_loan",
        "debase_currency",
        "buy_trade_company_button",
        "trade_company_button",
        "subject_military_focus",
        "toggle_overlord",
        "prov_button",
        "interactions_dropdown_button",
        "leader_button",
        "disbandbutton",
        "shield",
        "promote_investments_button",
        "scornful",
        "interact_button",
        "settlement_growth_checkbox",
        "CoreShieldButton",
        "history",
        "great_project_pic",
        "migrate_tribe_button",
        "add_tribal_land_button",
        "abandon_colony",
        "list_button",
        "merge_button",
        "open_unit_view",
        "open_province_view",
        "add_trade_to_company_button",
        "NextNodeButton",
        "light_ships_in_node",
        "piracy_shield",
        "trade_node_trader_shield",
        "build_manufactory",
        "statists",
        "monarchists",
    ];
    let bounds = client_bounds(tree);
    let mut ranked = Vec::new();
    for (w, c) in controls(tree, focus_prefixes) {
        let Some(r) = c.screen_rect else { continue };
        if c.name.is_empty() || !c.visible || r.w < 6 || r.h < 6 {
            continue;
        }
        let Some(point) = center(r, bounds) else { continue };
        let hud = HUD.iter().any(|h| w.path.starts_with(h)) || w.name.ends_with("_mapicon");
        let direct = matches!(w.relation.as_str(), "root" | "subwindow");
        let first = w.path.ends_with("[0]");
        let priority = if !direct && !first {
            usize::MAX
        } else if let Some(i) = HIGHLIGHTS.iter().position(|&n| n == c.name) {
            i
        } else if c.name.starts_with("f_button_") {
            HIGHLIGHTS.len()
        } else if first && w.path.contains("outliner") {
            HIGHLIGHTS.len() + 1
        } else {
            usize::MAX
        };
        let kind = match c.kind.as_str() {
            "button" | "checkbox" => 0,
            "icon" => 1,
            "text_box" => 2,
            _ => 3,
        };
        let rank = (priority, !direct && !first, kind, !direct, &w.path, &c.name, &c.kind);
        ranked.push((hud, rank, Target { path: &w.path, name: &c.name, kind: &c.kind, point }));
    }
    if focus_prefixes.is_empty() && ranked.iter().any(|(hud, ..)| !hud) {
        ranked.retain(|(hud, ..)| !hud);
    }
    ranked.sort_by_key(|(_, rank, _)| *rank);
    let mut seen = BTreeSet::new();
    let mut result: Vec<_> = ranked.into_iter().map(|(_, _, t)| t).filter(|t| seen.insert((t.path, t.name, t.kind))).collect();
    if max >= 3 && result.len() > max && !result[..max].iter().any(|t| t.path.ends_with("[0]")) {
        if let Some(i) = result.iter().position(|t| t.path.ends_with("[0]")) {
            result.swap(max - 1, i);
        }
    }
    result.truncate(max);
    result
}

fn sample_tooltips(game: &mut Game, targets: Vec<Target<'_>>) -> Played<Vec<TooltipSample>> {
    let mut samples = Vec::with_capacity(targets.len());
    for target in targets {
        move_to(game, target.point)?;
        let end = Instant::now() + Duration::from_millis(1500);
        let tip = loop {
            sleep(Duration::from_millis(25));
            let tip: NativeTooltipSnapshot = ask_ui(game, &NativeUiRequest::Tooltip {})?;
            if tip.settled || Instant::now() >= end {
                break tip;
            }
        };
        samples.push(TooltipSample { window_path: target.path.into(), control_name: target.name.into(), control_kind: target.kind.into(), tip });
    }
    Ok(samples)
}

#[derive(Clone, Copy)]
enum SessionEntry {
    Start(&'static str),
    Bookmark(matrix::Bookmark),
    Load(&'static str),
}

impl SessionEntry {
    fn label(self) -> &'static str {
        match self {
            Self::Start(tag) => tag,
            Self::Bookmark(bookmark) => bookmark.label(),
            Self::Load(save) => save,
        }
    }
}

fn play_run(
    game: &mut Game,
    (mode, options, sessions): (&'static str, &str, &str),
    max_hovers: usize,
    run: &mut Run,
    failures: &mut Failures,
    reference: Option<&Run>,
) -> Played<()> {
    game.options(Some(options.into()));
    let filter: Option<BTreeSet<&str>> =
        (sessions != "all" && !sessions.trim().is_empty()).then(|| sessions.split(',').map(str::trim).filter(|s| !s.is_empty()).collect());
    let mut needs_restart = true;
    for entry in [
        SessionEntry::Start("TUR"),
        SessionEntry::Start("MNG"),
        SessionEntry::Load(EARLY),
        SessionEntry::Load(MIDDLE),
        SessionEntry::Load(LATE),
        SessionEntry::Bookmark(matrix::Bookmark::Poland),
        SessionEntry::Bookmark(matrix::Bookmark::Reformation),
        SessionEntry::Bookmark(matrix::Bookmark::FrenchRevolution),
        SessionEntry::Bookmark(matrix::Bookmark::Republic),
    ] {
        let label = entry.label();
        if let Some(allowed) = &filter {
            if !allowed.contains(label) {
                continue;
            }
        }
        if needs_restart {
            game.restart()?;
            needs_restart = false;
        }
        let mut last_stop = format!("{label}_entry");
        let step = (|| -> Played<()> {
            let loaded: Session = match entry {
                SessionEntry::Start(country) => game.ask(&MenuRequest::Start { country: CountryTag::parse(country) })?,
                SessionEntry::Bookmark(bookmark) => bookmark.start(game)?,
                SessionEntry::Load(save) => game.ask(&MenuRequest::Load { save: save.into() })?,
            };
            let () = ask_ui(game, &TimeRequest::Pause {})?;
            if matches!(entry, SessionEntry::Load(save) if save != EARLY) {
                // Vanilla always renders the loaded viewer's initial HUD frame
                // before servicing the observer switch over the remote pipe.
                let _ = capture_settled_tree(game, mode, &last_stop, failures)?;
                game.observe_with_no_country()?;
            } else {
                settle_questions(game)?;
            }
            let tree = capture_settled_tree(game, mode, &last_stop, failures)?;
            let mut tour = Tour { game, mode, run, reference, tree, date: loaded.date, max_hovers, notes: vec![], failures, last_stop: &mut last_stop };
            tour.dismiss_menu()?;
            match entry {
                SessionEntry::Start("TUR") => tour.ottomans()?,
                SessionEntry::Start("MNG") => tour.ming_and_mamluks()?,
                SessionEntry::Start(_) => unreachable!(),
                SessionEntry::Load(EARLY) => {
                    tour.england()?;
                    tour.early_matrix()?;
                }
                SessionEntry::Bookmark(bookmark) => tour.bookmark_matrix(bookmark)?,
                SessionEntry::Load(MIDDLE) => tour.reformation()?,
                SessionEntry::Load(_) => tour.revolution()?,
            }
            Ok(())
        })();
        match step {
            Ok(()) => {
                if game.return_to_menu().is_err() {
                    game.end();
                    needs_restart = true;
                }
            }
            Err(Stop::Hung(reason) | Stop::Crashed(reason)) => {
                failures.process_hangs.push(HangRecord { mode, save: label, stop_id: last_stop, reason });
                game.end();
                needs_restart = true;
            }
            Err(Stop::Failed(reason)) => {
                game.end();
                return Err(Stop::Failed(format!("{mode} {last_stop}: {reason}")));
            }
            Err(other) => {
                game.end();
                return Err(other);
            }
        }
    }
    if game.runs() {
        game.end();
    }
    Ok(())
}

struct Tour<'a> {
    game: &'a mut Game,
    mode: &'static str,
    run: &'a mut Run,
    reference: Option<&'a Run>,
    tree: NativeUiTree,
    date: Date,
    max_hovers: usize,
    notes: Vec<Note>,
    failures: &'a mut Failures,
    last_stop: &'a mut String,
}

// The option list is live. An answer can invalidate later questions or
// cause another event. Re-read it after every answer and require two quiet
// frames after the viewer change before inspecting any panel.
fn settle_questions(game: &mut Game) -> Played<()> {
    let deadline = Instant::now() + UI_STEP;
    let mut quiet = false;
    loop {
        let questions: Vec<Question> = ask_ui(game, &QuestionRequest::List {})?;
        if let Some(q) = questions.first() {
            quiet = false;
            let choice = q.options.first().ok_or_else(|| Stop::Failed(format!("question {} has no available option", q.event)))?;
            let request = QuestionRequest::Answer { question: q.id, option: choice.option };
            if let Err(e) = game.try_ask::<()>(&request, UI_STEP)? {
                if e.code != eu4_harmony_remote::Code::NotFound
                    && !(e.code == eu4_harmony_remote::Code::Rejected
                        && (e.message.contains("earlier ordered inputs") || e.message.contains("answer in progress")))
                {
                    return Err(Stop::Failed(format!("answering {}: {}", q.event, e.message)));
                }
            }
        } else if quiet {
            return Ok(());
        } else {
            quiet = true;
        }
        if Instant::now() >= deadline {
            return Err(Stop::Failed(format!("startup questions did not settle: {questions:?}")));
        }
        sleep(Duration::from_millis(50));
    }
}

impl Tour<'_> {
    fn note(&mut self, action: impl Into<String>, reason: impl Into<String>) {
        self.notes.push(Note { action: action.into(), reason: reason.into() });
    }

    // Audit intermediate navigation as well as the named stops.
    fn refresh(&mut self) -> Played<()> {
        self.tree = capture_settled_tree(self.game, self.mode, self.last_stop, self.failures)?;
        Ok(())
    }

    fn open(&self, windows: &[&str]) -> bool {
        self.tree.windows.iter().any(|w| matches_window(w, windows))
    }

    fn key(&mut self, name: &str) -> Played<()> {
        let () = ask_ui(self.game, &InputRequest::Key { keys: Keys::parse(name).map_err(Stop::Failed)?, repeat: None })?;
        self.refresh()
    }

    fn dismiss_menu(&mut self) -> Played<()> {
        for _ in 0..16 {
            let topmost = self.tree.windows.iter().rev().find_map(|w| {
                if !w.open || w.relation != "root" {
                    return None;
                }
                match w.name.as_str() {
                    "startup_screen" | "startupscreen" | "country_history" | "countryhistory" | "country_history_window" => {
                        Some((w.path.clone(), &["close_button", "closebutton", "close"][..], true))
                    }
                    "DefaultPopup" if !w.controls.iter().any(|c| c.visible && matches!(c.name.as_str(), "DeclineButton" | "CancelButton")) => {
                        Some((w.path.clone(), &["CenterOK", "AgreeButton", "OKButton"][..], false))
                    }
                    "DefaultInfoDialog" if !w.controls.iter().any(|c| c.visible && matches!(c.name.as_str(), "DeclineButton" | "CancelButton")) => {
                        Some((w.path.clone(), &["AgreeButton", "OKButton", "CenterOK"][..], false))
                    }
                    "menu" | "menu_panel" => Some((w.path.clone(), &["menu_resume_button", "back_button", "close_button"][..], true)),
                    _ => None,
                }
            });
            let Some((path, buttons, allow_escape)) = topmost else {
                break;
            };
            let before = self.tree.windows.iter().filter(|w| w.open && w.path == path).count();
            if let Ok(point) = click_control(&self.tree, &[path.as_str()], buttons) {
                self.click(point, Button::Left)?;
                if self.tree.windows.iter().filter(|w| w.open && w.path == path).count() < before {
                    continue;
                }
            }
            if allow_escape {
                let total_before = self.tree.windows.len();
                self.key("escape")?;
                if self.tree.windows.iter().filter(|w| w.open && w.path == path).count() < before || self.tree.windows.len() < total_before {
                    continue;
                }
            }
            break;
        }
        Ok(())
    }

    fn click(&mut self, Point { x, y }: Point, button: Button) -> Played<()> {
        let () = ask_ui(self.game, &InputRequest::Click { x, y, button: Some(button), count: None, modifiers: None, scale: None })?;
        self.refresh()
    }

    fn try_click_control(&mut self, windows: &[&str], names: &[&str]) -> Played<bool> {
        match click_control(&self.tree, windows, names) {
            Ok(point) => {
                self.click(point, Button::Left)?;
                Ok(true)
            }
            Err(reason) => {
                self.note(format!("click {} in {}", names.join(" or "), windows.join(" or ")), reason);
                // A failed click is a new stop too. Do not reuse the tree
                // from before the previous stop's hovers.
                self.refresh()?;
                Ok(false)
            }
        }
    }

    fn tag(&mut self, country: &str) -> Played<bool> {
        let response = match self.game.try_ask::<String>(&ConsoleRequest::Run { command: format!("tag {country}") }, UI_STEP)? {
            Ok(response) => response,
            Err(_) => return Ok(false),
        };
        let () = ask_ui(self.game, &TimeRequest::Pause {})?;
        let session = self.game.session()?;
        let ok = !session.observing && session.player == CountryTag::parse(country);
        if ok {
            settle_questions(self.game)?;
            self.refresh()?;
            self.dismiss_menu()?;
            settle_questions(self.game)?;
            self.refresh()?;
            let after = self.game.session()?;
            self.game.check(!after.observing && after.player == session.player, format!("viewer changed while settling {country}"))?;
        } else {
            self.note(format!("tag {country}"), format!("player {:?}, {response}", session.player));
        }
        Ok(ok)
    }

    fn look(&mut self, province: ProvinceId, height: u32) -> Played<()> {
        let _: Camera = ask_ui(self.game, &CameraRequest::LookAt { province: Some(province), x: None, y: None, glide: Some(false) })?;
        let _: Camera = ask_ui(self.game, &CameraRequest::Zoom { height })?;
        self.refresh()
    }

    fn stop(&mut self, id: &str, focus: &[&str]) -> Played<()> {
        *self.last_stop = id.into();
        let clock: Time = ask_ui(self.game, &TimeRequest::Get {})?;
        self.game.check(clock.paused && clock.date == self.date, format!("time changed at {id} from {:?} to {clock:?}", self.date))?;
        let player = self.game.session()?.player;
        if !self.open(focus) {
            self.note(format!("focus {}", focus.join(" or ")), "window not open");
        }
        let targets = match id {
            "1444_eng_map_hover" => vec![Target { path: "map", name: "London", kind: "map", point: map_center(&self.tree) }],
            "1444_eng_hud" => hover_targets(&self.tree, focus, 24),
            _ => hover_targets(&self.tree, focus, self.max_hovers),
        };
        let tooltips = sample_tooltips(self.game, targets)?;
        move_to(self.game, neutral_point(&self.tree))?;
        let capture = Capture {
            player,
            date: clock.date,
            navigation: std::mem::take(&mut self.notes),
            settled_timed_out: !self.tree.settled || !animations_settled(&self.tree),
            tree: self.tree.clone(),
            tooltips,
        };
        self.game.check(self.run.insert(id.into(), capture).is_none(), format!("duplicate UI stop {id}"))
    }

    fn visit(&mut self, id: &str, windows: &[&str], names: &[&str], focus: &[&str]) -> Played<()> {
        *self.last_stop = id.into();
        self.try_click_control(windows, names)?;
        self.stop(id, focus)
    }

    fn close(&mut self, windows: &[&str]) -> Played<()> {
        if self.open(windows) {
            let dismiss = [
                "DeclineButton",
                "CancelButton",
                "CenterOK",
                "OKButton",
                "close_button",
                "closebutton",
                "close",
                "institution_close_button",
                "close_edicts_button",
                "back_button",
                "back",
                "cancel_button",
                "cancel",
            ];
            if let Ok(point) = click_control(&self.tree, windows, &dismiss) {
                self.click(point, Button::Left)?;
            }
            if self.open(windows) {
                self.key("escape")?;
            }
            self.dismiss_menu()?;
        }
        Ok(())
    }

    // Only dismiss a window added by this click. An in-place confirmation
    // must never receive a second click, and a disabled opener must not
    // cause Escape to close the underlying panel.
    fn popup(&mut self, id: &str, windows: &[&str], names: &[&str]) -> Played<()> {
        *self.last_stop = id.into();
        let mut before = BTreeMap::<String, usize>::new();
        for w in self.tree.windows.iter().filter(|w| matches!(w.relation.as_str(), "root" | "subwindow") && !is_mapicon_window(w)) {
            *before.entry(w.path.clone()).or_default() += 1;
        }
        let clicked = self.try_click_control(windows, names)?;
        let mut seen = BTreeMap::<String, usize>::new();
        let mut added = Vec::new();
        if clicked {
            for w in self.tree.windows.iter().filter(|w| matches!(w.relation.as_str(), "root" | "subwindow") && !is_mapicon_window(w)) {
                let count = seen.entry(w.path.clone()).or_default();
                *count += 1;
                if *count > before.get(&w.path).copied().unwrap_or(0) && !added.contains(&w.path) {
                    added.push(w.path.clone());
                }
            }
        }
        let paths: Vec<_> = added.iter().map(String::as_str).collect();
        if clicked && paths.is_empty() {
            self.note(names.join(" or "), "no new window opened");
        }
        self.stop(id, &paths)?;
        if !paths.is_empty() {
            self.close(&paths)?;
        }
        Ok(())
    }

    fn tab(&mut self, tab: &str) -> Played<()> {
        if !self.open(TABS) {
            self.try_click_control(&["topbar"], &["player_shield"])?;
        }
        self.try_click_control(TABS, &[tab])?;
        Ok(())
    }

    fn close_country(&mut self) -> Played<()> {
        // In vanilla the page and the common tabs can be separate roots.
        if self.open(TABS) {
            if let Ok(p) = click_control(&self.tree, &["country"], &["close_button"]) {
                self.click(p, Button::Left)?;
            }
            if self.open(TABS) {
                self.key("escape")?;
            }
            self.dismiss_menu()?;
        }
        Ok(())
    }

    fn ottomans(&mut self) -> Played<()> {
        let session = self.game.session()?;
        self.game.check(session.player == Some(CountryTag(*b"TUR")), format!("expected Ottomans, got {session:?}"))?;
        self.stop("1444_tur_hud", HUD_FOCUS)?;
        self.country_pages_for("1444_tur", false)?;
        self.game.check(!self.open(TABS), "expected country tabs to close cleanly after Ottoman 14-page tour")
    }

    fn ming_and_mamluks(&mut self) -> Played<()> {
        let session = self.game.session()?;
        self.game.check(session.player == Some(CountryTag(*b"MNG")), format!("expected Ming, got {session:?}"))?;
        self.stop("1444_mng_start_hud", HUD_FOCUS)?;
        self.strip("1444_mng_start", 2)?;
        self.tab("tab_gov")?;
        self.stop("1444_mng_start_tab_gov", &["countrygovernmentview"])?;
        self.tab("tab_religion")?;
        self.stop("1444_mng_start_tab_religion", &["countryreligionview"])?;
        self.close_country()?;
        if self.tag("MAM")? {
            self.tab("tab_gov")?;
            self.stop("1444_mam_tab_gov", &["countrygovernmentview"])?;
            self.close_country()?;
        }
        Ok(())
    }

    fn england(&mut self) -> Played<()> {
        let session = self.game.session()?;
        self.game.check(session.player == Some(CountryTag(*b"ENG")), format!("expected England, got {session:?}"))?;
        self.stop("1444_eng_hud", HUD_FOCUS)?;
        self.look(ProvinceId(236), 220)?;
        self.stop("1444_eng_map_hover", &[])?;
        self.country_pages_for("1444_eng", true)?;
        self.popup("1444_eng_ages_popup", &["topbar"], &["current_age_button"])?;
        self.strip("1444_eng", 3)?;
        self.great_powers("1444_eng_great_powers")?;
        self.provinces()?;
        self.army()?;
        self.builder_and_ledger()?;

        self.tag("FRA")?;
        self.tab("tab_subjects")?;
        self.stop("1444_fra_subjects", &["countrysubjectview", "countrysubjectsview"])?;
        self.visit(
            "1444_fra_subject_selected",
            &["subjects_listbox[0]", "subject_item"],
            &["interactions_dropdown_button", "prov_button"],
            &["selected_subject_window", "subject_interaction_window", "countrysubjectview"],
        )?;
        self.close(&["selected_subject_window", "subject_interaction_window"])?;
        self.close_country()?;

        self.tag("MNG")?;
        self.stop("1444_mng_hud", HUD_FOCUS)?;
        self.strip("1444_mng", 1)?;
        for (tag, id, frame) in [("ETH", "1444_eth_blessings", 7), ("AZT", "1444_azt_religious_reforms", 5), ("PAW", "1444_paw_natives", 5)] {
            *self.last_stop = id.into();
            self.tag(tag)?;
            let slots = self.slots();
            let button = slots.iter().find(|(_, f)| **f == Some(frame)).or_else(|| slots.first_key_value().filter(|_| slots.len() == 1));
            if let Some((name, _)) = button {
                self.popup(id, STRIP, &[name])?;
            } else {
                self.note(format!("find {tag} panel button with frame {frame}"), format!("visible slots {slots:?}"));
                self.stop(id, STRIP)?;
            }
        }
        Ok(())
    }

    fn country_pages_for(&mut self, prefix: &str, english_diplomacy: bool) -> Played<()> {
        for (tab, page) in [
            ("economy", "countryeconomyview"),
            ("technology", "countrytechnologyview"),
            ("court", "countrycourtview"),
            ("gov", "countrygovernmentview"),
            ("diplomacy", "countrydiplomacyview"),
            ("trade", "countrytradeview"),
            ("religion", "countryreligionview"),
            ("missions", "countrymissionsview"),
            ("decisions", "countrydecisionsview"),
            ("ideas", "countryideasview"),
            ("stability", "countrystabilityview"),
            ("military", "countrymilitaryview"),
            ("subjects", "countrysubjectview"),
            ("estates", "countryestatesview"),
        ] {
            self.tab(&format!("tab_{tab}"))?;
            let id = if tab == "diplomacy" { "diplomacy_self" } else { tab };
            self.stop(&format!("{prefix}_tab_{id}"), &[page])?;
            match tab {
                "economy" if english_diplomacy => {
                    self.popup(&format!("{prefix}_economy_take_loan_click"), &[page], &["take_loan"])?;
                    // Closing the page also clears an in-place confirmation.
                    self.close_country()?;
                    self.tab("tab_economy")?;
                    self.popup(&format!("{prefix}_economy_debase_click"), &[page], &["debase_currency"])?;
                    self.close_country()?;
                }
                "technology" if english_diplomacy => {
                    self.popup(&format!("{prefix}_tech_institutions"), &[page], &["show_institutions", "institution_button"])?
                }
                "court" if english_diplomacy => self.popup(
                    &format!("{prefix}_court_advisors"),
                    &["abilities_listbox", "countrycourtview_abilitylistitem", page],
                    &["advisor_button", "hire_advisor"],
                )?,
                "gov" => {
                    self.popup(
                        &format!("{prefix}_gov_reforms"),
                        &[page, "topbar"],
                        &["government_change", "government_reform_button", "government_reforms_button", "reform_button"],
                    )?;
                    if !self.open(&[page]) {
                        self.tab("tab_gov")?;
                    }
                    self.popup(&format!("{prefix}_gov_modifiers"), &[page], &["modifier_view_button", "modifiers_button"])?;
                }
                "diplomacy" if english_diplomacy => self.diplomacy()?,
                "decisions" if english_diplomacy => self.popup(
                    &format!("{prefix}_decisions_policies"),
                    &["countrydecisionsview_possiblepolicy", "policies_window"],
                    &["button", "policy_slot"],
                )?,
                "ideas" if english_diplomacy => {
                    self.popup(&format!("{prefix}_ideas_picker"), &[page, "countryideaview_ideagroupunlockitem"], &["unlock", "select_button"])?
                }
                "stability" if english_diplomacy => {
                    self.popup(&format!("{prefix}_stability_subpanel"), &[page], &["overex_manage", "overextension", "handlethem", "handle_them"])?
                }
                "military" if english_diplomacy => {
                    self.popup(&format!("{prefix}_military_unit_picker"), &[page], &["infantry_type_button", "infantry_button"])?
                }
                "estates" => {
                    // The last slot in the first estate's list opens the picker.
                    // Earlier slots may already have privileges to revoke.
                    let slot = self.tree.windows.iter().find_map(|w| {
                        w.containers
                            .iter()
                            .find(|c| c.name == "privileges_list" && c.visible && c.row_count > 0)
                            .map(|c| format!("{}/privileges_list[{}]", w.path, c.row_count - 1))
                    });
                    self.popup(
                        &format!("{prefix}_estates_privileges"),
                        &[slot.as_deref().unwrap_or(page)],
                        &["add_privilege", "privilege_frame_button", "privilege_frame"],
                    )?;
                    let bounds = client_bounds(&self.tree);
                    let scroll_point = controls(&self.tree, &["estates_listbox", page])
                        .find_map(|(_, c)| c.visible.then_some(c.screen_rect).flatten().and_then(|r| center(r, bounds)));
                    if let Some(Point { x, y }) = scroll_point {
                        let () = ask_ui(self.game, &InputRequest::Scroll { x, y, direction: Direction::Down, amount: Some(4), modifiers: None, scale: None })?;
                        self.refresh()?;
                        self.stop(&format!("{prefix}_estates_scrolled"), &[page])?;
                        let () = ask_ui(self.game, &InputRequest::Scroll { x, y, direction: Direction::Up, amount: Some(4), modifiers: None, scale: None })?;
                        self.refresh()?;
                    }
                }
                _ => {}
            }
        }
        self.close_country()
    }

    fn diplomacy(&mut self) -> Played<()> {
        self.popup("1444_eng_diplo_create_vassals", DIPLO, &["button_createvassals"])?;
        if !self.open(DIPLO) {
            self.tab("tab_diplomacy")?;
        }
        self.visit("1444_eng_diplo_opinions", DIPLO, &["show_opinions"], DIPLO)?;
        self.visit("1444_eng_diplo_feedback", DIPLO, &["show_diplofeedback"], DIPLO)?;
        if controls(&self.tree, DIPLO).any(|(_, c)| c.name == "add_rival") {
            self.popup("1444_eng_diplo_rivals", DIPLO, &["add_rival"])?;
        } else {
            self.popup("1444_eng_diplo_rivals", &["rivals_box"], &["shield"])?;
        }
        self.try_click_control(DIPLO, &["show_diploactions"])?;
        self.close_country()?;
        self.look(ProvinceId(183), 180)?;
        let center = map_center(&self.tree);
        self.click(center, Button::Right)?;
        if self.open(DIPLO) {
            self.try_click_control(DIPLO, &["show_diploactions"])?;
        }
        self.stop("1444_eng_diplo_foreign_actions", DIPLO)?;
        // All diplomatic actions share a control name. Only select actions
        // known to open a separate proposal, never an arbitrary enabled row.
        let id = "1444_eng_diplo_action_dialog";
        if self.proposal().is_none() {
            self.try_click_control(&["diploactionentry_category"], &["button_diploaction"])?;
        }
        if let Some(path) = self.proposal() {
            self.popup(id, &[&path], &["button_diploaction"])?;
        } else {
            self.note("open French diplomatic proposal", "no visible enabled proposal with a separate confirmation");
            self.stop(id, DIPLO)?;
        }
        self.close_country()
    }

    fn proposal(&self) -> Option<String> {
        let bounds = client_bounds(&self.tree);
        controls(&self.tree, &["diploaction_list"])
            .find(|(_, c)| {
                c.visible
                    && c.screen_rect.and_then(|r| center(r, bounds)).is_some()
                    && c.disabled != Some(true)
                    && c.name == "button_diploaction"
                    && c.text.as_ref().is_some_and(|s| {
                        let caption = s.to_ascii_lowercase();
                        ["declare war", "send gift", "offer alliance", "royal marriage"].iter().any(|name| caption.trim().starts_with(name))
                    })
            })
            .map(|(w, _)| w.path.clone())
    }

    fn slots(&self) -> BTreeMap<String, Option<i32>> {
        controls(&self.tree, STRIP).filter(|(_, c)| c.visible && c.name.starts_with("f_button_")).map(|(_, c)| (c.name.clone(), c.frame)).collect()
    }

    fn strip(&mut self, prefix: &str, minimum: usize) -> Played<()> {
        let mut names: BTreeSet<_> = self.slots().into_keys().collect();
        for i in 1..=minimum {
            names.insert(format!("f_button_{i}"));
        }
        let stop_prefix = format!("{prefix}_strip_");
        if let Some(reference) = self.reference {
            for id in reference.keys().filter_map(|id| id.strip_prefix(&stop_prefix)) {
                names.insert(format!("f_button_{id}"));
            }
        }
        for name in names {
            let suffix = name.trim_start_matches("f_button_");
            self.popup(&format!("{prefix}_strip_{suffix}"), STRIP, &[&name])?;
        }
        Ok(())
    }

    fn great_powers(&mut self, id: &str) -> Played<()> {
        self.popup(id, &["topbar"], &["great_power_button", "open_great_powers"])
    }

    fn deselect_units(&mut self) -> Played<()> {
        if self.open(&["multi_unitpanel", "single_unitpanel"]) {
            if let Ok(p) = click_control(&self.tree, &["multi_unitpanel"], &["deselect_all", "remove_unit_from_selection_button"]) {
                self.click(p, Button::Left)?;
            }
            if self.open(&["multi_unitpanel", "single_unitpanel"]) {
                self.key("escape")?;
            }
            self.dismiss_menu()?;
        }
        Ok(())
    }

    fn province(&mut self, province: ProvinceId) -> Played<()> {
        self.dismiss_menu()?;
        self.close(&["provinceview", "colonisationpanel", "siege"])?;
        self.deselect_units()?;
        self.look(province, 130)?;
        for point in map_terrain_candidates(&self.tree) {
            self.click(point, Button::Left)?;
            if self.open(&["provinceview", "colonisationpanel", "siege"]) {
                return Ok(());
            }
            self.deselect_units()?;
        }
        Ok(())
    }

    pub(super) fn right_click_province(&mut self, province: ProvinceId) -> Played<()> {
        self.dismiss_menu()?;
        self.close_country()?;
        self.deselect_units()?;
        self.look(province, 130)?;
        for point in map_terrain_candidates(&self.tree) {
            self.click(point, Button::Right)?;
            if self.open(DIPLO) {
                return Ok(());
            }
            self.deselect_units()?;
        }
        Ok(())
    }

    fn ensure_london(&mut self) -> Played<()> {
        if !self.open(PROVINCE) {
            self.province(ProvinceId(236))?;
        }
        Ok(())
    }

    fn provinces(&mut self) -> Played<()> {
        self.province(ProvinceId(236))?;
        self.stop("1444_eng_province_buildings", PROVINCE)?;
        self.popup("1444_eng_province_institutions", PROVINCE, &["institution_icon", "institutions_button"])?;
        self.ensure_london()?;
        if !self.open(&["buildings_window"]) {
            self.try_click_control(PROVINCE, &["buildings_button"])?;
        }
        // A "building" button inside the picker places an order. Only
        // target empty slots in the existing province building display when unlocked.
        if click_control(&self.tree, &["buildings_window", "building_progress_entry"], &["empty_building_slot", "building_canbuild"]).is_ok()
            || self.reference.is_some_and(|r| r.contains_key("1444_eng_province_building_picker"))
        {
            self.popup("1444_eng_province_building_picker", &["buildings_window", "building_progress_entry"], &["empty_building_slot", "building_canbuild"])?;
            self.ensure_london()?;
        }
        self.popup("1444_eng_province_goods", PROVINCE, &["resource_icon", "tradegoods_button"])?;
        self.ensure_london()?;
        self.visit("1444_eng_province_state", PROVINCE, &["states_tab_button", "state_tab"], &["state_window"])?;
        self.popup("1444_eng_province_edicts", &["state_window"], &["view_edicts_button"])?;
        self.ensure_london()?;
        self.try_click_control(PROVINCE, &["province_tab_button", "province_tab"])?;
        self.popup("1444_eng_trade_node_view", PROVINCE, &["tradenode_button", "open_tradenode"])?;
        self.close(&["TradeNodeInterface", "tradenode"])?;
        self.close(PROVINCE)?;

        // Alencon (1879) and Labourd (173) are inland provinces owned by England with non-accepted culture and zero separatism.
        let _: String = ask_ui(self.game, &ConsoleRequest::Run { command: "dip 200".into() })?;
        self.province(ProvinceId(1879))?;
        if !self.open(&["province_window"]) {
            self.province(ProvinceId(173))?;
        }
        self.popup("1444_eng_province_cultures", PROVINCE, &["change_culture_button"])?;
        self.close(PROVINCE)?;

        let _: String = ask_ui(self.game, &ConsoleRequest::Run { command: "cash 2000".into() })?;
        self.province(ProvinceId(334))?;
        self.stop("1444_eng_foreign_province", PROVINCE)?;
        if click_control(&self.tree, PROVINCE, &["buy_trade_company_button", "charter_company_button", "trade_company_button"]).is_ok()
            || self.reference.is_some_and(|r| r.contains_key("1444_eng_charter_company_modal"))
        {
            self.popup("1444_eng_charter_company_modal", PROVINCE, &["buy_trade_company_button", "charter_company_button", "trade_company_button"])?;
        }
        self.close(PROVINCE)
    }

    fn select_army(&mut self) -> Played<()> {
        use eu4_harmony_remote::armies::{Army, ArmyKind, ArmyRequest};
        let armies: Vec<Army> = ask_ui(self.game, &ArmyRequest::List {})?;
        let outliner_row = self.tree.windows.iter().find_map(|w| {
            (w.path.starts_with("outliner/") && w.controls.iter().any(|c| c.name == "entry_text" && c.text.as_deref().is_some_and(|t| t.contains("Army"))))
                .then(|| w.path.clone())
        });
        if let Some(row) = outliner_row {
            if self.try_click_control(&[&row], &["outliner_standard"])? && self.open(UNIT) {
                return Ok(());
            }
        }
        let mut selected = false;
        for army in armies.iter().filter(|a| a.kind == ArmyKind::Army && a.province.is_some()).take(3) {
            self.look(army.province.unwrap(), 220)?;
            let (cw, ch) = client_bounds(&self.tree);
            let (cx, cy) = (cw / 2, ch / 2);
            for half in [cw / 16, cw / 8, cw / 4] {
                let () = ask_ui(
                    self.game,
                    &InputRequest::Drag {
                        from_x: cx.saturating_sub(half),
                        from_y: cy.saturating_sub(half),
                        to_x: (cx + half).min(cw.saturating_sub(1)),
                        to_y: (cy + half).min(ch.saturating_sub(1)),
                        button: Some(Button::Left),
                        modifiers: None,
                        scale: None,
                    },
                )?;
                self.refresh()?;
                if self.open(UNIT) {
                    selected = true;
                    break;
                }
            }
            if selected {
                break;
            }
        }
        if !selected {
            self.note("select land army", "could not open unit panel via outliner or drag selection");
        }
        Ok(())
    }

    fn army(&mut self) -> Played<()> {
        self.select_army()?;
        self.stop("1444_eng_army_panel", UNIT)?;
        self.popup("1444_eng_leader_picker", UNIT, &["leader_button", "select_leader_button"])?;
        if !self.open(UNIT) {
            self.select_army()?;
        }
        self.popup("1444_eng_army_disband_modal", UNIT, &["disbandbutton", "disband_button"])?;
        self.close(UNIT)
    }

    fn builder_and_ledger(&mut self) -> Played<()> {
        self.visit("1444_eng_macro_default", &["topbar", "menubar"], &["open_build_interface_button", "build_interface_button"], MACRO)?;
        for (tab, names) in [
            ("land_units", &["land_units_button"][..]),
            ("army_template", &["land_templates_button", "army_template_button"]),
            ("naval_units", &["navy_units_button", "naval_units_button"]),
            ("buildings", &["buildings_button"]),
            ("core", &["core_button"]),
            ("missionary", &["missionary_button"]),
            ("local_autonomy", &["autonomy_button", "local_autonomy_button"]),
            ("culture", &["culture_button"]),
            ("development", &["development_button"]),
            ("estates", &["estates_button"]),
            ("states", &["states_button"]),
            ("diplomatic", &["diplomacy_button", "diplomatic_button"]),
            ("exploit", &["exploit_button"]),
        ] {
            let id = format!("1444_eng_macro_{tab}");
            let visible = controls(&self.tree, MACRO).any(|(w, c)| {
                c.visible && names.contains(&c.name.as_str()) && (w.name == "macro_build_interface" || w.name == "land_units_header" || w.name.contains("tabs"))
            });
            if visible || self.reference.is_some_and(|r| r.contains_key(&id)) {
                self.visit(&id, MACRO, names, MACRO)?;
            }
        }
        self.close(MACRO)?;
        if !self.try_click_control(&["minimap_panel", "menubar"], &["ledger_button"])? {
            self.key("l")?;
        }
        self.stop("1444_eng_ledger_open", &["ledger"])?;
        for i in 1..=4 {
            self.visit(&format!("1444_eng_ledger_{i}"), &["ledger"], &["next", "next_button"], &["ledger"])?;
        }
        self.close(&["ledger"])
    }

    fn reformation(&mut self) -> Played<()> {
        self.stop("1600_observer_hud", HUD_FOCUS)?;
        let catholic = self.reference.and_then(|r| r.get("1600_catholic_religion")).and_then(|s| s.player);
        for country in ["SPA", "CAS", "FRA", "HAB", "POR", "POL"] {
            if let Some(tag) = catholic {
                if Some(tag) != CountryTag::parse(country) {
                    continue;
                }
            }
            if self.tag(country)? {
                break;
            }
        }
        self.tab("tab_religion")?;
        self.stop("1600_catholic_religion", &["countryreligionview"])?;
        self.close_country()?;

        let war = &["button_war_overview_item", "war_overview_button", "war_shield"];
        let shields = &["menubar", "WarOverviewButtonWindow", "waroverview_shieldItem"];
        // Replay the same country changes even when B fails to show a shield.
        let target = self.reference.and_then(|r| r.get("1600_war_overview")).and_then(|s| s.player);
        for country in ["SPA", "CAS", "TUR", "FRA", "HAB", "MNG", "RUS", "ENG", "GBR", "POL", "SWE", "POR"] {
            if let Some(tag) = target {
                if Some(tag) != CountryTag::parse(country) {
                    continue;
                }
            }
            if !self.tag(country)? {
                continue;
            }
            if target.is_some() || click_control(&self.tree, shields, war).is_ok() {
                break;
            }
        }
        self.visit("1600_war_overview", shields, war, &["waroverview"])?;
        self.visit("1600_peace_dialog", &["waroverview"], &["goto_peace_view", "sue_for_peace", "peace_tab"], &["peace_view"])?;
        self.close(&["peace_view"])?;
        self.close(&["waroverview"])?;

        let protestant = self.reference.and_then(|r| r.get("1600_protestant_religion")).and_then(|s| s.player);
        for country in ["SWE", "ENG", "GBR", "BRA", "PRU", "DAN", "SAX"] {
            if let Some(tag) = protestant {
                if Some(tag) != CountryTag::parse(country) {
                    continue;
                }
            }
            if !self.tag(country)? {
                continue;
            }
            self.tab("tab_religion")?;
            if protestant.is_some() || self.open(&["protestant_specific_window"]) || country == "SAX" {
                break;
            }
            self.close_country()?;
        }
        self.stop("1600_protestant_religion", &["countryreligionview", "protestant_specific_window"])?;
        self.popup("1600_church_aspects", &["protestant_specific_window", "countryreligionview"], &["view_aspects", "church_aspects_button"])?;
        self.close_country()
    }

    fn revolution(&mut self) -> Played<()> {
        let late_target = self.reference.and_then(|r| r.get("1800_hud")).and_then(|s| s.player);
        for country in ["FRA", "RFR", "GBR", "ENG", "PRU", "HAB", "RUS", "TUR", "SPA", "CAS"] {
            if let Some(tag) = late_target {
                if Some(tag) != CountryTag::parse(country) {
                    continue;
                }
            }
            if self.tag(country)? {
                break;
            }
        }
        self.stop("1800_hud", HUD_FOCUS)?;
        self.strip("1800_late", 0)?;
        self.great_powers("1800_great_powers")?;
        self.popup("1800_ages_popup", &["topbar"], &["current_age_button"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_remote::native_ui::{GuiPoint, NativeContainerSnapshot};

    fn control(name: &str) -> NativeElementSnapshot {
        NativeElementSnapshot {
            name: name.into(),
            kind: "button".into(),
            visible: true,
            disabled: Some(false),
            focused: None,
            truncated: None,
            frame: Some(1),
            index: Some(3),
            alpha_permille: Some(1000),
            text: Some("Take loan".into()),
            position: GuiPoint::default(),
            screen_rect: Some(ScreenRect { x: 20, y: 30, w: 11, h: 12 }),
        }
    }

    fn window(path: &str) -> NativeWindowEntry {
        NativeWindowEntry {
            path: path.into(),
            name: path.into(),
            relation: "root".into(),
            open: true,
            slide_state: 0,
            position: GuiPoint::default(),
            controls: vec![control("take_loan")],
            containers: vec![NativeContainerSnapshot { name: "rows".into(), kind: "list_box".into(), visible: true, row_count: 4 }],
        }
    }

    fn capture() -> Capture {
        Capture {
            player: Some(CountryTag(*b"ENG")),
            date: Date(42),
            navigation: Vec::new(),
            settled_timed_out: false,
            tree: NativeUiTree {
                unbound_controls: vec![],
                closed_window_draws: vec![],
                settled: true,
                cursor_index: Some(0),
                client_size: Some(GuiPoint { x: 1920, y: 1080 }),
                windows: vec![window("economy")],
            },
            tooltips: vec![TooltipSample {
                window_path: "economy".into(),
                control_name: "take_loan".into(),
                control_kind: "button".into(),
                tip: NativeTooltipSnapshot {
                    settled: true,
                    visible: true,
                    hit_element: Some("take_loan".into()),
                    displayed: "Balance".into(),
                    main: "§YBalance§!\n10".into(),
                    delayed: "Interest".into(),
                },
            }],
        }
    }

    fn run(c: Capture) -> Run {
        BTreeMap::from([("stop".into(), c)])
    }

    #[test]
    fn coverage_uses_direct_names_and_open_windows_from_both_runs() {
        let gui = r##"
            # windowType = { name = "comment" }
            guiTypes = {
                windowType = {
                    buttonType = { name = "button" text = "# }" }
                    windowType = { name = "nested" }
                    name = "economy" # name = "comment"
                    name = "ignored"
                }
                WindowType = { name="closed" }
                windowType = { buttonType = { name = "unnamed_parent" } }
            }
        "##;
        let mut names = window_names(gui);
        names.sort_unstable();
        assert_eq!(names, ["closed", "economy", "nested"]);
        let dir = std::env::temp_dir().join(format!("eu4h-window-coverage-{}", std::process::id()));
        let interface = dir.join("interface");
        fs::create_dir_all(&interface).unwrap();
        fs::write(interface.join("one.gui"), gui).unwrap();
        fs::write(interface.join("two.gui"), r#"windowType={name="closed"} windowType={name="absent"}"#).unwrap();
        fs::write(interface.join("FrontEnd.gui"), gui).unwrap();
        fs::write(interface.join("ingamelobby.gui"), gui).unwrap();
        let mut other = capture();
        other.tree.windows = vec![window("nested"), NativeWindowEntry { open: false, ..window("closed") }];
        let ledger = Ledger { game_dir: Some(dir.clone()), vanilla: run(capture()), three_thread: run(other), ..Default::default() };
        ledger.write_files(&dir).unwrap();
        let md = fs::read_to_string(dir.join("ui-parity-ledger.md")).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(serde_json::to_value(ledger).unwrap().get("game_dir").is_none());
        let coverage = md.split_once("## Window coverage").unwrap().1.split_once("## Stops").unwrap().0;
        assert!(coverage.contains("2 of 5") && coverage.contains("across 2") && coverage.contains("Excluded 2"));
        assert!(coverage.contains("- `absent` (`two.gui`)\n- `closed` (`one.gui`, `two.gui`)"));
    }

    #[test]
    fn equal_trees_and_reordered_controls_ignore_display_timing_and_catch_geometry_cursor_and_scene_leaks() {
        assert!(diff_runs(&run(capture()), &run(capture())).is_empty());
        let mut a = capture();
        let mut b = capture();
        a.tree.windows[0].controls.push(control("other"));
        b.tree.windows[0].controls.insert(0, control("other"));
        a.tree.closed_window_draws = vec!["alerts_parent".into()];
        b.tree.closed_window_draws = vec!["alerts_parent".into()];
        b.tooltips[0].tip.displayed.clear();
        assert!(diff_runs(&run(a), &run(b)).is_empty());

        let mut a = capture();
        let mut b = capture();
        a.tree.closed_window_draws = vec!["alerts_parent".into()];
        b.tree.windows[0].controls[0].screen_rect.as_mut().unwrap().x += 1;
        b.tree.windows[0].controls[0].alpha_permille = Some(0);
        b.tree.windows[0].position.y += 4;
        b.tree.cursor_index = Some(1);
        b.tree.closed_window_draws = vec!["alerts_parent".into(), "hre_window".into()];
        let cats: Vec<_> = diff_runs(&run(a), &run(b)).into_iter().map(|d| d.category).collect();
        assert_eq!(cats, ["closed_window_draw", "cursor", "window_position", "control_alpha", "control_rect"]);
    }

    #[test]
    fn wall_clock_pulsing_controls_allow_phase_differences_but_reject_frozen_or_out_of_range_alpha() {
        let make_stop = |shield_alpha: u16, empty_alpha: u16, upgrade_alpha: u16| {
            let mut c = capture();
            let mut topbar = window("topbar");
            let mut glow = control("player_shield_glow");
            glow.kind = "icon".into();
            glow.alpha_permille = Some(shield_alpha);
            topbar.controls = vec![glow];

            let mut empty_plot = window("provinceview/buildings_window/general_buildings_window/empty0_0");
            empty_plot.name = "building".into();
            let mut empty_canbuild = control("building_canbuild");
            empty_canbuild.alpha_permille = Some(empty_alpha);
            empty_plot.controls = vec![empty_canbuild];

            let mut upgrade_plot = window("provinceview/buildings_window/general_buildings_window/fort_15th");
            upgrade_plot.name = "building".into();
            let mut upgrade_canbuild = control("building_canbuild");
            upgrade_canbuild.alpha_permille = Some(upgrade_alpha);
            upgrade_plot.controls = vec![upgrade_canbuild];

            c.tree.windows = vec![topbar, empty_plot, upgrade_plot];
            c.tooltips.clear();
            c
        };

        let vanilla =
            BTreeMap::from([("s1".into(), make_stop(420, 514, 610)), ("s2".into(), make_stop(815, 240, 740)), ("s3".into(), make_stop(260, 890, 890))]);
        let pulsing_three_thread =
            BTreeMap::from([("s1".into(), make_stop(730, 903, 820)), ("s2".into(), make_stop(190, 310, 590)), ("s3".into(), make_stop(910, 675, 675))]);
        assert!(diff_runs(&vanilla, &pulsing_three_thread).is_empty());

        // Frozen `1000` across 3+ stops is caught immediately.
        let frozen_three_thread = BTreeMap::from([
            ("s1".into(), make_stop(1000, 1000, 1000)),
            ("s2".into(), make_stop(1000, 1000, 1000)),
            ("s3".into(), make_stop(1000, 1000, 1000)),
        ]);
        let frozen_diffs = diff_runs(&vanilla, &frozen_three_thread);
        assert_eq!(frozen_diffs.len(), 3);
        assert!(frozen_diffs.iter().all(|d| d.category == "control_alpha" && d.detail["frozen_at_1000"] == true));

        // Out-of-bounds empty plot (`< 200`) and upgrade plot (`< 550`) are each rejected on a single stop.
        let out_of_range =
            BTreeMap::from([("s1".into(), make_stop(730, 150, 400)), ("s2".into(), make_stop(190, 310, 590)), ("s3".into(), make_stop(910, 675, 675))]);
        let range_diffs = diff_runs(&vanilla, &out_of_range);
        assert_eq!(range_diffs.len(), 2);
        assert!(range_diffs.iter().all(|d| d.category == "control_alpha"));
    }

    #[test]
    fn missing_extra_and_duplicate_windows_and_missing_stops_are_not_lost() {
        let mut a = capture();
        a.tree.windows.push(window("economy"));
        a.tree.windows.push(window("confirmation"));
        let mut b = capture();
        b.tree.windows.push(window("other"));
        let diffs = diff_runs(&run(a), &run(b));
        assert_eq!(diffs.len(), 3);
        assert!(diffs.iter().all(|d| d.category == "open_window"));
        assert_eq!(diffs[0].detail["change"], "missing_in_three_thread");
        assert_eq!(diffs[1].window_occurrence, 1);
        assert_eq!(diffs[2].detail["change"], "extra_in_three_thread");
        assert_eq!(diff_runs(&Run::new(), &run(capture()))[0].detail["scope"], "stop");
    }

    #[test]
    fn containers_compare_counts_visibility_presence_and_kind() {
        let mut a = capture();
        let mut b = capture();
        let ca = &mut a.tree.windows[0].containers;
        let cb = &mut b.tree.windows[0].containers;
        ca.push(ca[0].clone());
        cb.push(cb[0].clone());
        cb[0].row_count = 2;
        cb[1].visible = false;
        ca.push(ca[0].clone());
        cb.push(cb[0].clone());
        cb[2].kind = "grid_box".into();
        let diffs = diff_runs(&run(a), &run(b));
        assert_eq!(diffs.len(), 4);
        assert!(diffs.iter().all(|d| d.category == "container"));
        assert_eq!(diffs[1].detail["vanilla"]["row_count"], 4);
        assert_eq!(diffs[1].detail["three_thread"]["row_count"], 2);
        assert_eq!(diffs[2].detail["three_thread"]["visible"], false);
    }

    #[test]
    fn control_occurrences_preserve_both_disabled_directions_text_visibility_and_presence() {
        let mut a = capture();
        let mut b = capture();
        let x = &mut a.tree.windows[0].controls;
        let y = &mut b.tree.windows[0].controls;
        x.extend([control(""), control(""), control("only_a")]);
        y.extend([control(""), control(""), control("only_b")]);
        x[2].disabled = Some(true);
        y[2].visible = false;
        y[2].frame = Some(99);
        y[0].disabled = Some(true);
        y[0].text = Some("Confirm".into());
        let diffs = diff_runs(&run(a), &run(b));
        assert_eq!(diffs.len(), 6);
        let disabled: Vec<_> = diffs.iter().filter(|d| d.category == "control_disabled").collect();
        assert_eq!(disabled.len(), 2);
        assert_eq!(disabled[0].detail["occurrence"], 1);
        assert_eq!(disabled[0].detail["vanilla"], true);
        assert_eq!(disabled[1].detail["three_thread"], true);
        assert!(diffs.iter().any(|d| d.category == "control_text" && d.detail["three_thread"] == "Confirm"));
        assert!(diffs.iter().any(|d| d.category == "control_visible"));
        assert_eq!(diffs.iter().filter(|d| d.category == "control_presence").count(), 2);
    }

    #[test]
    fn either_frame_or_bound_index_matters_on_visible_controls() {
        let mut a = capture();
        let mut b = capture();
        a.tree.windows[0].controls.push(control("shield"));
        b.tree.windows[0].controls.push(control("shield"));
        b.tree.windows[0].controls[0].frame = None;
        b.tree.windows[0].controls[1].index = Some(5);
        let diffs = diff_runs(&run(a), &run(b));
        assert_eq!(diffs.len(), 2);
        assert!(diffs.iter().all(|d| d.category == "control_frame_or_index"));
    }

    #[test]
    fn tooltip_text_is_lossless_and_visibility_and_delay_alone_also_count() {
        let mut b = capture();
        b.tooltips[0].tip.main = "[Root.GetName]".into();
        b.tooltips[0].tip.delayed.clear();
        let diffs = diff_runs(&run(capture()), &run(b));
        assert_eq!(diffs.len(), 1);
        assert_eq!(diffs[0].category, "tooltip");
        let d = &diffs[0].detail;
        assert_eq!(d["vanilla_main"], "§YBalance§!\n10");
        assert_eq!(d["three_thread_main"], "[Root.GetName]");
        assert_eq!(d["vanilla_delayed"], "Interest");
        assert_eq!(d["three_thread_delayed"], "");
        assert_eq!(d["tags"], json!(["simplified_or_different_text", "missing_delayed", "unexpanded_brackets"]));
        let mut b = capture();
        b.tooltips[0].tip.visible = false;
        assert_eq!(diff_runs(&run(capture()), &run(b))[0].detail["tags"][0], "missing_in_three_thread");
        let mut b = capture();
        b.tooltips[0].tip.delayed.clear();
        assert_eq!(diff_runs(&run(capture()), &run(b)).len(), 1);
        let mut b = capture();
        b.tooltips.clear();
        assert_eq!(diff_runs(&run(capture()), &run(b))[0].category, "tooltip");
    }

    #[test]
    fn hover_targets_are_keyed_clipped_deduplicated_and_include_first_rows() {
        let mut tree = capture().tree;
        let mut row = window("economy/rows[0]");
        row.relation = "list_row".into();
        row.controls = vec![control("row")];
        tree.windows.push(row);
        tree.windows.push(window("topbar"));
        let c = &mut tree.windows[0].controls;
        c.extend([control("take_loan"), control(""), control("a"), control("b"), control("hidden"), control("tiny"), control("outside")]);
        c[5].visible = false;
        c[6].screen_rect.as_mut().unwrap().h = 5;
        c[7].screen_rect.as_mut().unwrap().x = 2000;
        let names = |n| hover_targets(&tree, &[], n).into_iter().map(|t| t.name).collect::<Vec<_>>();
        assert_eq!(names(0), Vec::<&str>::new());
        assert_eq!(names(3), ["take_loan", "a", "row"]);
        assert_eq!(names(10), ["take_loan", "a", "b", "row"]);
        assert_eq!(hover_targets(&tree, &["topbar"], 10).len(), 1);
        assert_eq!(click_control(&tree, &["economy"], &["take_loan"]), Ok(Point { x: 25, y: 36 }));
        tree.windows[0].controls[0].kind = "checkbox".into();
        assert_eq!(click_control(&tree, &["economy"], &["take_loan"]), Ok(Point { x: 25, y: 36 }));
        assert_eq!(click_control(&tree, &[], &["hidden"]), Err("hidden"));
        assert_eq!(click_control(&tree, &[], &["outside"]), Err("off_screen"));
    }

    #[test]
    fn an_unbound_control_or_stuck_animation_rejects_even_an_identical_tree() {
        use eu4_harmony_remote::native_ui::{UnboundControlReason, UnboundControlViolation};
        let mut tree = capture().tree;
        assert!(checked_tree(tree.clone()).is_ok());
        tree.settled = false;
        assert!(checked_tree(tree.clone()).is_err());
        tree.settled = true;
        tree.windows[0].slide_state = 2;
        assert!(checked_tree(tree.clone()).is_err());
        tree.windows[0].slide_state = 0;
        tree.unbound_controls.push(UnboundControlViolation {
            window_name: "economy".into(),
            control_name: "take_loan".into(),
            kind: "button".into(),
            left: true,
            right: false,
            callback_rva: None,
            reason: UnboundControlReason::EmptySignalNotDecorative,
        });
        let mut ledger = Ledger::default();
        ledger.failures.rejected_tree = Some(tree.clone());
        let summary = ledger.summary(Path::new("."));
        assert_eq!(summary.unbound, 1);
        assert!(ledger.check(&summary).is_err());
        assert!(matches!(checked_tree(tree), Err(Stop::Failed(why)) if why.contains("take_loan")));
    }

    #[test]
    fn ledger_preserves_complete_captures_and_every_difference_in_both_formats() {
        let mut b = capture();
        b.tree.windows[0].controls[0].text = Some("Confirm".into());
        b.navigation.push(Note { action: "click take_loan".into(), reason: "disabled".into() });
        b.tooltips[0].tip.delayed = "Changed\n§Y[Root.GetName]§!".into();
        let mut ledger = Ledger { vanilla: run(capture()), three_thread: run(b), enforce: true, ..Default::default() };
        ledger.audit(vec!["thread-boundary: unbound button activated name=take_loan".into()]);
        ledger.discrepancies = diff_runs(&ledger.vanilla, &ledger.three_thread);
        let dir = std::env::temp_dir().join(format!("eu4h-ui-parity-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let folder = dir.join("nested");
        ledger.write(&folder).unwrap();
        let data: Value = serde_json::from_reader(File::open(folder.join("ui-parity-ledger.json")).unwrap()).unwrap();
        let md = fs::read_to_string(folder.join("ui-parity-ledger.md")).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!(data["vanilla"]["stop"]["tree"]["windows"][0]["controls"][0]["text"], "Take loan");
        assert_eq!(data["three_thread"]["stop"]["tooltips"][0]["main"], "§YBalance§!\n10");
        assert_eq!(data["three_thread"]["stop"]["navigation"][0]["reason"], "disabled");
        assert_eq!(data["discrepancies"].as_array().unwrap().len(), 2);
        for diff in data["discrepancies"].as_array().unwrap() {
            assert!(md.contains(&diff.to_string()));
        }
        assert!(md.contains("unbound button activated name=take_loan"));
        let r = ledger.summary(&folder);
        assert!(ledger.check(&r).is_err());
        ledger.enforce = false;
        assert!(ledger.check(&r).is_err());
        ledger.unbound_buttons.clear();
        assert!(ledger.check(&ledger.summary(&folder)).is_ok());
    }

    #[test]
    fn boundary_violations_and_process_hangs_are_fatal_even_when_enforcement_is_off() {
        let mut ledger = Ledger { vanilla: run(capture()), three_thread: run(capture()), ..Default::default() };
        ledger.three_thread.get_mut("stop").unwrap().tooltips[0].tip.settled = false;
        let unbound = "thread-boundary: unbound button activated name=go";
        ledger.audit(vec![unbound.into(), unbound.into()]);
        let r = ledger.summary(Path::new("."));
        assert_eq!((r.timeouts, r.unbound), (1, 1));
        assert!(ledger.check(&r).is_err());

        let mut isolated = Ledger { vanilla: run(capture()), three_thread: run(capture()), ..Default::default() };
        isolated.audit(vec!["drawing: governance projection failed: native rows still own the container".into()]);
        let r_iso = isolated.summary(Path::new("."));
        assert_eq!(r_iso.projection_failures, 1);
        assert!(isolated.check(&r_iso).is_err());
        ledger.enforce = true;
        assert!(ledger.check(&r).is_err());
        ledger.enforce = false;
        let mut hung = Ledger {
            vanilla: run(capture()),
            three_thread: run(capture()),
            failures: Failures {
                process_hangs: vec![HangRecord {
                    mode: "three_thread",
                    save: EARLY,
                    stop_id: "1444_paw_natives".into(),
                    reason: "native_ui.tree had no answer in 15 s".into(),
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(hung.summary(Path::new(".")).hangs, 1);
        assert!(hung.check(&hung.summary(Path::new("."))).is_err());
        hung.failures.process_hangs.clear();
        ledger.audit(vec!["thread-boundary: violation kind=overflow".into()]);
        assert!(ledger.check(&ledger.summary(Path::new("."))).is_err());
    }

    #[test]
    fn open_map_icons_must_stop_moving_between_samples() {
        let mut first = capture().tree;
        first.windows.push(window("unit_mapicon"));
        let mut second = first.clone();
        second.windows[1].position.y += 1;
        assert!(animations_settled(&second));
        assert!(!positions_settled(&first, &second));
        second.windows[1].open = false;
        assert!(!positions_settled(&first, &second));
        first.windows[1].open = false;
        assert!(positions_settled(&first, &second));
    }

    fn unit_row(idx: usize, label: &str, info: &str) -> NativeWindowEntry {
        let mut entry = control("entry_text");
        entry.kind = "text_box".into();
        entry.text = Some(label.into());
        let mut strength = control("info_text");
        strength.kind = "text_box".into();
        strength.text = Some(info.into());
        NativeWindowEntry {
            path: format!("outliner/outliner_list[{idx}]"),
            name: "outliner_unit_entry".into(),
            relation: "list_row".into(),
            open: true,
            slide_state: 0,
            position: GuiPoint::default(),
            controls: vec![entry, strength],
            containers: Vec::new(),
        }
    }

    #[test]
    fn tied_units_move_their_screen_rectangles_to_the_sorted_slots() {
        let mut sample = capture();
        sample.tree.windows = vec![unit_row(1, "B", "12,000"), unit_row(2, "A", "12,000")];
        let slots = [GuiPoint { x: 3, y: 8 }, GuiPoint { x: 7, y: 32 }];
        for (row, pos) in sample.tree.windows.iter_mut().zip(slots) {
            row.position = pos;
            for (i, control) in row.controls.iter_mut().enumerate() {
                control.screen_rect = Some(ScreenRect { x: pos.x + i as i32, y: pos.y + 5, w: 11, h: 12 });
            }
        }
        let (sorted, _) = canonicalize_equal_strength_outliner_units(&sample);
        for ((row, slot), label) in sorted.iter().zip(&sample.tree.windows).zip(["A", "B"]) {
            assert_eq!(row.controls[0].text.as_deref(), Some(label));
            assert_eq!(row.path, slot.path);
            assert_eq!(row.position, slot.position);
            for (control, expected) in row.controls.iter().zip(&slot.controls) {
                assert_eq!(control.screen_rect, expected.screen_rect);
                assert_eq!(control.position, expected.position);
            }
        }
    }

    #[test]
    fn equal_strength_outliner_unit_ties_ignore_heap_order_without_masking_strength_or_estate_order() {
        let mut a = capture();
        let mut b = capture();
        a.tree.windows = vec![unit_row(1, "Free Company", "12,000"), unit_row(2, "Frisian Free Company", "12,000 £general_16 ")];
        b.tree.windows = vec![unit_row(1, "Frisian Free Company", "12,000 £general_16 "), unit_row(2, "Free Company", "12,000")];
        assert!(diff_runs(&run(a), &run(b)).is_empty());

        let mut wrong_strength = capture();
        let mut reference = capture();
        reference.tree.windows = vec![unit_row(1, "1st Army", "20,000"), unit_row(2, "2nd Army", "12,000")];
        wrong_strength.tree.windows = vec![unit_row(1, "2nd Army", "12,000"), unit_row(2, "1st Army", "20,000")];
        assert!(!diff_runs(&run(reference), &run(wrong_strength)).is_empty());

        let mut estate_a = capture();
        let mut estate_b = capture();
        estate_a.tree.windows = vec![unit_row(1, "Clergy", "50%"), unit_row(2, "Nobility", "50%")];
        estate_b.tree.windows = vec![unit_row(1, "Nobility", "50%"), unit_row(2, "Clergy", "50%")];
        estate_a.tree.windows[0].name = "outliner_standard_entry".into();
        estate_a.tree.windows[1].name = "outliner_standard_entry".into();
        estate_b.tree.windows[0].name = "outliner_standard_entry".into();
        estate_b.tree.windows[1].name = "outliner_standard_entry".into();
        assert!(!diff_runs(&run(estate_a), &run(estate_b)).is_empty());

        let mut mapicon_a = capture();
        let mut mapicon_b = capture();
        mapicon_a.tree.windows = vec![window("unit_mapicon")];
        mapicon_b.tree.windows = vec![window("unit_mapicon")];
        mapicon_a.tree.windows[0].controls[0].visible = false;
        mapicon_b.tree.windows[0].controls[0].visible = false;
        mapicon_a.tree.windows[0].controls[0].text = Some("-100%".into());
        mapicon_b.tree.windows[0].controls[0].text = Some("100%".into());
        let ra = run(mapicon_a);
        let mut rb = run(mapicon_b);
        assert!(diff_runs(&ra, &rb).is_empty());
        rb.get_mut("stop").unwrap().tree.windows[0].controls[0].visible = true;
        assert!(!diff_runs(&ra, &rb).is_empty());

        let mut sub_a = capture();
        let mut sub_b = capture();
        let mut big_a = window("development_mapicon/big");
        big_a.name = "big".into();
        let mut big_b = big_a.clone();
        big_b.controls[0].screen_rect.as_mut().unwrap().y += 1;
        sub_a.tree.windows = vec![big_a];
        sub_b.tree.windows = vec![big_b];
        assert!(diff_runs(&run(sub_a), &run(sub_b)).is_empty());
    }
}
