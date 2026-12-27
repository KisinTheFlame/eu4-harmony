//! A producer retains the last full CPU image independently of the texture
//! currently being drawn. Frames share only the image. Updating a pair
//! counts as one submission, including retries after a partial device copy.
use super::{colors, weather};
use crate::d3d9::{
    stream,
    uploads::{self, Ticket},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::Application;
use eu4_harmony_core_native::points::Point;
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) const UPDATE_TEXTURE: usize = 0x1fd1378;
pub(super) const TEXEL_BYTES: usize = 4;
pub(super) const GRAPHICS: usize = 8;
pub(super) const RENDERER: usize = 0x88;
const TRANSFER_RESULT: usize = 0x16d7f06;
const RELEASE_SURFACE: usize = 0x16d7f0e;
const SURFACE: usize = 0x98;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x16d7e90, "48 85 c0 74 7f 48 8b 08 48 85 c9 74 77", "ignore a missing texture wrapper or device texture"),
        Point::keep(0x16d7e7f, "48 8b 84 24 98 00 00 00 41 8b f9 41 8b d8 48 8b f2", "texture update source pixels preserved in rsi").uses(&[SURFACE]),
        Point::keep(0x16d7efc, "89 7c 24 5c ff 15 d2 f1 48 00", "copy source pixels to the texture surface"),
        // A jump out of the function at D3DX's return PC looks like an
        // epilog to RtlVirtualUnwind. It takes the pitch for the caller's
        // address instead of unwinding 0x68 bytes.
        Point::mid_hook_after_call(TRANSFER_RESULT, "48 8b 8c 24 98 00 00 00", "texture copy result before releasing the surface", &COPIED).uses(&[SURFACE]),
        Point::keep(RELEASE_SURFACE, "48 8b 01 ff 50 10", "release the updated surface"),
        Point::replace_hook(0x13042a0, "48 89 5c 24 08 57 48 83 ec 20", "release the map textures", &RELEASE),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Extent {
    pub width: u32,
    pub height: u32,
}

impl Extent {
    // The native allocation size is a signed 32-bit byte count.
    pub(super) fn byte_len(self) -> Result<usize> {
        self.width
            .checked_mul(self.height)
            .and_then(|n| n.checked_mul(TEXEL_BYTES as u32))
            .filter(|&n| n != 0 && n <= i32::MAX as u32)
            .map(|n| n as usize)
            .ok_or_else(|| format!("invalid texture size {}x{}", self.width, self.height))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Texture(usize);

impl Texture {
    pub(super) fn resolve(m: &Memory, slot: usize, renderer: Renderer, size: Extent, pixels: &[u8]) -> Result<Self> {
        if m.ptr(slot)? == 0 {
            weather::create(m, slot, renderer, size, pixels)?;
        }
        Self::read(m, slot)
    }

    pub(super) fn device(self, m: &Memory) -> Result<usize> {
        m.ptr(self.0)
    }

    pub(super) fn read(m: &Memory, slot: usize) -> Result<Self> {
        let handle = m.ptr(slot)?;
        if handle == 0 || m.ptr(handle)? == 0 {
            return Err("missing device texture".into());
        }
        Ok(Self(handle))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Renderer(pub usize);

// The back end returns void even when it skipped a missing texture or
// D3DX failed. Match the source of our own synchronous call only. Other
// texture users, including nested uploads, keep native behavior.
#[derive(Clone, Copy)]
struct Transfer {
    source: usize,
    result: Option<i32>,
}

impl Transfer {
    fn observe(&mut self, source: usize, result: i32) {
        if self.source == source {
            self.result = Some(result);
        }
    }

    fn check(self) -> Result<()> {
        match self.result {
            Some(code) if code >= 0 => Ok(()),
            Some(code) => Err(format!("surface copy failed ({code:#x})")),
            None => Err("surface copy skipped".into()),
        }
    }
}

thread_local! {
    static COPYING: Cell<Option<Transfer>> = const { Cell::new(None) };
}

mid_hook! {
    COPIED(ctx) -> Release = RELEASE_SURFACE => {
        if let Some(mut transfer) = COPYING.get() {
            transfer.observe(ctx.rsi, ctx.rax as i32);
            COPYING.set(Some(transfer));
        }
        ctx.rcx = unsafe { *(ctx.stack_addr(SURFACE as isize) as *const usize) };
        Exit::Release
    }
}

impl Renderer {
    pub(super) fn upload(self, m: &Memory, texture: Texture, size: Extent, pixels: &[u8]) -> Result<Ticket> {
        if stream::active() {
            return uploads::queue_texture(m, texture.device(m)?, size.width, size.height, pixels);
        }
        if size.byte_len()? != pixels.len() {
            return Err("inconsistent map texture size".into());
        }
        let update = m.ptr(m.at(UPDATE_TEXTURE))?;
        let source = pixels.as_ptr() as usize;
        let previous = COPYING.replace(Some(Transfer { source, result: None }));
        let called = m.call(update, &[self.0, source, size.width as usize, size.height as usize, TEXEL_BYTES, texture.0]);
        let transfer = COPYING.replace(previous);
        called?;
        transfer.ok_or("missing map texture transfer")?.check()?;
        Ok(Ticket::default())
    }
}

pub(super) trait Image: Sized + Eq {
    type Handles: Copy + Eq;
    const NAME: &'static str;
    fn handles(m: &Memory, layers: usize) -> Result<Self::Handles>;
    fn resolve(&self, m: &Memory, layers: usize, renderer: Renderer) -> Result<Self::Handles>;
    fn read(m: &Memory, layers: usize) -> Result<Self>;
    fn upload(&self, handles: Self::Handles, upload: impl FnMut(Texture, Extent, &[u8]) -> Result<()>) -> Result<()>;
}

struct Resident<I: Image> {
    image: Arc<I>,
    handles: I::Handles,
    pending: Option<Renderer>,
    queued: Vec<Ticket>,
}

impl<I: Image> Resident<I> {
    // A pending pair is ordered before subsequent draws. Keep the image
    // for recovery, but do not schedule it twice while the copy is pending.
    fn ready(&self) -> bool {
        self.pending.is_some() && self.queued.is_empty()
    }

    fn poll(&mut self) {
        if self.queued.is_empty() {
            return;
        }
        if self.queued.iter().any(|ticket| ticket.result() == Some(false)) {
            self.queued.clear();
        } else if self.queued.iter().all(|ticket| ticket.result() == Some(true)) {
            self.pending = None;
            self.queued.clear();
        }
    }
}

pub(super) struct Slot<I: Image> {
    produced: Mutex<Option<Arc<I>>>,
    resident: Mutex<Option<Resident<I>>>,
}

impl<I: Image> Slot<I> {
    pub(super) const fn new() -> Self {
        Self { produced: Mutex::new(None), resident: Mutex::new(None) }
    }

    fn lock(&self) -> MutexGuard<'_, Option<Resident<I>>> {
        let mut slot = self.resident.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(resident) = slot.as_mut() {
            resident.poll();
        }
        slot
    }

    pub(super) fn reset(&self) {
        self.invalidate_pixels();
        *self.lock() = None;
    }

    // Native fills overwrite persistent CPU arrays. Multiple fills before a
    // publication need only one copy, and dropping a build cannot lose it.
    pub(super) fn invalidate_pixels(&self) {
        *self.produced.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn pixels(&self, read: impl FnOnce() -> Result<I>) -> Result<Arc<I>> {
        let mut produced = self.produced.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(image) = produced.as_ref() {
            return Ok(image.clone());
        }
        let image = Arc::new(read()?);
        *produced = Some(image.clone());
        Ok(image)
    }

    fn pending(&self) -> bool {
        self.lock().as_ref().is_some_and(Resident::ready)
    }

    pub(super) fn stage(&self, image: I, handles: I::Handles, renderer: Renderer) {
        self.invalidate_pixels();
        *self.lock() = Some(Resident { image: Arc::new(image), handles, pending: Some(renderer), queued: Vec::new() });
    }

    fn adopt(&self, image: &Arc<I>, handles: I::Handles, renderer: Renderer) {
        let mut current = self.lock();
        if current.as_ref().is_some_and(|p| p.handles == handles && Arc::ptr_eq(&p.image, image)) {
            return;
        }
        *current = Some(Resident { image: image.clone(), handles, pending: Some(renderer), queued: Vec::new() });
    }

    fn capture(&self, m: &Memory, layers: usize) -> Result<Arc<I>> {
        let handles = I::handles(m, layers).inspect_err(|_| self.reset())?;
        let mut current = self.lock();
        if let Some(p) = current.as_mut().filter(|p| p.handles == handles) {
            #[cfg(feature = "dev")]
            if p.ready() {
                let reference = I::read(m, layers)?;
                if *p.image != reference {
                    // Inline recovery must use the last completed native fill.
                    p.image = Arc::new(reference);
                    return Err(format!("{} snapshot differs from the completed native fill", I::NAME));
                }
                log!("drawing: {} match the native fill", I::NAME);
            }
            return Ok(p.image.clone());
        }
        // First publication after creation or a synchronous fill. Never
        // retain an old target if reading the new source fails.
        *current = None;
        let image = Arc::new(I::read(m, layers)?);
        *current = Some(Resident { image: image.clone(), handles, pending: None, queued: Vec::new() });
        Ok(image)
    }

    // No slot lock across graphics calls. Verify identity again afterwards
    // so a reentrant release cannot retire a later transfer.
    fn submit(&self, m: &Memory, image: &Arc<I>) -> Result<()> {
        self.submit_with(image, |renderer, texture, size, pixels| renderer.upload(m, texture, size, pixels))
    }

    fn submit_with(&self, image: &Arc<I>, mut upload: impl FnMut(Renderer, Texture, Extent, &[u8]) -> Result<Ticket>) -> Result<()> {
        let matches = |p: &&mut Resident<I>| Arc::ptr_eq(&p.image, image);
        let stale = || format!("{} superseded", I::NAME);
        let (renderer, handles) = {
            let mut current = self.lock();
            let p = current.as_mut().filter(matches).ok_or_else(stale)?;
            let Some(renderer) = p.pending.filter(|_| p.ready()) else { return Ok(()) };
            (renderer, p.handles)
        };
        let mut queued = Vec::new();
        image.upload(handles, |texture, size, pixels| {
            queued.push(upload(renderer, texture, size, pixels).map_err(|e| format!("{}: {e}", I::NAME))?);
            // A device release during the first call retires the second
            // destination too. Do not enter the driver with that handle.
            self.lock().as_mut().filter(matches).ok_or_else(stale)?;
            Ok(())
        })?;
        self.lock().as_mut().filter(matches).ok_or_else(stale)?.queued = queued;
        Ok(())
    }

    // A transition can drain deferred work without releasing the device.
    // Failed transfers survive that pause until retried or really retired.
    fn retire_uploaded(&self) {
        self.invalidate_pixels();
        self.lock().take_if(|p| p.pending.is_none());
    }

    pub(super) fn flush_inline(&self, m: &Memory) {
        let image = self.lock().as_ref().filter(|p| p.ready()).map(|p| p.image.clone());
        if let Some(image) = image {
            if let Err(e) = self.submit(m, &image) {
                log_once!("drawing: inline map texture upload failed: {e}");
            }
        }
    }
}

pub(super) static COLORS: Slot<colors::Image> = Slot::new();
pub(super) static WEATHER: Slot<weather::Image> = Slot::new();

#[derive(Default)]
pub(super) struct Images {
    colors: Arc<colors::Image>,
    weather: Arc<weather::Image>,
    produced: bool,
}

impl Images {
    pub(super) fn capture(m: &Memory, layers: usize) -> Result<Self> {
        if super::producing_layers() {
            return Ok(Self {
                colors: COLORS.pixels(|| colors::Image::read(m, layers))?,
                weather: WEATHER.pixels(|| weather::Image::read(m, layers))?,
                produced: true,
            });
        }
        Ok(Self { colors: COLORS.capture(m, layers)?, weather: WEATHER.capture(m, layers)?, produced: false })
    }

    pub(super) fn submit(&self, m: &Memory) -> Result<()> {
        if self.produced {
            if !super::on_main() {
                return Err("map textures require the main thread".into());
            }
            let map = m.ptr(m.ptr(m.at(super::APP))? + Application::MAP)?;
            let layers = m.ptr(map + super::PDX_MAP)?;
            let renderer = Renderer(m.ptr(m.ptr(layers + GRAPHICS)? + RENDERER)?);
            if renderer.0 == 0 {
                return Err("missing map renderer".into());
            }
            let colors = self.colors.resolve(m, layers, renderer)?;
            let weather = self.weather.resolve(m, layers, renderer)?;
            COLORS.adopt(&self.colors, colors, renderer);
            WEATHER.adopt(&self.weather, weather, renderer);
        }
        COLORS.submit(m, &self.colors)?;
        WEATHER.submit(m, &self.weather)
    }
}

pub(super) fn superseded() -> bool {
    COLORS.lock().is_none() || WEATHER.lock().is_none()
}

pub(super) fn pending() -> bool {
    COLORS.pending() || WEATHER.pending()
}

pub(super) fn flush_inline(m: &Memory) {
    COLORS.flush_inline(m);
    WEATHER.flush_inline(m);
}

pub(super) fn drain(m: &Memory) {
    flush_inline(m);
    COLORS.retire_uploaded();
    WEATHER.retire_uploaded();
}

pub(super) fn reset() {
    COLORS.reset();
    WEATHER.reset();
}

replace_hook! {
    RELEASE(_ctx) => {
        reset();
        Replace::Original
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn producing_the_next_weather_pair_cannot_retire_the_pair_being_submitted() {
        let slot = Slot::<weather::Image>::new();
        let produce = || slot.pixels(|| Ok(weather::Image::default())).unwrap();
        let first = produce();
        assert!(slot.lock().is_none());
        let handles = weather::Handles { fog: Texture(1), mud: Texture(2) };
        let renderer = Renderer(4);
        slot.adopt(&first, handles, renderer);
        let mut copies = Vec::new();
        slot.submit_with(&first, |_, target, _, _| {
            copies.push(target);
            if target == handles.fog {
                slot.invalidate_pixels();
                drop(produce());
            }
            Ok(Ticket::default())
        })
        .unwrap();
        assert_eq!(copies, [handles.fog, handles.mud]);
        let next = slot.pixels(|| panic!("copied the dropped build's pixels again")).unwrap();
        assert!(!Arc::ptr_eq(&first, &next));
        slot.adopt(&first, handles, renderer);
        assert!(!slot.pending());
        slot.adopt(&next, handles, renderer);
        assert!(slot.pending());
        slot.submit_with(&next, |_, _, _, _| Ok(Ticket::default())).unwrap();
        assert!(!slot.pending());
        slot.adopt(&next, weather::Handles { fog: Texture(3), ..handles }, renderer);
        assert!(slot.pending());
    }

    #[test]
    fn unwinding_the_surface_copy_reaches_the_minimap_caller() {
        use eu4_harmony_core_base::stack::Context;
        use eu4_harmony_core_native::points::{hex, Action, Place};
        use windows_sys::Win32::System::Diagnostics::Debug::{RtlVirtualUnwind, IMAGE_RUNTIME_FUNCTION_ENTRY, UNW_FLAG_NHANDLER};

        // Use the back end's x64 unwind codes (save rsi/rbx, allocate
        // 0x60, push rdi) and model MinHook's rel32 jump outside the function.
        // No game or executable memory is needed.
        let mut image = [0u8; 0x100];
        image[0xc0..0xd0].copy_from_slice(&hex("01 0f 06 00 0f 64 0f 00 0f 34 0e 00 0f b2 0b 70").unwrap());
        let mut function = IMAGE_RUNTIME_FUNCTION_ENTRY { BeginAddress: 0, EndAddress: 0xb4, ..Default::default() };
        function.Anonymous.UnwindInfoAddress = 0xc0;
        let point = points().into_iter().find(|p| matches!(p.place, Place::Rva(TRANSFER_RESULT))).unwrap();
        assert!(matches!(point.action, Action::Jump { after_call: true, .. }));
        assert_eq!(hex(&point.bytes).unwrap(), hex("48 8b 8c 24 98 00 00 00").unwrap());
        let offset = TRANSFER_RESULT - 0x16d7e70;
        image[offset..offset + 6].copy_from_slice(&[0x90, 0xe9, 0, 0x10, 0, 0]);
        let mut stack = [0u64; 16];
        stack[0] = 268 * 4; // Pitch in the argument home area, never a return address.
        stack[0x68 / 8] = 0x10b7e76;
        let base = image.as_ptr() as u64;
        let mut context = Context::zeroed();
        context.0.Rip = base + (TRANSFER_RESULT - 0x16d7e70) as u64;
        context.0.Rsp = stack.as_ptr() as u64;
        let mut data = std::ptr::null_mut();
        let mut frame = 0;
        unsafe { RtlVirtualUnwind(UNW_FLAG_NHANDLER, base, context.0.Rip, &function, &mut context.0, &mut data, &mut frame, std::ptr::null_mut()) };
        assert_eq!(context.0.Rip, 0x10b7e76);
        assert_eq!(context.0.Rsp, stack.as_ptr() as u64 + 0x70);
    }

    #[test]
    fn only_a_successful_copy_of_the_requested_surface_counts() {
        let mut transfer = Transfer { source: 1, result: None };
        transfer.observe(2, 0);
        assert!(transfer.check().is_err());
        transfer.observe(1, -1);
        assert!(transfer.check().is_err());
        transfer.observe(1, 0);
        transfer.observe(2, -1);
        transfer.check().unwrap();
    }

    #[test]
    fn retry_skipped_frames_repeated_draws_and_retirement_preserve_image_identity() {
        let slot = Slot::<colors::Image>::new();
        let stage = || {
            slot.stage(colors::Image::default(), Texture(5), Renderer(3));
            slot.lock().as_ref().unwrap().image.clone()
        };
        let old = stage();
        let new = stage();
        assert!(slot.submit_with(&old, |_, _, _, _| panic!("consumed a later transfer")).is_err());
        assert!(slot.submit_with(&new, |_, _, _, _| Err("device unavailable".into())).is_err());
        assert!(slot.pending());
        slot.submit_with(&new, |r, t, _, _| {
            assert_eq!(r.0, 3);
            assert_eq!(t, Texture(5));
            Ok(Ticket::default())
        })
        .unwrap();
        assert!(!slot.pending());
        slot.submit_with(&new, |_, _, _, _| panic!("duplicate GUI transfer")).unwrap();
        let old = stage();
        assert!(slot
            .submit_with(&old, |_, _, _, _| {
                stage();
                Ok(Ticket::default())
            })
            .is_err());
        assert!(slot.pending());
        slot.reset();
        assert!(!slot.pending());
        assert!(slot.submit_with(&new, |_, _, _, _| panic!("submitted to a retired texture")).is_err());
    }

    #[test]
    fn keep_both_weather_images_until_the_device_confirms_both_copies() {
        let slot = Slot::<weather::Image>::new();
        let handles = weather::Handles { fog: Texture(1), mud: Texture(2) };
        slot.stage(weather::Image::default(), handles, Renderer(3));
        let image = slot.lock().as_ref().unwrap().image.clone();
        let mut reports = Vec::new();
        slot.submit_with(&image, |_, _, _, _| {
            let (ticket, report) = Ticket::deferred();
            reports.push(report);
            Ok(ticket)
        })
        .unwrap();
        slot.retire_uploaded();
        slot.submit_with(&image, |_, _, _, _| panic!("duplicated in-flight transfer")).unwrap();
        assert!(!slot.pending());
        for (report, success) in reports.into_iter().zip([true, false]) {
            report(success);
        }
        assert!(slot.pending());
        let mut retried = Vec::new();
        slot.submit_with(&image, |_, texture, _, _| {
            retried.push(texture);
            Ok(Ticket::default())
        })
        .unwrap();
        assert_eq!(retried, [handles.fog, handles.mud]);
        slot.retire_uploaded();
        assert!(slot.lock().is_none());
    }

    #[test]
    fn a_failed_second_copy_retries_the_pair_and_release_stops_it_between_copies() {
        let slot = Slot::<weather::Image>::new();
        let handles = weather::Handles { fog: Texture(1), mud: Texture(2) };
        let stage = || {
            slot.stage(weather::Image::default(), handles, Renderer(3));
            slot.lock().as_ref().unwrap().image.clone()
        };
        let image = stage();
        let mut calls = Vec::new();
        assert!(slot
            .submit_with(&image, |_, target, _, _| {
                calls.push(target);
                if target == handles.mud {
                    return Err("device lost".into());
                }
                Ok(Ticket::default())
            })
            .is_err());
        slot.retire_uploaded();
        assert!(slot.pending());
        slot.submit_with(&image, |_, target, _, _| {
            calls.push(target);
            Ok(Ticket::default())
        })
        .unwrap();
        assert_eq!(calls, [handles.fog, handles.mud, handles.fog, handles.mud]);
        slot.retire_uploaded();
        assert!(slot.lock().is_none());
        let next = stage();
        assert!(slot
            .submit_with(&next, |_, target, _, _| {
                assert_eq!(target, handles.fog);
                slot.reset();
                Ok(Ticket::default())
            })
            .is_err());
        assert!(!slot.pending());
    }

    #[test]
    fn texture_wrapper_must_have_a_live_device_texture() {
        let m = Memory { base: 0 };
        let missing = 0usize;
        let empty = &missing as *const _ as usize;
        let live = &empty as *const _ as usize;
        assert!(Texture::read(&m, empty).is_err());
        assert!(Texture::read(&m, live).is_err());
        assert_eq!(Texture::read(&m, &live as *const _ as usize).unwrap(), Texture(live));
    }
}
