//! Native page refreshes own the widgets, input order and one-shot effects.
//! Only repeatable list calculations cross to the interface thread. Each
//! page has one replaceable input, including its answer. Neither a busy
//! interface thread nor a reset can delay a native refresh.
mod culture;
mod opinions;
mod page;

use eu4_harmony_core_native::points::Point;
use page::Page;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Mutex;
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
    Frame(FRAME.replace(Some(generation())))
}

pub(super) fn suspend() -> Frame {
    Frame(FRAME.take())
}

fn active() -> bool {
    FRAME.get().is_some_and(current) && super::main_holds()
}

fn current(captured: u64) -> bool {
    super::on_main() && RUNNING.load(Ordering::Acquire) && captured == generation()
}

fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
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

pub(super) fn log_stats() {
    CULTURE.log("culture");
    OPINIONS.log("opinions");
}
