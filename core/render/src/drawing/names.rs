//! Capture the two completed label banks. The game still lays out the
//! strings, culls each box, computes the camera fade and draws the glyphs.
//! Only the renderer holds native index, vertex and render-state handles.
use super::{glyphs, prepare::MAP_NAMES_LEVEL};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

pub(super) const LOCAL: usize = 0x4e8;
pub(super) const COUNTRY: usize = 0x590;
const BUFFERS: usize = 0x70;
const LABELS: usize = 0x78;
pub(super) const STATE: usize = 0x80;
pub(super) const BLEND: usize = 0x88;
const JOB: usize = 0x90;
const ATLAS: usize = 0x970;
const RECORD: usize = 0x28;
pub(super) const GROUP: usize = 0x20;
const ENSURE: GameFunction<1> = GameFunction::at(0xfd7f00);
const RELEASE_LAYER: GameFunction<1> = GameFunction::at(0xfd80f0);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(RELEASE_LAYER, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57", "release map label layer draw resources"),
        Point::replace_hook(ENSURE, "48 89 5c 24 08", "prepare map label indices and render states on the main thread", &ENSURE_RESOURCES),
        Point::replace_hook(0xfd58b0, "40 55 56 57 41 54 41 55", "retire the previous name draw lists before layout", &REBUILD),
        Point::mid_hook(0x10a5ac2, "8b 93 38 06 00 00", "select the name level used by the camera fade", &LEVEL).uses(&[MAP_NAMES_LEVEL]),
        Point::keep(0x10a5ac8, "85 d2 75 31", "test the name level"),
        Point::mid_hook(0x10a5c6c, "48 8d 8b e8 04 00 00", "select province and sea labels", &LOCAL_NAMES).uses(&[LOCAL]),
        Point::keep(0x10a5c73, "f3 0f 10 83 fc 00 00 00", "province and sea label fade"),
        Point::mid_hook(0x10a5cdf, "48 8d 8b 90 05 00 00", "select country labels", &COUNTRY_NAMES).uses(&[COUNTRY]),
        Point::keep(0x10a5ce6, "f3 0f 10 83 fc 00 00 00", "country label fade"),
        Point::keep(0xfd78bf, "48 8b 81 90 00 00 00 48 85 c0 74 52 48 8b 40 10 48 85 c0 74 49", "check for a pending name layout job").uses(&[JOB]),
        Point::keep(0xfd790a, "49 89 44 24 70 4b 8d 04 c4 49 89 44 24 78", "select the completed buffer and record vectors").uses(&[BUFFERS, LABELS]),
        Point::keep(0xfd791d, "49 8b 44 24 78 48 8b 08 48 8b 40 08 48 3b c1", "test the active label record span").uses(&[LABELS]),
        Point::keep(0xfd799f, "49 8b 94 24 88 00 00 00 49 8b cf ff 15 a0 99 ff 00 49 8b 94 24 80 00 00 00", "native label render states").uses(&[BLEND, STATE]),
        Point::keep(0xfd7b9a, "49 8b 14 24 49 8b cf ff 15 39 96 ff 00", "bind the label index buffer"),
        Point::keep(0xfd7d72, "48 8b 3c 2e 48 3b fb 74 60", "compare the current and previous label font"),
        Point::mid_hook(0xfd7d7b, "8b 97 70 09 00 00", "resolve the captured label atlas", &FONT).uses(&[ATLAS]),
        Point::keep(0xfd7d81, "48 8b 4c 24 58 e8 85 c1 6e 00", "resolve the label texture by index"),
        Point::keep(0xfd7ddb, "0f bf 44 2e 22 4c 8d 44 24 60 0f bf 54 2e 20 33 ff 69 d8 b4 00 00 00 45 33 c9 49 8b 44 24 70 48 c1 e2 05 48 89 7c 24 28 48 89 7c 24 20 48 8b 08 48 8b 04 0a", "label slot and vertex buffer group").uses(&[BUFFERS, GROUP]),
        Point::keep(0xfd7e20, "0f bf 44 2e 26 44 8b cb 49 8b cf 8d 14 40 03 d2 44 8d 04 85 00 00 00 00", "glyph count and quad size"),
        Point::keep(0xfd7e43, "48 83 c6 28 49 83 ee 01", "advance one label").uses(&[RECORD]),
    ]
}

// Both layout entry points ensure the layer before allocating any pages.
// The layout itself needs only the CPU vectors. Defer even the lazy first
// creation of indices and render states until the main thread submits.
replace_hook! {
    ENSURE_RESOURCES(ctx) => {
        if super::producing_layers() {
            glyphs::defer_layer(ctx.rcx);
            Replace::Return
        } else {
            Replace::Original
        }
    }
}

pub(super) fn ensure_owned_layer(m: &Memory) -> Result<[usize; 3]> {
    let mut raw = [0usize; 19];
    let result = ENSURE.call(m, [raw.as_mut_ptr() as usize]);
    let handles = [raw[0], raw[16], raw[17]];
    if result.is_err() || handles.contains(&0) {
        release_owned_layer(m, handles);
        result?;
        return Err("missing map label draw resources".into());
    }
    Ok(handles)
}

pub(super) fn release_owned_layer(m: &Memory, [indices, state, blend]: [usize; 3]) {
    if indices != 0 || state != 0 || blend != 0 {
        let mut raw = [0usize; 19];
        raw[0] = indices;
        raw[16] = state;
        raw[17] = blend;
        let _ = RELEASE_LAYER.call(m, [raw.as_mut_ptr() as usize]);
    }
}

pub(super) fn release_native_layer(m: &Memory, layer: usize) {
    let _ = RELEASE_LAYER.call(m, [layer]);
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
struct Label {
    // Upper half distinguishes two fonts sharing the same atlas. Lower
    // half is the texture index consumed by the native texture manager.
    font: usize,
    bounds: [u32; 6],
    group: u16,
    slot: u16,
    province: u16,
    glyphs: u16,
}

#[repr(C)]
#[derive(Default)]
struct Buffer {
    handle: usize,
    reserved: [usize; 3],
}

#[derive(Default)]
struct Batch {
    local: Vec<Label>,
    country: Vec<Label>,
}

#[derive(Default)]
pub(super) struct Snapshot {
    batch: Arc<Batch>,
    level: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Span {
    start: usize,
    count: usize,
}

impl Span {
    fn read(m: &Memory, header: usize, stride: usize, limit: usize) -> Result<Self> {
        let start = m.ptr(header)?;
        let count = containers::span(start, m.ptr(header + 8)?, stride, limit)?;
        Ok(Self { start, count })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bank {
    records: Span,
    buffers: Span,
    pages: usize,
    staged: bool,
    indices: usize,
    state: usize,
    blend: usize,
}

impl Bank {
    fn read(m: &Memory, layer: usize) -> Result<Self> {
        if m.ptr(layer + JOB)? != 0 {
            // Native drawing polls and swaps the finished bank. Never take
            // a snapshot across that swap or block waiting for a worker.
            return Err("name bank swap still pending".into());
        }
        let pages = m.ptr(layer + BUFFERS)?;
        let records = Span::read(m, m.ptr(layer + LABELS)?, RECORD, containers::MOST)?;
        let buffers = Span::read(m, pages, GROUP, i16::MAX as usize + 1)?;
        let staged = super::producing_layers();
        let [indices, state, blend] = if staged {
            glyphs::take_initial(m, layer)?;
            glyphs::note_layer_pages(layer, pages, buffers.count);
            [0; 3]
        } else {
            [m.ptr(layer)?, m.ptr(layer + STATE)?, m.ptr(layer + BLEND)?]
        };
        Ok(Self { records, buffers, pages, staged, indices, state, blend })
    }

    fn copy(self, m: &Memory) -> Result<Vec<Label>> {
        let mut records = vec![Label::default(); self.records.count];
        if !records.is_empty() {
            // Label has no padding and every bit pattern is valid. Copy the
            // entire ordered bank in one checked read, including float bits.
            let bytes = unsafe { std::slice::from_raw_parts_mut(records.as_mut_ptr().cast(), records.len() * RECORD) };
            m.read_into(self.records.start, bytes)?;
        }
        let mut fonts = std::collections::HashMap::new();
        for label in &mut records {
            if label.group as usize >= self.buffers.count || label.slot >= 100 || label.glyphs > 45 || label.font == 0 {
                return Err("invalid map label batch".into());
            }
            let next = fonts.len() + 1;
            let key = match fonts.entry(label.font) {
                std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                std::collections::hash_map::Entry::Vacant(e) => *e.insert((next << 32) | m.u32(label.font + ATLAS)? as usize),
            };
            label.font = key;
        }
        Ok(records)
    }
}

#[repr(C)]
struct Vector {
    begin: usize,
    end: usize,
    capacity: usize,
}

impl Vector {
    fn new<T>(items: &[T]) -> Self {
        let begin = items.as_ptr() as usize;
        let end = begin + std::mem::size_of_val(items);
        Self { begin, end, capacity: end }
    }
}

// Only fields read by 0xfd7880 are populated. The native routine never
// changes a bank without a pending job. Vector headers live in a Box so
// moving the binding cannot invalidate either address.
#[repr(C)]
struct Layer {
    indices: usize,
    reserved: [usize; 13],
    buffers: usize,
    records: usize,
    state: usize,
    blend: usize,
    job: usize,
}

const _: () = {
    assert!(size_of::<Label>() == RECORD);
    assert!(std::mem::offset_of!(Label, group) == 0x20);
    assert!(std::mem::offset_of!(Label, slot) == 0x22);
    assert!(std::mem::offset_of!(Label, glyphs) == 0x26);
    assert!(size_of::<Buffer>() == GROUP);
    assert!(std::mem::offset_of!(Layer, buffers) == BUFFERS);
    assert!(std::mem::offset_of!(Layer, records) == LABELS);
    assert!(std::mem::offset_of!(Layer, state) == STATE);
    assert!(std::mem::offset_of!(Layer, blend) == BLEND);
    assert!(std::mem::offset_of!(Layer, job) == JOB);
};

struct Binding {
    layer: Layer,
    _headers: Box<[Vector; 2]>,
    _buffers: Vec<Buffer>,
}

impl Binding {
    fn new([indices, state, blend]: [usize; 3], handles: &[usize], labels: &[Label]) -> Result<Self> {
        let mut buffers = Vec::with_capacity(handles.len());
        for &handle in handles {
            if handle == 0 {
                return Err("map label page not submitted".into());
            }
            buffers.push(Buffer { handle, ..Default::default() });
        }
        let headers = Box::new([Vector::new(&buffers), Vector::new(labels)]);
        let layer = Layer {
            indices,
            reserved: [0; 13],
            buffers: std::ptr::from_ref(&headers[0]) as usize,
            records: std::ptr::from_ref(&headers[1]) as usize,
            state,
            blend,
            job: 0,
        };
        Ok(Self { layer, _headers: headers, _buffers: buffers })
    }
}

struct Resident {
    map: usize,
    banks: [Bank; 2],
    batch: Arc<Batch>,
    bindings: OnceLock<Arc<Bindings>>,
}

struct Bindings {
    local: Binding,
    country: Binding,
    _labels: Arc<Batch>,
}

impl Resident {
    fn bind(&self, m: &Memory) -> Result<Arc<Bindings>> {
        if let Some(bound) = self.bindings.get() {
            return Ok(bound.clone());
        }
        let bind = |offset: usize, bank: Bank, labels: &[Label]| {
            let layer = self.map + offset;
            if bank.staged {
                let resources = glyphs::layer_resources(m, layer)?;
                let handles = glyphs::page_handles(m, bank.pages, bank.buffers.count)?;
                Binding::new(resources, &handles, labels)
            } else {
                let resources = [m.ptr(layer)?, m.ptr(layer + STATE)?, m.ptr(layer + BLEND)?];
                let handles = (0..bank.buffers.count).map(|group| m.ptr(bank.buffers.start + group * GROUP)).collect::<Result<Vec<_>>>()?;
                Binding::new(resources, &handles, labels)
            }
        };
        let local = bind(LOCAL, self.banks[0], &self.batch.local)?;
        let country = bind(COUNTRY, self.banks[1], &self.batch.country)?;
        Ok(self.bindings.get_or_init(|| Arc::new(Bindings { local, country, _labels: self.batch.clone() })).clone())
    }
}

static CACHE: Mutex<Option<Arc<Resident>>> = Mutex::new(None);

fn cache() -> MutexGuard<'static, Option<Arc<Resident>>> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn invalidate() {
    *cache() = None;
}

pub(super) fn invalidate_layer(layer: usize) {
    let mut resident = cache();
    if resident.as_ref().is_some_and(|v| layer == v.map + LOCAL || layer == v.map + COUNTRY) {
        *resident = None;
    }
}

pub(super) fn superseded() -> bool {
    cache().is_none()
}

replace_hook! {
    REBUILD(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        let is_local = m
            .ptr(m.at(super::APP))
            .and_then(|app| if app == 0 { Ok(0) } else { m.ptr(app + eu4_harmony_core_native::objects::Application::MAP) })
            .is_ok_and(|map| map != 0 && ctx.rcx == map + LOCAL);
        if is_local {
            super::FORCE_MAP_NAMES_REBUILD.store(false, std::sync::atomic::Ordering::Release);
        }
        invalidate();
        glyphs::before_rebuild(&m);
        Replace::Original
    }
}

pub(super) fn capture(m: &Memory, map: usize) -> Result<Snapshot> {
    let level = m.u32(map + MAP_NAMES_LEVEL)?;
    let banks = [Bank::read(m, map + LOCAL)?, Bank::read(m, map + COUNTRY)?];
    if let Some(view) = cache().as_ref().filter(|view| view.map == map && view.banks == banks) {
        return Ok(Snapshot { batch: view.batch.clone(), level });
    }
    let batch = Arc::new(Batch { local: banks[0].copy(m)?, country: banks[1].copy(m)? });
    #[cfg(feature = "dev")]
    log!("drawing: label banks captured, local {} country {} level {}", batch.local.len(), batch.country.len(), level);
    *cache() = Some(Arc::new(Resident { map, banks, batch: batch.clone(), bindings: OnceLock::new() }));
    Ok(Snapshot { batch, level })
}

struct Active {
    view: Arc<Bindings>,
    level: u32,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

impl Snapshot {
    pub(super) fn is_current(&self) -> bool {
        cache().as_ref().is_some_and(|v| Arc::ptr_eq(&v.batch, &self.batch))
    }
}

pub(super) fn activate(frame: &Snapshot) -> Result<impl Drop> {
    struct Restore(Option<Active>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.replace(self.0.take());
        }
    }
    let view = cache().as_ref().filter(|v| Arc::ptr_eq(&v.batch, &frame.batch)).cloned().ok_or("retired name buffers")?;
    let view = view.bind(&eu4_harmony_core_native::hooked_memory())?;
    let old = ACTIVE.replace(Some(Active { view, level: frame.level }));
    Ok(Restore(old, std::marker::PhantomData))
}

mid_hook! {
    LEVEL(ctx) -> Next = 0x10a5ac8 => {
        ctx.rdx = ACTIVE.with_borrow(|s| s.as_ref().map_or_else(|| unsafe { *((ctx.rbx + MAP_NAMES_LEVEL) as *const u32) }, |a| a.level)) as usize;
        Exit::Next
    }
}

mid_hook! {
    LOCAL_NAMES(ctx) -> Next = 0x10a5c73 => {
        ctx.rcx = ACTIVE.with_borrow(|s| s.as_ref().map_or_else(|| ctx.rbx + LOCAL, |a| std::ptr::from_ref(&a.view.local.layer) as usize));
        Exit::Next
    }
}

mid_hook! {
    COUNTRY_NAMES(ctx) -> Next = 0x10a5ce6 => {
        ctx.rcx = ACTIVE.with_borrow(|s| s.as_ref().map_or_else(|| ctx.rbx + COUNTRY, |a| std::ptr::from_ref(&a.view.country.layer) as usize));
        Exit::Next
    }
}

mid_hook! {
    FONT(ctx) -> Next = 0xfd7d81 => {
        ctx.rdx = if ACTIVE.with_borrow(Option::is_some) {
            ctx.rdi as u32 as usize
        } else {
            unsafe { *((ctx.rdi + ATLAS) as *const u32) as usize }
        };
        Exit::Next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_capture_owns_float_bits_font_identity_and_order() {
        let m = Memory { base: 0 };
        let mut fonts = [[0u32; ATLAS / 4 + 1]; 2];
        for font in &mut fonts {
            font[ATLAS / 4] = 735;
        }
        let first = Label { font: fonts[0].as_ptr() as usize, bounds: [0x8000_0000; 6], slot: 99, glyphs: 45, ..Label::default() };
        let second = Label { font: fonts[1].as_ptr() as usize, ..first };
        let mut source = [first, second, first];
        let group = Buffer { handle: 77, ..Buffer::default() };
        let bank = Bank {
            records: Span { start: source.as_ptr() as usize, count: source.len() },
            buffers: Span { start: std::ptr::from_ref(&group) as usize, count: 1 },
            pages: 0,
            staged: false,
            indices: 100,
            state: 101,
            blend: 102,
        };
        let labels = bank.copy(&m).unwrap();
        source[0].slot = 100;
        std::hint::black_box(&source);
        assert!(bank.copy(&m).is_err());
        assert_eq!(labels[0].slot, 99);
        assert_eq!(labels[0].bounds, first.bounds);
        assert_eq!(labels[0], labels[2]);
        assert_ne!(labels[0].font, labels[1].font);
        assert_eq!(labels[1].font as u32, 735);
        let binding = Binding::new([bank.indices, bank.state, bank.blend], &[group.handle], &labels).unwrap();
        assert_eq!(m.ptr(m.ptr(binding.layer.records).unwrap()).unwrap(), labels[0].font);
        assert_eq!(m.ptr(m.ptr(binding.layer.buffers).unwrap()).unwrap(), 77);
        assert_eq!(binding.layer.job, 0);
    }

    #[test]
    fn owned_resources_use_temporary_layers_and_bind_without_native_slots() {
        use eu4_harmony_core_native::test_image::Image;
        thread_local! {
            static RELEASED: std::cell::Cell<[usize; 19]> = const { std::cell::Cell::new([0; 19]) };
        }
        extern "C" fn ensure(at: usize) -> usize {
            let raw = unsafe { &mut *(at as *mut [usize; 19]) };
            raw[0] = 71;
            raw[16] = 72;
            raw[17] = 73;
            0
        }
        extern "C" fn release(at: usize) -> usize {
            RELEASED.set(unsafe { *(at as *const [usize; 19]) });
            0
        }
        let image = Image::new();
        image.function(ENSURE.rva(), ensure as *const ()).function(RELEASE_LAYER.rva(), release as *const ());
        let m = image.memory();
        let handles = ensure_owned_layer(m).unwrap();
        assert_eq!(handles, [71, 72, 73]);
        let binding = Binding::new(handles, &[81, 82], &[]).unwrap();
        assert_eq!([binding.layer.indices, binding.layer.state, binding.layer.blend], handles);
        let pages = m.ptr(binding.layer.buffers).unwrap();
        assert_eq!(m.ptr(pages), Ok(81));
        assert_eq!(m.ptr(pages + GROUP), Ok(82));
        release_owned_layer(m, handles);
        let mut expected = [0usize; 19];
        expected[0] = 71;
        expected[16] = 72;
        expected[17] = 73;
        assert_eq!(RELEASED.take(), expected);
    }

    #[test]
    fn unfinished_bank_cannot_be_captured() {
        let mut layer = [0usize; JOB / 8 + 1];
        layer[JOB / 8] = 1;
        assert!(Bank::read(&Memory { base: 0 }, layer.as_ptr() as usize).is_err());
    }
}
