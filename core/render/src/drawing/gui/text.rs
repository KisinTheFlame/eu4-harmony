//! Capture text after the game's frame selection and Harmony's pixel
//! correction. Preserve the native shader clock, animation origin, colors
//! and matrix together, even for controls that move between updates.
use super::{backend::Backend, Pose, Target, NO_OP};
use eu4_harmony_core_native::{memory::Memory, objects::TextTexture, points::Point};
use std::cell::Cell;

const MESH: usize = 0x298;
const TRANSFORM_ARG: isize = 0x100;
const CONSTANTS: usize = 0x2349698;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1550971, "49 8b e9", "save the text transform from R9 in RBP"),
        Point::method(TextTexture::CLASS, 0xc0, NO_OP, "empty pre-draw text method"),
        Point::keep(0x1550a91, "4c 8b 0d 00 8c df 00", "text constant buffer").uses(&[CONSTANTS]),
        Point::keep(0x14dc811, "ba 70 00 00 00 48 8b 8f 88 00 00 00 ff d0 48 89 05 72 ce e6 00", "text constant buffer size").uses(&[0x70, CONSTANTS]),
        Point::keep(0x1550ab6, "48 89 6c 24 20 e8 80 0d 00 00", "pass the saved transform as the fifth argument to text mesh preparation"),
        Point::keep(0x1551863, "4d 8b f9 49 8b f0 48 8b fa 48 8b d9 48 83 b9 78 02 00 00 00 75 32", "text buffer, effect, context and node")
            .uses(&[TextTexture::TEXTURE]),
        Point::keep(0x15518b2, "48 8b 95 00 01 00 00 48 8d 4d c0", "text transform argument").uses(&[TRANSFORM_ARG as usize]),
        Point::mid_hook(TextTexture::CONSTANTS_READY, "49 8b d7 48 8b cf", "take the completed text constants before upload", &CAPTURE),
        Point::keep(0x1551aac, "48 8b 46 20", "text sampler array").uses(&[0x20]),
        Point::keep(0x1551ad6, "48 8b 56 08", "text blend state").uses(&[8]),
        Point::keep(0x1551ae3, "48 8b 16", "text shaders"),
        Point::keep(0x1551aef, "48 8d 8b 98 02 00 00 48 8b d7 e8 82 b6 06 00", "submit the text mesh").uses(&[MESH]),
        Point::keep(0x1551afe, "4c 8d 9c 24 c0 01 00 00", "return after text submission"),
        Point::keep(0x15bd18a, "83 39 00 48 8b da 48 8b f9 74 64 33 c0 4c 8d 41 10", "empty mesh check and vertex buffer").uses(&[0x10]),
        Point::keep(0x15bd1b4, "8b 57 20", "mesh topology").uses(&[0x20]),
        Point::keep(0x15bd1c0, "48 8b 57 18 48 8b cb 48 85 d2 74 22", "optional mesh index buffer").uses(&[0x18]),
    ]
}

struct Mesh {
    vertices: usize,
    topology: u32,
    indices: usize,
}

pub(super) struct Packet {
    buffer: usize,
    constants: [u32; 28],
    texture: usize,
    sampler: usize,
    blend: usize,
    shaders: usize,
    mesh: Option<Mesh>,
}

impl Packet {
    fn read(m: &Memory, node: usize, effect: usize, buffer: usize, source: usize) -> Option<Self> {
        if m.u32(buffer).ok()? != 28 {
            return None;
        }
        // Copy every byte the native upload consumes, including the tail
        // after the two time values. Never interpret that tail as floats.
        let mut constants = [0u32; 28];
        let bytes = unsafe { std::slice::from_raw_parts_mut(constants.as_mut_ptr().cast(), size_of::<[u32; 28]>()) };
        m.read_into(source, bytes).ok()?;
        let samplers = m.ptr(effect + 0x20).ok()?;
        let mesh = node + MESH;
        Some(Self {
            buffer,
            constants,
            texture: m.ptr(node + TextTexture::TEXTURE).ok()?,
            sampler: if samplers == 0 { 0 } else { m.ptr(samplers).ok()? },
            blend: m.ptr(effect + 8).ok()?,
            shaders: m.ptr(effect).ok()?,
            mesh: if m.u32(mesh).ok()? == 0 {
                None
            } else {
                Some(Mesh { vertices: m.ptr(mesh + 0x10).ok()?, topology: m.u32(mesh + 0x20).ok()?, indices: m.ptr(mesh + 0x18).ok()? })
            },
        })
    }

    pub(super) fn submit(&self, backend: &Backend) {
        backend.constants(self.buffer, &self.constants);
        backend.texture(self.texture, 0, self.sampler);
        backend.states(self.blend, self.shaders);
        // 0x15bd180 tests the count after all of the above state changes.
        if let Some(mesh) = &self.mesh {
            backend.vertices(mesh.vertices);
            backend.topology(mesh.topology);
            if mesh.indices == 0 {
                backend.draw();
            } else {
                backend.indexed(mesh.indices);
            }
        }
    }
}

thread_local! {
    static TRANSFORM: Cell<usize> = const { Cell::new(0) };
    static READY: Cell<Option<Packet>> = const { Cell::new(None) };
}

pub(super) fn capture(m: &Memory, node: usize, target: &Target, pose: &Pose) -> Option<Packet> {
    // Only this branch can run before the preceding commands have drained:
    // no clock restart, texture creation, scene switch or mesh rebuild.
    if TRANSFORM.get() != 0 || m.u8(node + TextTexture::DIRTY).ok()? != 0 || m.ptr(node + TextTexture::TEXTURE).ok()? == 0 {
        return None;
    }
    // Use the address of this call's pose only as an identity. A nested
    // draw, even of the same text node, has a different transform argument.
    TRANSFORM.set(pose.transform.as_ptr() as usize);
    super::draw_native(node, target, pose);
    TRANSFORM.set(0);
    READY.take()
}

mid_hook! {
    CAPTURE(ctx) -> Native = 0x1551a83, Done = 0x1551afe => {
        let expected = TRANSFORM.get();
        if expected != 0 && expected == unsafe { *(ctx.frame_addr(TRANSFORM_ARG) as *const usize) } {
            // On a failed copy, skip submission here as well. The caller
            // drains the run and retries natively. The only write so far
            // is the idempotent frame selection at node + 0x2c0.
            READY.set(Packet::read(&eu4_harmony_core_native::hooked_memory(), ctx.rbx, ctx.rsi, ctx.r15, ctx.r8));
            Exit::Done
        } else {
            ctx.rdx = ctx.r15;
            ctx.rcx = ctx.rdi;
            Exit::Native
        }
    }
}

// Stand in for the game reaching CAPTURE with its stack constants.
#[cfg(test)]
pub(super) fn test_constants_ready(node: usize, effect: usize, buffer: usize) {
    let words = [0u32; 28];
    READY.set(Packet::read(&Memory { base: 0 }, node, effect, buffer, words.as_ptr() as usize));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn commands_do_not_borrow_the_node_effect_sampler_list_or_native_stack() {
        let m = Memory { base: 0 };
        let buffer = Object::new(4).u32(0, 28);
        let mut expected: [u32; 28] = std::array::from_fn(|i| i as u32);
        expected[24] = 15.25f32.to_bits();
        expected[25] = 10.5f32.to_bits();
        let packet = {
            let node = Object::new(0x300).u64(TextTexture::TEXTURE, 11).u32(MESH, 4).u64(MESH + 0x10, 55).u64(MESH + 0x18, 66).u32(MESH + 0x20, 5);
            let effect = Object::new(0x28).u64(0, 22).u64(8, 33).points_to(0x20, Object::new(8).u64(0, 44));
            let words = expected;
            Packet::read(&m, node.at(), effect.at(), buffer.at(), words.as_ptr() as usize).unwrap()
        };
        assert_eq!(packet.constants, expected);
        assert_eq!(packet.buffer, buffer.at());
        assert_eq!(packet.texture, 11);
        assert_eq!(packet.shaders, 22);
        assert_eq!(packet.blend, 33);
        assert_eq!(packet.sampler, 44);
        let mesh = packet.mesh.unwrap();
        assert_eq!(mesh.vertices, 55);
        assert_eq!(mesh.indices, 66);
        assert_eq!(mesh.topology, 5);
    }

    #[test]
    fn empty_mesh_keeps_state_and_unexpected_constant_count_refuses_capture() {
        let m = Memory { base: 0 };
        let node = Object::new(0x300).u64(TextTexture::TEXTURE, 11);
        let effect = Object::new(0x28).u64(0, 22).u64(8, 33);
        let buffer = Object::new(4);
        let words = [42u32; 28];
        let read = |count: u32| {
            buffer.set(0, &count.to_le_bytes());
            Packet::read(&m, node.at(), effect.at(), buffer.at(), words.as_ptr() as usize)
        };
        assert!(read(29).is_none());
        assert!(read(27).is_none());
        let packet = read(28).unwrap();
        assert!(packet.mesh.is_none());
        assert_eq!(packet.constants, words);
        assert_eq!(packet.texture, 11);
        assert_eq!(packet.shaders, 22);
        assert_eq!(packet.sampler, 0);
    }

    #[test]
    fn animation_restarts_and_missing_textures_stay_native() {
        let m = Memory { base: 0 };
        let mut node = [0u8; 0x300];
        let target = Target { graphics: 0, context: 0 };
        let pose = Pose { transform: [0.; 16], time: 0., state: 1 };
        assert!(capture(&m, node.as_ptr() as usize, &target, &pose).is_none());
        node[TextTexture::TEXTURE] = 1;
        node[TextTexture::DIRTY] = 1;
        assert!(capture(&m, node.as_ptr() as usize, &target, &pose).is_none());
        assert_eq!(node[TextTexture::DIRTY], 1);
    }
}
