//! Native page refreshes own the widgets, input order and one-shot effects.
//! Only repeatable list calculations cross to the interface thread. Each
//! page has one replaceable input, including its answer. Neither a busy
//! interface thread nor a reset can delay a native refresh.
mod culture;
mod opinions;

use eu4_harmony_core_native::points::Point;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::thread::{self, JoinHandle};

#[cfg(test)]
mod tests;

pub(super) fn points() -> Vec<Point> {
    let mut points = culture::points();
    points.extend(opinions::points());
    points
}

static CULTURE: Page<culture::Input, culture::Output> = Page::new();
static OPINIONS: Page<opinions::Request, opinions::Selection> = Page::new();
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static FRAME: Cell<Option<u64>> = const { Cell::new(None) };
}

pub(super) struct Frame(Option<u64>);

impl Drop for Frame {
    fn drop(&mut self) {
        FRAME.set(self.0);
    }
}

// Only the scheduler can open a frame. An unmediated native call nested
// inside one must not inherit access. Restoration cannot undo a reset.
pub(super) fn frame() -> Frame {
    Frame(FRAME.replace(Some(GENERATION.load(Ordering::Acquire))))
}

pub(super) fn suspend() -> Frame {
    Frame(FRAME.take())
}

fn active() -> bool {
    super::on_main() && super::main_holds() && RUNNING.load(Ordering::Acquire) && FRAME.get() == Some(GENERATION.load(Ordering::Acquire))
}

pub(super) fn reset() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
    CULTURE.clear();
    OPINIONS.clear();
}

struct Worker {
    wake: SyncSender<()>,
    handle: JoinHandle<()>,
}

impl Worker {
    fn start(work: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        // A token covers all pages, even if several changed while busy.
        let (wake, ready) = sync_channel(1);
        let handle = thread::Builder::new().name("eu4-harmony interface".into()).spawn(move || {
            eu4_harmony_core_base::guarded("interface thread", || {
                let tid = eu4_harmony_core_base::thread_id();
                #[cfg(feature = "dev")]
                let _worker = eu4_harmony_core_base::WorkerThreadGuard::register(tid);
                log!("drawing: interface thread started (tid {tid})");
                while ready.recv().is_ok() {
                    work();
                }
            });
        })?;
        Ok(Self { wake, handle })
    }

    fn notify(&self) {
        let _ = self.wake.try_send(());
    }

    fn stop(self) {
        drop(self.wake);
        let _ = self.handle.join();
    }
}

pub(super) fn start() {
    // Check interactive search first, but finish one request from each
    // page before checking it again. No unbounded stream can starve either.
    match Worker::start(|| {
        OPINIONS.compute(opinions::compute);
        CULTURE.compute(culture::compute);
    }) {
        Ok(worker) => {
            *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
            RUNNING.store(true, Ordering::Release);
        }
        Err(e) => log!("drawing: native interface refreshes only ({e})"),
    }
}

pub(super) fn stop() {
    RUNNING.store(false, Ordering::Release);
    let worker = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(worker) = worker {
        worker.stop();
        log_stats();
        log!("drawing: interface thread stopped");
    }
}

struct Job<I, O> {
    input: I,
    output: OnceLock<Arc<O>>,
}

struct Page<I, O> {
    current: Mutex<Option<Arc<Job<I, O>>>>,
    computed: AtomicU64,
    missed: AtomicU64,
    used: AtomicU64,
    rows: AtomicU64,
}

impl<I: Eq, O> Page<I, O> {
    const fn new() -> Self {
        Self { current: Mutex::new(None), computed: AtomicU64::new(0), missed: AtomicU64::new(0), used: AtomicU64::new(0), rows: AtomicU64::new(0) }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Arc<Job<I, O>>>> {
        self.current.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn clear(&self) {
        self.lock().take();
    }

    fn cold(&self) -> bool {
        active() && self.lock().is_none()
    }

    fn prefetch(&self, input: I) {
        let _ = self.lookup(input);
    }

    fn request(&self, input: I) -> Option<Arc<O>> {
        let answer = self.lookup(input);
        if answer.is_none() {
            self.missed.fetch_add(1, Ordering::Relaxed);
        }
        answer
    }

    fn lookup(&self, input: I) -> Option<Arc<O>> {
        self.submit(input, active, || {
            if let Some(worker) = WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                worker.notify();
            }
        })
    }

    fn submit(&self, input: I, valid: impl FnOnce() -> bool, notify: impl FnOnce()) -> Option<Arc<O>> {
        let mut slot = self.lock();
        if !valid() {
            return None;
        }
        if let Some(job) = slot.as_ref().filter(|job| job.input == input) {
            return job.output.get().cloned();
        }
        *slot = Some(Arc::new(Job { input, output: OnceLock::new() }));
        drop(slot);
        notify();
        None
    }

    // The sole consumer clones a handle, then computes outside every
    // lock. Replacing or clearing the slot detaches an outstanding job:
    // even if its values recur later it can only fill its own OnceLock.
    fn compute(&self, build: impl FnOnce(&I) -> O) {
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
    fn applied(&self, count: usize) {
        self.used.fetch_add(1, Ordering::Relaxed);
        self.rows.fetch_add(count as u64, Ordering::Relaxed);
    }

    fn log(&self, page: &str) {
        let computed = self.computed.swap(0, Ordering::Relaxed);
        let missed = self.missed.swap(0, Ordering::Relaxed);
        let used = self.used.swap(0, Ordering::Relaxed);
        let rows = self.rows.swap(0, Ordering::Relaxed);
        if computed != 0 || missed != 0 || used != 0 {
            log!("drawing: interface {page}: {computed} computed, {missed} misses, {used} applied ({rows} rows)");
        }
    }
}

pub(super) fn log_stats() {
    CULTURE.log("culture");
    OPINIONS.log("opinions");
}
