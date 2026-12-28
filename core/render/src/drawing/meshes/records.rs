//! Copy immutable placement data and bind the renderer's revocable resources
//! separately. Only the projection step produces native draw records.
use super::*;
use eu4_harmony_core_native::containers::{self, MOST};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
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
pub(super) enum ParentMatrix {
    Slot(usize),
    Fixed([f32; 16]),
}

#[derive(Clone, Copy)]
pub(super) enum ChildAttachment {
    Bone { parent: ParentMatrix, bone: usize, local_from_bone: [f32; 16] },
    Rigid { parent_slot: usize, local_from_parent: [f32; 16] },
}

pub(super) fn words_to_f32(words: [u32; 16]) -> [f32; 16] {
    words.map(f32::from_bits)
}

pub(super) fn f32_to_words(mat: [f32; 16]) -> [u32; 16] {
    mat.map(f32::to_bits)
}

pub(super) fn mul_4x4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0f32; 16];
    for r in 0..4 {
        let a0 = a[r * 4];
        let a1 = a[r * 4 + 1];
        let a2 = a[r * 4 + 2];
        let a3 = a[r * 4 + 3];
        for c in 0..4 {
            out[r * 4 + c] = a0 * b[c] + a1 * b[4 + c] + a2 * b[8 + c] + a3 * b[12 + c];
        }
    }
    out
}

pub(super) fn scale_axes(mut mat: [f32; 16], scale: f32) -> [f32; 16] {
    for v in &mut mat[..12] {
        *v *= scale;
    }
    mat
}

#[derive(Clone, Copy, Default)]
pub(super) struct CapturedAttachment {
    pub attachment: Option<ChildAttachment>,
    pub animation: usize,
}

pub(super) struct Placement {
    pub kind: usize,
    pub transform: [u32; 16],
    pub attachment: Option<ChildAttachment>,
    pub constants: Option<Range<usize>>,
    pub levels: Range<usize>,
    pub translucent: u8,
    pub sampler: i32,
}

type Material = [u32; MATERIAL_SIZE / 4];

#[derive(Default)]
pub(super) struct Values {
    pub scene: scene::Scene,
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

// Only the fields addressed by the normal and shadow loops. There is no
// native vtable, owner, spatial link, or pointer to the mesh instance here.
// The original type supplies the actual GPU parts. Its identity is also
// the renderer's cache key. Bones are read from the advancing animation.
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Object {
    unused: usize,
    pub kind: usize,
    pub transform: [u32; 16],
    pub flags: u64,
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
    assert!(offset_of!(Object, transform) == TRANSFORM);
    assert!(offset_of!(Object, flags) == scene::FLAGS);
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
    pub particles: particles::Bindings,
    pub rings: [Option<scene::Root>; 2],
    pub values: Arc<Values>,
    pub objects: Vec<Object>,
    pub attachment_animations: Vec<usize>,
    pub has_dynamic_attachments: bool,
    pub levels: Vec<Span>,
    pub instances: HashMap<usize, usize>,
    animations: HashSet<usize>,
    materials: HashMap<u64, Range<usize>>,
}

impl Resident {
    #[cfg(feature = "dev")]
    pub fn bytes(&self) -> usize {
        use std::mem::size_of_val;
        let values = &self.values;
        values.scene.bytes()
            + size_of_val(&*self.objects)
            + size_of_val(&*self.attachment_animations)
            + size_of_val(&*self.levels)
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
        self.instances.contains_key(&resource) || self.animations.contains(&resource) || self.particles.contains(resource)
    }

    pub fn clear(&mut self, out: &mut Values) {
        self.rings = [None, None];
        self.particles.reset();
        self.materials.clear();
        out.placements.clear();
        out.constants.clear();
        out.levels.clear();
        out.materials.clear();
        self.instances.clear();
        self.animations.clear();
        self.objects.clear();
        self.attachment_animations.clear();
        self.has_dynamic_attachments = false;
        self.levels.clear();
    }

    #[cfg(test)]
    pub fn capture_object(&mut self, m: &Memory, out: &mut Values, mesh: usize, raw: Object, kind: usize) -> Result<usize> {
        self.capture_attached_object(m, out, mesh, raw, kind, CapturedAttachment::default())
    }

    pub fn capture_attached_object(
        &mut self,
        m: &Memory,
        out: &mut Values,
        mesh: usize,
        raw: Object,
        kind: usize,
        attached: CapturedAttachment,
    ) -> Result<usize> {
        let slot = out.placements.len();
        if slot >= MOST {
            return Err("too many map mesh placements".into());
        }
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
            // Repeated scenery shares material bytes, including across
            // types. Verify a hash hit against the complete level before
            // redirecting a header. A collision only loses sharing.
            let mut hash = DefaultHasher::new();
            out.materials[start..].hash(&mut hash);
            let key = hash.finish();
            if let Some(shared) = self.materials.get(&key).filter(|range| out.materials[(*range).clone()] == out.materials[start..]) {
                out.materials.truncate(start);
                out.levels.push(shared.clone());
            } else {
                self.materials.insert(key, start..start + len);
                out.levels.push(start..start + len);
            }
        }
        out.placements.push(Placement {
            kind,
            transform: raw.transform,
            attachment: attached.attachment,
            constants,
            levels: first..first + count,
            translucent: raw.translucent,
            sampler: raw.sampler,
        });
        self.instances.insert(mesh, slot);
        if raw.animation != 0 {
            self.animations.insert(raw.animation);
        }
        if attached.animation != 0 {
            self.animations.insert(attached.animation);
        }
        self.has_dynamic_attachments |= attached.attachment.is_some();
        self.attachment_animations.push(attached.animation);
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
        self.values = values;
    }
}
