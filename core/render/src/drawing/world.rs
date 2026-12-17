//! One producer and one consumer for native single-player simulation.
//! Queue capacity is one. A normal frame can start the next command batch
//! only after consuming the previous completion. Display refreshes never
//! acknowledge a batch. Input may borrow the world at a native checkpoint.
//! No main loop poll waits for the worker or for an input acknowledgement.
use super::presentation::Presentation;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Session {
    pub world: usize,
    pub session: usize,
}

pub(super) enum Work {
    Commands(Session),
    Save(super::Autosave),
}

// Only the worker owns the operation once it starts. The mailbox keeps
// the identity and completion information needed at checkpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Request {
    number: u64,
    session: Option<Session>,
}

pub(super) struct Dispatch {
    pub request: Request,
    pub work: Work,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Loan(pub(super) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Access {
    Normal(Option<Session>),
    Interface(Loan),
    Display,
    Unavailable,
}

enum Slot {
    Ready(Option<Session>),
    Queued(Work),
    Running(Request),
    Offered(Request, Loan),
    Borrowed(Request, Loan),
    Stopped,
}

impl Slot {
    fn busy(&self) -> bool {
        matches!(self, Self::Queued(_) | Self::Running(_))
    }

    fn can_lend(&self) -> bool {
        matches!(self, Self::Queued(Work::Commands(_)) | Self::Running(Request { session: Some(_), .. }))
    }
}

struct Mailbox {
    slot: Slot,
    next: u64,
    drains: usize,
    asked: Option<Instant>,
    retried: bool,
    yields: u64,
    latency: Duration,
}

impl Mailbox {
    fn issue(&mut self) -> u64 {
        self.next = self.next.wrapping_add(1);
        self.next
    }
}

pub(super) struct Executor {
    mailbox: Mutex<Mailbox>,
    worker: Condvar,
    wake: OnceLock<isize>,
    input: AtomicBool,
    requested: AtomicBool,
}

impl Executor {
    pub(super) const fn new() -> Self {
        Self {
            mailbox: Mutex::new(Mailbox { slot: Slot::Ready(None), next: 0, drains: 0, asked: None, retried: false, yields: 0, latency: Duration::ZERO }),
            worker: Condvar::new(),
            wake: OnceLock::new(),
            input: AtomicBool::new(false),
            requested: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Mailbox> {
        self.mailbox.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn wait<'a>(&self, mailbox: MutexGuard<'a, Mailbox>) -> MutexGuard<'a, Mailbox> {
        self.worker.wait(mailbox).unwrap_or_else(|e| e.into_inner())
    }

    // The event is a wakeup hint. Only the mailbox grants access. Create
    // and update it while holding the mailbox lock to avoid a lost wake.
    pub(super) fn progress_event(&self) -> isize {
        if let Some(&handle) = self.wake.get() {
            return handle;
        }
        self.event(&self.lock())
    }

    /// A short command can finish before the main thread drops the
    /// presentation ticket. Keep its ready receipt (or loan) as a wakeup,
    /// but never spin on the signaled event of an idle or stopped worker.
    pub(super) fn pending_progress_event(&self) -> isize {
        let m = self.lock();
        if m.drains == 0 && matches!(m.slot, Slot::Queued(_) | Slot::Running(_) | Slot::Offered(..) | Slot::Ready(Some(_))) {
            self.event(&m)
        } else {
            0
        }
    }

    fn event(&self, m: &Mailbox) -> isize {
        let idle = !m.slot.busy();
        *self.wake.get_or_init(|| {
            use windows_sys::Win32::System::Threading::CreateEventW;
            unsafe { CreateEventW(std::ptr::null(), 1, i32::from(idle), std::ptr::null()) as isize }
        })
    }

    fn signal(&self, signaled: bool) {
        if let Some(&handle) = self.wake.get() {
            if handle != 0 {
                use windows_sys::Win32::System::Threading::{ResetEvent, SetEvent};
                unsafe {
                    if signaled {
                        let _ = SetEvent(handle as _);
                    } else {
                        let _ = ResetEvent(handle as _);
                    }
                }
            }
        }
    }

    pub(super) fn request_input(&self) {
        // Further input joins the upcoming interface pass in native order.
        self.input.store(true, Ordering::Release);
    }

    /// The display turn has already polled. A native-only event found
    /// during its local pass should not miss the very next checkpoint.
    pub(super) fn request_from_display(&self) {
        let mut m = self.lock();
        if m.drains == 0 && !matches!(m.slot, Slot::Stopped) {
            self.request_input();
            self.arm_loan(&mut m, false);
        }
    }

    /// A normal turn may submit the queued tick without touching the
    /// native event list. Only a native frame serves that input. New
    /// input during the pass can request another loan.
    pub(super) fn begin_input_pass(&self) {
        self.input.store(false, Ordering::Release);
    }

    /// Interrupt display pacing only if another poll can arm a loan.
    /// Saves and already armed loans wake the main thread on progress.
    pub(super) fn pending_input(&self) -> bool {
        self.input.load(Ordering::Acquire) && !self.requested.load(Ordering::Acquire) && self.can_lend()
    }

    pub(super) fn busy(&self) -> bool {
        self.lock().slot.busy()
    }

    /// An offer wakes the main thread, but only poll transfers ownership.
    /// A pending receipt and a drain likewise do not authorize UI reads.
    pub(super) fn main_owns(&self) -> bool {
        let m = self.lock();
        m.drains == 0 && matches!(m.slot, Slot::Ready(None) | Slot::Borrowed(..))
    }

    /// Identify one uninterrupted interval of command execution. Each
    /// offered loan advances `next` even when the same request resumes.
    /// A submission sample must never wait for a mailbox owner.
    #[cfg(feature = "dev")]
    pub(super) fn running_batch(&self) -> Option<u64> {
        self.running_request(false)
    }

    #[cfg(feature = "dev")]
    pub(super) fn running_request(&self, save: bool) -> Option<u64> {
        let m = self.mailbox.try_lock().ok()?;
        (m.drains == 0 && matches!(m.slot, Slot::Running(request) if request.session.is_none() == save)).then_some(m.next)
    }

    /// An offered loan also signals progress, but still belongs to the
    /// simulation until the next poll. Do not inspect the world or sleep
    /// through that checkpoint or a completed batch awaiting its receipt.
    pub(super) fn can_pace_idle(&self) -> bool {
        let m = self.lock();
        m.drains == 0 && matches!(m.slot, Slot::Ready(None))
    }

    pub(super) fn can_lend(&self) -> bool {
        self.lock().slot.can_lend()
    }

    /// Called once per OS frame. Keep a request armed across any number
    /// of intervening draws, including an entire non-yielding native phase.
    pub(super) fn poll(&self, needs_frame: bool) -> Access {
        let mut m = self.lock();
        if m.drains != 0 {
            return Access::Unavailable;
        }
        match m.slot {
            Slot::Ready(receipt) => {
                m.slot = Slot::Ready(None);
                Access::Normal(receipt)
            }
            Slot::Offered(request, loan) => {
                m.slot = Slot::Borrowed(request, loan);
                m.retried |= needs_frame;
                self.requested.store(false, Ordering::Release);
                Access::Interface(loan)
            }
            Slot::Queued(_) | Slot::Running(_) => {
                self.arm_loan(&mut m, needs_frame);
                Access::Display
            }
            Slot::Borrowed(..) | Slot::Stopped => Access::Unavailable,
        }
    }

    fn arm_loan(&self, m: &mut Mailbox, needs_frame: bool) {
        // A lost device or native-only pass cannot turn every
        // checkpoint into another unsuccessful frame attempt.
        if m.slot.can_lend() && m.asked.is_none() && (self.input.load(Ordering::Acquire) || (needs_frame && !m.retried)) {
            m.retried |= needs_frame;
            m.asked = Some(Instant::now());
            self.requested.store(true, Ordering::Release);
        }
    }

    pub(super) fn submit_commands(&self, session: Session) -> bool {
        self.submit(Work::Commands(session)).is_ok()
    }

    /// The caller still owns the world on rejection. Run the very same
    /// operation inline, outside the mailbox lock.
    pub(super) fn run_autosave(&self, save: super::Autosave, allow_dispatch: bool) {
        if !allow_dispatch {
            return save();
        }
        if let Err(Work::Save(rejected)) = self.submit(Work::Save(save)) {
            rejected();
        }
    }

    fn submit(&self, work: Work) -> Result<(), Work> {
        let mut m = self.lock();
        if m.drains != 0 || !matches!(m.slot, Slot::Ready(None)) {
            return Err(work);
        }
        m.retried = false;
        m.slot = Slot::Queued(work);
        // A save can leave both input and a queued tick. The worker may
        // reach its first checkpoint before the next OS frame.
        self.arm_loan(&mut m, false);
        self.signal(false);
        self.worker.notify_all();
        Ok(())
    }

    pub(super) fn receive(&self) -> Option<Dispatch> {
        let mut m = self.lock();
        loop {
            match &m.slot {
                Slot::Queued(work) => {
                    let session = match work {
                        Work::Commands(session) => Some(*session),
                        Work::Save(_) => None,
                    };
                    let request = Request { number: m.issue(), session };
                    let Slot::Queued(work) = std::mem::replace(&mut m.slot, Slot::Running(request)) else { unreachable!() };
                    return Some(Dispatch { request, work });
                }
                Slot::Stopped => return None,
                _ => m = self.wait(m),
            }
        }
    }

    pub(super) fn complete(&self, request: Request) {
        let mut m = self.lock();
        assert!(matches!(m.slot, Slot::Running(r) if r == request));
        self.requested.store(false, Ordering::Release);
        m.asked = None;
        m.slot = Slot::Ready(request.session);
        self.signal(true);
        self.worker.notify_all();
    }

    /// A native day may offer several checkpoints. Give each loan its
    /// own identity so returning an old loan cannot release a later one.
    pub(super) fn checkpoint(&self, presentation: &Presentation) {
        if !self.requested.load(Ordering::Acquire) {
            presentation.sim_release_crossing();
            return;
        }
        presentation.leave_simulation();
        {
            let mut m = self.lock();
            if let (Some(since), 0, Slot::Running(r)) = (m.asked.take(), m.drains, &m.slot) {
                let r = *r;
                let loan = Loan(m.issue());
                m.yields += 1;
                m.latency += since.elapsed();
                m.slot = Slot::Offered(r, loan);
                self.signal(true);
                self.worker.notify_all();
                while matches!(m.slot, Slot::Offered(..) | Slot::Borrowed(..)) {
                    m = self.wait(m);
                }
            }
            // Ownership can be returned and the next request armed before
            // the worker wakes. Never clear a new request on this side.
        }
        presentation.enter_simulation();
    }

    pub(super) fn return_loan(&self, loan: Loan) {
        let mut m = self.lock();
        if let Slot::Borrowed(request, current) = m.slot {
            if current == loan {
                self.resume(&mut m, request);
            }
        }
    }

    fn resume(&self, m: &mut Mailbox, request: Request) {
        self.requested.store(false, Ordering::Release);
        m.slot = Slot::Running(request);
        self.signal(false);
        self.worker.notify_all();
    }

    /// Only lifecycle transitions wait for a running request. The main
    /// thread restores its borrowed native flags and drops its presentation
    /// ticket first. A device reset keeps an unconsumed session completion.
    pub(super) fn drain(&self, on_main: bool, reset_world: bool, stop: bool) {
        let mut m = self.lock();
        if matches!(m.slot, Slot::Stopped) {
            return;
        }
        // Synchronous window dispatch can reenter through another
        // transition. Only the last drain may reopen the mailbox.
        m.drains += 1;
        #[cfg(feature = "dev")]
        super::display_test::cancel();
        self.requested.store(false, Ordering::Release);
        m.asked = None;
        loop {
            match m.slot {
                Slot::Offered(r, _) => self.resume(&mut m, r),
                Slot::Borrowed(r, _) if on_main => self.resume(&mut m, r),
                Slot::Ready(_) | Slot::Stopped => break,
                _ if on_main => m = crate::window_input::wait_for_worker(&self.worker, m, || self.lock()),
                _ => m = self.wait(m),
            }
        }
        if stop {
            m.slot = Slot::Stopped;
        } else if reset_world && !matches!(m.slot, Slot::Stopped) {
            m.slot = Slot::Ready(None);
        }
        m.drains -= 1;
        if reset_world || stop {
            self.input.store(false, Ordering::Release);
        }
        self.signal(true);
        self.worker.notify_all();
    }

    pub(super) fn take_yield_stats(&self) -> (u64, Duration) {
        let mut m = self.lock();
        (std::mem::take(&mut m.yields), std::mem::take(&mut m.latency))
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        if let Some(&handle) = self.wake.get() {
            if handle != 0 {
                unsafe {
                    let _ = windows_sys::Win32::Foundation::CloseHandle(handle as _);
                }
            }
        }
    }
}
