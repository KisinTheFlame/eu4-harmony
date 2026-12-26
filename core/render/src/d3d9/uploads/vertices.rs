//! The back end writes vertex and index buffers outside IDirect3DDevice9.
//! Capture their bytes before returning the builders' storage to the game.
use super::{
    capture, copy_source, record, storage,
    stream::{self, Resource},
    Ticket,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::points::Point;
use std::ffi::c_void;
use std::ptr;
use windows::core::HRESULT;
use windows::Win32::Foundation::{E_POINTER, S_OK};
use windows::Win32::Graphics::Direct3D9::{IDirect3DIndexBuffer9, IDirect3DVertexBuffer9};

const STRIDE: usize = 8;
const COUNT: usize = 0xc;
const USAGE: usize = 0x10;
const DYNAMIC: u32 = 0x200;
const NO_OVERWRITE: u32 = 0x1000;
const DISCARD: u32 = 0x2000;
const LOCK: usize = 0x58;
const UNLOCK: usize = 0x60;
const INDEX_COUNT: usize = 8;
const INDEX_USAGE: usize = 0xc;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x16d6640, "48 85 d2 0f 84 a6 00 00 00", "record one vertex range", &VERTICES),
        Point::replace_hook(0x16d66f0, "48 85 d2 0f 84 93 01 00 00", "record gathered vertex ranges", &GATHER),
        Point::keep(0x16d6701, "4c 8b 1a 49 8b f9 4c 63 4c 24 70 4d 8b f0 48 8b f2", "source pointers, element counts and number of ranges"),
        Point::keep(0x16d67d2, "44 39 56 0c 48 89 5c 24 58 44 0f 46 56 0c f7 46 10 00 02 00 00 74 1e 8b 8c 24 80 00 00 00", "gathered buffer capacity, usage and lock mode"),
        Point::keep(0x16d6809, "44 0f af 56 08 4c 8d 4c 24 58 49 8b 03 8b 54 24 78 89 4c 24 20 49 8b cb 45 8b c2 ff 50 58", "gathered stride, byte offset and lock"),
        Point::keep(0x16d6840, "0f af 14 9f 48 8b c8 44 8b c2 49 8b 14 de e8 fd ee 35 00", "concatenate each range in order"),
        Point::replace_hook(0x16d7030, "48 89 5c 24 08 48 89 74 24 18", "record index buffer updates", &INDICES),
        Point::keep(0x16d7048, "45 85 c9 7f 03 8b 7a 08 f7 42 0c 00 02 00 00 74 1b 8b 4c 24 68 85 c9 74 05 83 f9 01 74 07 ba 00 20 00 00 eb 09 ba 00 10 00 00", "index count and dynamic lock modes").uses(&[INDEX_COUNT, INDEX_USAGE]),
        Point::keep(0x16d7076, "48 8b 0b 44 8d 04 3f 48 c7 44 24 48 00 00 00 00 4c 8d 4c 24 48 89 54 24 20 33 d2 48 8b 01 ff 50 58", "two-byte indices at offset zero"),
        Point::keep(0x16d6653, "4c 8b 12 49 8b f0 48 8b fa 4d 85 d2 0f 84 80 00 00 00 48 89 5c 24 40 8b 5a 0c 45 85 c9 78 07 41 3b d9 41 0f 47 d9", "device vertex buffer and element count").uses(&[COUNT]),
        Point::keep(0x16d6679, "33 c9 f7 42 10 00 02 00 00 48 89 4c 24 48 74 17 8b 4c 24 68 85 c9 74 0a 83 f9 01 b9 00 10 00 00 74 05 b9 00 20 00 00", "vertex buffer usage and dynamic lock modes").uses(&[USAGE, DYNAMIC as usize, NO_OVERWRITE as usize, DISCARD as usize]),
        Point::keep(0x16d66a0, "49 8b 02 4c 8d 4c 24 48 44 8b c3 89 4c 24 20 44 0f af 42 08 49 8b ca 8b 54 24 60 ff 50 58 48 8b 4c 24 48 48 85 c9 74 0f 0f af 5f 08 48 8b d6 44 8b c3 e8 79 f0 35 00 48 8b 0f 48 8b 01 ff 50 60", "vertex upload byte offset, stride, Lock and Unlock").uses(&[STRIDE, LOCK, UNLOCK]),
    ]
}

fn flags(usage: u32, mode: u32) -> u32 {
    if usage & DYNAMIC == 0 {
        0
    } else if mode == 1 {
        NO_OVERWRITE
    } else {
        DISCARD
    }
}

pub(crate) fn capacity(m: &Memory, handle: usize, stride: usize) -> Result<usize> {
    if handle == 0 || m.ptr(handle)? == 0 || stride == 0 || m.u32(handle + STRIDE)? as usize != stride {
        return Err("missing or incompatible vertex buffer".into());
    }
    let count = m.u32(handle + COUNT)?;
    count.checked_mul(stride as u32).map(|size| size as usize).ok_or_else(|| "vertex buffer size overflow".into())
}

pub(crate) fn update(m: &Memory, handle: usize, first_byte: usize, stride: usize, bytes: &[u8], mode: u32) -> Result<Ticket> {
    if !stream::active() {
        upload(m, handle, first_byte, stride, bytes, mode)?;
        return Ok(Ticket::default());
    }
    validate(m, handle, first_byte, stride, bytes)?;
    let mut ticket = Ticket::default();
    let buffer = Buffer::vertices(m.ptr(handle)?)?;
    buffer.queue(first_byte as u32, flags(m.u32(handle + USAGE)?, mode), bytes.to_vec(), Some(&mut ticket));
    Ok(ticket)
}

fn validate(m: &Memory, handle: usize, first_byte: usize, stride: usize, bytes: &[u8]) -> Result<()> {
    let size = capacity(m, handle, stride)?;
    if bytes.is_empty() || !bytes.len().is_multiple_of(stride) || first_byte.checked_add(bytes.len()).is_none_or(|end| end > size) {
        return Err("vertex upload outside device buffer".into());
    }
    Ok(())
}

// A new, unpublished vegetation buffer is initialized before PreLoad and
// installation. It cannot be referenced by any pending draw.
pub(crate) fn upload(m: &Memory, handle: usize, first_byte: usize, stride: usize, bytes: &[u8], mode: u32) -> Result<()> {
    validate(m, handle, first_byte, stride, bytes)?;
    let device = m.ptr(handle)?;
    let lock = m.vslot(device, LOCK)?;
    let unlock = m.vslot(device, UNLOCK)?;
    let options = flags(m.u32(handle + USAGE)?, mode);
    let mut destination = 0usize;
    let result = m.call(lock, &[device, first_byte, bytes.len(), (&raw mut destination) as usize, options as usize])? as i32;
    if result < 0 {
        return Err(format!("vertex buffer Lock failed ({result:#x})"));
    }
    // Pair every successful Lock even when copying fails.
    let copied = m.write_in_process(destination, bytes);
    let result = m.call(unlock, &[device])? as i32;
    copied?;
    if result < 0 {
        return Err(format!("vertex buffer Unlock failed ({result:#x})"));
    }
    Ok(())
}

enum Buffer {
    Vertex(Resource<IDirect3DVertexBuffer9>),
    Index(Resource<IDirect3DIndexBuffer9>),
}

impl Buffer {
    fn vertices(raw: usize) -> Result<Self> {
        // The retained pointer is the first field of the checked vertex
        // wrapper and is live for the duration of the update.
        unsafe { Resource::retain(raw as *mut c_void) }.map(Self::Vertex).ok_or_else(|| "missing vertex buffer".into())
    }

    fn queue(self, offset: u32, options: u32, bytes: Vec<u8>, ticket: Option<&mut Ticket>) {
        record(bytes.len(), ticket, move || self.write(offset, options, &bytes));
    }

    fn write(&self, offset: u32, options: u32, bytes: &[u8]) -> HRESULT {
        let mut destination = ptr::null_mut();
        let size = bytes.len() as u32;
        let locked = unsafe {
            match self {
                Self::Vertex(buffer) => buffer.get().Lock(offset, size, &mut destination, options),
                Self::Index(buffer) => buffer.get().Lock(offset, size, &mut destination, options),
            }
        };
        if let Err(error) = locked {
            return error.code();
        }
        if !destination.is_null() {
            // Lock granted exactly this range. A zero-size write still has
            // lock semantics (notably DISCARD), but copies no source bytes.
            unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), destination.cast(), bytes.len()) };
        }
        let unlocked = unsafe {
            match self {
                Self::Vertex(buffer) => buffer.get().Unlock(),
                Self::Index(buffer) => buffer.get().Unlock(),
            }
        };
        match unlocked {
            Err(error) => error.code(),
            Ok(()) if destination.is_null() => E_POINTER,
            Ok(()) => S_OK,
        }
    }
}

// Native code reads the source only after Lock returns a destination.
// Establish that the byte range fits before allocating or reading it.
struct WriteRange {
    stride: u32,
    remaining: u32,
}

impl WriteRange {
    fn new(capacity: u32, stride: u32, offset: u32) -> Result<Self> {
        let remaining = capacity.checked_mul(stride).and_then(|size| size.checked_sub(offset)).ok_or("invalid buffer size or offset")?;
        if stride == 0 {
            return Err("zero buffer stride".into());
        }
        Ok(Self { stride, remaining })
    }

    fn bytes(&self, count: u32) -> Result<usize> {
        count.checked_mul(self.stride).filter(|&size| size <= self.remaining).map(|size| size as usize).ok_or_else(|| "write exceeds buffer capacity".into())
    }
}

fn index_bytes(capacity: u32, requested: i32) -> Result<usize> {
    let count = if requested > 0 { requested as u32 } else { capacity };
    WriteRange::new(capacity, 2, 0)?.bytes(count)
}

fn indices(m: &Memory, ctx: &MidContext) -> Result<()> {
    let size = index_bytes(m.u32(ctx.rdx + INDEX_COUNT)?, ctx.r9d() as i32)?;
    let options = flags(m.u32(ctx.rdx + INDEX_USAGE)?, m.u32(ctx.stack_addr(0x30))?);
    // Index wrappers own a live index buffer at offset zero.
    let buffer = unsafe { Resource::retain(m.ptr(ctx.rdx)? as *mut c_void) }.ok_or("missing index buffer")?;
    Buffer::Index(buffer).queue(0, options, copy_source(m, ctx.r8, size)?, None);
    Ok(())
}

fn gather(m: &Memory, pointers: usize, counts: usize, ranges: i32, target: WriteRange) -> Result<Vec<u8>> {
    let ranges = usize::try_from(ranges).unwrap_or_default();
    if counts.checked_add(4 * ranges).is_none() || pointers.checked_add(8 * ranges).is_none() {
        return Err("invalid vertex range table".into());
    }
    let mut total = 0u32;
    for i in 0..ranges {
        total = total.checked_add(m.u32(counts + 4 * i)?).ok_or("vertex range count overflow")?;
    }
    let mut out = storage(target.bytes(total)?)?;
    let mut rest = out.as_mut_slice();
    for i in 0..ranges {
        let len = target.bytes(m.u32(counts + 4 * i)?)?;
        if len == 0 {
            continue;
        }
        let (range, tail) = rest.split_at_mut_checked(len).ok_or("vertex range changed")?;
        m.read_into(m.ptr(pointers + 8 * i)?, range)?;
        rest = tail;
    }
    if !rest.is_empty() {
        return Err("vertex range changed".into());
    }
    Ok(out)
}

enum Source {
    Single,
    Gather,
}

fn vertices(m: &Memory, ctx: &MidContext, source: Source) -> Result<()> {
    if ctx.rdx == 0 {
        return Ok(());
    }
    let raw = m.ptr(ctx.rdx)?;
    if raw == 0 {
        return Ok(());
    }
    let capacity = m.u32(ctx.rdx + COUNT)?;
    let stride = m.u32(ctx.rdx + STRIDE)?;
    let usage = m.u32(ctx.rdx + USAGE)?;
    let offset_arg = match source {
        Source::Single => 0x28,
        Source::Gather => 0x30,
    };
    let first = m.u32(ctx.stack_addr(offset_arg))?;
    let target = WriteRange::new(capacity, stride, first)?;
    let bytes = match source {
        Source::Single => {
            let count = u32::try_from(ctx.r9d() as i32).unwrap_or(capacity).min(capacity);
            copy_source(m, ctx.r8, target.bytes(count)?)?
        }
        Source::Gather => gather(m, ctx.r8, ctx.r9, m.i32(ctx.stack_addr(0x28))?, target)?,
    };
    let options = flags(usage, m.u32(ctx.stack_addr(offset_arg + 8))?);
    Buffer::vertices(raw)?.queue(first, options, bytes, None);
    Ok(())
}

replace_hook! {
    VERTICES(ctx) => { capture(ctx, |m, ctx| vertices(m, ctx, Source::Single)) }
}

replace_hook! {
    GATHER(ctx) => { capture(ctx, |m, ctx| vertices(m, ctx, Source::Gather)) }
}

replace_hook! {
    INDICES(ctx) => { capture(ctx, indices) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct Buffer {
        vtable: *const usize,
        data: [u8; 16],
        locks: u32,
        unlocks: u32,
        options: u32,
        fail: i32,
    }

    unsafe extern "system" fn lock(device: *mut Buffer, offset: usize, _len: usize, destination: *mut usize, options: u32) -> i32 {
        let buffer = unsafe { &mut *device };
        buffer.locks += 1;
        buffer.options = options;
        if buffer.fail == 1 {
            return -1;
        }
        if buffer.fail != 2 {
            unsafe { *destination = buffer.data.as_mut_ptr().add(offset) as usize };
        }
        0
    }

    unsafe extern "system" fn unlock(device: *mut Buffer) -> i32 {
        let buffer = unsafe { &mut *device };
        buffer.unlocks += 1;
        -i32::from(buffer.fail == 3)
    }

    #[test]
    fn original_flags_and_checked_partial_transfers() {
        assert_eq!(flags(0, 1), 0);
        assert_eq!(flags(DYNAMIC, 0), DISCARD);
        assert_eq!(flags(DYNAMIC, 2), DISCARD);
        let mut table = [0usize; UNLOCK / 8 + 1];
        table[LOCK / 8] = lock as *const () as usize;
        table[UNLOCK / 8] = unlock as *const () as usize;
        let mut device = Buffer { vtable: table.as_ptr(), data: [0; 16], locks: 0, unlocks: 0, options: 0, fail: 0 };
        let wrapper = [(&raw mut device) as usize, 4 | (4 << 32), DYNAMIC as usize];
        let handle = wrapper.as_ptr() as usize;
        let m = Memory { base: 0 };
        let write = || upload(&m, handle, 12, 4, &[8; 4], 1);
        write().unwrap();
        assert_eq!(device.options, NO_OVERWRITE);
        assert_eq!(&device.data[..12], &[0; 12]);
        assert_eq!(&device.data[12..], &[8; 4]);
        for (offset, stride) in [(13, 4), (usize::MAX, 4), (0, 8), (0, 0)] {
            assert!(upload(&m, handle, offset, stride, &[0; 4], 0).is_err());
        }
        assert_eq!(device.locks, 1);
        for failure in 1..=3 {
            device.fail = failure;
            assert!(write().is_err());
        }
        assert_eq!(device.locks, 4);
        assert_eq!(device.unlocks, 3);
    }

    #[test]
    fn gathering_owns_the_exact_disjoint_ranges() {
        let m = Memory { base: 0 };
        let mut source = [1u8, 2, 3, 4, 5, 6];
        let base = source.as_ptr() as usize;
        let pointers = [base + 4, 0, base];
        let counts = [1u32, 0, 2];
        let copy = |offset| gather(&m, pointers.as_ptr() as usize, counts.as_ptr() as usize, 3, WriteRange::new(4, 2, offset).unwrap());
        let owned = copy(2).unwrap();
        source.fill(0);
        assert_eq!(owned, [5, 6, 1, 2, 3, 4]);
        assert!(copy(3).is_err());
    }

    #[test]
    fn indices_use_capacity_only_for_nonpositive_counts() {
        assert_eq!(index_bytes(4, -1), Ok(8));
        assert_eq!(index_bytes(4, 0), Ok(8));
        assert_eq!(index_bytes(4, 3), Ok(6));
        assert!(index_bytes(4, 5).is_err());
        assert!(index_bytes(4, i32::MAX).is_err());
        assert!(index_bytes(u32::MAX, 1).is_err());
    }

    #[test]
    fn vertex_offsets_and_sizes_must_fit_the_device_lock() {
        assert!(WriteRange::new(1, 0, 0).is_err());
        assert!(WriteRange::new(4, 4, 17).is_err());
        assert!(WriteRange::new(u32::MAX, 2, 0).is_err());
        let tail = WriteRange::new(4, 4, 12).unwrap();
        assert_eq!(tail.bytes(0), Ok(0));
        assert_eq!(tail.bytes(1), Ok(4));
        assert!(tail.bytes(2).is_err());
        assert!(tail.bytes(1 << 30).is_err());
        assert!(WriteRange::new(u32::MAX, 1, u32::MAX - 1).unwrap().bytes(2).is_err());
    }

    #[test]
    fn gather_validates_the_total_before_reading_any_payload() {
        let m = Memory { base: 0 };
        let counts = [1u32, 2];
        let target = WriteRange::new(3, 2, 1).unwrap();
        let error = gather(&m, 0, counts.as_ptr() as usize, 2, target).unwrap_err();
        assert_eq!(error, "write exceeds buffer capacity");
        let counts = [u32::MAX, 1];
        let target = WriteRange::new(3, 2, 0).unwrap();
        let error = gather(&m, 0, counts.as_ptr() as usize, 2, target).unwrap_err();
        assert_eq!(error, "vertex range count overflow");
    }
}
