//! The renderer records writes to published font pages in the same order as
//! the draws using them. Private pages still get immediate upload results:
//! the font loader can roll back before replacing the game's bitmap page.
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use windows::core::Result;
use windows::Win32::Foundation::{E_INVALIDARG, POINT, RECT};
use windows::Win32::Graphics::Direct3D9::{IDirect3DDevice9, IDirect3DTexture9, D3DFMT_A8R8G8B8, D3DLOCKED_RECT, D3DPOOL_SYSTEMMEM, D3DVIEWPORT9};

/// The long-lived device is always the real, multithreaded one. Pixel
/// alignment alone needs the producer's current viewport and projection.
pub struct Drawing {
    pub real: fn(&IDirect3DDevice9) -> IDirect3DDevice9,
    pub projection: fn(&IDirect3DDevice9, Option<&mut [f32; 16]>) -> Result<D3DVIEWPORT9>,
    pub recording: fn(&IDirect3DDevice9) -> bool,
    pub upload: fn(&IDirect3DTexture9, &IDirect3DTexture9, Upload),
    pub mips: fn(&IDirect3DTexture9),
    pub drain: fn() -> bool,
}

static DRAWING: OnceLock<Drawing> = OnceLock::new();

pub fn install(drawing: Drawing) {
    let _ = DRAWING.set(drawing);
}

pub(super) fn real(device: &IDirect3DDevice9) -> IDirect3DDevice9 {
    DRAWING.get().map_or_else(|| device.clone(), |d| (d.real)(device))
}

/// Reads from whichever device owns the logical state of the current draw.
pub(super) fn projection(device: &IDirect3DDevice9, matrix: Option<&mut [f32; 16]>) -> Result<D3DVIEWPORT9> {
    let read = DRAWING.get().map_or(read_projection as _, |d| d.projection);
    read(device, matrix)
}

pub fn read_projection(device: &IDirect3DDevice9, matrix: Option<&mut [f32; 16]>) -> Result<D3DVIEWPORT9> {
    let mut viewport = D3DVIEWPORT9::default();
    unsafe {
        if let Some(matrix) = matrix {
            device.GetVertexShaderConstantF(0, matrix.as_mut_ptr(), 4)?;
        }
        device.GetViewport(&mut viewport)?;
    }
    Ok(viewport)
}

pub(super) fn recording(device: &IDirect3DDevice9) -> Option<&'static Drawing> {
    DRAWING.get().filter(|d| (d.recording)(device))
}

/// Allow three batches of glyphs (recording, ready and in replay) plus
/// headroom. Keep charging failures until they succeed or the page dies.
/// Exhaustion uses the page's existing upload rollback path.
const LIMIT: usize = 64 * 1024 * 1024;
static RESERVED: AtomicUsize = AtomicUsize::new(0);
static RETRY: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
pub(super) static UPLOAD_TEST: Mutex<()> = Mutex::new(());

pub(super) fn retries_due() -> bool {
    RETRY.swap(false, Ordering::Acquire)
}

/// The page's system-memory texture, reused until a larger glyph arrives.
/// Recorded writes keep their own reference if this storage is replaced.
#[derive(Clone, Default)]
pub(super) struct Staging {
    width: u32,
    height: u32,
    texture: Option<IDirect3DTexture9>,
}

impl Staging {
    pub fn for_glyph(&mut self, device: &IDirect3DDevice9, pixels: &Pixels) -> eu4_harmony_core_base::Result<&IDirect3DTexture9> {
        if self.width < pixels.width || self.height < pixels.height {
            let width = pixels.width.next_multiple_of(64);
            let height = pixels.height.next_multiple_of(64);
            let mut texture = None;
            unsafe { device.CreateTexture(width, height, 1, 0, D3DFMT_A8R8G8B8, D3DPOOL_SYSTEMMEM, &mut texture, std::ptr::null_mut()) }
                .map_err(|e| format!("staging texture: {e}"))?;
            if texture.is_none() {
                return Err("no staging texture".into());
            }
            *self = Self { width, height, texture };
        }
        Ok(self.texture.as_ref().expect("staging texture for a nonempty glyph"))
    }
}

pub(super) struct Pixels {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl Pixels {
    pub fn new(x: u32, y: u32, width: u32, height: u32, data: Vec<u8>) -> eu4_harmony_core_base::Result<Self> {
        if width == 0 || height == 0 || (width as usize * 4).checked_mul(height as usize) != Some(data.len()) {
            return Err("invalid glyph bitmap size".into());
        }
        Ok(Self { x, y, width, height, data })
    }

    /// The staging texture is scratch space. Lock, copy, unlock and update
    /// are one indivisible command in the device stream, never two jobs
    /// sharing the staging texture's previous contents.
    pub(super) fn put(&self, device: &IDirect3DDevice9, page: &IDirect3DTexture9, staging: &IDirect3DTexture9) -> Result<()> {
        let row = self.width as usize * 4;
        let rect = RECT { left: 0, top: 0, right: self.width as i32, bottom: self.height as i32 };
        let at = POINT { x: self.x as i32, y: self.y as i32 };
        let mut locked = D3DLOCKED_RECT::default();
        unsafe {
            staging.LockRect(0, &mut locked, &rect, 0)?;
            if locked.pBits.is_null() || locked.Pitch < 0 || (locked.Pitch as usize) < row {
                staging.UnlockRect(0)?;
                return Err(E_INVALIDARG.into());
            }
            for (n, source) in self.data.chunks_exact(row).enumerate() {
                let line = locked.pBits.cast::<u8>().add(n * locked.Pitch as usize);
                std::ptr::copy_nonoverlapping(source.as_ptr(), line, row);
            }
            staging.UnlockRect(0)?;
            device.UpdateSurface(&staging.GetSurfaceLevel(0)?, &rect, &page.GetSurfaceLevel(0)?, &at)
        }
    }
}

/// A page may be shared by several fonts. While an optional upload is in
/// flight, none may bake its pixels into a persistent caption texture.
/// The page owns this list. A new page at the same address gets a new list.
#[derive(Default)]
pub(super) struct Captions {
    active: AtomicBool,
    pending: Mutex<HashSet<Slot>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Slot {
    x: u32,
    y: u32,
}

impl Captions {
    /// Take at most one lock per caption and none on an idle page.
    pub fn pending(&self) -> Option<impl Fn(&super::glyphs::Glyph) -> bool + '_> {
        let slots = if self.active.load(Ordering::Acquire) { Some(self.pending.try_lock().ok()?) } else { None };
        Some(move |glyph: &super::glyphs::Glyph| {
            glyph.width != 0 && glyph.height != 0 && slots.as_ref().is_some_and(|slots| slots.contains(&Slot { x: glyph.x.into(), y: glyph.y.into() }))
        })
    }
}

struct Pending(Pixels, Option<Weak<Captions>>);

impl Pending {
    fn charge(pixels: &Pixels) -> usize {
        pixels.data.capacity() + size_of::<Pending>()
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        RESERVED.fetch_sub(Self::charge(&self.0), Ordering::Relaxed);
    }
}

/// The page owns its failures. The drawing thread never takes the font
/// manager's lock or accesses the page wrapper, font or glyph cache.
#[derive(Clone, Default)]
pub(super) struct Failures(Arc<Mutex<Vec<Pending>>>);

impl Failures {
    pub fn is_empty(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }

    pub fn reserve(&self, pixels: Pixels) -> eu4_harmony_core_base::Result<Upload> {
        let cost = Pending::charge(&pixels);
        RESERVED
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| used.checked_add(cost).filter(|&bytes| bytes <= LIMIT))
            .map_err(|_| "too many outstanding font page writes".to_string())?;
        Ok(Upload { pending: Pending(pixels, None), failures: self.clone() })
    }

    /// Take the failures before reissuing them. Each entry gets at most
    /// one attempt per frame, even if the retry fails immediately.
    pub fn take(&self) -> impl Iterator<Item = Upload> + '_ {
        let entries = std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()));
        entries.into_iter().map(|pending| Upload { pending, failures: self.clone() })
    }
}

/// One glyph's immutable payload. References to the destination and staging
/// textures are retained by the renderer alongside this value.
pub struct Upload {
    pending: Pending,
    failures: Failures,
}

impl Upload {
    /// Register before submitting. Rejection leaves the page free to undo
    /// the placement. The same pending write survives cancellation and retry.
    pub(super) fn for_caption(mut self, page: &Arc<Captions>) -> eu4_harmony_core_base::Result<Self> {
        let mut slots = page.pending.try_lock().map_err(|_| "caption uploads busy")?;
        // Every occupied position has a live, byte-charged Pending until
        // success or page destruction, including across canceled batches.
        if !slots.insert(Slot { x: self.pixels().x, y: self.pixels().y }) {
            return Err("caption position already pending".into());
        }
        page.active.store(true, Ordering::Release);
        self.pending.1 = Some(Arc::downgrade(page));
        Ok(self)
    }

    fn succeeded(self) {
        let Some(page) = self.pending.1.as_ref().and_then(Weak::upgrade) else { return };
        let mut slots = page.pending.lock().unwrap_or_else(|e| e.into_inner());
        let slot = Slot { x: self.pixels().x, y: self.pixels().y };
        slots.remove(&slot);
        if slots.is_empty() {
            *slots = HashSet::new();
            page.active.store(false, Ordering::Release);
        }
    }

    pub fn bytes(&self) -> usize {
        self.pending.0.data.capacity()
    }

    pub(super) fn pixels(&self) -> &Pixels {
        &self.pending.0
    }

    pub fn failed(self) {
        self.failures.0.lock().unwrap_or_else(|e| e.into_inner()).push(self.pending);
        RETRY.store(true, Ordering::Release);
    }

    /// # Safety
    /// Pass the original device and the exact page and A8R8G8B8 staging
    /// texture supplied with this upload. No other write may use the
    /// staging texture until UpdateSurface returns.
    pub unsafe fn execute(self, device: &IDirect3DDevice9, page: &IDirect3DTexture9, staging: &IDirect3DTexture9) -> Result<()> {
        let result = self.pixels().put(device, page, staging);
        if result.is_err() {
            self.failed();
        } else {
            self.succeeded();
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_nonempty_a8r8g8b8_images_reach_the_staging_texture() {
        assert!(Pixels::new(0, 0, 0, 1, Vec::new()).is_err());
        assert!(Pixels::new(0, 0, 2, 3, vec![0; 23]).is_err());
        assert!(Pixels::new(0, 0, 2, 3, vec![0; 32]).is_err());
        assert!(Pixels::new(0, 0, 2, 3, vec![0; 24]).is_ok());
    }

    #[test]
    fn outstanding_writes_keep_their_own_pixels_and_retry_only_on_their_page() {
        let _exclusive = UPLOAD_TEST.lock().unwrap();
        let page = Failures::default();
        let next = Failures::default();
        let glyph = |x, byte| Pixels::new(x, 5, 2, 1, vec![byte; 8]).unwrap();
        let a = page.reserve(glyph(1, 77)).unwrap();
        let b = page.reserve(glyph(4, 88)).unwrap();
        let charged = RESERVED.load(Ordering::Relaxed);
        assert!(charged > 0);
        std::thread::spawn(move || {
            assert_eq!(a.pixels().data, [77; 8]);
            assert_eq!(b.pixels().data, [88; 8]);
            a.failed();
            b.failed();
        })
        .join()
        .unwrap();
        assert!(retries_due());
        assert!(!retries_due());
        assert!(next.is_empty());
        assert!(!page.is_empty());
        let mut round = page.take();
        let first = round.next().unwrap();
        assert_eq!(first.pixels().x, 1);
        first.failed();
        let second = round.next().unwrap();
        assert_eq!(second.pixels().x, 4);
        assert!(round.next().is_none());
        assert!(retries_due());
        assert_eq!(RESERVED.load(Ordering::Relaxed), charged);
        drop(second);
        drop(round);
        drop(page);
        assert_eq!(RESERVED.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn only_success_on_the_original_page_releases_a_caption_slot() {
        let _exclusive = UPLOAD_TEST.lock().unwrap();
        let failures = Failures::default();
        let page = Arc::new(Captions::default());
        let reserve = |page, x| failures.reserve(Pixels::new(x, 5, 1, 1, vec![0; 4]).unwrap()).unwrap().for_caption(page);
        let glyph = super::super::glyphs::Glyph { x: 1, y: 5, width: 1, height: 1, ..Default::default() };
        let first = reserve(&page, 1).unwrap();
        assert!(page.pending().unwrap()(&glyph));
        {
            let _busy = page.pending.lock().unwrap();
            assert!(page.pending().is_none());
            assert!(reserve(&page, 2).is_err());
        }
        first.failed();
        assert!(retries_due());
        let retry = failures.take().next().unwrap();
        assert!(page.pending().unwrap()(&glyph));
        let replacement = Arc::new(Captions::default());
        let next = reserve(&replacement, 1).unwrap();
        retry.succeeded();
        assert!(!page.pending().unwrap()(&glyph));
        assert!(replacement.pending().unwrap()(&glyph));
        let mut queued = vec![next];
        for x in 2..=256 {
            queued.push(reserve(&replacement, x).unwrap());
        }
        let charged = RESERVED.load(Ordering::Relaxed);
        assert!(reserve(&replacement, 1).is_err());
        assert_eq!(RESERVED.load(Ordering::Relaxed), charged);
        queued.pop().unwrap().failed();
        let last = super::super::glyphs::Glyph { x: 256, ..glyph };
        for upload in queued {
            upload.succeeded();
        }
        assert!(!replacement.pending().unwrap()(&glyph));
        assert!(replacement.pending().unwrap()(&last));
        assert!(retries_due());
        failures.take().next().unwrap().succeeded();
        assert!(!replacement.active.load(Ordering::Acquire));
        assert_eq!(replacement.pending.lock().unwrap().capacity(), 0);
        assert_eq!(RESERVED.load(Ordering::Relaxed), 0);
    }
}
