//! One isolated test-game run. Hold a real command batch before its first
//! native update, without a presentation ticket or a world loan. The ordinary
//! display loop continues to pump input, step the camera and submit L1 draws.
//! The worker owns the timeout even if the display stops making progress.
mod input;

use super::{
    running_batch,
    staged::{self, Frame},
};
use crate::{
    input::GuiPos,
    present,
    screenshot::{self, Shot},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{camera::functions, Camera, InGameIdler},
};
use std::{
    cell::RefCell,
    fmt::Write,
    fs,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, OnceLock},
    time::{Duration, Instant},
};

pub struct CameraStop {
    pub x: u32,
    pub y: u32,
    pub height: u32,
    pub glide: bool,
    pub input: bool,
}

struct Test {
    folder: PathBuf,
    stops: Vec<CameraStop>,
    gate: Mutex<Gate>,
    resume: Condvar,
}

enum Gate {
    Ready,
    // Only the main thread takes the tour out, never holding the mutex
    // across game calls, screenshot work or disk I/O.
    Held(Option<Tour>),
    Finished,
}

static TEST: OnceLock<Test> = OnceLock::new();

pub fn camera_tour(folder: PathBuf, stops: Vec<CameraStop>) {
    let _ = TEST.set(Test { folder, stops, gate: Mutex::new(Gate::Ready), resume: Condvar::new() });
}

pub(super) fn hold() {
    let Some(test) = TEST.get() else { return };
    if !test.folder.join("start").is_file() || !staged::is_active() {
        return;
    }
    // A concurrent drain either sees the hold and cancels it, or prevents
    // this nonblocking sample from recognizing a running command.
    let mut gate = test.gate.lock().unwrap_or_else(|e| e.into_inner());
    if !matches!(*gate, Gate::Ready) {
        return;
    }
    let Some(batch) = running_batch() else { return };
    *gate = Gate::Held(Some(Tour::new(batch)));
    test.wait(gate, Duration::from_secs(30));
}

impl Test {
    fn wait(&self, gate: std::sync::MutexGuard<'_, Gate>, timeout: Duration) -> bool {
        let (mut gate, _) = self.resume.wait_timeout_while(gate, timeout, |g| matches!(g, Gate::Held(_))).unwrap_or_else(|e| e.into_inner());
        if matches!(*gate, Gate::Held(_)) {
            *gate = Gate::Finished;
            drop(gate);
            log!("camera tour: failed (simulation wait timed out)");
            return false;
        }
        true
    }

    fn end(&self, result: Result<()>) {
        let mut gate = self.gate.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*gate, Gate::Held(_)) {
            *gate = Gate::Finished;
            self.resume.notify_one();
            drop(gate);
            match result {
                Ok(()) => log!("camera tour: completed {} stops", self.stops.len()),
                Err(reason) => log!("camera tour: failed ({reason})"),
            }
        }
    }
}

pub(super) fn cancel() {
    if let Some(test) = TEST.get() {
        test.end(Err("world drained".into()));
    }
}

// These are the known live-world alternatives at prepared map draw sites.
// Checking them supplements the batch and publication checks. It is not a
// general-purpose memory read detector.
pub(super) fn world_access(reason: &'static str) {
    if let Some(test) = TEST.get() {
        test.end(Err(reason.into()));
    }
}

#[derive(Default)]
struct Counts {
    models: Option<Models>,
    icons: Option<Icons>,
    particles: Option<usize>,
    windows: Vec<Window>,
}

struct Models {
    units: usize,
    total: usize,
}
struct Icons {
    total: usize,
    strength: usize,
}
struct Window {
    position: GuiPos,
    width: i32,
    height: i32,
}

thread_local! {
    static DRAW: RefCell<Option<Counts>> = const { RefCell::new(None) };
}

pub(super) fn active() -> bool {
    DRAW.with_borrow(Option::is_some)
}

pub(super) fn meshes(visible_units: usize, visible_models: usize) {
    DRAW.with_borrow_mut(|draw| {
        if let Some(c) = draw {
            c.models = Some(Models { units: visible_units, total: visible_models });
        }
    });
}

pub(super) fn particles(visible: usize) {
    DRAW.with_borrow_mut(|draw| {
        if let Some(c) = draw {
            c.particles = Some(visible);
        }
    });
}

pub(super) fn icons(visible_icons: usize, visible_strength_windows: usize) {
    DRAW.with_borrow_mut(|draw| {
        if let Some(c) = draw {
            c.icons = Some(Icons { total: visible_icons, strength: visible_strength_windows });
        }
    });
}

pub(super) fn strength_window(position: GuiPos, width: i32, height: i32) {
    DRAW.with_borrow_mut(|draw| {
        if let Some(c) = draw {
            c.windows.push(Window { position, width, height });
        }
    });
}

struct Tour {
    playback: input::Playback,
    batch: u64,
    sequence: Option<u64>,
    index: usize,
    shot: Option<Arc<Shot>>,
    gliding_from: Option<View>,
    glide_frames: usize,
    frames: String,
    windows: String,
}

impl Tour {
    fn new(batch: u64) -> Self {
        Self {
            playback: input::Playback::default(),
            batch,
            sequence: None,
            index: 0,
            shot: None,
            gliding_from: None,
            glide_frames: 0,
            frames: "index\tsequence\tbatch\tsubmitted\tx\ty\theight\tleft\tright\tunits\tmeshes\ticons\tstrength_windows\tdraw_us\tglide_frames\tparticles\n"
                .into(),
            windows: "index\tx\ty\twidth\theight\n".into(),
        }
    }

    fn verify(&mut self, batch: Option<u64>, sequence: u64) -> Result<()> {
        if batch != Some(self.batch) || *self.sequence.get_or_insert(sequence) != sequence {
            return Err(format!("stop {}: world batch or publication changed", self.index));
        }
        Ok(())
    }

    fn before(&mut self, test: &Test, m: &Memory, frame: &Frame) -> Result<Step> {
        self.verify(running_batch(), frame.sequence())?;
        if let Some(shot) = &self.shot {
            let Some(result) = shot.taken() else { return Ok(Step::Wait) };
            let image = result.map_err(|e| e.message)?;
            fs::write(test.folder.join(format!("{}.png", self.index)), image.png).map_err(|e| e.to_string())?;
            self.shot = None;
            self.index += 1;
            self.glide_frames = 0;
            if self.index == test.stops.len() {
                fs::write(test.folder.join("windows.tsv"), &self.windows).map_err(|e| e.to_string())?;
                fs::write(test.folder.join("frames.tsv"), &self.frames).map_err(|e| e.to_string())?;
                return Ok(Step::Done);
            }
        }
        // The PNG can finish encoding just before the presenting thread
        // unlocks the previous surface. Keep drawing while that happens.
        if screenshot::is_active() {
            return Ok(Step::Wait);
        }
        let stop = &test.stops[self.index];
        let idler = frame.idler();
        let camera = m.ptr(idler + InGameIdler::CAMERA)?;
        if camera == 0 || m.ptr(camera)? != m.at(Camera::CLASS) || m.u8(camera + Camera::LOCKED)? != 0 {
            return Err("missing or locked camera".into());
        }
        if stop.input {
            if !self.playback.advance(self.index, m, camera)? {
                return Ok(Step::Wait);
            }
        } else if self.index != 0 {
            if let Some(origin) = self.gliding_from {
                let current = View::read(m, camera)?;
                if !current.near(stop) {
                    if current != origin {
                        self.glide_frames += 1;
                    }
                    return Ok(Step::Wait);
                }
                if self.glide_frames == 0 {
                    return Err("glide reached its destination without an intermediate view".into());
                }
                self.gliding_from = None;
            } else {
                // The game's own goal setter picks the nearest wrapped copy.
                // No province lookup, manual matrix updates or synthetic dt.
                functions::LOOK_AT_POSITION.call(m, [idler, stop.x as usize, stop.y as usize])?;
                let x = f32::from_bits(m.u32(camera + Camera::GOAL_LOOK_AT)?);
                let goal = [x, stop.height as f32, stop.y as f32];
                functions::LOOK_FROM.call(m, [camera, goal.as_ptr() as usize])?;
                if stop.glide {
                    self.gliding_from = Some(View::read(m, camera)?);
                    return Ok(Step::Wait);
                }
            }
            functions::SETTLE.call(m, [camera])?;
        }
        let view = View::read(m, camera)?;
        if !stop.input && !view.near(stop) {
            return Err(format!("stop {}: camera is at {view:?}", self.index));
        }
        self.shot = Some(screenshot::request(100).map_err(|e| e.message)?);
        Ok(Step::Capture(view))
    }

    fn record(&mut self, view: View, counts: Counts, elapsed: Duration) -> Result<()> {
        let models = counts.models.ok_or("missing model projection")?;
        let icons = counts.icons.ok_or("missing icon projection")?;
        let particles = counts.particles.ok_or("missing particle projection")?;
        if counts.windows.len() != icons.strength {
            return Err("missing strength window bounds".into());
        }
        let index = self.index;
        for window in counts.windows {
            let [x, y] = window.position.xy();
            writeln!(self.windows, "{index}\t{x}\t{y}\t{}\t{}", window.width, window.height).unwrap();
        }
        writeln!(
            self.frames,
            "{index}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{particles}",
            self.sequence.unwrap(),
            self.batch,
            present::submitted(),
            view.x,
            view.y,
            view.height,
            u8::from(view.left),
            u8::from(view.right),
            models.units,
            models.total,
            icons.total,
            icons.strength,
            elapsed.as_micros(),
            self.glide_frames
        )
        .unwrap();
        Ok(())
    }
}

enum Step {
    Wait,
    Capture(View),
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct View {
    x: u32,
    y: u32,
    height: u32,
    left: bool,
    right: bool,
}

impl View {
    fn read(m: &Memory, camera: usize) -> Result<Self> {
        let coordinate = |offset| -> Result<i32> {
            let value = f32::from_bits(m.u32(camera + offset)?);
            if !value.is_finite() {
                return Err("non-finite camera coordinate".into());
            }
            Ok(value.round() as i32)
        };
        let views = Camera::from_addr(camera).ok_or("missing camera")?.views(m)?;
        Ok(Self {
            x: coordinate(Camera::LOOK_AT)?.rem_euclid(5632) as u32,
            y: coordinate(Camera::LOOK_AT + 8)? as u32,
            height: coordinate(Camera::POSITION + 4)? as u32,
            left: views.left_active,
            right: views.right_active,
        })
    }

    fn near(&self, stop: &CameraStop) -> bool {
        self.x == stop.x && self.y == stop.y && self.height == stop.height
    }
}

pub(super) fn observe(m: &Memory, frame: &Frame, draw: impl FnOnce() -> bool) -> bool {
    let Some(test) = TEST.get() else { return draw() };
    let Some(mut tour) = ({
        let mut gate = test.gate.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *gate {
            Gate::Held(run) => run.take(),
            _ => None,
        }
    }) else {
        return draw();
    };
    // A panic can be caught by a native hook outside this function. Do not
    // leave a partly observed frame or wait for the simulation timeout.
    struct InFlight<'a>(&'a Test);
    impl Drop for InFlight<'_> {
        fn drop(&mut self) {
            if std::thread::panicking() {
                DRAW.take();
                self.0.end(Err("interrupted display".into()));
            }
        }
    }
    let _guard = InFlight(test);
    let step = match tour.before(test, m, frame) {
        Ok(step) => step,
        Err(reason) => {
            test.end(Err(reason));
            return draw();
        }
    };
    if matches!(step, Step::Capture(_)) {
        DRAW.set(Some(Counts::default()));
    }
    let started = Instant::now();
    let drawn = draw();
    let elapsed = started.elapsed();
    let counts = DRAW.take();
    let result = tour.verify(running_batch(), frame.sequence()).and_then(|_| {
        if !drawn || staged::current_sequence(frame.idler()) != Some(frame.sequence()) {
            Err("L1 draw dropped or publication retired".into())
        } else if let Step::Capture(view) = step {
            tour.record(view, counts.unwrap(), elapsed)
        } else {
            Ok(())
        }
    });
    if result.is_err() || matches!(step, Step::Done) {
        test.end(result);
    } else if let Gate::Held(slot) = &mut *test.gate.lock().unwrap_or_else(|e| e.into_inner()) {
        *slot = Some(tour);
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_returned_loan_or_new_publication_breaks_a_tour() {
        let mut tour = Tour::new(7);
        tour.verify(Some(7), 18).unwrap();
        tour.verify(Some(7), 18).unwrap();
        assert!(tour.verify(Some(8), 18).is_err());
        assert!(tour.verify(None, 18).is_err());
        assert!(tour.verify(Some(7), 19).is_err());
    }

    #[test]
    fn timeout_or_cancellation_even_inside_draw_frees_the_worker() {
        let test = Test { folder: PathBuf::new(), stops: vec![], gate: Mutex::new(Gate::Held(None)), resume: Condvar::new() };
        assert!(!test.wait(test.gate.lock().unwrap(), Duration::ZERO));
        assert!(matches!(*test.gate.lock().unwrap(), Gate::Finished));
        std::thread::scope(|scope| {
            let mut gate = test.gate.lock().unwrap();
            *gate = Gate::Held(None);
            scope.spawn(|| test.end(Err("drained".into())));
            assert!(test.wait(gate, Duration::from_secs(5)));
            assert!(matches!(*test.gate.lock().unwrap(), Gate::Finished));
        });
    }

    #[test]
    fn a_frame_without_all_projection_reports_cannot_pass() {
        let mut tour = Tour::new(7);
        tour.verify(Some(7), 18).unwrap();
        let view = View { x: 2800, y: 1500, height: 120, left: false, right: false };
        assert!(tour.record(view, Counts::default(), Duration::ZERO).is_err());
        DRAW.set(Some(Counts::default()));
        meshes(3, 7);
        icons(5, 1);
        particles(2);
        strength_window(GuiPos::new(6, 7), 80, 42);
        tour.record(view, DRAW.take().unwrap(), Duration::from_micros(51)).unwrap();
        assert_eq!(tour.windows.lines().last().unwrap(), "0\t6\t7\t80\t42");
        let line = tour.frames.lines().last().unwrap();
        assert!(line.starts_with("0\t18\t7\t"));
        assert!(line.ends_with("\t2800\t1500\t120\t0\t0\t3\t7\t5\t1\t51\t0\t2"));
    }
}
