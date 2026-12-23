//! A caller waits only for its own stack entry and services calls in the other direction.
use super::*;
use crate::drawing::{self, PRESENTATION};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HandoffTarget {
    Main,
    Sim,
}
use HandoffTarget::*;

pub(super) struct HandoffFrame {
    id: u64,
    target: HandoffTarget,
    pub(super) job: Option<Box<dyn FnOnce() + Send>>,
    pub(super) done: bool,
    pub(super) cancelled: bool,
}

impl Mailbox {
    pub(super) fn main_requested(&self) -> bool {
        self.handoffs.last().is_some_and(|f| f.target == Main && f.job.is_some())
    }

    fn refresh_owner(&mut self) {
        if let Owner::MainHandoff { main_active, .. } = &mut self.owner {
            *main_active = self.handoffs.last().is_some_and(|f| f.target == Main && f.job.is_none() && !f.done);
        }
    }
}

impl Executor {
    pub(in crate::drawing) fn main_holds_exclusive_world(&self) -> bool {
        let m = self.lock();
        match m.owner {
            Owner::Normal(_) => true,
            Owner::MainHandoff { main_active, .. } => main_active,
            Owner::Queued(_) | Owner::Running(_) => false,
            Owner::Stopped | Owner::Idle => m.context.is_none(),
        }
    }

    pub(in crate::drawing) fn main_active(&self) -> bool {
        matches!(self.lock().owner, Owner::MainHandoff { main_active: true, .. })
    }

    fn serve<'a>(&'a self, mut m: MutexGuard<'a, Mailbox>, target: HandoffTarget) -> MutexGuard<'a, Mailbox> {
        let frame = m.handoffs.last_mut().unwrap();
        let id = frame.id;
        let job = frame.job.take().unwrap();
        m.refresh_owner();
        self.sync_wake(&m);
        drop(m);
        let live = std::ptr::eq(self, &drawing::WORLD_EXECUTOR);
        if target == Main && live {
            let _lock = PRESENTATION.acquire_presentation();
            job();
            if self.active_context().is_none() {
                let mem = eu4_harmony_core_native::hooked_memory();
                if let Ok(idler) = mem.ptr(mem.at(drawing::APP)).and_then(|a| mem.ptr(a + drawing::Application::CURRENT_IDLER)) {
                    if drawing::idler_owners(&mem, idler).is_some() && drawing::single_player_session(&mem, idler).is_some() {
                        drawing::sim_loop::enter_session(&mem, idler);
                    }
                }
            }
            if let Some(ctx) = self.active_context() {
                self.note_world_dirty(ctx.revision.next());
                drawing::staged::bump_gui_reuse_epoch();
            }
        } else {
            job();
            if live {
                PRESENTATION.sim_release_crossing();
            }
        }
        m = self.lock();
        let frame = m.handoffs.last_mut().unwrap();
        assert_eq!(frame.id, id);
        frame.done = true;
        m.refresh_owner();
        self.worker.notify_all();
        m
    }

    pub(in crate::drawing) fn poll_main_handoff(&self) -> bool {
        let m = self.lock();
        if !m.main_requested() {
            return false;
        }
        drop(self.serve(m, Main));
        true
    }

    fn send<R: Send + 'static>(&self, target: HandoffTarget, run: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let job = Box::new(move || {
            let _ = tx.send(std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)));
        });
        let mut m = self.lock();
        if target == Main {
            if m.drains != 0 || matches!(m.owner, Owner::Stopped) {
                return Err("session transition in progress".into());
            }
            if matches!(m.owner, Owner::Running(_)) {
                let Owner::Running(task) = std::mem::replace(&mut m.owner, Owner::Idle) else { unreachable!() };
                m.owner = Owner::MainHandoff { task, main_active: false };
            }
        }
        assert!(matches!(m.owner, Owner::MainHandoff { main_active, .. } if main_active == (target == Sim)));
        let id = m.issue();
        m.handoffs.push(HandoffFrame { id, target, job: Some(job), done: false, cancelled: false });
        m.refresh_owner();
        self.sync_wake(&m);
        self.worker.notify_all();
        if target == Main && std::ptr::eq(self, &drawing::WORLD_EXECUTOR) {
            drawing::wake_main_loop();
        }
        loop {
            let top = m.handoffs.last().unwrap();
            if top.id == id && top.done {
                let frame = m.handoffs.pop().unwrap();
                if m.handoffs.is_empty() {
                    let Owner::MainHandoff { task, .. } = std::mem::replace(&mut m.owner, Owner::Idle) else { unreachable!() };
                    m.owner = Owner::Running(task);
                }
                m.refresh_owner();
                self.sync_wake(&m);
                self.worker.notify_all();
                drop(m);
                if frame.cancelled {
                    return Err("session transition in progress".into());
                }
                return match rx.recv().unwrap() {
                    Ok(value) => Ok(value),
                    Err(payload) => std::panic::resume_unwind(payload),
                };
            }
            m = if top.target != target && top.job.is_some() {
                let other = top.target;
                self.serve(m, other)
            } else if target == Sim {
                crate::window_input::wait_for_worker(&self.worker, m, || self.lock())
            } else {
                self.wait(m)
            };
        }
    }

    pub(in crate::drawing) fn run_on_main_from_sim<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
        self.send(Main, f)
    }

    pub(in crate::drawing) fn run_on_sim_during_main_handoff<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> R {
        PRESENTATION.with_main_presentation_suspended(std::ptr::eq(self, &drawing::WORLD_EXECUTOR), || self.send(Sim, f).unwrap())
    }
}
