//! One ordered device timeline per renderer. The game serializes callers
//! that observe or change the same native state. They copy the resulting
//! device calls here. The drawing thread never acquires a game lock.
//!
//! Presentation ends a batch, but a query, a large upload or a skipped
//! presentation can also seal a prefix. Such prefixes must execute exactly
//! once. Later calls can refer to the same textures and buffers.
mod calls;
mod queue;

use eu4_harmony_core_base as base;
use queue::Queue;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::core::{Interface, HRESULT};
use windows::Win32::Graphics::Direct3D9::IDirect3DDevice9;

#[cfg(test)]
mod tests;

/// An owned reference to the exact D3D interface in a recording. Resource
/// writes are themselves ordered calls, or execute after a drain. AddRef
/// alone would not protect resource contents from a concurrent overwrite.
#[derive(Clone)]
pub(super) struct Resource<T: Interface>(T);

// SAFETY: retain admits only interfaces of the multithreaded device.
// No operation here exposes a &T across threads.
unsafe impl<T: Interface> Send for Resource<T> {}

impl<T: Interface> Resource<T> {
    /// # Safety
    /// The pointer must be null or a live T on the game's multithreaded
    /// D3D9 device. The interface must allow use and release on the drawing
    /// thread. All references must retire before reset or final device release.
    pub unsafe fn retain(raw: *mut c_void) -> Option<Self> {
        unsafe { T::from_raw_borrowed(&raw) }.cloned().map(Self)
    }

    pub fn get(&self) -> &T {
        &self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    Main,
    Shadow,
    Loading,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Receipt {
    pub sequence: u64,
    pub origin: Origin,
    pub present: HRESULT,
    pub failure: Option<HRESULT>,
    pub elapsed: Duration,
    pub done_at: Instant,
}

static DEVICE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
static QUEUE: Queue<IDirect3DDevice9> = Queue::new();
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

thread_local! {
    #[cfg(test)]
    pub(super) static ON_WAIT: Cell<Option<fn()>> = const { Cell::new(None) };
    static CONSUMER: Cell<bool> = const { Cell::new(false) };
    static RELEASE: RefCell<Vec<fn()>> = const { RefCell::new(Vec::new()) };
}

/// Register worker-local resource cleanup outside the DLL loader lock.
/// Register once on first use of the resource on the drawing thread.
pub fn on_exit(cleanup: fn()) {
    assert!(on_worker());
    RELEASE.with_borrow_mut(|callbacks| callbacks.push(cleanup));
}

pub fn on_worker() -> bool {
    CONSUMER.get()
}

pub fn active() -> bool {
    !on_worker() && !DEVICE.load(Ordering::Acquire).is_null()
}

/// The pointer is the underlying device, not the recording interface.
pub fn recording(device: *mut c_void) -> bool {
    !device.is_null() && !on_worker() && device == DEVICE.load(Ordering::Acquire)
}

/// Workers never change the recording generation. A synchronous window
/// message dispatched by a producer can close and restart it.
pub(crate) fn generation() -> u64 {
    QUEUE.generation()
}

/// # Safety
/// The device is live, created with D3DCREATE_MULTITHREADED. The caller
/// serializes start/stop against producers and keeps the game's own device
/// reference through stop, ensuring final release on the window thread.
pub(crate) unsafe fn start(device: *mut c_void) -> bool {
    if active() {
        return recording(device);
    }
    let Some(retained) = (unsafe { Resource::<IDirect3DDevice9>::retain(device) }) else {
        return false;
    };
    QUEUE.open();
    let worker = std::thread::Builder::new().name("eu4-harmony drawing".into()).spawn(move || {
        base::guarded("drawing thread", || {
            CONSUMER.set(true);
            let tid = base::thread_id();
            #[cfg(feature = "dev")]
            let _worker = base::WorkerThreadGuard::register(tid);
            log!("drawing: device thread started (tid {tid})");
            QUEUE.replay(retained.get(), eu4_harmony_core_native::probes::replay_begins);
            for cleanup in RELEASE.take().into_iter().rev() {
                cleanup();
            }
            drop(retained);
        });
    });
    match worker {
        Ok(handle) => {
            super::fonts::install();
            *WORKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
            DEVICE.store(device, Ordering::Release);
            true
        }
        Err(error) => {
            QUEUE.close();
            log!("drawing: could not start device thread ({error})");
            false
        }
    }
}

/// Called by the device owner after excluding all other producers.
pub(crate) fn stop() -> bool {
    if !active() {
        return true;
    }
    if !QUEUE.close() {
        return false;
    }
    DEVICE.store(std::ptr::null_mut(), Ordering::Release);
    let worker = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(worker) = worker {
        worker.join().expect("drawing thread terminated unexpectedly");
    }
    true
}

/// Append a call to the active device recording. Account for additional
/// heap storage in bytes, excluding the inline closure itself. A false
/// return means the device retired while waiting for queue capacity.
pub fn record(bytes: usize, op: impl FnOnce(&IDirect3DDevice9) -> HRESULT + Send + 'static) -> bool {
    assert!(active());
    QUEUE.record(bytes, op)
}

/// Seal a frame and return its sequence. Zero means no active device.
pub(crate) fn publish(origin: Origin, present: impl FnOnce(&IDirect3DDevice9) -> HRESULT + Send + 'static) -> u64 {
    if !active() {
        return 0;
    }
    QUEUE.publish(origin, present)
}

pub(crate) fn take_receipt() -> Option<Receipt> {
    QUEUE.take_receipt()
}

pub(crate) fn full() -> bool {
    active() && QUEUE.full()
}

/// After releasing the native locks, let the consumer make room for a
/// new draft. This does not wait for the frame just sealed to be drawn.
pub(crate) fn pace() {
    if active() {
        QUEUE.pace();
    }
}

/// Publish updates even when no presentation follows.
pub(crate) fn flush() {
    if active() {
        QUEUE.flush();
    }
}

/// Before a synchronous device operation whose answer depends on the stream.
/// The caller excludes conflicting producers until the operation returns.
/// A window message can retire even a device that reopens at the same
/// address. Discard the pending operation in that case.
pub(crate) fn drain() -> bool {
    !active() || QUEUE.drain()
}
