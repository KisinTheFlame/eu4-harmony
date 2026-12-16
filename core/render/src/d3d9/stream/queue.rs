//! One in replay, one queued, and one under construction. No device call,
//! Release, synchronous window dispatch or join under the queue mutex.
use super::{calls::Calls, Origin, Receipt};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Instant;
use windows::core::HRESULT;

const IN_FLIGHT: u64 = 2;
const BATCH_BYTES: usize = 16 * 1024 * 1024;
const RECEIPTS: usize = 8;

type Present<D> = Box<dyn FnOnce(&D) -> HRESULT + Send>;

struct Batch<D> {
    sequence: u64,
    calls: Calls<D>,
    present: Option<(Origin, Present<D>)>,
}

struct State<D> {
    open: bool,
    issued: u64,
    completed: u64,
    draft: Calls<D>,
    ready: VecDeque<Batch<D>>,
    recycled: Vec<Calls<D>>,
    receipts: VecDeque<Receipt>,
}

impl<D> State<D> {
    const fn new() -> Self {
        Self { open: false, issued: 0, completed: 0, draft: Calls::new(), ready: VecDeque::new(), recycled: Vec::new(), receipts: VecDeque::new() }
    }

    fn full(&self) -> bool {
        self.issued - self.completed >= IN_FLIGHT
    }

    fn finish(&mut self, batch: Batch<D>, receipt: Option<Receipt>) {
        self.completed = batch.sequence;
        self.recycled.push(batch.calls);
        if let Some(receipt) = receipt {
            self.receipts.push_back(receipt);
            // A loading loop need not poll for every presentation. Do not
            // allow successful results to conceal an unobserved device error.
            if self.receipts.len() > RECEIPTS {
                // Keep the first error and the latest result of each
                // origin, with their actual timestamps and sequence numbers.
                let mut errors = [false; 3];
                let old = self.receipts.iter().enumerate().find_map(|(i, earlier)| {
                    let error = earlier.present != HRESULT(0) || earlier.failure.is_some();
                    if error && !std::mem::replace(&mut errors[earlier.origin as usize], true) {
                        return None;
                    }
                    self.receipts.iter().skip(i + 1).any(|r| r.origin == earlier.origin).then_some(i)
                });
                self.receipts.remove(old.expect("more than two receipts per origin"));
            }
        }
    }
}

pub(super) struct Queue<D> {
    // Changes under the state lock. A producer can cheaply validate a
    // borrowed device between callbacks without reacquiring that lock.
    generation: AtomicU64,
    state: Mutex<State<D>>,
    ready: Condvar,
    completed: Condvar,
}

impl<D> Queue<D> {
    pub const fn new() -> Self {
        Self { generation: AtomicU64::new(0), state: Mutex::new(State::new()), ready: Condvar::new(), completed: Condvar::new() }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, State<D>> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn open(&self) {
        let mut state = self.lock();
        assert!(!state.open);
        state.open = true;
    }

    /// A sent window message can synchronously retire this very device.
    /// Only the caller that closed the generation may join its worker.
    pub fn close(&self) -> bool {
        let Some(mut state) = self.idle() else { return false };
        *state = State::new();
        self.generation.fetch_add(1, Ordering::Release);
        self.ready.notify_one();
        self.completed.notify_all();
        true
    }

    pub fn full(&self) -> bool {
        self.lock().full()
    }

    pub fn pace(&self) {
        drop(self.writable());
    }

    fn wait<'a>(&'a self, state: MutexGuard<'a, State<D>>) -> MutexGuard<'a, State<D>> {
        #[cfg(test)]
        if let Some(dispatch) = super::ON_WAIT.take() {
            drop(state);
            dispatch();
            return self.lock();
        }
        if !eu4_harmony_core_base::is_main_thread() {
            return self.completed.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        crate::window_input::wait_for_worker(&self.completed, state, || self.lock())
    }

    fn writable(&self) -> Option<MutexGuard<'_, State<D>>> {
        let mut state = self.lock();
        while state.issued - state.completed > IN_FLIGHT {
            let generation = self.generation();
            state = self.wait(state);
            if generation != self.generation() {
                return None;
            }
        }
        state.open.then_some(state)
    }

    pub fn record(&self, bytes: usize, op: impl FnOnce(&D) -> HRESULT + Send + 'static) -> bool {
        let Some(mut state) = self.writable() else { return false };
        state.draft.push(bytes, op);
        // Even a single oversized upload is indivisible. Seal it before
        // another producer can add an arbitrary run of retained resources.
        if state.draft.bytes() >= BATCH_BYTES {
            self.seal(&mut state, None);
        }
        true
    }

    pub fn flush(&self) {
        let mut state = self.lock();
        if state.draft.bytes() != 0 {
            self.seal(&mut state, None);
        }
    }

    pub fn publish(&self, origin: Origin, present: impl FnOnce(&D) -> HRESULT + Send + 'static) -> u64 {
        let Some(mut state) = self.writable() else { return 0 };
        self.seal(&mut state, Some((origin, Box::new(present))));
        state.issued
    }

    // When both slots are occupied the sealed draft stays third. Queue
    // it before dispatching messages or yielding the producer lock. The
    // window thread can release its presentation lock before calling pace.
    // A nested producer also waits in writable before starting a draft.
    fn seal(&self, state: &mut State<D>, present: Option<(Origin, Present<D>)>) {
        debug_assert!(state.open && state.issued - state.completed <= IN_FLIGHT);
        let spare = state.recycled.pop().unwrap_or_else(Calls::new);
        let calls = std::mem::replace(&mut state.draft, spare);
        state.issued += 1;
        let sequence = state.issued;
        state.ready.push_back(Batch { sequence, calls, present });
        self.ready.notify_one();
    }

    pub fn drain(&self) -> bool {
        self.idle().is_some()
    }

    // Recheck the draft as well as in-flight work after each wait.
    // Dispatching a sent message may have appended more device calls.
    fn idle(&self) -> Option<MutexGuard<'_, State<D>>> {
        let mut state = self.lock();
        let generation = self.generation();
        while state.open && generation == self.generation() {
            if state.draft.bytes() != 0 {
                self.seal(&mut state, None);
            }
            if state.completed == state.issued {
                return Some(state);
            }
            state = self.wait(state);
        }
        None
    }

    pub fn take_receipt(&self) -> Option<Receipt> {
        self.lock().receipts.pop_front()
    }

    fn receive(&self) -> Option<Batch<D>> {
        let mut state = self.lock();
        while state.open {
            if let Some(batch) = state.ready.pop_front() {
                return Some(batch);
            }
            state = self.ready.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        None
    }

    pub fn replay(&self, device: &D, begin: impl Fn()) {
        let mut failure = None;
        while let Some(mut batch) = self.receive() {
            begin();
            let error = batch.calls.execute(device);
            failure = failure.or(error);
            let receipt = batch.present.take().map(|(origin, submit)| {
                let started = Instant::now();
                let present = submit(device);
                let done_at = Instant::now();
                Receipt { sequence: batch.sequence, origin, present, failure: failure.take(), elapsed: done_at.duration_since(started), done_at }
            });
            self.lock().finish(batch, receipt);
            self.completed.notify_all();
        }
    }
}
