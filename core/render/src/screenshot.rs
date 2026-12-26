//! Screenshots for remote control (ADR remote-control-uses-capabilities) and
//! isolated developer camera tests:
//! the frame the player sees, the framework UI included, as a PNG.
//!
//! The main thread seals requests into the next frame it submits, after the
//! overlay. The presenting thread reads that frame back over several presents
//! ([`d3d9`]). Requests received during a readback take the first frame after
//! it releases the surface. A separate worker copies, scales and encodes the
//! pixels ([`png`]). The presenting thread unlocks the surface once the copy
//! finishes, even if PNG encoding is still in progress.
pub mod d3d9;
pub mod png;

use crate::d3d9::{front, stream};
use eu4_harmony_core_base::{ActivityLease, ShutdownGate};
use eu4_harmony_remote::{Code, Error};
use std::ffi::c_void;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Direct3D9::IDirect3DDevice9;

/// A screenshot taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// The size of the frame it was taken from.
    pub frame_width: u32,
    pub frame_height: u32,
}

/// A screenshot asked for, until it is taken. Whoever asked keeps it and
/// looks at it later; dropping it gives it up.
pub struct Shot {
    percent: u32,
    taken: Mutex<Option<Result<Image, Error>>>,
}

impl Shot {
    pub fn new(percent: u32) -> Arc<Self> {
        Arc::new(Self { percent, taken: Mutex::new(None) })
    }

    /// The image's size in percent of the frame's.
    #[cfg(test)]
    pub fn percent(&self) -> u32 {
        self.percent
    }

    pub fn finish(&self, result: Result<Image, Error>) {
        *self.taken.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
        super::drawing::wake_main_loop();
    }

    /// The image, or why there is none, once taken (handed out once).
    pub fn taken(&self) -> Option<Result<Image, Error>> {
        self.taken.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// Nobody waits for it any more: the capture holds the only reference.
    fn given_up(shot: &Arc<Self>) -> bool {
        Arc::strong_count(shot) == 1
    }
}

/// Refuses an image size that is not 1 to 100 percent of the frame's.
pub fn check_scale(percent: u32) -> Result<(), Error> {
    use eu4_harmony_remote::screenshot::SCALES;
    if !SCALES.contains(&percent) {
        return Err(Error::new(Code::InvalidArgument, format!("scale is a percent from {} to {}; {percent} is not one", SCALES.start(), SCALES.end())));
    }
    Ok(())
}

/// Asks for a screenshot of the next frame the main thread presents, at
/// `percent` of its size (1 to 100).
pub fn screenshot(from_remote: bool, percent: u32) -> Result<Arc<Shot>, Error> {
    if !from_remote {
        return Err(Error::new(Code::Unavailable, "only remote control takes screenshots"));
    }
    request(percent)
}

pub(super) fn request(percent: u32) -> Result<Arc<Shot>, Error> {
    check_scale(percent)?;
    let shot = Shot::new(percent);
    INBOX.ask(shot.clone())?;
    Ok(shot)
}

/// The lease follows the requests from the inbox through the device queue
/// until readback finishes. Polling frames carry no lease of their own.
struct Requests {
    shots: Vec<Arc<Shot>>,
    _lease: ActivityLease<'static>,
}

impl Requests {
    fn fail(&mut self, error: &Error) {
        if !self.shots.is_empty() {
            finish_all(std::mem::take(&mut self.shots), error);
        }
    }
}

impl Drop for Requests {
    fn drop(&mut self) {
        if !self.shots.is_empty() {
            self.fail(&Error::new(Code::Unavailable, "the frame was discarded before screenshot readback"));
        }
    }
}

struct Inbox {
    pending: Mutex<Option<Requests>>,
    active: ShutdownGate,
}

impl Inbox {
    const fn new() -> Self {
        Self { pending: Mutex::new(None), active: ShutdownGate::new() }
    }

    fn ask(&'static self, shot: Arc<Shot>) -> Result<(), Error> {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(requests) = pending.as_mut() {
            requests.shots.push(shot);
        } else {
            let lease = self.active.try_enter().ok_or_else(|| Error::new(Code::Unavailable, "the game is quitting"))?;
            *pending = Some(Requests { shots: vec![shot], _lease: lease });
        }
        Ok(())
    }

    fn take(&self) -> Option<Requests> {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    fn close(&self) -> Option<Requests> {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        self.active.begin_shutdown();
        pending.take()
    }
}

static INBOX: Inbox = Inbox::new();

/// How long the presenting thread spent on one frame.
#[derive(Clone, Copy, Default)]
struct Spent {
    /// At the frame's present, copying it on the GPU.
    copy: Duration,
    /// At the presents after, until the frame was locked in memory.
    read: Duration,
    /// Presents from the frame's to the one it was locked at.
    frames: u32,
    /// Of `read`: making the surface in memory (None when it was kept from
    /// the frame before), `GetRenderTargetData`, and locking, over how many
    /// tries.
    made: Option<Duration>,
    transfer: Duration,
    locking: Duration,
    tries: u32,
}

enum Stage {
    Idle,
    /// The frame copied on the GPU, for these shots.
    Copied {
        copy: d3d9::FrameCopy,
        shots: Vec<Arc<Shot>>,
        spent: Spent,
    },
    /// The copy being read into memory.
    Reading {
        copy: d3d9::FrameCopy,
        reading: d3d9::Reading,
        shots: Vec<Arc<Shot>>,
        spent: Spent,
    },
    /// The frame stays locked until the worker signals or exits. Device
    /// teardown only needs to wait for the pixel copy, never for encoding.
    CopyingOut {
        copied: Receiver<()>,
        locked: d3d9::Locked,
        memory: d3d9::Memory,
        shape: d3d9::Shape,
        spent: Spent,
    },
}

struct Readback {
    /// Holds the lease until the surface is released. Additional requests
    /// sealed on later frames wait here for the next copy.
    pending: Requests,
    stage: Stage,
}

struct Capture {
    current: Option<Readback>,
    /// The surface in memory the last frame was read into, for the next.
    memory: Option<d3d9::Memory>,
}

// The presenting thread alone advances readback. On the game's multithreaded
// device the main thread may release surfaces after draining the drawing queue.
unsafe impl Send for Capture {}

static CAPTURE: Mutex<Capture> = Mutex::new(Capture { current: None, memory: None });

fn capture() -> std::sync::MutexGuard<'static, Capture> {
    CAPTURE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether a screenshot capture or GPU readback is currently pending or in
/// flight, so frame-rate pacing does not skip presenting the next frame.
pub(super) fn is_active() -> bool {
    !INBOX.active.is_idle()
}

fn finish_all(shots: Vec<Arc<Shot>>, fail: &Error) {
    log!("screenshot failed: {}", fail.message);
    for shot in shots {
        shot.finish(Err(fail.clone()));
    }
}

/// At the main thread's overlay boundary. Never consult the inbox during
/// playback: the producer may already have received requests for later frames.
pub fn presenting(device: *mut c_void) {
    if !is_active() {
        return;
    }
    let device = front::real(device);
    if device.is_null() {
        log_once!("screenshot: D3D9 device is null while screenshot request is pending");
        return;
    }
    let requests = if super::drawing::has_pending_camera_orders() { None } else { INBOX.take() };
    if stream::recording(device) {
        let bytes = requests.as_ref().map_or(0, |r| r.shots.capacity() * size_of::<Arc<Shot>>());
        stream::record(bytes, move |device| {
            eu4_harmony_core_base::guarded("screenshot", || readback(device, requests));
            S_OK
        });
    } else if let Some(device) = unsafe { d3d9::device(&device) } {
        readback(device, requests);
    }
}

fn readback(device: &IDirect3DDevice9, requests: Option<Requests>) {
    let mut capture = capture();
    if INBOX.active.is_shutting_down() {
        if let Some(mut requests) = requests {
            requests.fail(&Error::new(Code::Unavailable, "the game is quitting"));
        }
        return;
    }
    if let Some(requests) = requests {
        capture.receive(requests);
    }
    let Capture { current, memory } = &mut *capture;
    if let Some(readback) = current {
        unsafe { readback.step(device, memory) };
        if matches!(readback.stage, Stage::Idle) {
            *current = None;
        }
    }
}

impl Capture {
    fn receive(&mut self, mut requests: Requests) {
        if let Some(current) = self.current.as_mut() {
            current.pending.shots.append(&mut requests.shots);
        } else {
            self.current = Some(Readback { pending: requests, stage: Stage::Idle });
        }
    }
}

impl Readback {
    unsafe fn step(&mut self, device: &IDirect3DDevice9, kept: &mut Option<d3d9::Memory>) {
        let started = Instant::now();
        let stage = std::mem::replace(&mut self.stage, Stage::Idle);
        self.stage = match stage {
            Stage::Idle => Stage::Idle,
            // The frame before was copied out: let it go.
            Stage::CopyingOut { ref copied, locked, memory, shape, spent } if copied.try_recv() != Err(TryRecvError::Empty) => {
                drop(locked);
                *kept = Some(memory);
                let total = spent.copy + spent.read + started.elapsed();
                let made = spent.made.map_or("kept from before".to_string(), |made| format!("made in {:.2} ms", ms(made)));
                log!(
                    "screenshot of a {}x{} frame (D3DFORMAT {}, multisampling {}), on the presenting thread: {:.2} ms copying it on the GPU at its present; {:.2} ms reading it back over the {} presents after (the surface in memory {made}, GetRenderTargetData {:.2} ms, locking {:.2} ms in {} tries); {:.2} ms letting it go; {:.2} ms in all",
                    shape.width,
                    shape.height,
                    shape.format.0,
                    shape.multisample.0,
                    ms(spent.copy),
                    ms(spent.read),
                    spent.frames,
                    ms(spent.transfer),
                    ms(spent.locking),
                    spent.tries,
                    ms(started.elapsed()),
                    ms(total)
                );
                Stage::Idle
            }
            stage @ Stage::CopyingOut { .. } => stage,
            Stage::Copied { mut copy, shots, mut spent } => {
                spent.frames += 1;
                match copy.ready().and_then(|ready| ready.then(|| copy.read(device, kept.take())).transpose()) {
                    Ok(None) => Stage::Copied { copy, shots, spent: spent.add(started) },
                    Ok(Some(reading)) => {
                        spent.made = reading.made;
                        spent.transfer = reading.transfer;
                        lock(copy, reading, shots, spent, started)
                    }
                    Err(fail) => {
                        finish_all(shots, &fail);
                        Stage::Idle
                    }
                }
            }
            Stage::Reading { copy, reading, shots, mut spent } => {
                spent.frames += 1;
                lock(copy, reading, shots, spent, started)
            }
        };
        if matches!(self.stage, Stage::Idle) {
            self.pending.shots.retain(|shot| !Shot::given_up(shot));
            if !self.pending.shots.is_empty() {
                let started = Instant::now();
                let shots = std::mem::take(&mut self.pending.shots);
                self.stage = match d3d9::FrameCopy::start(device) {
                    Ok(copy) => Stage::Copied { copy, shots, spent: Spent { copy: started.elapsed(), ..Spent::default() } },
                    Err(fail) => {
                        finish_all(shots, &fail);
                        Stage::Idle
                    }
                };
            }
        }
    }
}

/// Locks the frame being read once it is in memory, and hands it to a
/// thread of its own to copy out.
unsafe fn lock(copy: d3d9::FrameCopy, reading: d3d9::Reading, shots: Vec<Arc<Shot>>, spent: Spent, started: Instant) -> Stage {
    match reading.lock() {
        Ok(d3d9::Lock::NotYet(reading)) => Stage::Reading { copy, reading, shots, spent: spent.add(started) },
        Ok(d3d9::Lock::Done(reading, locked)) => {
            let (signal, copied) = mpsc::sync_channel(1);
            let spent = Spent { locking: reading.locking, tries: reading.tries(), ..spent };
            let memory = reading.into_memory();
            let frame = Frame { bits: locked.bits as usize, pitch: locked.pitch, shape: copy.shape };
            // Weak, so that the thread, counting who holds a shot, finds a
            // shot given up as given up from its first instant.
            let kept: Vec<Weak<Shot>> = shots.iter().map(Arc::downgrade).collect();
            let thread = std::thread::Builder::new()
                .name("eu4-harmony screenshot".into())
                .spawn(move || eu4_harmony_core_base::guarded("screenshot", || frame.take(shots, signal)));
            match thread {
                Ok(_) => Stage::CopyingOut { copied, locked, memory, shape: copy.shape, spent: spent.add(started) },
                Err(e) => {
                    let waiting = kept.iter().filter_map(Weak::upgrade).collect();
                    finish_all(waiting, &Error::new(Code::Unavailable, format!("no thread to encode the frame: {e}")));
                    Stage::Idle
                }
            }
        }
        Err(fail) => {
            finish_all(shots, &fail);
            Stage::Idle
        }
    }
}

impl Spent {
    /// With the time spent at this present.
    fn add(mut self, started: Instant) -> Self {
        self.read += started.elapsed();
        self
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// The game is about to reset the device: a frame copied on the GPU goes
/// with its render target, and its shots take the next frame. A frame
/// already in memory stays.
pub fn device_reset() {
    if let Some(current) = capture().current.as_mut() {
        current.reset();
    }
}

impl Readback {
    fn reset(&mut self) {
        match std::mem::replace(&mut self.stage, Stage::Idle) {
            Stage::Copied { shots, .. } | Stage::Reading { shots, .. } => {
                log!("screenshot: the device is reset before the frame was read back; the next frame is taken");
                self.pending.shots.splice(..0, shots);
            }
            other => self.stage = other,
        }
    }
}

/// A renderer teardown also retires system-memory surfaces. The renderer
/// still owns the device on the window thread. After shutdown's timeout,
/// keep the locked surface alive as promised by `shutdown`.
pub(crate) fn device_release() {
    let mut capture = capture();
    capture.memory = None;
    if INBOX.active.is_shutting_down() {
        return;
    }
    if let Some(current) = capture.current.as_mut() {
        current.reset();
        if let Stage::CopyingOut { copied, .. } = &current.stage {
            let _ = copied.recv();
            current.stage = Stage::Idle;
        }
        if current.pending.shots.is_empty() {
            capture.current = None;
        }
    }
}

/// Releases every Direct3D 9 surface held for screenshots when the game quits,
/// including the retained system-memory staging surface and any in-flight
/// copyout once its worker finishes reading the locked buffer.
///
/// Returns `true` when every COM surface has been dropped, or `false` if an
/// in-flight copyout worker did not finish within `limit` (in which case the
/// locked surface is kept alive to avoid racing the worker's raw pointer read).
pub fn shutdown(limit: Duration) -> bool {
    let quitting = Error::new(Code::Unavailable, "the game is quitting");
    if let Some(mut requests) = INBOX.close() {
        requests.fail(&quitting);
    }
    let mut capture = capture();
    capture.memory = None;
    if let Some(current) = capture.current.as_mut() {
        current.pending.fail(&quitting);
        if let Stage::CopyingOut { copied, .. } = &current.stage {
            if copied.recv_timeout(limit) == Err(RecvTimeoutError::Timeout) {
                return false;
            }
        }
    }
    if let Some(Readback { stage: Stage::Copied { shots, .. } | Stage::Reading { shots, .. }, .. }) = capture.current.take() {
        finish_all(shots, &quitting);
    }
    true
}

/// A frame locked in memory, as the screenshot thread reads it.
struct Frame {
    bits: usize,
    pitch: usize,
    shape: d3d9::Shape,
}

impl Frame {
    /// On the screenshot thread: copies the pixels out, signals so the
    /// presenting thread can unlock the surface, then makes each shot's PNG.
    fn take(self, shots: Vec<Arc<Shot>>, signal: SyncSender<()>) {
        let _com = png::Com::new();
        let started = Instant::now();
        let (width, height) = (self.shape.width, self.shape.height);
        // The presenting thread keeps the frame locked through this copy.
        let picture = unsafe { png::Picture::copy(self.bits as *const u8, self.pitch, width, height) };
        let _ = signal.send(());
        let picture = match picture {
            Ok(picture) => picture,
            Err(e) => return finish_all(shots, &Error::new(Code::Unavailable, format!("the frame's pixels cannot be held: {e}"))),
        };
        log!("screenshot: the {width}x{height} frame's pixels copied out in {:.1} ms", ms(started.elapsed()));
        for shot in shots {
            if Shot::given_up(&shot) {
                log!("screenshot at {}%: given up before it was encoded", shot.percent);
                continue;
            }
            let started = Instant::now();
            let result = match picture.png(shot.percent) {
                Ok((png, w, h)) => {
                    log!("screenshot at {}%: {w}x{h}, a PNG of {} bytes, encoded in {:.1} ms", shot.percent, png.len(), ms(started.elapsed()));
                    Ok(Image { png, width: w, height: h, frame_width: width, frame_height: height })
                }
                Err(e) => {
                    log!("screenshot at {}%: cannot be encoded: {e}", shot.percent);
                    Err(Error::new(Code::Unavailable, format!("the frame cannot be encoded as PNG: {e}")))
                }
            };
            shot.finish(result);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_remote_control_takes_screenshots_from_1_to_100_percent() {
        assert_eq!(screenshot(false, 50).err().map(|f| f.code), Some(Code::Unavailable));
        for wrong in [0, 101] {
            let fail = screenshot(true, wrong).err().unwrap();
            assert_eq!(fail.code, Code::InvalidArgument);
            assert!(fail.message.contains(&wrong.to_string()), "{}", fail.message);
        }
        // A worker may be inside a blocking GetRenderTargetData call.
        let _reading = capture();
        let shot = screenshot(true, 50).unwrap();
        assert_eq!(shot.percent(), 50);
        assert!(shot.taken().is_none());
        assert!(is_active());
        let mut requests = INBOX.take().unwrap();
        assert!(requests.shots.iter().any(|asked| Arc::ptr_eq(asked, &shot)));
        drop(shot);
        requests.shots.retain(|shot| !Shot::given_up(shot));
        drop(requests);
        assert!(!is_active());
    }

    #[test]
    fn replay_only_sees_requests_sealed_into_the_frame() {
        static INBOX: Inbox = Inbox::new();
        let first = Shot::new(75);
        let second = Shot::new(25);
        let later = Shot::new(100);
        INBOX.ask(first.clone()).unwrap();
        INBOX.ask(second.clone()).unwrap();
        let frame = INBOX.take().unwrap();
        assert!(!INBOX.active.is_idle());
        assert!(INBOX.take().is_none());
        INBOX.ask(later.clone()).unwrap();
        let mut capture = Capture { current: None, memory: None };
        capture.receive(frame);
        let pending = &mut capture.current.as_mut().unwrap().pending.shots;
        assert_eq!(pending.len(), 2);
        assert!(Arc::ptr_eq(&pending[0], &first));
        assert!(Arc::ptr_eq(&pending[1], &second));
        // A later batch may arrive during readback. Only one active lease
        // is needed after transfer, even while no more batches are pending.
        capture.receive(INBOX.take().unwrap());
        let pending = &mut capture.current.as_mut().unwrap().pending.shots;
        assert_eq!(pending.len(), 3);
        assert!(Arc::ptr_eq(&pending[2], &later));
        pending.clear();
        assert!(!INBOX.active.is_idle());
        drop(capture);
        assert!(INBOX.active.is_idle());
    }

    #[test]
    fn discarded_frames_and_closed_inboxes_resolve_their_waiters() {
        static INBOX: Inbox = Inbox::new();
        let discarded = Shot::new(25);
        INBOX.ask(discarded.clone()).unwrap();
        drop(INBOX.take());
        assert_eq!(discarded.taken().unwrap().unwrap_err().code, Code::Unavailable);
        assert!(INBOX.active.is_idle());
        let last = Shot::new(50);
        INBOX.ask(last.clone()).unwrap();
        INBOX.close().unwrap().fail(&Error::new(Code::Unavailable, "quitting"));
        assert_eq!(last.taken().unwrap().unwrap_err().message, "quitting");
        assert!(INBOX.active.is_idle());
        assert_eq!(INBOX.ask(Shot::new(100)).unwrap_err().code, Code::Unavailable);
    }

    #[test]
    fn a_shot_is_handed_out_once() {
        let shot = Shot::new(100);
        let image = Image { png: vec![1], width: 1, height: 1, frame_width: 1, frame_height: 1 };
        shot.finish(Ok(image.clone()));
        assert_eq!(shot.taken().unwrap().unwrap(), image);
        assert!(shot.taken().is_none());
    }

    #[test]
    fn the_screenshot_thread_makes_each_shot_and_lets_the_frame_go_first() {
        // Two pixels across, one down, as a locked surface holds them.
        let pixels = [0u8, 0, 255, 0, 255, 0, 0, 0];
        let frame = Frame {
            bits: pixels.as_ptr() as usize,
            pitch: 8,
            shape: d3d9::Shape {
                width: 2,
                height: 1,
                format: windows::Win32::Graphics::Direct3D9::D3DFMT_X8R8G8B8,
                multisample: windows::Win32::Graphics::Direct3D9::D3DMULTISAMPLE_NONE,
            },
        };
        let (full, half, given_up) = (Shot::new(100), Shot::new(50), Shot::new(100));
        let (signal, copied) = mpsc::sync_channel(1);
        let shots = vec![full.clone(), half.clone(), given_up];
        frame.take(shots, signal);
        assert_eq!(copied.try_recv(), Ok(()));
        let full = full.taken().unwrap().unwrap();
        assert_eq!((full.width, full.height, full.frame_width, full.frame_height), (2, 1, 2, 1));
        assert_eq!(&full.png[..4], b"\x89PNG");
        let half = half.taken().unwrap().unwrap();
        assert_eq!((half.width, half.height, half.frame_width, half.frame_height), (1, 1, 2, 1));
    }
}
