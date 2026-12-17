use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

#[cfg(test)]
mod tests;

struct Entry<I, O> {
    input: I,
    output: Arc<O>,
}

// The GUI thread is the only reader and builder. A world reset can
// revoke its generation and clear both caches from another thread.
pub(super) struct Page<I, O> {
    current: Mutex<Option<Entry<I, O>>>,
    computed: AtomicU64,
    used: AtomicU64,
    rows: AtomicU64,
}

impl<I: Eq + Send + Sync + 'static, O: Send + Sync + 'static> Page<I, O> {
    pub(super) const fn new() -> Self {
        Self { current: Mutex::new(None), computed: AtomicU64::new(0), used: AtomicU64::new(0), rows: AtomicU64::new(0) }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Entry<I, O>>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn clear(&self) {
        self.lock().take();
    }

    pub(super) fn previous<T>(&self, read: impl FnOnce(&I) -> T) -> Option<T> {
        self.lock().as_ref().map(|entry| read(&entry.input))
    }

    // Only the liveness check may borrow the native refresh. A function
    // pointer keeps the builder from closing over its caller's handles.
    pub(super) fn resolve(&self, input: I, valid: impl Fn() -> bool, build: fn(&I) -> O) -> Option<Arc<O>> {
        {
            let slot = self.lock();
            if !valid() {
                return None;
            }
            if let Some(entry) = slot.as_ref().filter(|entry| entry.input == input) {
                return Some(entry.output.clone());
            }
        }
        let output = Arc::new(build(&input));
        let mut slot = self.lock();
        if !valid() {
            return None;
        }
        self.computed.fetch_add(1, Ordering::Relaxed);
        *slot = Some(Entry { input, output: output.clone() });
        Some(output)
    }

    pub(super) fn applied(&self, count: usize) {
        self.used.fetch_add(1, Ordering::Relaxed);
        self.rows.fetch_add(count as u64, Ordering::Relaxed);
    }

    pub(super) fn log(&self, page: &str) {
        let computed = self.computed.swap(0, Ordering::Relaxed);
        let used = self.used.swap(0, Ordering::Relaxed);
        let rows = self.rows.swap(0, Ordering::Relaxed);
        if computed != 0 || used != 0 {
            log!("drawing: interface {page}: {computed} computed, {used} applied ({rows} rows)");
        }
    }
}
