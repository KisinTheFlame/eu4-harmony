//! Lower bounds on concurrent progress, counted once per successful worker
//! submission. Keeping only the latest milestone can miss an overlap when
//! callbacks contend for the recorder lock. The strict timestamp tests never
//! turn a milestone outside the interval into evidence of progress inside it.

#[derive(Clone, Copy)]
struct Stamp {
    at: u64,
    tid: u32,
}

#[derive(Default)]
struct Progress {
    last: Option<Stamp>,
    during_replay: u64,
    during_present: u64,
}

impl Progress {
    fn count(&mut self, replay: Stamp, began: u64, end: u64) {
        let Some(event) = self.last else { return };
        if event.tid != replay.tid && replay.at < event.at && event.at < end {
            self.during_replay += 1;
            self.during_present += u64::from(began < event.at);
        }
    }
}

#[derive(Default)]
pub(super) struct Overlap {
    gui: Progress,
    frames: Progress,
    simulation: Progress,
    replay: Option<Stamp>,
    worker: Option<u32>,
    samples: u64,
}

impl Overlap {
    pub fn prepared(&mut self, at: u64, tid: u32) {
        self.gui.last = Some(Stamp { at, tid });
    }

    /// Includes GUI frames that reuse a prepared interface. A seal precedes
    /// queue admission, so it cannot count the frame being replayed.
    pub fn sealed(&mut self, at: u64, tid: u32) {
        self.frames.last = Some(Stamp { at, tid });
    }

    pub fn day_finished(&mut self, at: u64, tid: u32) {
        self.simulation.last = Some(Stamp { at, tid });
    }

    pub fn replay_begins(&mut self, at: u64, tid: u32) {
        self.replay = Some(Stamp { at, tid });
    }

    pub fn presented(&mut self, began: u64, end: u64, tid: u32) {
        let Some(replay) = self.replay.take() else { return };
        if replay.tid != tid || replay.at > began || began > end {
            return;
        }
        self.worker = Some(tid);
        self.samples += 1;
        self.gui.count(replay, began, end);
        self.frames.count(replay, began, end);
        self.simulation.count(replay, began, end);
    }

    pub fn log(&self, generation: u64) {
        log!(
            "performance window {generation}: last gui_tid={} sim_tid={} drawing_tid={} worker_samples={} \
             replay_with_gui_update={} replay_with_new_seal={} replay_with_day_end={} \
             present_with_gui_update={} present_with_new_seal={} present_with_day_end={}",
            self.gui.last.map_or(0, |s| s.tid),
            self.simulation.last.map_or(0, |s| s.tid),
            self.worker.unwrap_or(0),
            self.samples,
            self.gui.during_replay,
            self.frames.during_replay,
            self.simulation.during_replay,
            self.gui.during_present,
            self.frames.during_present,
            self.simulation.during_present,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_milestones_strictly_inside_a_successful_worker_interval() {
        let mut overlap = Overlap::default();
        overlap.sealed(9, 1);
        overlap.replay_begins(10, 3);
        overlap.prepared(11, 1);
        overlap.day_finished(13, 2);
        overlap.presented(12, 14, 3);
        overlap.replay_begins(20, 3);
        overlap.sealed(21, 1);
        overlap.prepared(22, 1);
        overlap.day_finished(23, 2);
        overlap.presented(21, 23, 3);
        // A different worker or an unpaired Present cannot claim the sample.
        overlap.replay_begins(30, 3);
        overlap.prepared(31, 1);
        overlap.presented(32, 33, 4);
        overlap.presented(32, 33, 3);
        // Equal timestamps and work from the submitting thread do not count.
        overlap.replay_begins(40, 3);
        overlap.prepared(40, 1);
        overlap.day_finished(42, 3);
        overlap.presented(41, 43, 3);
        assert_eq!(overlap.samples, 3);
        assert_eq!(overlap.gui.during_replay, 2);
        assert_eq!(overlap.gui.during_present, 1);
        assert_eq!(overlap.frames.during_replay, 1);
        assert_eq!(overlap.frames.during_present, 0);
        assert_eq!(overlap.simulation.during_replay, 1);
        assert_eq!(overlap.simulation.during_present, 1);
    }
}
