use super::{active, WORKER};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

#[cfg(test)]
mod tests;

fn notify() {
    if let Some(worker) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        worker.notify();
    }
}

struct Job<I, O> {
    input: I,
    output: OnceLock<Arc<O>>,
}

pub(super) struct Page<I, O> {
    current: Mutex<Option<Arc<Job<I, O>>>>,
    computed: AtomicU64,
    missed: AtomicU64,
    used: AtomicU64,
    rows: AtomicU64,
}

impl<I: Eq, O> Page<I, O> {
    pub(super) const fn new() -> Self {
        Self { current: Mutex::new(None), computed: AtomicU64::new(0), missed: AtomicU64::new(0), used: AtomicU64::new(0), rows: AtomicU64::new(0) }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<Job<I, O>>>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn clear(&self) {
        self.lock().take();
    }

    pub(super) fn cold(&self) -> bool {
        active() && self.lock().is_none()
    }

    // The previous input can seed an edit, never authorize its answer.
    // Release the lock before the edit can replace the current job.
    pub(super) fn previous<T>(&self, edit: impl FnOnce(&I) -> Option<T>) -> Option<T> {
        let job = self.lock().clone()?;
        edit(&job.input)
    }

    pub(super) fn prefetch(&self, input: I, valid: impl FnOnce() -> bool) {
        self.lookup(input, valid, Some(notify));
    }

    pub(super) fn request(&self, input: I, valid: impl FnOnce() -> bool) -> Option<Arc<O>> {
        self.lookup(input, valid, Some(notify)).or_else(|| self.miss())
    }

    pub(super) fn ready_only(&self, input: I, valid: impl FnOnce() -> bool) -> Option<Arc<O>> {
        self.lookup(input, valid, None::<fn()>).or_else(|| self.miss())
    }

    fn miss(&self) -> Option<Arc<O>> {
        self.missed.fetch_add(1, Ordering::Relaxed);
        None
    }

    fn lookup(&self, input: I, valid: impl FnOnce() -> bool, notify: Option<impl FnOnce()>) -> Option<Arc<O>> {
        let mut slot = self.lock();
        // A reset may have revoked this refresh during capture.
        if !valid() {
            return None;
        }
        if let Some(job) = slot.as_ref().filter(|job| job.input == input) {
            return job.output.get().cloned();
        }
        let notify = notify?;
        *slot = Some(Arc::new(Job { input, output: OnceLock::new() }));
        drop(slot);
        notify();
        None
    }

    // The sole consumer clones a handle, then computes outside every
    // lock. Replacing or clearing the slot detaches an outstanding job:
    // even if its values recur later it can only fill its own OnceLock.
    pub(super) fn compute(&self, build: impl FnOnce(&I) -> O) {
        let job = self.lock().clone();
        if let Some(job) = job {
            job.output.get_or_init(|| {
                let result = build(&job.input);
                self.computed.fetch_add(1, Ordering::Relaxed);
                Arc::new(result)
            });
        }
    }

    // Count actual widget applications, separately from completed work.
    pub(super) fn applied(&self, count: usize) {
        self.used.fetch_add(1, Ordering::Relaxed);
        self.rows.fetch_add(count as u64, Ordering::Relaxed);
    }

    pub(super) fn log(&self, page: &str) {
        let computed = self.computed.swap(0, Ordering::Relaxed);
        let missed = self.missed.swap(0, Ordering::Relaxed);
        let used = self.used.swap(0, Ordering::Relaxed);
        let rows = self.rows.swap(0, Ordering::Relaxed);
        if computed != 0 || missed != 0 || used != 0 {
            log!("drawing: interface {page}: {computed} computed, {missed} misses, {used} applied ({rows} rows)");
        }
    }
}
