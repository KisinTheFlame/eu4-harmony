//! Send the same inputs as remote control, with optional real-time and
//! submitted-frame waits after each gesture. The driver records delivery,
//! never success. The scenario inspects the pixels and executed commands.
use super::{
    display_test::{self, Route, Sample},
    staged::Frame,
};
use crate::{
    d3d9,
    input::{self, Action, FrameSize, Taken},
    present, window_input,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub struct GuiStop {
    pub input: Option<Action>,
    pub frames: u32,
    pub ms: u32,
}

pub fn gui_tour(folder: PathBuf, stops: Vec<GuiStop>, during_save: bool) {
    let frames = "index\tsequence\tbatch\tsubmitted\tstarted_us\thandled_us\tcaptured_us\thandled_frame\tinput\n".into();
    let kind = if during_save { display_test::Kind::Save } else { display_test::Kind::Gui };
    display_test::install(folder, kind, stops.len(), Tour { stops, frames, size: None, pending: None });
}

struct Tour {
    stops: Vec<GuiStop>,
    frames: String,
    size: Option<FrameSize>,
    pending: Option<Pending>,
}

#[derive(Clone, Copy)]
struct Moment {
    elapsed: Duration,
    submitted: u64,
}

struct Pending {
    started: Duration,
    input: Option<Taken>,
    handled: Option<Moment>,
    capture: Option<Moment>,
}

impl Pending {
    fn ready(&mut self, stop: &GuiStop, now: Moment, delivered: bool) -> bool {
        if !delivered {
            return false;
        }
        let since = self.handled.get_or_insert(now);
        if now.submitted < since.submitted + u64::from(stop.frames) || now.elapsed < since.elapsed + Duration::from_millis(u64::from(stop.ms)) {
            return false;
        }
        self.capture = Some(now);
        true
    }

    fn record(self, at: &Sample, submitted: u64, frames: &mut String) -> Result<()> {
        let handled = self.handled.ok_or("missing input delivery")?;
        let capture = self.capture.ok_or("missing GUI capture")?;
        if submitted != capture.submitted + 1 {
            return Err(format!("stop {} did not submit exactly one screenshot frame", at.index));
        }
        writeln!(
            frames,
            "{}\t{}\t{}\t{submitted}\t{}\t{}\t{}\t{}\t{}",
            at.index,
            at.sequence,
            at.batch,
            self.started.as_micros(),
            handled.elapsed.as_micros(),
            capture.elapsed.as_micros(),
            handled.submitted,
            self.input.map_or(0, |taken| taken.0)
        )
        .unwrap();
        Ok(())
    }
}

impl Route for Tour {
    fn ready(&mut self, at: &Sample, _: &Memory, _: &Frame) -> Result<bool> {
        // Use the main thread's logical viewport under presentation ownership.
        let device = d3d9::producer(d3d9::last_device());
        let (width, height) = unsafe { d3d9::screen(device) };
        let size = FrameSize::new(width as u32, height as u32);
        if size.is_empty() || *self.size.get_or_insert(size) != size || window_input::window().is_none() {
            return Err(format!("stop {}: missing window or changed viewport {size:?}", at.index));
        }
        let stop = &self.stops[at.index];
        if self.pending.is_none() {
            let started = at.started.elapsed();
            let input = stop.input.clone().map(|action| input::take(true, action, 100)).transpose().map_err(|e| e.message)?;
            self.pending = Some(Pending { started, input, handled: None, capture: None });
        }
        let pending = self.pending.as_mut().unwrap();
        // Native frames normally service the input plan. During the hold only
        // GUI frames run, so deliver one ordinary step per submission here.
        if pending.input.is_some() && pending.handled.is_none() {
            input::presenting(size);
        }
        let delivered = pending.input.is_none_or(input::handled);
        let now = Moment { elapsed: at.started.elapsed(), submitted: present::submitted() };
        Ok(pending.ready(stop, now, delivered))
    }

    fn record(&mut self, at: &Sample, _: Duration) -> Result<()> {
        self.pending.take().ok_or("missing GUI stop")?.record(at, present::submitted(), &mut self.frames)
    }

    fn save(&self, folder: &Path) -> Result<()> {
        fs::write(folder.join("frames.tsv"), &self.frames).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moment(ms: u64, submitted: u64) -> Moment {
        Moment { elapsed: Duration::from_millis(ms), submitted }
    }

    fn sample() -> Sample {
        Sample { index: 2, batch: 4, sequence: 19, started: std::time::Instant::now() }
    }

    #[test]
    fn both_waits_start_after_the_last_step_and_only_the_requested_submission_counts() {
        let stop = GuiStop { input: Some(Action::Move { at: (12, 42), modifiers: vec![] }), frames: 2, ms: 300 };
        let mut pending = Pending { started: Duration::from_millis(1), input: Some(Taken(17)), handled: None, capture: None };
        assert!(!pending.ready(&stop, moment(300, 5), false));
        assert!(!pending.ready(&stop, moment(401, 6), true));
        assert!(!pending.ready(&stop, moment(700, 8), true));
        assert!(pending.ready(&stop, moment(701, 9), true));
        let mut frames = String::new();
        pending.record(&sample(), 10, &mut frames).unwrap();
        assert_eq!(frames, "2\t19\t4\t10\t1000\t401000\t701000\t6\t17\n");
    }

    #[test]
    fn a_wait_without_input_needs_real_submissions_and_cannot_reuse_a_previous_frame() {
        let stop = GuiStop { input: None, frames: 1, ms: 0 };
        let mut pending = Pending { started: Duration::ZERO, input: None, handled: None, capture: None };
        assert!(!pending.ready(&stop, moment(0, 4), true));
        assert!(!pending.ready(&stop, moment(500, 4), true));
        assert!(pending.ready(&stop, moment(501, 5), true));
        assert!(pending.record(&sample(), 5, &mut String::new()).is_err());
    }
}
