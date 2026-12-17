//! The GUI submits through the same slots as the game, including the
//! redirects installed by crossings. No device state is cached here.
use super::{
    resources::{IndexBuffer, Texture, VertexBuffer},
    Target,
};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;

#[cfg(test)]
mod tests;

const EFFECTS: usize = 0x580;
const EFFECT_SIZE: usize = 0x38;
const EFFECT_COUNT: i32 = 0x400;
const DEFAULT_EFFECT: usize = 0x242b828;
pub(super) const SPRITE_QUAD: usize = 0x23495b0;
pub(super) const SPRITE_CONSTANTS: usize = 0x23495c0;
pub(super) const TEXT_CONSTANTS: usize = 0x2349698;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(
            0x16d22e0,
            "4d 8b d0 48 8b c2 48 85 d2 74 1c 41 83 f9 ff 75 03 44 8b 0a 48 8b 48 08 49 8b d2 4d 63 c1 49 c1 e0 02",
            "constant buffer word count",
        )
        .uses(&[8]),
        Point::keep(0x16d85cc, "48 85 c0 74 0c 49 8b 1c 2f 48 85 db 74 03 8b 73 08", "read one optional sampler per texture"),
        Point::keep(0x1550a5d, "85 db 78 13 48 63 c3 4c 8d 86 80 05 00 00 48 6b c8 38 4c 03 c1 eb 07 4c 8d 05 ad ad ed 00", "text effect table and fallback")
            .uses(&[EFFECTS, EFFECT_SIZE, DEFAULT_EFFECT]),
        Point::keep(
            0x156cb27,
            "45 85 db 78 13 49 63 c3 4c 8d 82 80 05 00 00 48 6b c8 38 4c 03 c1 eb 07 4c 8d 05 e2 ec eb 00",
            "sprite effect table and fallback",
        )
        .uses(&[EFFECTS, EFFECT_SIZE, DEFAULT_EFFECT]),
        Point::keep(0x14d91d9, "41 8d 55 38 41 b8 00 04 00 00 e8 30 a1 55 00", "construct the graphics effect array")
            .uses(&[EFFECT_SIZE, EFFECT_COUNT as usize]),
        Point::keep(0x16c61c7, "48 8b 47 28 48 2b 47 20 48 c1 f8 03", "count effect sampler pointers").uses(&[0x20, 0x28]),
        Point::keep(0x156ca49, "ff 15 41 47 a6 00", "upload four GUI vertices").uses(&[0x1fd1190]),
        Point::keep(0x1551a83, "ff 15 47 f7 a7 00", "fill the GUI constant buffer").uses(&[0x1fd11d0]),
        Point::keep(0x1551aa6, "ff 15 3c f7 a7 00", "upload GUI constants").uses(&[0x1fd11e8]),
        Point::keep(0x1551ad0, "ff 15 1a f7 a7 00", "bind the GUI texture and sampler").uses(&[0x1fd11f0]),
        Point::keep(0x1551add, "ff 15 f5 f6 a7 00", "bind the GUI blend state").uses(&[0x1fd11d8]),
        Point::keep(0x1551ae9, "ff 15 b1 f6 a7 00", "bind GUI shaders").uses(&[0x1fd11a0]),
        Point::keep(0x15bd1ae, "ff 15 e4 3f a1 00", "bind the GUI vertex buffer").uses(&[0x1fd1198]),
        Point::keep(0x15bd1ba, "ff 15 b0 3f a1 00", "select GUI topology").uses(&[0x1fd1170]),
        Point::keep(0x15bd1cc, "ff 15 0e 40 a1 00", "bind the GUI index buffer").uses(&[0x1fd11e0]),
        Point::keep(0x15bd1e7, "48 ff 25 7a 3f a1 00", "draw indexed GUI geometry").uses(&[0x1fd1168]),
        Point::keep(0x15bd1f3, "ff 15 0f 40 a1 00", "draw GUI geometry").uses(&[0x1fd1208]),
    ]
}

pub(super) struct Packet {
    pub effect: Effect,
    pub texture: Texture,
    pub constants: [u32; 28],
    pub geometry: Geometry,
}

pub(super) enum Geometry {
    Sprite { secondary: Option<Texture>, vertices: [u32; 20] },
    Text(Option<Mesh>),
}

pub(super) struct Mesh {
    pub vertices: VertexBuffer,
    pub topology: u32,
    pub indices: Option<IndexBuffer>,
}

// Only the renderer may hand out shader and sampler addresses. It keeps
// them across calls and can read the previous sampler on the next bind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Effect(i32);

impl Effect {
    fn record(self, m: &Memory, graphics: usize) -> usize {
        if self.0 < 0 {
            m.at(DEFAULT_EFFECT)
        } else {
            graphics + EFFECTS + self.0 as usize * EFFECT_SIZE
        }
    }

    // Reject an unreadable binding while the caller can still choose
    // the native draw, before changing any shared sprite state.
    pub(super) fn checked(m: &Memory, graphics: usize, index: i32, secondary: bool) -> Option<Self> {
        if index >= EFFECT_COUNT {
            return None;
        }
        let effect = Self(index);
        let mut bytes = [0; 0x30];
        m.read_into(effect.record(m, graphics), &mut bytes).ok()?;
        let samplers = usize::from_le_bytes(bytes[0x20..0x28].try_into().unwrap());
        let end = usize::from_le_bytes(bytes[0x28..].try_into().unwrap());
        if samplers == 0 {
            return (!secondary && end == 0).then_some(effect);
        }
        let size = end.checked_sub(samplers)?;
        let required = if secondary { 6 } else { 1 };
        if !size.is_multiple_of(8) || size / 8 < required {
            return None;
        }
        m.ptr(samplers).ok()?;
        if secondary {
            m.ptr(samplers + 0x28).ok()?;
        }
        Some(effect)
    }

    // The text draw has already selected the effect. Recover just its
    // index, rejecting a record that the checked selection cannot produce.
    pub(super) fn text(m: &Memory, graphics: usize, record: usize) -> Option<Self> {
        let index = if record == m.at(DEFAULT_EFFECT) {
            -1
        } else {
            let offset = record.checked_sub(graphics.checked_add(EFFECTS)?)?;
            if !offset.is_multiple_of(EFFECT_SIZE) {
                return None;
            }
            (offset / EFFECT_SIZE).try_into().ok()?
        };
        Self::checked(m, graphics, index, false)
    }
}

pub(super) struct Backend {
    memory: Memory,
    graphics: usize,
    context: usize,
    fill: unsafe extern "C" fn(usize, usize, *const u32, i32),
    upload_constants: unsafe extern "C" fn(usize, usize, u32, u32, u32, i32),
    bind_texture: unsafe extern "C" fn(usize, u32, *const *const Texture, u32, u32, *const usize),
    set_blend: unsafe extern "C" fn(usize, usize),
    set_shaders: unsafe extern "C" fn(usize, usize),
    write: unsafe extern "C" fn(usize, usize, *const u32, u32, u32, u32),
    bind_vertices: unsafe extern "C" fn(usize, u32, *const *const VertexBuffer, u32, usize, usize),
    topology: unsafe extern "C" fn(usize, u32),
    draw: unsafe extern "C" fn(usize, u32, u32),
    bind_indices: unsafe extern "C" fn(usize, *const IndexBuffer),
    draw_indexed: unsafe extern "C" fn(usize, u32, u32, u32),
}

impl Backend {
    pub(super) fn new(m: &Memory, target: &Target) -> Self {
        // Resolve each checked slot once per list, after hooks are installed.
        unsafe {
            Self {
                memory: *m,
                graphics: target.graphics,
                context: target.context,
                fill: *(m.at(0x1fd11d0usize) as *const _),
                upload_constants: *(m.at(0x1fd11e8usize) as *const _),
                bind_texture: *(m.at(0x1fd11f0usize) as *const _),
                set_blend: *(m.at(0x1fd11d8usize) as *const _),
                set_shaders: *(m.at(0x1fd11a0usize) as *const _),
                write: *(m.at(0x1fd1190usize) as *const _),
                bind_vertices: *(m.at(0x1fd1198usize) as *const _),
                topology: *(m.at(0x1fd1170usize) as *const _),
                draw: *(m.at(0x1fd1208usize) as *const _),
                bind_indices: *(m.at(0x1fd11e0usize) as *const _),
                draw_indexed: *(m.at(0x1fd1168usize) as *const _),
            }
        }
    }

    pub(super) fn submit(&self, packet: &Packet) {
        // A device wait can pump a reset even in the middle of a packet.
        // No argument of the next call may read the old effect table.
        macro_rules! issue {
            ($call:expr) => {{
                $call;
                if !super::current() {
                    return;
                }
            }};
        }
        let effect = packet.effect.record(&self.memory, self.graphics);
        let context = self.context;
        macro_rules! constants {
            ($slot:expr) => {{
                let buffer = *(self.memory.at($slot) as *const usize);
                issue!((self.fill)(context, buffer, packet.constants.as_ptr(), -1));
                issue!((self.upload_constants)(context, buffer, 3, 0, 0, -1));
            }};
        }
        unsafe {
            let samplers = *((effect + 0x20) as *const *const usize);
            if matches!(packet.geometry, Geometry::Text(_)) {
                constants!(TEXT_CONSTANTS);
            }
            issue!((self.bind_texture)(context, 1, &std::ptr::from_ref(&packet.texture), 1, 0, samplers));
            if let Geometry::Sprite { secondary, .. } = &packet.geometry {
                if let Some(texture) = secondary {
                    issue!((self.bind_texture)(context, 1, &std::ptr::from_ref(texture), 1, 5, samplers.add(5)));
                }
                constants!(SPRITE_CONSTANTS);
            }
            issue!((self.set_blend)(context, *((effect + 8) as *const usize)));
            issue!((self.set_shaders)(context, *(effect as *const usize)));
            match &packet.geometry {
                Geometry::Sprite { vertices, .. } => {
                    issue!((self.topology)(context, 4));
                    let quad = *(self.memory.at(SPRITE_QUAD) as *const usize);
                    issue!((self.write)(context, quad, vertices.as_ptr(), 4, 0, 0));
                    issue!((self.bind_vertices)(context, 1, &(quad as *const VertexBuffer), 0, 0, 0));
                }
                // 0x15bd180 tests the count only after all state changes.
                Geometry::Text(None) => return,
                Geometry::Text(Some(mesh)) => {
                    issue!((self.bind_vertices)(context, 1, &std::ptr::from_ref(&mesh.vertices), 0, 0, 0));
                    issue!((self.topology)(context, mesh.topology));
                    if let Some(indices) = &mesh.indices {
                        issue!((self.bind_indices)(context, indices));
                        (self.draw_indexed)(context, 0, 0, 0);
                        return;
                    }
                }
            }
            (self.draw)(context, 0, 0);
        }
    }
}
