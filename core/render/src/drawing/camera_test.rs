//! Camera gestures and projection counts on a held display test.
mod input;

use super::{
    display_test::{self, Route, Sample},
    staged::Frame,
};
use crate::{input::GuiPos, present};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{camera::functions, Camera, InGameIdler},
};
use std::{
    cell::RefCell,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub struct CameraStop {
    pub x: u32,
    pub y: u32,
    pub height: u32,
    pub glide: bool,
    pub input: bool,
}

pub fn camera_tour(folder: PathBuf, stops: Vec<CameraStop>) {
    display_test::install(folder, display_test::Kind::Camera, stops.len(), Tour::new(stops));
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
    stops: Vec<CameraStop>,
    view: Option<View>,
    gliding_from: Option<View>,
    glide_frames: usize,
    settled_fades: Option<[u32; 3]>,
    settle_started: Option<Instant>,
    frames: String,
    windows: String,
}

impl Tour {
    fn new(stops: Vec<CameraStop>) -> Self {
        Self {
            playback: input::Playback::default(),
            stops,
            view: None,
            gliding_from: None,
            glide_frames: 0,
            settled_fades: None,
            settle_started: None,
            frames: "index\tsequence\tbatch\tsubmitted\tx\ty\theight\tleft\tright\tunits\tmeshes\ticons\tstrength_windows\tdraw_us\tglide_frames\tparticles\n"
                .into(),
            windows: "index\tx\ty\twidth\theight\n".into(),
        }
    }
}

impl Drop for Tour {
    fn drop(&mut self) {
        if self.view.is_some() {
            DRAW.take();
        }
    }
}

impl Route for Tour {
    fn ready(&mut self, at: &Sample, m: &Memory, frame: &Frame) -> Result<bool> {
        let stop = &self.stops[at.index];
        let idler = frame.idler();
        let camera = m.ptr(idler + InGameIdler::CAMERA)?;
        if camera == 0 || m.ptr(camera)? != m.at(Camera::CLASS) || m.u8(camera + Camera::LOCKED)? != 0 {
            return Err("missing or locked camera".into());
        }
        if self.settled_fades.is_none() {
            if stop.input {
                if !self.playback.advance(at.index, m, camera)? {
                    return Ok(false);
                }
            } else if at.index != 0 {
                if let Some(origin) = self.gliding_from {
                    let current = View::read(m, camera)?;
                    if !current.near(stop) {
                        if current != origin {
                            self.glide_frames += 1;
                        }
                        return Ok(false);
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
                        return Ok(false);
                    }
                }
                functions::SETTLE.call(m, [camera])?;
            }
        }
        let view = View::read(m, camera)?;
        if !stop.input && !view.near(stop) {
            return Err(format!("stop {}: camera is at {view:?}", at.index));
        }
        if !stop.input {
            // Map label and trade-route fades (`map + 0x63c`, `+0x640`, `+0x100`)
            // ramp at 1.0 per second across draw frames (`0x10a5a28..0x10a5b29`)
            // until clamping to `0.0` or `1.0`. Hold on the same publication
            // until those fades reach their steady-state endpoints regardless of
            // display refresh rate, matching the reference stop.
            let map = m.ptr(m.ptr(idler + 0x330)? + 0x360)?;
            let fades = [m.u32(map + 0x63c)?, m.u32(map + 0x640)?, m.u32(map + 0x100)?];
            let endpoints = fades.into_iter().all(|bits| bits == 0 || bits == 1f32.to_bits());
            let stable = self.settled_fades == Some(fades) && endpoints;
            self.settled_fades = Some(fades);
            let started = *self.settle_started.get_or_insert_with(Instant::now);
            if !stable && started.elapsed() < Duration::from_millis(1500) {
                return Ok(false);
            }
        }
        self.view = Some(view);
        DRAW.set(Some(Counts::default()));
        Ok(true)
    }

    fn save(&self, folder: &Path) -> Result<()> {
        fs::write(folder.join("windows.tsv"), &self.windows).map_err(|e| e.to_string())?;
        fs::write(folder.join("frames.tsv"), &self.frames).map_err(|e| e.to_string())
    }

    fn record(&mut self, at: &Sample, elapsed: Duration) -> Result<()> {
        let view = self.view.take().ok_or("missing camera view")?;
        let counts = DRAW.take().ok_or("missing projection reports")?;
        let models = counts.models.ok_or("missing model projection")?;
        let icons = counts.icons.ok_or("missing icon projection")?;
        let particles = counts.particles.ok_or("missing particle projection")?;
        if counts.windows.len() != icons.strength {
            return Err("missing strength window bounds".into());
        }
        let index = at.index;
        for window in counts.windows {
            let [x, y] = window.position.xy();
            writeln!(self.windows, "{index}\t{x}\t{y}\t{}\t{}", window.width, window.height).unwrap();
        }
        writeln!(
            self.frames,
            "{index}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{particles}",
            at.sequence,
            at.batch,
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
        self.glide_frames = 0;
        self.settled_fades = None;
        self.settle_started = None;
        Ok(())
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_without_all_projection_reports_cannot_pass() {
        let mut tour = Tour::new(vec![]);
        let at = Sample { index: 0, batch: 7, sequence: 18, started: std::time::Instant::now() };
        let view = View { x: 2800, y: 1500, height: 120, left: false, right: false };
        tour.view = Some(view);
        DRAW.set(Some(Counts::default()));
        assert!(tour.record(&at, Duration::ZERO).is_err());
        tour.view = Some(view);
        DRAW.set(Some(Counts::default()));
        meshes(3, 7);
        icons(5, 1);
        particles(2);
        strength_window(GuiPos::new(6, 7), 80, 42);
        tour.record(&at, Duration::from_micros(51)).unwrap();
        assert_eq!(tour.windows.lines().last().unwrap(), "0\t6\t7\t80\t42");
        let line = tour.frames.lines().last().unwrap();
        assert!(line.starts_with("0\t18\t7\t"));
        assert!(line.ends_with("\t2800\t1500\t120\t0\t0\t3\t7\t5\t1\t51\t0\t2"));
    }
}
