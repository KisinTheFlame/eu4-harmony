//! One isolated run on a real publication. The simulation thread owns the
//! command batch and the timeout, without a presentation ticket. The display
//! takes the run out of the gate across all game calls, screenshot work and I/O.
use super::{
    running_batch,
    staged::{self, Frame},
};
use crate::screenshot::{self, Shot};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(30);

pub(super) struct Sample {
    pub index: usize,
    pub batch: u64,
    pub sequence: u64,
    pub started: Instant,
}

impl Sample {
    fn verify(&self, batch: Option<u64>, sequence: Option<u64>) -> Result<()> {
        if batch != Some(self.batch) || sequence != Some(self.sequence) {
            return Err(format!("stop {}: world batch or publication changed", self.index));
        }
        if self.started.elapsed() >= LIMIT {
            return Err(format!("stop {}: simulation wait timed out", self.index));
        }
        Ok(())
    }
}

pub(super) trait Route: Send {
    /// Advance one display frame. True asks for this frame's screenshot.
    fn ready(&mut self, at: &Sample, m: &Memory, frame: &Frame) -> Result<bool>;
    fn record(&mut self, at: &Sample, draw: Duration) -> Result<()>;
    fn save(&self, folder: &Path) -> Result<()>;
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Kind {
    Camera,
    Gui,
}

struct Run {
    route: Box<dyn Route>,
    at: Sample,
    shot: Option<Arc<Shot>>,
}

enum Gate {
    Ready(Box<dyn Route>),
    Held(Option<Run>),
    Finished(Result<()>),
}

struct Test {
    folder: PathBuf,
    kind: Kind,
    stops: usize,
    gate: Mutex<Gate>,
    resume: Condvar,
}

static TEST: OnceLock<Test> = OnceLock::new();

pub(super) fn install(folder: PathBuf, kind: Kind, stops: usize, route: impl Route + 'static) {
    let _ = TEST.set(Test { folder, kind, stops, gate: Mutex::new(Gate::Ready(Box::new(route))), resume: Condvar::new() });
}

pub(super) fn hold() {
    let Some(test) = TEST.get() else { return };
    if !test.folder.join("start").is_file() {
        return;
    }
    let Some(sequence) = staged::published_sequence() else { return };
    let mut gate = test.lock();
    if !matches!(*gate, Gate::Ready(_)) {
        return;
    }
    // A concurrent drain either sees the hold and cancels it, or prevents
    // this nonblocking sample from recognizing a running command.
    let Some(batch) = running_batch() else { return };
    let Gate::Ready(route) = std::mem::replace(&mut *gate, Gate::Held(None)) else { unreachable!() };
    let started = Instant::now();
    let at = Sample { index: 0, batch, sequence, started };
    *gate = Gate::Held(Some(Run { route, at, shot: None }));
    if test.kind == Kind::Gui {
        log!("gui tour: held batch {batch}");
    }
    // Only the worker reports the outcome. In particular, a late PNG or
    // cancellation cannot race the timeout and produce a second verdict.
    match (test.kind, test.wait(gate, LIMIT.saturating_sub(started.elapsed()))) {
        (Kind::Gui, Err(reason)) => log!("gui tour: failed ({reason})"),
        (Kind::Camera, Err(reason)) => log!("camera tour: failed ({reason})"),
        (Kind::Gui, Ok(())) => {
            log!("gui tour: captured {} stops on batch {batch}", test.stops);
            log!("gui tour: resumed batch {batch}");
        }
        (Kind::Camera, Ok(())) => log!("camera tour: completed {} stops", test.stops),
    }
}

impl Test {
    fn lock(&self) -> MutexGuard<'_, Gate> {
        self.gate.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait(&self, gate: MutexGuard<'_, Gate>, timeout: Duration) -> Result<()> {
        let (mut gate, _) = self.resume.wait_timeout_while(gate, timeout, |g| matches!(g, Gate::Held(_))).unwrap_or_else(|e| e.into_inner());
        if let Gate::Finished(result) = &*gate {
            return result.clone();
        }
        let reason = "simulation wait timed out".to_string();
        *gate = Gate::Finished(Err(reason.clone()));
        Err(reason)
    }

    fn end(&self, result: Result<()>) {
        let mut gate = self.lock();
        if matches!(*gate, Gate::Held(_)) {
            *gate = Gate::Finished(result);
            self.resume.notify_one();
        }
    }
}

pub(super) fn cancel() {
    world_access("world drained");
}

// These checks cover known live-world alternatives in prepared draws.
// They complement the loan and publication checks, not arbitrary reads.
pub(super) fn world_access(reason: &'static str) {
    if let Some(test) = TEST.get() {
        test.end(Err(reason.into()));
    }
}

enum Step {
    Wait,
    Capture,
    Done,
}

impl Run {
    fn before(&mut self, test: &Test, m: &Memory, frame: &Frame) -> Result<Step> {
        self.at.verify(running_batch(), Some(frame.sequence()))?;
        if let Some(shot) = &self.shot {
            let Some(result) = shot.taken() else { return Ok(Step::Wait) };
            let image = result.map_err(|e| e.message)?;
            fs::write(test.folder.join(format!("{}.png", self.at.index)), image.png).map_err(|e| e.to_string())?;
            self.shot = None;
            self.at.index += 1;
            if self.at.index == test.stops {
                self.route.save(&test.folder)?;
                return Ok(Step::Done);
            }
        }
        // Encoding can finish before the previous surface is unlocked.
        if screenshot::is_active() || !self.route.ready(&self.at, m, frame)? {
            return Ok(Step::Wait);
        }
        self.shot = Some(screenshot::request(100).map_err(|e| e.message)?);
        Ok(Step::Capture)
    }
}

pub(super) fn observe(m: &Memory, frame: &Frame, draw: impl FnOnce() -> bool) -> bool {
    let Some(test) = TEST.get() else { return draw() };
    let Some(mut run) = ({
        let mut gate = test.lock();
        match &mut *gate {
            Gate::Held(slot) => slot.take(),
            _ => None,
        }
    }) else {
        return draw();
    };
    // A native hook can catch the panic outside this call.
    struct InFlight(&'static Test);
    impl Drop for InFlight {
        fn drop(&mut self) {
            if std::thread::panicking() {
                self.0.end(Err("interrupted display".into()));
            }
        }
    }
    let _guard = InFlight(test);
    let step = match run.before(test, m, frame) {
        Ok(step) => step,
        Err(reason) => {
            test.end(Err(reason));
            return draw();
        }
    };
    let started = Instant::now();
    let drawn = draw();
    let elapsed = started.elapsed();
    let result = run.at.verify(running_batch(), staged::current_sequence(frame.idler())).and_then(|_| {
        if !drawn {
            Err("L1 draw dropped".into())
        } else if matches!(step, Step::Capture) {
            run.route.record(&run.at, elapsed)
        } else {
            Ok(())
        }
    });
    if result.is_err() || matches!(step, Step::Done) {
        test.end(result);
    } else if let Gate::Held(slot) = &mut *test.lock() {
        *slot = Some(run);
    }
    drawn
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_returned_loan_or_new_publication_breaks_a_tour() {
        let at = Sample { index: 0, batch: 7, sequence: 18, started: Instant::now() };
        at.verify(Some(7), Some(18)).unwrap();
        assert!(at.verify(Some(8), Some(18)).is_err());
        assert!(at.verify(None, Some(18)).is_err());
        assert!(at.verify(Some(7), Some(19)).is_err());
        assert!(at.verify(Some(7), None).is_err());
    }

    #[test]
    fn timeout_or_cancellation_even_inside_draw_frees_the_worker_and_overrides_late_success() {
        let test = Test { folder: PathBuf::new(), kind: Kind::Gui, stops: 0, gate: Mutex::new(Gate::Held(None)), resume: Condvar::new() };
        assert!(test.wait(test.lock(), Duration::ZERO).is_err());
        test.end(Ok(()));
        assert!(matches!(*test.lock(), Gate::Finished(Err(_))));
        std::thread::scope(|scope| {
            let mut gate = test.lock();
            *gate = Gate::Held(None);
            scope.spawn(|| test.end(Err("drained".into())));
            assert_eq!(test.wait(gate, Duration::from_secs(5)).unwrap_err(), "drained");
            assert!(matches!(*test.lock(), Gate::Finished(Err(_))));
        });
    }
}
