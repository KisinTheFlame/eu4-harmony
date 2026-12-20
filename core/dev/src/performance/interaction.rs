//! Evidence for input handled against an existing interface while a day is
//! running. This counts passes, then frames (several passes can coalesce).
//! A missed nonblocking mailbox sample can only reduce the overlap counts.
use super::{Interaction, InteractionStart, Kind, Window};
use eu4_harmony_core_native::probes::LocalFrame;

impl Window {
    pub(super) fn interaction_start(&self) -> InteractionStart {
        InteractionStart {
            generation: self.generation,
            day: self.local.day,
            batch: eu4_harmony_core_render::drawing::running_batch(),
            update: self.prepared,
            gui_tid: eu4_harmony_core_base::main_thread(),
            sim_tid: if crate::performance_hooks::day_open() { self.local.sim_tid } else { 0 },
        }
    }
}

#[derive(Default)]
struct Counts {
    handled: u64,
    during_day: u64,
    sealed: u64,
    presented: u64,
    same_day: u64,
}

#[derive(Default)]
pub(super) struct Local {
    day: u64,
    sim_tid: u32,
    pending: Option<LocalFrame>,
    wheel: Counts,
    scroll: Counts,
    drag: Counts,
    pointer: Counts,
    caret: Counts,
    tooltip: Counts,
    last: Option<Threads>,
}

struct Threads {
    gui: u32,
    simulation: u32,
    drawing: u32,
}

impl Local {
    pub(super) fn observe(&mut self, kind: Kind) {
        match kind {
            Kind::DayBegins { .. } if eu4_harmony_core_base::is_sim_thread() => {
                self.day += 1;
                self.sim_tid = eu4_harmony_core_base::thread_id();
            }
            Kind::DayBegins { .. } | Kind::DayEnds { .. } | Kind::Interruption(_) | Kind::Context(_) => self.sim_tid = 0,
            Kind::Prepared { .. } | Kind::Invalidated { .. } => {}
            _ => return,
        }
        self.pending = None;
    }

    fn count(&mut self, changes: Interaction, add: impl Fn(&mut Counts)) {
        if changes.wheel != 0 {
            add(&mut self.wheel);
        }
        if changes.scrolled {
            add(&mut self.scroll);
        }
        if changes.dragged {
            add(&mut self.drag);
        }
        if changes.pointer {
            add(&mut self.pointer);
        }
        if changes.caret {
            add(&mut self.caret);
        }
        if changes.tooltip {
            add(&mut self.tooltip);
        }
    }

    pub(super) fn handled(&mut self, start: InteractionStart, now: InteractionStart, mut changes: Interaction) {
        let hidden = std::mem::take(&mut changes.tooltip_hidden);
        if start.generation != now.generation || (!hidden && changes == Interaction::default()) {
            return;
        }
        self.count(changes, |c| c.handled += 1);
        if start != now || start.batch.is_none() || start.update.is_none() || start.sim_tid == 0 || start.gui_tid == start.sim_tid {
            self.pending = None;
            return;
        }
        self.count(changes, |c| c.during_day += 1);
        let mut frame = LocalFrame { start, changes };
        if let Some(previous) = self.pending.take().filter(|p| p.start == start) {
            frame.changes.wheel = changes.wheel.saturating_add(previous.changes.wheel);
            frame.changes.scrolled |= previous.changes.scrolled;
            frame.changes.dragged |= previous.changes.dragged;
            frame.changes.pointer |= previous.changes.pointer;
            frame.changes.caret |= previous.changes.caret;
            // A second input turn can dismiss a tooltip before the device
            // receives any of its pixels. Keep unrelated input in that frame.
            frame.changes.tooltip |= previous.changes.tooltip && !hidden;
        }
        self.pending = (frame.changes != Interaction::default()).then_some(frame);
    }

    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn seal(&mut self, now: InteractionStart, tid: u32) -> Option<LocalFrame> {
        let frame = self.pending.take().filter(|p| p.start == now && tid == now.gui_tid)?;
        self.count(frame.changes, |c| c.sealed += 1);
        Some(frame)
    }

    pub(super) fn presented(&mut self, frame: LocalFrame, now: InteractionStart, tid: u32) {
        if tid == frame.start.gui_tid || tid == frame.start.sim_tid {
            return;
        }
        let uninterrupted = frame.start == now;
        self.count(frame.changes, |c| {
            c.presented += 1;
            c.same_day += u64::from(uninterrupted);
        });
        if uninterrupted {
            self.last = Some(Threads { gui: now.gui_tid, simulation: now.sim_tid, drawing: tid });
        }
    }

    pub(super) fn log(&self, generation: u64) {
        for (kind, c) in [
            ("wheel", &self.wheel),
            ("scroll", &self.scroll),
            ("drag", &self.drag),
            ("pointer", &self.pointer),
            ("caret", &self.caret),
            ("tooltip", &self.tooltip),
        ] {
            log!(
                "performance window {generation}: local GUI {kind} handled={} during_day={} sealed={} presented={} same_day={}",
                c.handled,
                c.during_day,
                c.sealed,
                c.presented,
                c.same_day,
            );
        }
        if let Some(t) = &self.last {
            log!("performance window {generation}: local GUI last same-day gui_tid={} sim_tid={} drawing_tid={}", t.gui, t.simulation, t.drawing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: InteractionStart = InteractionStart { generation: 1, day: 2, batch: Some(3), update: Some(4), gui_tid: 5, sim_tid: 6 };
    const DRAG: Interaction = Interaction { wheel: 0, scrolled: false, dragged: true, pointer: false, caret: false, tooltip: false, tooltip_hidden: false };

    #[test]
    fn a_dismissal_before_submission_retracts_only_the_tooltip() {
        let mut local = Local::default();
        let show = Interaction { tooltip: true, ..Interaction::default() };
        let hide = Interaction { tooltip_hidden: true, ..Interaction::default() };
        local.handled(START, START, show);
        local.handled(START, START, hide);
        assert!(!local.pending());
        local.handled(START, START, show);
        local.handled(START, START, DRAG);
        local.handled(START, START, hide);
        let frame = local.seal(START, 5).unwrap();
        local.presented(frame, START, 7);
        assert_eq!(local.drag.same_day, 1);
        assert_eq!(local.tooltip.handled, 2);
        assert_eq!(local.tooltip.sealed, 0);
        assert_eq!(local.tooltip.presented, 0);
    }

    #[test]
    fn several_local_passes_attach_only_to_the_first_frame() {
        let mut local = Local::default();
        local.handled(START, START, Interaction::default());
        assert!(!local.pending());
        local.handled(START, START, Interaction { tooltip: true, ..Interaction::default() });
        local.handled(START, START, Interaction { caret: true, ..Interaction::default() });
        local.handled(START, START, Interaction { wheel: 1, scrolled: true, ..Interaction::default() });
        local.handled(START, START, Interaction { wheel: 1, ..DRAG });
        let frame = local.seal(START, 5).unwrap();
        assert!(local.seal(START, 5).is_none());
        local.presented(frame, START, 7);
        assert_eq!(local.wheel.handled, 2);
        assert_eq!(local.wheel.during_day, 2);
        assert_eq!(local.scroll.during_day, 1);
        assert_eq!(local.scroll.same_day, 1);
        assert_eq!(local.wheel.same_day, 1);
        assert_eq!(local.drag.same_day, 1);
        assert_eq!(local.pointer.same_day, 0);
        assert_eq!(local.caret.handled, 1);
        assert_eq!(local.caret.same_day, 1);
        assert_eq!(local.tooltip.handled, 1);
        assert_eq!(local.tooltip.same_day, 1);
    }

    #[test]
    fn a_new_update_or_day_disqualifies_each_stage_separately() {
        for next in [
            InteractionStart { batch: None, ..START },
            InteractionStart { batch: Some(4), ..START },
            InteractionStart { day: 3, ..START },
            InteractionStart { update: Some(5), ..START },
            InteractionStart { sim_tid: 0, ..START },
        ] {
            let mut local = Local::default();
            local.handled(START, next, DRAG);
            assert_eq!(local.drag.during_day, 0);
            local.handled(START, START, DRAG);
            assert!(local.seal(next, 5).is_none());
            local.handled(START, START, DRAG);
            let frame = local.seal(START, 5).unwrap();
            local.presented(frame, next, 7);
            assert_eq!(local.drag.presented, 1);
            assert_eq!(local.drag.same_day, 0);
        }
    }

    #[test]
    fn a_fresh_interface_or_the_wrong_thread_cannot_claim_a_local_frame() {
        let mut local = Local::default();
        local.handled(START, START, DRAG);
        local.observe(Kind::Prepared { id: 5 });
        assert!(!local.pending());
        local.handled(START, START, DRAG);
        assert!(local.seal(START, 6).is_none());
        for tid in [5, 6] {
            local.handled(START, START, DRAG);
            let frame = local.seal(START, 5).unwrap();
            local.presented(frame, START, tid);
        }
        assert_eq!(local.drag.presented, 0);
    }

    #[test]
    fn only_successful_worker_returns_in_the_same_collection_count() {
        use super::super::{Context, SealedSubmission, Submission};
        let now = std::time::Instant::now();
        let context = Context { session: 1, speed: 5, paused: false, target_us: None };
        let mut w = Window::new(1, now, 1, false, context, 16);
        let tid = eu4_harmony_core_base::thread_id();
        let start = InteractionStart { gui_tid: tid.wrapping_add(1), sim_tid: tid.wrapping_add(2), ..START };
        let submission = |generation| Submission {
            sealed: SealedSubmission { generation, update: start.update, local: Some(LocalFrame { start, changes: DRAG }) },
            began: Some(now),
        };
        w.submission_ends(1, submission(1), false, false);
        w.submission_ends(2, submission(1), true, true);
        w.submission_ends(3, submission(2), true, false);
        assert_eq!(w.local.drag.presented, 0);
        w.submission_ends(4, submission(1), true, false);
        assert_eq!(w.local.drag.presented, 1);
        assert_eq!(w.local.drag.same_day, 0);
    }
}
