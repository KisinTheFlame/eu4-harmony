//! The +0x33d pass has already updated all four vertices per crossing when
//! it reaches TRANSFER. Keep the native blockade query and color calculation
//! there. Resolve the device buffer only when the GUI submits this version.
use super::{map::SHOW_BORDERS, prepare, producing_layers, vertices, SETTINGS};
use crate::d3d9::uploads::Ticket;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};

const MESH: usize = 0x13c8;
const VECTOR: usize = 0x13d0;
const BUFFER: usize = 0x10;
const RENDERER: usize = 0x88;
const STRIDE: usize = 0x1c;
const ACQUIRE: usize = 0x13bd6c9;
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
        Point::keep(0x13bd6ac, "48 8b b4 24 a0 00 00 00 4c 8b 0d 45 3b c1 00", "strait mesh slot and graphics context getter"),
        Point::mid_hook(0x13bd6bb, "49 8b 3c 24 48 8b 88 88 00 00 00 48 8b 36", "stage straits before acquiring the graphics context", &TRANSFER)
            .uses(&[RENDERER]),
        Point::keep(ACQUIRE, "41 ff d1 48 8b d8 ff 15 f3 3b c1 00 48 8b 56 10 41 b9 ff ff ff ff", "acquire the context and load the vertex buffer")
            .uses(&[BUFFER]),
        Point::keep(
            0x13bd6df,
            "4c 8b c7 c7 44 24 28 00 00 00 00 48 8b cb c7 44 24 20 00 00 00 00 ff 15 95 3a c1 00",
            "upload all strait vertices at byte offset zero",
        ),
        Point::keep(RETURN, "48 83 c4 70 41 5d 41 5c 5f 5e 5b", "restore the strait refresh caller's stack and registers"),
        Point::replace_hook(0x13bd706, "48 ff 25 b3 3b c1 00", "release only an acquired strait graphics context", &RELEASE_CONTEXT),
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
    handle: usize,
}

impl Target {
    fn read(m: &Memory, mesh: usize) -> Result<Option<Self>> {
        if mesh == 0 {
            // A map with no crossings has no mesh.
            return Ok(None);
        }
        Ok(Some(Self { handle: m.ptr(mesh + BUFFER)? }))
    }

    fn validate(self, m: &Memory, size: usize) -> Result<()> {
        if vertices::capacity(m, self.handle, STRIDE)? != size {
            return Err("strait buffer replaced".into());
        }
        Ok(())
    }
}

impl Vertices {
    fn copy(m: &Memory, vector: usize) -> Result<Self> {
        let source = m.ptr(vector)?;
        let size = m.ptr(vector + 8)?.checked_sub(source).ok_or("reversed strait vertex range")?;
        if source == 0 || size == 0 || !size.is_multiple_of(4 * STRIDE) || size > u32::MAX as usize {
            return Err("inconsistent strait vertex range".into());
        }
        Ok(Vertices { data: m.bytes(source, size)?, visible: false })
    }
}

struct Resident {
    mesh: usize,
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
struct Slot(Mutex<Vec<Resident>>);

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Vec<Resident>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        for resident in slot.iter_mut() {
            if let Transfer::Queued(ticket) = &resident.transfer {
                if let Some(success) = ticket.result() {
                    resident.transfer = if success { Transfer::Complete } else { Transfer::Ready };
                }
            }
        }
        slot
    }

    fn stage(&self, m: &Memory, mesh: usize, vector: usize) -> Result<()> {
        let vertices = Arc::new(Vertices::copy(m, vector)?);
        let mut slot = self.lock();
        // Publication leases can still refer to an earlier generation.
        slot.retain(|r| r.mesh == mesh && Arc::strong_count(&r.vertices) > 1);
        slot.push(Resident { mesh, vertices, transfer: Transfer::Ready });
        Ok(())
    }

    fn release(&self, mesh: usize) {
        self.lock().retain(|r| r.mesh != mesh);
    }

    fn submit_with(&self, vertices: &Arc<Vertices>, upload: impl FnOnce(usize, &[u8]) -> Result<Ticket>) -> Result<()> {
        let matches = |r: &Resident| Arc::ptr_eq(vertices, &r.vertices);
        let mesh = {
            let mut slot = self.lock();
            let index = slot.iter().position(matches).ok_or("straits superseded")?;
            slot.drain(..index);
            let r = &mut slot[0];
            match r.transfer {
                Transfer::Complete | Transfer::Queued(_) => return Ok(()),
                Transfer::Uploading => return Err("strait upload already in progress".into()),
                Transfer::Ready => {}
            }
            r.transfer = Transfer::Uploading;
            r.mesh
        };
        let result = upload(mesh, &vertices.data);
        let mut slot = self.lock();
        let current = slot.first_mut().filter(|r| matches(r)).ok_or("straits retired during upload")?;
        current.transfer = Transfer::Queued(result.inspect_err(|_| current.transfer = Transfer::Ready)?);
        Ok(())
    }
}

static SLOT: Slot = Slot(Mutex::new(Vec::new()));

mid_hook! {
    TRANSFER(ctx) -> Native = ACQUIRE, Done = RETURN => {
        let mesh = unsafe { *(ctx.rsi as *const usize) };
        if mesh == 0 {
            SLOT.lock().clear();
            WITHOUT_CONTEXT.set(true);
            return Exit::Done;
        }
        if prepare::rebuilding_passes() || producing_layers() {
            let m = eu4_harmony_core_native::hooked_memory();
            if let Err(e) = SLOT.stage(&m, mesh, ctx.r12) {
                SLOT.lock().clear();
                log!("drawing: cannot stage strait vertices: {e}");
            }
            WITHOUT_CONTEXT.set(true);
            return Exit::Done;
        }
        SLOT.lock().clear();
        ctx.rdi = unsafe { *(ctx.r12 as *const usize) };
        ctx.rcx = unsafe { *((ctx.rax + RENDERER) as *const usize) };
        ctx.rsi = mesh;
        Exit::Native
    }
}

// The native epilogue ends with an indirect tail call, even for an empty
// map. At this point the original return address is on top of the stack.
thread_local! { static WITHOUT_CONTEXT: Cell<bool> = const { Cell::new(false) }; }

replace_hook! {
    RELEASE_CONTEXT(_ctx) => {
        if WITHOUT_CONTEXT.replace(false) { Replace::Return } else { Replace::Original }
    }
}

replace_hook! {
    RELEASE(ctx) => {
        SLOT.release(ctx.rcx);
        Replace::Original
    }
}

pub(super) fn capture(m: &Memory, layers: usize, visible: bool) -> Result<Arc<Vertices>> {
    let mesh = m.ptr(layers + MESH)?;
    let mut slot = SLOT.lock();
    if let Some(r) = slot.last_mut().filter(|r| r.mesh == mesh) {
        if matches!(r.transfer, Transfer::Uploading) {
            return Err("straits still uploading".into());
        }
        #[cfg(feature = "dev")]
        if mesh != 0 && matches!(r.transfer, Transfer::Ready) {
            let native = Vertices::copy(m, layers + VECTOR)?;
            if native.data != r.vertices.data {
                r.vertices = Arc::new(native);
                return Err("strait snapshot differs from the native vertices".into());
            }
            log!("drawing: straits match {} native vertices", r.vertices.data.len() / STRIDE);
        }
        if r.vertices.visible != visible && Arc::strong_count(&r.vertices) > 1 {
            let mut next = r.vertices.clone();
            Arc::make_mut(&mut next).visible = visible;
            let transfer = if matches!(r.transfer, Transfer::Complete) { Transfer::Complete } else { Transfer::Ready };
            slot.retain(|r| Arc::strong_count(&r.vertices) > 1);
            slot.push(Resident { mesh, vertices: next.clone(), transfer });
            return Ok(next);
        }
        if r.vertices.visible != visible {
            Arc::make_mut(&mut r.vertices).visible = visible;
        }
        return Ok(r.vertices.clone());
    }
    slot.clear();
    let mut data = if mesh != 0 { Vertices::copy(m, layers + VECTOR)? } else { Vertices::default() };
    data.visible = visible;
    let vertices = Arc::new(data);
    slot.push(Resident { mesh, vertices: vertices.clone(), transfer: Transfer::Complete });
    Ok(vertices)
}

pub(super) fn submit(m: &Memory, data: &Arc<Vertices>) -> Result<()> {
    SLOT.submit_with(data, |mesh, bytes| {
        let target = Target::read(m, mesh)?.ok_or("missing strait mesh")?;
        target.validate(m, bytes.len())?;
        let ticket = vertices::update(m, target.handle, 0, STRIDE, bytes, 0)?;
        #[cfg(feature = "dev")]
        log!("drawing: straits submitted, {} vertices", bytes.len() / STRIDE);
        Ok(ticket)
    })
}

pub(super) fn flush_inline(m: &Memory) {
    let data = SLOT.lock().last().filter(|r| matches!(r.transfer, Transfer::Ready)).map(|r| r.vertices.clone());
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
    let mut slot = SLOT.lock();
    let next = slot.pop().filter(|r| !matches!(r.transfer, Transfer::Complete));
    slot.clear();
    slot.extend(next);
}

pub(super) fn pending() -> bool {
    SLOT.lock().last().is_some_and(|r| matches!(r.transfer, Transfer::Ready | Transfer::Uploading))
}

pub(super) fn superseded() -> bool {
    SLOT.lock().is_empty()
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
        let copied = Vertices::copy(&m, vector.as_ptr() as usize).unwrap();
        assert_eq!(copied.data, source);
        source.fill(0);
        assert_ne!(copied.data, source);
        let short = [begin, begin + STRIDE * 3];
        assert!(Vertices::copy(&m, short.as_ptr() as usize).is_err());
        let reversed = [begin + 1, begin];
        assert!(Vertices::copy(&m, reversed.as_ptr() as usize).is_err());
    }

    #[test]
    fn staging_needs_no_device_and_submission_checks_the_current_buffer() {
        let slot = Slot::default();
        let m = Memory { base: 0 };
        let mut source = [8u8; STRIDE * 4];
        let start = source.as_ptr() as usize;
        let vector = [start, start + source.len()];
        let mut mesh = [0usize; 3];
        let address = mesh.as_ptr() as usize;
        slot.stage(&m, address, vector.as_ptr() as usize).unwrap();
        let first = slot.lock().last().unwrap().vertices.clone();
        source.fill(9);
        slot.stage(&m, address, vector.as_ptr() as usize).unwrap();
        let next = slot.lock().last().unwrap().vertices.clone();
        let upload = |mesh, bytes: &[u8]| {
            Target::read(&m, mesh)?.unwrap().validate(&m, bytes.len())?;
            Ok(Ticket::default())
        };
        assert!(slot.submit_with(&first, upload).is_err());
        let mut wrapper = [1usize, STRIDE | (3 << 32)];
        mesh[BUFFER / 8] = wrapper.as_ptr() as usize;
        assert!(slot.submit_with(&first, upload).is_err());
        wrapper[1] = STRIDE | (4 << 32);
        slot.submit_with(&first, upload).unwrap();
        assert_eq!(first.data, [8; 4 * STRIDE]);
        slot.submit_with(&next, upload).unwrap();
        assert_eq!(next.data, source);
        assert!(slot.submit_with(&first, upload).is_err());
        std::hint::black_box((mesh, wrapper));
    }

    #[test]
    fn failures_retry_and_a_release_retires_only_its_own_target() {
        let slot = Slot::default();
        let frame = Arc::new(Vertices { data: vec![1; STRIDE * 4], visible: true });
        slot.lock().push(Resident { mesh: 5, vertices: frame.clone(), transfer: Transfer::Ready });
        slot.release(4);
        assert!(slot.submit_with(&frame, |_, _| Err("device lost".into())).is_err());
        assert!(matches!(slot.lock()[0].transfer, Transfer::Ready));
        slot.submit_with(&frame, |_, data| {
            assert!(slot.submit_with(&frame, |_, _| unreachable!()).is_err());
            assert_eq!(data, &frame.data);
            Ok(Ticket::default())
        })
        .unwrap();
        slot.submit_with(&frame, |_, _| unreachable!()).unwrap();
        slot.release(5);
        slot.lock().push(Resident { mesh: 5, vertices: Arc::new(Vertices::default()), transfer: Transfer::Ready });
        assert!(slot.submit_with(&frame, |_, _| unreachable!()).is_err());
        assert!(matches!(slot.lock()[0].transfer, Transfer::Ready));
    }
}
