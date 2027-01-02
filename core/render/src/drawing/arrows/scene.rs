//! Freeze the native arrow pass at the end of the map marker update.
//! A draw needs the results of route construction, including the original
//! uploaded mesh and both boxes. It never needs to sample terrain again.
pub(super) mod published;
#[cfg(test)]
mod tests;
use super::*;
use eu4_harmony_core_native::containers;
use std::collections::HashMap;

pub(super) const CAMERAS: usize = 6;
pub(super) const VECTOR: usize = 0x18;
pub(super) const GROUP: usize = 0x20;
pub(super) const MEMBERS: usize = 8;
pub(super) const TEXTURES: usize = 0x128;
pub(super) const EFFECT: usize = 0x158;
pub(super) const STYLE: usize = 8;
pub(super) const STYLE_INDEX: usize = 0x38;
pub(super) const VISIBLE: usize = 0x50;
pub(super) const MESH: usize = 0x58;
pub(super) const PLACE: usize = 0x60;
pub(super) const PATH: usize = 0x68;
pub(super) const WRAPPED: usize = 0x84;
pub(super) const BOUNDS: usize = 0x88;
pub(super) const WRAP_BOUNDS: usize = 0xa0;
pub(super) const SHIFT: usize = 0xb8;
pub(super) const PROGRESS: usize = 0x20;
pub(super) const CURRENT: usize = 0x24;
pub(super) const SECONDARY: usize = 0x30;
pub(super) const ADVANCE: usize = 0x34;
pub(super) const FLAG: usize = 0x78;
pub(super) const STRIDE: usize = 0x14;

// Give the original leaf routine the exact offsets it reads. In particular,
// none of the bytes between the progress values come from the unit's place.
#[repr(C)]
#[derive(Default)]
struct Progress {
    prefix: [u32; 8],
    first: u32,
    current: u32,
    gap: [u32; 2],
    secondary: u32,
    advance: u32,
    reserved: [u32; 16],
    flag: u8,
}

impl Progress {
    fn read(m: &Memory, place: usize) -> Result<Self> {
        let mut raw = [0; FLAG + 1 - PROGRESS];
        m.read_into(place + PROGRESS, &mut raw)?;
        Ok(Self {
            first: word(&raw, 0),
            current: word(&raw, CURRENT - PROGRESS),
            secondary: word(&raw, SECONDARY - PROGRESS),
            advance: word(&raw, ADVANCE - PROGRESS),
            flag: raw[FLAG - PROGRESS],
            ..Default::default()
        })
    }

    #[cfg(any(test, feature = "dev"))]
    fn values(&self) -> [u32; 6] {
        let end = if self.flag == 0 { [(-1.0f32).to_bits(); 2] } else { [0, self.first] };
        [self.first, self.current, self.secondary, self.advance, end[0], end[1]]
    }
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

#[repr(C)]
#[derive(Clone)]
struct Style {
    prefix: [u8; TEXTURES],
    textures: [u32; 4],
    gap: [u8; EFFECT - TEXTURES - 16],
    effect: u32,
}

impl Style {
    fn read(m: &Memory, source: usize) -> Result<Self> {
        let mut raw = [0; 16];
        m.read_into(source + TEXTURES, &mut raw)?;
        Ok(Self {
            prefix: [0; TEXTURES],
            textures: std::array::from_fn(|i| word(&raw, i * 4)),
            gap: [0; EFFECT - TEXTURES - 16],
            effect: m.u32(source + EFFECT)?,
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Boxes {
    wrapped: u8,
    pad: [u8; 3],
    primary: [u32; 6],
    shifted: [u32; 6],
    shift: u32,
}

struct Arrow {
    visible: u8,
    progress: Progress,
    boxes: Boxes,
}

#[derive(Clone)]
struct Group {
    style: Style,
    order: Vec<usize>,
}

// Only indices into the same publication cross the boundary. A new frame
// cannot be paired with a retired mesh, even at a reused native address.
#[derive(Default)]
struct Frame {
    arrows: Vec<Arrow>,
    views: [Vec<Group>; CAMERAS],
}

#[derive(Clone, Default)]
pub(in super::super) struct Snapshot(Arc<Frame>);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Span {
    start: usize,
    end: usize,
    capacity: usize,
}

impl Span {
    fn of<T>(items: &[T]) -> Self {
        let start = items.as_ptr() as usize;
        let end = start + std::mem::size_of_val(items);
        Self { start, end, capacity: end }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Bucket {
    style: usize,
    pointers: Span,
}

#[repr(C)]
struct Object {
    prefix: [u8; VISIBLE],
    visible: u8,
    reserved: [u8; 7],
    mesh: usize,
    progress: usize,
    gap: [u8; WRAPPED - PATH],
    boxes: Boxes,
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<Span>() == VECTOR);
    assert!(size_of::<Bucket>() == GROUP);
    assert!(offset_of!(Bucket, pointers) == MEMBERS);
    assert!(offset_of!(Style, textures) == TEXTURES);
    assert!(offset_of!(Style, effect) == EFFECT);
    assert!(offset_of!(Progress, first) == PROGRESS);
    assert!(offset_of!(Progress, current) == CURRENT);
    assert!(offset_of!(Progress, secondary) == SECONDARY);
    assert!(offset_of!(Progress, advance) == ADVANCE);
    assert!(offset_of!(Progress, flag) == FLAG);
    assert!(offset_of!(Object, visible) == VISIBLE);
    assert!(offset_of!(Object, mesh) == MESH);
    assert!(offset_of!(Object, progress) == PLACE);
    assert!(offset_of!(Object, boxes) == WRAPPED);
    assert!(WRAPPED + offset_of!(Boxes, primary) == BOUNDS);
    assert!(WRAPPED + offset_of!(Boxes, shifted) == WRAP_BOUNDS);
    assert!(WRAPPED + offset_of!(Boxes, shift) == SHIFT);
};

// Each mesh stays owned by the native arrow until that arrow tries to
// release it. The visible records below hold no other game addresses.
pub(super) struct Resident {
    frame: Arc<Frame>,
    headers: [Span; CAMERAS],
    objects: Vec<Object>,
    _groups: [Vec<Bucket>; CAMERAS],
    _pointers: Vec<usize>,
}

impl Resident {
    pub(super) fn headers(&self) -> usize {
        self.headers.as_ptr() as usize
    }

    pub(super) fn owns(&self, mesh: usize) -> bool {
        self.objects.iter().any(|o| o.mesh == mesh)
    }

    #[cfg(feature = "dev")]
    pub(super) fn check_draw(&self, ptr: usize, words: [u32; 6]) -> bool {
        let Some(offset) = ptr.checked_sub(self.objects.as_ptr() as usize) else { return false };
        offset.is_multiple_of(size_of::<Object>()) && self.frame.arrows.get(offset / size_of::<Object>()).is_some_and(|a| a.progress.values() == words)
    }

    #[cfg(feature = "dev")]
    pub(super) fn count(&self) -> usize {
        self.objects.len()
    }

    pub(super) fn snapshot(&self) -> Snapshot {
        Snapshot(self.frame.clone())
    }
    pub(super) fn matches(&self, snapshot: &Snapshot) -> bool {
        Arc::ptr_eq(&self.frame, &snapshot.0)
    }

    #[cfg(test)]
    pub(in crate::drawing::arrows) fn test_empty() -> Self {
        Self::bind(Frame::default(), Vec::new())
    }

    fn bind(frame: Frame, meshes: Vec<usize>) -> Self {
        debug_assert_eq!(frame.arrows.len(), meshes.len());
        let frame = Arc::new(frame);
        let objects: Vec<_> = frame
            .arrows
            .iter()
            .zip(meshes)
            .map(|(arrow, mesh)| Object {
                prefix: [0; VISIBLE],
                visible: arrow.visible,
                reserved: [0; 7],
                mesh,
                progress: std::ptr::from_ref(&arrow.progress) as usize,
                gap: [0; WRAPPED - PATH],
                boxes: arrow.boxes,
            })
            .collect();
        let pointers: Vec<_> = frame.views.iter().flatten().flat_map(|g| g.order.iter().map(|&i| std::ptr::from_ref(&objects[i]) as usize)).collect();
        let mut next = 0;
        let groups: [Vec<_>; CAMERAS] = std::array::from_fn(|v| {
            frame.views[v]
                .iter()
                .map(|g| {
                    let end = next + g.order.len();
                    let span = Span::of(&pointers[next..end]);
                    next = end;
                    Bucket { style: std::ptr::from_ref(&g.style) as usize, pointers: span }
                })
                .collect()
        });
        let headers = std::array::from_fn(|i| Span::of(&groups[i]));
        Self { frame, headers, objects, _groups: groups, _pointers: pointers }
    }

    pub(super) fn capture(m: &Memory, lists: usize) -> Result<Self> {
        let mut frame = Frame::default();
        let mut meshes = Vec::new();
        let mut index = HashMap::new();
        let mut headers = [Span::default(); CAMERAS];
        // Span and Bucket contain only native integers, with no padding.
        unsafe {
            read_array(m, lists, &mut headers)?;
        }
        let mut scratch = Vec::new();
        let mut budget = containers::MOST;
        for (camera, (groups, header)) in frame.views.iter_mut().zip(headers).enumerate() {
            let n = containers::span(header.start, header.end, GROUP, i16::MAX as usize + 1)?;
            if n == 0 {
                continue;
            }
            scratch.resize(n, Bucket::default());
            unsafe {
                read_array(m, header.start, &mut scratch)?;
            }
            for bucket in &scratch {
                let refs = bucket.pointers;
                let count = containers::span(refs.start, refs.end, size_of::<usize>(), budget)?;
                if count == 0 {
                    continue;
                }
                if camera >= 3 {
                    return Err("unexpected arrows outside map cameras".into());
                }
                budget -= count;
                let mut order = vec![0usize; count];
                unsafe {
                    read_array(m, refs.start, &mut order)?;
                }
                for id in &mut order {
                    let address = *id;
                    let entry = match index.entry(address) {
                        std::collections::hash_map::Entry::Occupied(e) => *e.get(),
                        std::collections::hash_map::Entry::Vacant(e) => {
                            let slot = frame.arrows.len();
                            let place = m.ptr(address + PLACE)?;
                            let mesh = m.ptr(address + MESH)?;
                            let progress = Progress::read(m, place)?;
                            let mut boxes = Boxes::default();
                            // Boxes has explicit padding. Do not publish the
                            // contents of the native alignment gap.
                            unsafe {
                                read_array(m, address + WRAPPED, std::slice::from_mut(&mut boxes))?;
                            }
                            boxes.pad = [0; 3];
                            let arrow = Arrow { visible: m.u8(address + VISIBLE)?, progress, boxes };
                            if mesh != 0 {
                                let n = containers::span(m.ptr(address + PATH)?, m.ptr(address + PATH + 8)?, 12, containers::MOST)?;
                                // The native ribbon builder emits 40 vertices for
                                // each interior segment, plus the two endpoints.
                                if n < 3 || m.u32(mesh)? as usize != 40 * n - 118 || m.u32(mesh + 8)? as usize != STRIDE {
                                    return Err("arrow mesh does not cover its route".into());
                                }
                            }
                            #[cfg(all(feature = "dev", not(test)))]
                            verify(m, address, place, &arrow, slot == 0 && mesh != 0)?;
                            frame.arrows.push(arrow);
                            meshes.push(mesh);
                            e.insert(slot);
                            slot
                        }
                    };
                    *id = entry;
                }
                groups.push(Group { style: Style::read(m, bucket.style)?, order });
            }
        }
        Ok(Self::bind(frame, meshes))
    }
}

// SAFETY: T must be padding-free and permit every possible bit pattern.
unsafe fn read_array<T>(m: &Memory, ptr: usize, data: &mut [T]) -> Result<()> {
    let bytes = unsafe { std::slice::from_raw_parts_mut(data.as_mut_ptr().cast(), std::mem::size_of_val(data)) };
    m.read_into(ptr, bytes)
}

#[cfg(all(feature = "dev", not(test)))]
fn verify(m: &Memory, arrow: usize, place: usize, input: &Arrow, trace_route: bool) -> Result<()> {
    let native = |at: usize| -> Result<[u32; 6]> {
        let mut words = [0u32; 6];
        let mut args = [0; 7];
        args[0] = at;
        for (arg, out) in args[1..].iter_mut().zip(&mut words) {
            *arg = std::ptr::from_mut(out) as usize;
        }
        GameFunction::<7>::at(READ).call(m, args)?;
        Ok(words)
    };
    let words = input.progress.values();
    if words != native(place)? || words != native(std::ptr::from_ref(&input.progress) as usize)? {
        return Err("arrow progress differs from the native reader".into());
    }
    // Check every arrow, but only trace the first route. Alternating
    // between several selected units would log every route on every frame.
    if trace_route {
        let start = m.ptr(arrow + PATH)?;
        let bytes = m.ptr(arrow + PATH + 8)? - start;
        let points = m.bytes(start, bytes)?;
        let key = points.into_iter().fold(0x811c9dc5u32, |hash, b| (hash ^ u32::from(b)).wrapping_mul(0x01000193));
        static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if LAST.swap(key, std::sync::atomic::Ordering::Relaxed) != key {
            log!(
                "drawing: arrow route {key:08x} matched native progress, {} samples, wrapped={} flag={}",
                bytes / 12,
                input.boxes.wrapped,
                input.progress.flag
            );
        }
    }
    Ok(())
}
