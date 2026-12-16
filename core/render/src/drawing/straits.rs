//! The +0x33d pass has already updated all four vertices per crossing when
//! it reaches TRANSFER. Keep the native blockade query and color calculation
//! there. Only the renderer retains a device allocation.
use super::{map::SHOW_BORDERS, prepare, vertices, SETTINGS};
use crate::d3d9::uploads::Ticket;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};

const MESH: usize = 0x13c8;
const VECTOR: usize = 0x13d0;
const BUFFER: usize = 0x10;
const STRIDE: usize = 0x1c;
const NATIVE_TRANSFER: usize = 0x13bd6df;
const RETURN: usize = 0x13bd6fb;
pub(super) const RELEASE_MESH: usize = 0x12e4df0;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::mid_hook_after_call(0x12db3bd, "48 8b 05 24 0a 15 01", "select strait visibility for the current frame", &VISIBILITY).uses(&[SETTINGS]),
        Point::keep(0x12db3c4, "80 b8 3a 01 00 00 00 0f 84 cd 00 00 00", "native strait visibility setting").uses(&[SHOW_BORDERS]),
        Point::keep(0x12db3d1, "48 83 bb c8 13 00 00 00 0f 84 bf 00 00 00", "draw an available strait mesh").uses(&[MESH]),
        Point::keep(0x12db49e, "ff c5 83 fd 03", "next map view after straits"),
        Point::keep(0x12dac0a, "48 8d 93 d0 13 00 00 48 8d 8b c8 13 00 00 e8 83 27 0e 00", "refresh strait mesh and CPU vertices").uses(&[MESH, VECTOR]),
        Point::keep(0x13bd3b7, "4c 8b e2", "strait vector in r12"),
        Point::keep(0x13bd6bb, "49 8b 3c 24 48 8b 88 88 00 00 00 48 8b 36", "completed strait vertices and mesh"),
        Point::mid_hook_after_call(0x13bd6d5, "48 8b 56 10 41 b9 ff ff ff ff", "stage full strait vertex transfer", &TRANSFER).uses(&[BUFFER]),
        Point::keep(
            NATIVE_TRANSFER,
            "4c 8b c7 c7 44 24 28 00 00 00 00 48 8b cb c7 44 24 20 00 00 00 00 ff 15 95 3a c1 00",
            "upload all strait vertices at byte offset zero",
        ),
        Point::keep(RETURN, "48 83 c4 70 41 5d 41 5c 5f 5e 5b 48 ff 25 b3 3b c1 00", "return from strait vertex transfer"),
        Point::keep(0x13be003, "49 8b 5f 08 49 2b 1f 48 c1 fb 02 48 b8 b7 6d db b6 6d db b6 6d 48 0f af d8", "strait vertex count from vector end and begin")
            .uses(&[8]),
        Point::keep(0x13be046, "48 89 47 10 c7 47 08 1c 00 00 00 89 1f", "initial strait vertex buffer and stride").uses(&[BUFFER, STRIDE]),
        Point::replace_hook(RELEASE_MESH, "48 89 5c 24 08 57 48 83 ec 20", "retire a released strait mesh", &RELEASE),
    ]
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Vertices {
    data: Vec<u8>,
    visible: bool,
}

thread_local! {
    static SHOW: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(super) fn activate(vertices: &Vertices) -> impl Drop {
    struct Restore(Option<bool>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SHOW.set(self.0);
        }
    }
    Restore(SHOW.replace(Some(vertices.visible)), std::marker::PhantomData)
}

mid_hook! {
    VISIBILITY(ctx) -> Native = 0x12db3c4, Check = 0x12db3d1, Next = 0x12db49e => {
        match SHOW.get() {
            Some(true) => Exit::Check,
            Some(false) => Exit::Next,
            None => {
                ctx.rax = unsafe { *(eu4_harmony_core_native::hooked_memory().at(SETTINGS) as *const usize) };
                Exit::Native
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target {
    mesh: usize,
    handle: usize,
}

impl Target {
    fn read(m: &Memory, mesh: usize) -> Result<Option<Self>> {
        if mesh == 0 {
            // A map with no crossings has no mesh.
            return Ok(None);
        }
        Ok(Some(Self { mesh, handle: m.ptr(mesh + BUFFER)? }))
    }

    fn copy(self, m: &Memory, vector: usize, source: usize) -> Result<Vertices> {
        let size = vertices::capacity(m, self.handle, STRIDE)?;
        if source == 0 || m.ptr(vector)? != source || size == 0 || !size.is_multiple_of(4 * STRIDE) || source.checked_add(size) != Some(m.ptr(vector + 8)?) {
            return Err("inconsistent strait vertex range".into());
        }
        Ok(Vertices { data: m.bytes(source, size)?, visible: false })
    }
}

struct Resident {
    target: Option<Target>,
    vertices: Arc<Vertices>,
    transfer: Transfer,
}

enum Transfer {
    Ready,
    Uploading,
    Queued(Ticket),
    Complete,
}

#[derive(Default)]
struct Slot(Mutex<Option<Resident>>);

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Option<Resident>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(resident) = slot.as_mut() {
            if let Transfer::Queued(ticket) = &resident.transfer {
                if let Some(success) = ticket.result() {
                    resident.transfer = if success { Transfer::Complete } else { Transfer::Ready };
                }
            }
        }
        slot
    }

    fn stage(&self, m: &Memory, mesh: usize, vector: usize, source: usize) -> Result<()> {
        let target = Target::read(m, mesh)?.ok_or("no strait mesh")?;
        let vertices = Arc::new(target.copy(m, vector, source)?);
        *self.lock() = Some(Resident { target: Some(target), vertices, transfer: Transfer::Ready });
        Ok(())
    }

    fn release(&self, mesh: usize) {
        self.lock().take_if(|r| r.target.is_some_and(|target| target.mesh == mesh));
    }

    fn submit_with(&self, vertices: &Arc<Vertices>, upload: impl FnOnce(Target, &[u8]) -> Result<Ticket>) -> Result<()> {
        let matches = |r: &&mut Resident| Arc::ptr_eq(vertices, &r.vertices);
        let target = {
            let mut slot = self.lock();
            let r = slot.as_mut().filter(matches).ok_or("straits superseded")?;
            match r.transfer {
                Transfer::Complete | Transfer::Queued(_) => return Ok(()),
                Transfer::Uploading => return Err("strait upload already in progress".into()),
                Transfer::Ready => {}
            }
            let target = r.target.ok_or("missing strait destination")?;
            r.transfer = Transfer::Uploading;
            target
        };
        let result = upload(target, &vertices.data);
        let mut slot = self.lock();
        let current = slot.as_mut().filter(matches).ok_or("straits retired during upload")?;
        current.transfer = Transfer::Queued(result.inspect_err(|_| current.transfer = Transfer::Ready)?);
        Ok(())
    }
}

static SLOT: Slot = Slot(Mutex::new(None));

mid_hook! {
    TRANSFER(ctx) -> Native = NATIVE_TRANSFER, Done = RETURN => {
        // The builder leaves the mesh null on a map without crossings.
        if ctx.rsi == 0 {
            *SLOT.lock() = None;
            return Exit::Done;
        }
        if prepare::rebuilding_passes() {
            let m = eu4_harmony_core_native::hooked_memory();
            match SLOT.stage(&m, ctx.rsi, ctx.r12, ctx.rdi) {
                Ok(()) => return Exit::Done,
                Err(e) => log!("drawing: using native strait upload: {e}"),
            }
        }
        *SLOT.lock() = None;
        // Replay the displaced instructions. Both exits retain the original
        // release paired with the context acquisition before this hook.
        ctx.rdx = unsafe { *((ctx.rsi + BUFFER) as *const usize) };
        ctx.r9 = u32::MAX as usize;
        Exit::Native
    }
}

replace_hook! {
    RELEASE(ctx) => {
        SLOT.release(ctx.rcx);
        Replace::Original
    }
}

pub(super) fn capture(m: &Memory, layers: usize, visible: bool) -> Result<Arc<Vertices>> {
    let target = Target::read(m, m.ptr(layers + MESH)?)?;
    let mut slot = SLOT.lock();
    if let Some(r) = slot.as_mut().filter(|r| r.target == target) {
        if matches!(r.transfer, Transfer::Uploading) {
            return Err("straits still uploading".into());
        }
        #[cfg(feature = "dev")]
        if let Some(target) = target.filter(|_| matches!(r.transfer, Transfer::Ready)) {
            let vector = layers + VECTOR;
            let native = target.copy(m, vector, m.ptr(vector)?)?;
            if native.data != r.vertices.data {
                r.vertices = Arc::new(native);
                return Err("strait snapshot differs from the native vertices".into());
            }
            log!("drawing: straits match {} native vertices", r.vertices.data.len() / STRIDE);
        }
        if r.vertices.visible != visible {
            Arc::make_mut(&mut r.vertices).visible = visible;
        }
        return Ok(r.vertices.clone());
    }
    *slot = None;
    let mut data = if let Some(target) = target {
        let vector = layers + VECTOR;
        target.copy(m, vector, m.ptr(vector)?)?
    } else {
        Vertices::default()
    };
    data.visible = visible;
    let vertices = Arc::new(data);
    *slot = Some(Resident { target, vertices: vertices.clone(), transfer: Transfer::Complete });
    Ok(vertices)
}

pub(super) fn submit(m: &Memory, data: &Arc<Vertices>) -> Result<()> {
    SLOT.submit_with(data, |target, bytes| {
        if Target::read(m, target.mesh)? != Some(target) || vertices::capacity(m, target.handle, STRIDE)? != bytes.len() {
            return Err("strait buffer replaced".into());
        }
        let ticket = vertices::update(m, target.handle, 0, STRIDE, bytes, 0)?;
        #[cfg(feature = "dev")]
        log!("drawing: straits submitted, {} vertices", bytes.len() / STRIDE);
        Ok(ticket)
    })
}

pub(super) fn flush_inline(m: &Memory) {
    let data = SLOT.lock().as_ref().filter(|r| matches!(r.transfer, Transfer::Ready)).map(|r| r.vertices.clone());
    if let Some(data) = data {
        if let Err(e) = submit(m, &data) {
            log_once!("drawing: inline strait upload failed: {e}");
        }
    }
}

pub(super) fn drain(m: &Memory) {
    flush_inline(m);
    reset();
}

pub(super) fn reset() {
    // A retry still belongs to the mesh until RELEASE. Losing this copy
    // would leave an old buffer with an already-consumed +0x33d request.
    SLOT.lock().take_if(|r| matches!(r.transfer, Transfer::Complete));
}

pub(super) fn pending() -> bool {
    SLOT.lock().as_ref().is_some_and(|r| matches!(r.transfer, Transfer::Ready | Transfer::Uploading))
}

pub(super) fn superseded() -> bool {
    SLOT.lock().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_all_vertex_fields_and_rejects_partial_quads() {
        let m = Memory { base: 0 };
        let mut source = [0u8; STRIDE * 4];
        for (i, b) in source.iter_mut().enumerate() {
            *b = i as u8;
        }
        let begin = source.as_ptr() as usize;
        let vector = [begin, begin + source.len()];
        let wrapper = [1, STRIDE | (4 << 32)];
        let target = Target { mesh: 1, handle: wrapper.as_ptr() as usize };
        let copied = target.copy(&m, vector.as_ptr() as usize, begin).unwrap();
        assert_eq!(copied.data, source);
        source.fill(0);
        assert_ne!(copied.data, source);
        let short = [begin, begin + STRIDE * 3];
        assert!(target.copy(&m, short.as_ptr() as usize, begin).is_err());
    }

    #[test]
    fn failures_retry_and_a_release_retires_only_its_own_target() {
        let slot = Slot::default();
        let frame = Arc::new(Vertices { data: vec![1; STRIDE * 4], visible: true });
        let target = Some(Target { mesh: 5, handle: 6 });
        *slot.lock() = Some(Resident { target, vertices: frame.clone(), transfer: Transfer::Ready });
        slot.release(4);
        assert!(slot.submit_with(&frame, |_, _| Err("device lost".into())).is_err());
        assert!(matches!(slot.lock().as_ref().unwrap().transfer, Transfer::Ready));
        slot.submit_with(&frame, |_, data| {
            assert!(slot.submit_with(&frame, |_, _| unreachable!()).is_err());
            assert_eq!(data, &frame.data);
            Ok(Ticket::default())
        })
        .unwrap();
        slot.submit_with(&frame, |_, _| unreachable!()).unwrap();
        slot.release(5);
        *slot.lock() = Some(Resident { target, vertices: Arc::new(Vertices::default()), transfer: Transfer::Ready });
        assert!(slot.submit_with(&frame, |_, _| unreachable!()).is_err());
        assert!(matches!(slot.lock().as_ref().unwrap().transfer, Transfer::Ready));
    }
}
