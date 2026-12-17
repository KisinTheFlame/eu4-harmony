//! Compare new sight lines from one publication with the game's drawing path.
use super::{
    logs::Mark,
    visual::{self, Frame},
    Build, Game, Parameter, Parameters, Played, Scenario, Stop,
};
use eu4_harmony_remote::{
    camera::{Camera, CameraRequest},
    input::{InputRequest, Keys},
    menu::MenuRequest,
    questions::{Question, QuestionRequest},
    screenshot::{Screenshot, ScreenshotRequest},
    session::Session,
    time::TimeRequest,
    CountryTag,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, path::Path, time::Duration};

pub struct CameraTour;

#[derive(Clone, Copy)]
struct View {
    x: u32,
    y: u32,
    height: u32,
    glide: bool,
}

const fn view(x: u32, y: u32, height: u32) -> View {
    View { x, y, height, glide: false }
}

const fn glide(to: View) -> View {
    View { glide: true, ..to }
}

const PARIS: View = view(2842, 1494, 120);
const ROUTE: &[View] = &[
    PARIS,
    glide(view(2806, 1548, 120)), // London
    view(4928, 1232, 120),        // Kyoto
    view(4928, 1232, 1300),
    glide(view(4928, 1232, 180)),
    view(5610, 325, 260), // Fiji and Tonga on opposite sides of the seam
    glide(view(22, 325, 260)),
    view(1254, 1187, 140), // Mexico
    PARIS,
];

fn start(game: &mut Game, fog: bool) -> Played<()> {
    game.restart()?;
    let country = fog.then_some(CountryTag(*b"FRA"));
    let session: Session = game.ask(&MenuRequest::Start { country })?;
    game.check(session.observing != fog && session.player == country, format!("expected {country:?}, got {session:?}"))?;
    let () = game.ask(&TimeRequest::Pause {})?;
    // The country introduction otherwise covers the center of each shot.
    let () = game.ask(&InputRequest::Key { keys: Keys::parse("escape").map_err(Stop::Failed)?, repeat: None })?;
    // A map tooltip at the default center can cover part of a unit counter.
    let () = game.ask(&InputRequest::Move { x: 51, y: 53, modifiers: None, scale: None })?;
    if fog {
        // France starts with The Hundred Years' War in France awaiting an
        // answer. Until answered, advance returns before a batch starts.
        let questions: Vec<Question> = game.ask(&QuestionRequest::List {})?;
        for q in questions {
            if let Some(first) = q.options.first() {
                let () = game.ask(&QuestionRequest::Answer { question: q.id, option: first.option })?;
            }
        }
    }
    Ok(())
}

fn look(game: &mut Game, view: View) -> Played<()> {
    let _: Camera = game.ask(&CameraRequest::LookAt { province: None, x: Some(view.x), y: Some(view.y), glide: None })?;
    let _: Camera = game.ask(&CameraRequest::Zoom { height: view.height })?;
    std::thread::sleep(Duration::from_millis(400));
    let now: Camera = game.ask(&CameraRequest::Get {})?;
    game.check(now.x == view.x && now.y == view.y && now.height == view.height, format!("unexpected camera {now:?}"))
}

fn reference(game: &mut Game, out: &Path) -> Played<()> {
    for (index, &view) in ROUTE.iter().enumerate() {
        look(game, view)?;
        let shot: Screenshot = game.ask(&ScreenshotRequest::Take { scale: None })?;
        fs::write(out.join(format!("reference-{index}.png")), shot.image.bytes).map_err(io)?;
    }
    Ok(())
}

fn io(err: std::io::Error) -> Stop {
    Stop::Failed(format!("camera tour: {err}"))
}

fn settings() -> String {
    let stops = ROUTE.iter().map(|&View { x, y, height, glide }| format!("{{ x = {x}, y = {y}, height = {height}, glide = {glide} }}")).collect::<Vec<_>>();
    format!("{SEED}camera-tour = [{}]\n", stops.join(", "))
}

const SEED: &str = "[test-switches]\nfixed-rng-seed = 111444\n";

impl Scenario for CameraTour {
    fn name(&self) -> &'static str {
        "camera-tour"
    }

    fn about(&self) -> &'static str {
        "pan, zoom and cross the seam on one publication and compare units with the game's drawing path"
    }

    fn build(&self, _: &Parameters) -> Build {
        Build::Dev
    }

    fn minutes(&self) -> u32 {
        2
    }

    fn parameters(&self) -> &'static [Parameter] {
        &[Parameter { name: "fog", default: "false", about: "play France and require concealed armies overseas" }]
    }

    fn play(&self, game: &mut Game, parameters: &Parameters, record: &mut Value) -> Played<()> {
        let fog = parameters.flag("fog")?;
        let user = game.user()?;
        let out = user.logs().join("camera-tour");
        // A fresh process for the held run prevents a visit for the reference
        // from populating any cache or creating units for the display thread.
        game.options(Some(format!("{SEED}game-paths = [\"drawing-thread\"]\n")));
        start(game, fog)?;
        fs::create_dir_all(&out).map_err(io)?;
        reference(game, &out)?;
        game.end();
        game.options(Some(settings()));
        start(game, fog)?;
        look(game, PARIS)?;
        let mark = Mark::of(&user);
        let capture = user.path().join("camera-tour");
        fs::create_dir_all(&capture).map_err(io)?;
        fs::write(capture.join("start"), []).map_err(io)?;
        let advanced = game.advance(1)?;
        let held = out.join("held");
        fs::rename(capture, &held).map_err(io)?;
        let messages = mark.messages(&user.core_log(), eu4_harmony_logging::CORE);
        let result = messages.iter().find(|line| line.starts_with("camera tour:"));
        game.check(
            result == Some(&format!("camera tour: completed {} stops", ROUTE.len())),
            format!("camera tour: {result:?}, advance stopped at {}", advanced.date),
        )?;
        let frames: Vec<Submission> = read_table(&held.join("frames.tsv"))?;
        *record = json!({"frames":frames, "comparisons":[]});
        verify(&frames, fog).map_err(Stop::Failed)?;
        for (i, frame) in frames.iter().enumerate() {
            let expected = screenshot(&out.join(format!("reference-{i}.png")))?;
            let actual = screenshot(&held.join(format!("{i}.png")))?;
            let comparison = compare(&expected, &actual);
            record["comparisons"].as_array_mut().unwrap().push(json!(comparison));
            game.check(comparison.agrees(frame), format!("stop {i}: differs from the game: {comparison:?}"))?;
        }
        Ok(())
    }

    fn report(&self, record: &Value) -> Vec<String> {
        let Some(rows) = record["frames"].as_array() else { return vec![] };
        rows.iter()
            .zip(record["comparisons"].as_array().into_iter().flatten())
            .map(|(row, diff)| {
                format!(
                    "- Frame {} on publication {} at ({}, {}), height {}: {} unit models, {} strength windows, {} matching labels.",
                    row["submitted"], row["sequence"], row["x"], row["y"], row["height"], row["units"], row["strength_windows"], diff["matched"]
                )
            })
            .collect()
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Submission {
    index: usize,
    sequence: u64,
    batch: u64,
    submitted: u64,
    x: u32,
    y: u32,
    height: u32,
    left: u8,
    right: u8,
    units: usize,
    meshes: usize,
    icons: usize,
    strength_windows: usize,
    draw_us: u64,
    glide_frames: usize,
}

fn read_table<T: serde::de::DeserializeOwned>(path: &Path) -> Played<Vec<T>> {
    let text = fs::read_to_string(path).map_err(io)?;
    let mut lines = text.lines();
    let names = lines.next().unwrap_or_default().split('\t').collect::<Vec<_>>();
    lines
        .map(|line| {
            let mut row = json!({});
            for (key, cell) in names.iter().zip(line.split('\t')) {
                row[*key] = json!(cell.parse::<i64>().map_err(|_| Stop::Failed(format!("invalid camera measurement {line}")))?);
            }
            serde_json::from_value(row).map_err(|e| Stop::Failed(format!("{}: {e}", path.display())))
        })
        .collect()
}

fn verify(frames: &[Submission], fog: bool) -> Result<(), String> {
    if frames.len() != ROUTE.len() {
        return Err(format!("expected {} stops, got {}", ROUTE.len(), frames.len()));
    }
    let origin = &frames[0];
    for (i, (f, goal)) in frames.iter().zip(ROUTE).enumerate() {
        if f.index != i || f.sequence != origin.sequence || f.batch != origin.batch || (i > 0 && frames[i - 1].submitted >= f.submitted) {
            return Err(format!("stop {i} changed publication or repeated a frame: {f:?}"));
        }
        if f.x != goal.x || f.y != goal.y || f.height != goal.height || (goal.glide && f.glide_frames == 0) {
            return Err(format!("stop {i} did not complete the planned camera movement: {f:?}"));
        }
        // From London, France can see the edge of the continent. Models
        // can intersect the frustum without a counter inside the screen.
        // Leave that stop to the independent screenshot comparison.
        let hidden = goal.height == 1300 || fog && (2..=7).contains(&i);
        if !(fog && i == 1) && ((f.units == 0) != hidden || (f.strength_windows == 0) != hidden) {
            return Err(format!("stop {i} has unexpected unit visibility: {f:?}"));
        }
    }
    let before = &frames[5];
    let after = &frames[6];
    // The nearest copy can remain active as the center crosses the seam.
    // The exact endpoints and intermediate frames were checked above.
    if before.left + before.right != 1 || after.left + after.right != 1 {
        return Err("the glide lost its wrap view".into());
    }
    Ok(())
}

fn screenshot(path: &Path) -> Played<Frame> {
    let (width, height, bgr) = visual::decode_png_bgr(&fs::read(path).map_err(io)?).map_err(Stop::Failed)?;
    Ok(Frame { width, height, frame_width: width, frame_height: height, bgr })
}

#[derive(Debug, Serialize)]
struct Comparison {
    scene_diff: f64,
    expected: usize,
    shown: usize,
    matched: usize,
    both_sides: bool,
}

impl Comparison {
    fn agrees(&self, frame: &Submission) -> bool {
        self.scene_diff < 0.10
            && self.expected == self.matched
            && self.shown == self.expected
            && if frame.strength_windows == 0 { self.expected == 0 } else { self.expected > 0 && (!matches!(frame.index, 5 | 6) || self.both_sides) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Marker {
    x: u32,
    y: u32,
    navy: bool,
}

// Locate the full green morale bars independently in both opening-day
// screenshots. The unscaled land and naval panels have the same seven-pixel
// gradient, with a gold or steel border respectively. Count only complete
// strips. The camera test also logs clipped and overlapping windows.
fn markers(frame: &Frame) -> Vec<Marker> {
    let stride = frame.width as usize * 3;
    let mut found = Vec::new();
    for (i, rgb) in frame.bgr.chunks_exact(3).enumerate() {
        if rgb[0] > 3 || !(140..=144).contains(&rgb[1]) || !(21..=27).contains(&rgb[2]) {
            continue;
        }
        let x = i as u32 % frame.width;
        let y = i as u32 / frame.width;
        if x < 75 || y < 4 || x + 75 >= frame.width || y + 20 >= frame.height {
            continue;
        }
        let center = i * 3;
        let green = |at: usize| frame.bgr[at + 1];
        if green(center - 3) < 137
            || green(center + 3) < 137
            || !(76..=86).contains(&green(center - 9))
            || !(76..=86).contains(&green(center + 9))
            || !(79..=91).contains(&green(center - 2 * stride))
            || !(50..=62).contains(&green(center + 11 * stride))
        {
            continue;
        }
        let navy = frame.bgr[center - 12] > frame.bgr[center - 10];
        found.push(Marker { x, y, navy });
    }
    found
}

fn compare(reference: &Frame, held: &Frame) -> Comparison {
    let expected = markers(reference);
    let actual = markers(held);
    let mut matched = 0;
    let mut left = false;
    let mut right = false;
    for marker in &expected {
        if !actual.contains(marker) {
            continue;
        }
        // The strength and flag are on opposite sides of the bar on land
        // and at sea. Check the two separately, including the white digits.
        let Marker { x, y, navy } = *marker;
        let flag = if navy { x + 43 } else { x - 67 };
        let label = if navy { x + 13 } else { x - 34 };
        let agrees = |at, width| reference.region_diff_ratio(held, at, y - 2, at + width, y + 13, 55).is_some_and(|d| d < 0.04);
        if agrees(flag, 21) && agrees(label, 24) {
            matched += 1;
            left |= x < held.width / 2;
            right |= x > held.width / 2;
        }
    }
    let same_size = reference.width == held.width && reference.height == held.height;
    Comparison {
        scene_diff: if same_size { reference.diff_ratio(held, 110) } else { 1.0 },
        expected: expected.len(),
        shown: actual.len(),
        matched,
        both_sides: left && right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> Vec<Submission> {
        ROUTE
            .iter()
            .enumerate()
            .map(|(index, v)| Submission {
                index,
                sequence: 7,
                batch: 19,
                submitted: index as u64 * 10,
                x: v.x,
                y: v.y,
                height: v.height,
                left: u8::from(index == 5),
                right: u8::from(index == 6),
                units: usize::from(index != 3),
                meshes: 10,
                icons: 10,
                strength_windows: usize::from(index != 3),
                draw_us: 1000,
                glide_frames: usize::from(v.glide) * 5,
            })
            .collect()
    }

    #[test]
    fn a_trip_must_stay_on_one_publication_and_cross_the_seam() {
        let mut stops = frames();
        assert!(verify(&stops, false).is_ok());
        assert!(verify(&stops, true).is_err());
        stops[6].sequence += 1;
        assert!(verify(&stops, false).is_err());
        stops[6].sequence -= 1;
        stops[6].right = 0;
        assert!(verify(&stops, false).is_err());
    }

    #[test]
    fn identical_terrain_cannot_hide_a_missing_label() {
        let mut scene = Frame { width: 400, height: 64, frame_width: 400, frame_height: 64, bgr: vec![0; 400 * 64 * 3] };
        let frame = &frames()[2];
        assert!(!compare(&scene, &scene).agrees(frame));
        let draw_bar = |scene: &mut Frame, x: usize| {
            let p = (20 * 400 + x) * 3;
            scene.bgr[p + 2] = 25;
            for (offset, g) in [(0, 142), (-1, 142), (1, 142), (-3, 81), (3, 81), (-800, 85), (4400, 56)] {
                scene.bgr[p.checked_add_signed(offset * 3).unwrap() + 1] = g;
            }
        };
        draw_bar(&mut scene, 120);
        let mut reference = scene.clone();
        draw_bar(&mut reference, 280);
        assert!(compare(&reference, &reference).agrees(frame));
        assert!(!compare(&reference, &scene).agrees(frame));
        let mut changed = reference.clone();
        changed.bgr[(20 * 400 + 250) * 3..(20 * 400 + 270) * 3].fill(255);
        assert!(!compare(&reference, &changed).agrees(frame));
    }
}
