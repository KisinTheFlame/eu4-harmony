//! Native memory ends at the capture boundary. A submission carries a
//! detail level and an index into the same frame's placements. The same
//! placement can serve several cameras, shadows and reflections.
use super::*;
use eu4_harmony_core_native::containers::{self, MOST};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

pub(super) const KIND: usize = 8;
pub(super) const TRANSFORM: usize = 0x10;
pub(super) const GEOMETRY: usize = 0x48;
pub(super) const SKELETON: usize = 0x58;
pub(super) const TRANSLUCENT: usize = 0x60;
pub(super) const CONSTANTS: usize = 0x90;
pub(super) const CONSTANT_SIZE: usize = 0x98;
pub(super) const MATERIALS: usize = 0xa0;
pub(super) const MATERIALS_END: usize = 0xa8;
pub(super) const TEXTURES: usize = 0xb8;
pub(super) const SAMPLER: usize = 0xe8;
pub(super) const PART_SIZE: usize = 0x108;
pub(super) const MATERIAL_SIZE: usize = 0x30;
const MAX_CONSTANTS: usize = 0xd0 - 0x40; // local constant buffer minus the matrix

#[derive(Clone, Copy)]
pub(super) struct Submission {
    pub slot: u32,
    pub level: u32,
}
pub(super) struct Placement {
    pub transform: [u32; 16],
    pub constants: Option<Range<usize>>,
    pub levels: Range<usize>,
    pub translucent: u8,
    pub sampler: i32,
}

type Material = [u32; MATERIAL_SIZE / 4];

#[derive(Default)]
pub(super) struct Values {
    pub passes: [[Range<usize>; MESH_VIEW_COUNT]; 3],
    pub order: Vec<Submission>,
    pub placements: Vec<Placement>,
    pub constants: Vec<u8>,
    pub levels: Vec<Range<usize>>,
    pub materials: Vec<Material>,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Span {
    pub start: usize,
    pub end: usize,
    capacity: usize,
}

impl Span {
    pub fn of<T>(slice: &[T]) -> Self {
        let start = slice.as_ptr() as usize;
        let end = start + std::mem::size_of_val(slice);
        Self { start, end, capacity: end }
    }

    pub fn count<T>(self, remaining: usize) -> Result<usize> {
        containers::span(self.start, self.end, size_of::<T>(), remaining)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Draw {
    pub level: u32,
    pub padding: u32,
    pub object: usize,
    pub transform: [u32; 16],
}

// A shadow pass often repeats the entire opaque list. Compare every
// consumed word before sharing its range, without growing a second list.
pub(super) fn same_draws(m: &Memory, mut start: usize, opaque: &[Draw]) -> Result<bool> {
    let mut scratch = [Draw::default(); 32];
    for chunk in opaque.chunks(scratch.len()) {
        let shadow = &mut scratch[..chunk.len()];
        unsafe {
            read(m, start, shadow)?;
        }
        if !chunk.iter().zip(shadow).all(|(a, b)| a.object == b.object && a.level == b.level && a.transform == b.transform) {
            return Ok(false);
        }
        start += std::mem::size_of_val(chunk);
    }
    Ok(true)
}

// Only the fields addressed by the normal and shadow loops. There is no
// native vtable, owner, spatial link, or pointer to the mesh instance here.
// The original type supplies the actual GPU parts. Its identity is also
// the renderer's cache key. Bones are read from the advancing animation.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Object {
    unused: usize,
    pub kind: usize,
    before_animation: [u8; SKELETON - 16],
    pub animation: usize,
    pub translucent: u8,
    before_constants: [u8; CONSTANTS - TRANSLUCENT - 1],
    pub constants: usize,
    pub size: u32,
    padding: u32,
    pub levels: Span,
    pub textures: [usize; 6],
    pub sampler: i32,
    tail: u32,
}

impl Default for Object {
    fn default() -> Self {
        // All fields are integers or arrays of integers.
        unsafe { std::mem::zeroed() }
    }
}

const _: () = {
    use std::mem::offset_of;
    assert!(size_of::<Draw>() == MESH_DRAW_ITEM_SIZE);
    assert!(offset_of!(Draw, object) == MESH_DRAW_ITEM_MESH);
    assert!(offset_of!(Draw, transform) == TRANSFORM);
    assert!(size_of::<Span>() == 0x18);
    assert!(offset_of!(Object, kind) == KIND);
    assert!(offset_of!(Object, animation) == SKELETON);
    assert!(offset_of!(Object, translucent) == TRANSLUCENT);
    assert!(offset_of!(Object, constants) == CONSTANTS);
    assert!(offset_of!(Object, size) == CONSTANT_SIZE);
    assert!(offset_of!(Object, levels) == MATERIALS);
    assert!(MATERIALS + offset_of!(Span, end) == MATERIALS_END);
    assert!(offset_of!(Object, textures) == TEXTURES);
    assert!(offset_of!(Object, sampler) == SAMPLER);
    assert!(size_of::<Object>() == 0xf0);
};

// SAFETY: T must have no implicit padding and accept all bit patterns.
// These reads use the same SEH boundary as Memory's scalar operations.
pub(super) unsafe fn read<T>(m: &Memory, address: usize, out: &mut [T]) -> Result<()> {
    if out.is_empty() {
        return Ok(());
    }
    let raw = unsafe { std::slice::from_raw_parts_mut(out.as_mut_ptr().cast(), std::mem::size_of_val(out)) };
    m.read_into(address, raw)
}

impl Object {
    pub fn read(m: &Memory, address: usize) -> Result<Self> {
        let mut data = Self::default();
        unsafe {
            read(m, address, std::slice::from_mut(&mut data))?;
        }
        Ok(data)
    }
}

// Resident is main-thread graphics state. Address keys are used only for
// deduplication and destruction notifications, never as published IDs.
#[derive(Default)]
pub(super) struct Resident {
    pub values: Arc<Values>,
    pub headers: [[Span; MESH_VIEW_COUNT]; 3],
    pub draws: Vec<Draw>,
    pub objects: Vec<Object>,
    pub levels: Vec<Span>,
    pub instances: HashMap<usize, usize>,
    animations: HashSet<usize>,
}

impl Resident {
    #[cfg(feature = "dev")]
    pub fn bytes(&self) -> usize {
        use std::mem::size_of_val;
        let values = &self.values;
        size_of_val(&*self.draws)
            + size_of_val(&*self.objects)
            + size_of_val(&*self.levels)
            + size_of_val(&*values.order)
            + size_of_val(&*values.placements)
            + values.constants.len()
            + size_of_val(&*values.levels)
            + size_of_val(&*values.materials)
    }

    #[cfg(feature = "dev")]
    pub fn animation_count(&self) -> usize {
        self.animations.len()
    }

    pub fn contains(&self, resource: usize) -> bool {
        self.instances.contains_key(&resource) || self.animations.contains(&resource)
    }

    pub fn capture(&mut self, m: &Memory, out: &mut Values, lists: [usize; 3]) -> Result<()> {
        out.order.clear();
        out.placements.clear();
        out.constants.clear();
        out.levels.clear();
        out.materials.clear();
        self.instances.clear();
        self.animations.clear();
        self.draws.clear();
        self.objects.clear();
        self.levels.clear();
        for (pass, base) in lists.into_iter().enumerate() {
            let mut views = [Span::default(); MESH_VIEW_COUNT];
            unsafe {
                read(m, base, &mut views)?;
            }
            for (view, span) in views.into_iter().enumerate() {
                let start = self.draws.len();
                let count = span.count::<Draw>(MOST - start)?;
                if pass == 2 {
                    let opaque = out.passes[0][view].clone();
                    if count == opaque.len() && same_draws(m, span.start, &self.draws[opaque.clone()])? {
                        out.passes[pass][view] = opaque;
                        continue;
                    }
                }
                self.draws.resize(start + count, Draw::default());
                unsafe {
                    read(m, span.start, &mut self.draws[start..])?;
                }
                for i in start..start + count {
                    let command = self.draws[i];
                    let existing = self.instances.get(&command.object).copied();
                    // Some emitters submit one object with several matrices.
                    // Never deduplicate by its address alone.
                    let slot = match existing {
                        Some(slot) if out.placements[slot].transform == command.transform => slot,
                        _ => self.capture_object(m, out, &command)?,
                    };
                    let lod = command.level as usize;
                    let placement = &out.placements[slot];
                    if lod >= placement.levels.len() {
                        return Err("mesh detail level outside material table".into());
                    }
                    out.order.push(Submission { slot: slot as u32, level: command.level });
                }
                out.passes[pass][view] = start..start + count;
            }
        }
        Ok(())
    }

    fn capture_object(&mut self, m: &Memory, out: &mut Values, command: &Draw) -> Result<usize> {
        let raw = Object::read(m, command.object)?;
        let slot = out.placements.len();
        let constants = if raw.constants == 0 {
            None
        } else {
            let size = raw.size as usize;
            if size > MAX_CONSTANTS {
                return Err("shader constants exceed the native mesh buffer".into());
            }
            let start = out.constants.len();
            out.constants.resize(start + size, 0);
            if size != 0 {
                m.read_into(raw.constants, &mut out.constants[start..])?;
            }
            Some(start..start + size)
        };
        let first = out.levels.len();
        let count = raw.levels.count::<Span>(MOST - first)?;
        let mut geometry = Span::default();
        unsafe {
            read(m, raw.kind + GEOMETRY, std::slice::from_mut(&mut geometry))?;
        }
        if count != geometry.count::<Span>(MOST)? {
            return Err("mesh geometry and material levels disagree".into());
        }
        // Reuse the header array as scratch. Publish ranges into our own
        // material storage. A malformed short table must not be padded:
        // the shadow pass has a diagnostic branch, the main pass has none.
        self.levels.resize(first + count, Span::default());
        unsafe {
            read(m, raw.levels.start, &mut self.levels[first..])?;
        }
        for (i, level) in self.levels[first..].iter().copied().enumerate() {
            let start = out.materials.len();
            let len = level.count::<Material>(MOST - start)?;
            let mut parts = Span::default();
            unsafe {
                read(m, geometry.start + i * size_of::<Span>(), std::slice::from_mut(&mut parts))?;
            }
            if len < containers::span(parts.start, parts.end, PART_SIZE, MOST)? {
                return Err("mesh has fewer materials than parts".into());
            }
            out.materials.resize(start + len, Material::default());
            unsafe {
                read(m, level.start, &mut out.materials[start..])?;
            }
            out.levels.push(start..start + len);
        }
        out.placements.push(Placement {
            transform: command.transform,
            constants,
            levels: first..first + count,
            translucent: raw.translucent,
            sampler: raw.sampler,
        });
        self.instances.insert(command.object, slot);
        if raw.animation != 0 {
            self.animations.insert(raw.animation);
        }
        self.objects.push(Object { kind: raw.kind, animation: raw.animation, textures: raw.textures, ..Object::default() });
        Ok(slot)
    }

    pub fn bind(&mut self, values: Arc<Values>) {
        // Every backing array now has its final size. No mutation of any
        // vector capacity is permitted for the lifetime of the binding.
        for (header, range) in self.levels.iter_mut().zip(&values.levels) {
            *header = Span::of(&values.materials[range.clone()]);
        }
        for (object, placement) in self.objects.iter_mut().zip(&values.placements) {
            object.translucent = placement.translucent;
            object.sampler = placement.sampler;
            if let Some(range) = &placement.constants {
                object.constants = values.constants[range.clone()].as_ptr() as usize;
                object.size = range.len() as u32;
            }
            object.levels = Span::of(&self.levels[placement.levels.clone()]);
        }
        for (draw, command) in self.draws.iter_mut().zip(&values.order) {
            let i = command.slot as usize;
            *draw = Draw { level: command.level, padding: 0, object: std::ptr::from_ref(&self.objects[i]) as usize, transform: values.placements[i].transform };
        }
        self.headers = std::array::from_fn(|pass| std::array::from_fn(|view| Span::of(&self.draws[values.passes[pass][view].clone()])));
        self.values = values;
    }
}
