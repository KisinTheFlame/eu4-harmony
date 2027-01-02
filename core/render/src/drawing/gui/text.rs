//! Capture text after the game's frame selection and Harmony's pixel
//! correction. Preserve the native shader clock, animation origin, colors
//! and matrix together, even for controls that move between updates.
use super::{
    backend::{Effect, Geometry, Mesh, Packet, TEXT_CONSTANTS},
    resources::{IndexBuffer, Texture, VertexBuffer},
    Pose, Target, NO_OP,
};
use eu4_harmony_core_native::{memory::Memory, objects::TextTexture, points::Point};
use std::cell::Cell;

const MESH: usize = 0x298;
const TRANSFORM_ARG: isize = 0x100;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1550971, "49 8b e9", "save the text transform from R9 in RBP"),
        Point::method(TextTexture::CLASS, 0xc0, NO_OP, "empty pre-draw text method"),
        Point::keep(0x1550a91, "4c 8b 0d 00 8c df 00", "text constant buffer").uses(&[TEXT_CONSTANTS]),
        Point::keep(0x14dc811, "ba 70 00 00 00 48 8b 8f 88 00 00 00 ff d0 48 89 05 72 ce e6 00", "text constant buffer size").uses(&[0x70, TEXT_CONSTANTS]),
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

#[derive(Clone, Copy)]
struct Request {
    transform: usize,
    graphics: usize,
}

impl Request {
    fn read(self, m: &Memory, node: usize, record: usize, buffer: usize, source: usize) -> Option<Packet> {
        if !super::current() {
            return None;
        }
        let effect = Effect::text(m, self.graphics, record)?;
        if m.u32(buffer).ok()? != 28 {
            return None;
        }
        // Copy every byte the native upload consumes, including the tail
        // after the two time values. Never interpret that tail as floats.
        let mut constants = [0u32; 28];
        let bytes = unsafe { std::slice::from_raw_parts_mut(constants.as_mut_ptr().cast(), size_of::<[u32; 28]>()) };
        m.read_into(source, bytes).ok()?;
        let mesh = node + MESH;
        // These wrappers belong to the live text draw and cannot be
        // rewritten or released while the constants hook is running.
        let texture = unsafe { Texture::retain(m, m.ptr(node + TextTexture::TEXTURE).ok()?)? };
        let geometry = if m.u32(mesh).ok()? == 0 {
            None
        } else {
            let vertices = unsafe { VertexBuffer::retain(m, m.ptr(mesh + 0x10).ok()?)? };
            let topology = m.u32(mesh + 0x20).ok()?;
            let indices = m.ptr(mesh + 0x18).ok()?;
            let indices = if indices == 0 { None } else { Some(unsafe { IndexBuffer::retain(m, indices)? }) };
            Some(Mesh { vertices, topology, indices })
        };
        Some(Packet { effect, texture, constants, geometry: Geometry::Text(geometry) })
    }
}

thread_local! {
    static REQUEST: Cell<Option<Request>> = const { Cell::new(None) };
    static READY: Cell<Option<Packet>> = const { Cell::new(None) };
}

pub(super) fn capture(m: &Memory, node: usize, target: &Target, pose: &Pose) -> Option<Packet> {
    // Only this branch can run before the preceding commands have drained:
    // no clock restart, texture creation, scene switch or mesh rebuild.
    if REQUEST.get().is_some() || m.u8(node + TextTexture::DIRTY).ok()? != 0 || m.ptr(node + TextTexture::TEXTURE).ok()? == 0 {
        return None;
    }
    // Use the address of this call's pose only as an identity. A nested
    // draw, even of the same text node, has a different transform argument.
    REQUEST.set(Some(Request { transform: pose.transform.as_ptr() as usize, graphics: target.graphics }));
    super::draw_native(node, target, pose);
    REQUEST.set(None);
    READY.take()
}

mid_hook! {
    CAPTURE(ctx) -> Native = 0x1551a83, Done = 0x1551afe => {
        if let Some(request) = REQUEST.get().filter(|r| r.transform == unsafe { *(ctx.frame_addr(TRANSFORM_ARG) as *const usize) }) {
            // On a failed copy, skip submission here as well. The caller
            // drains the run and retries natively. The only write so far
            // is the idempotent frame selection at node + 0x2c0.
            READY.set(request.read(&eu4_harmony_core_native::hooked_memory(), ctx.rbx, ctx.rsi, ctx.r15, ctx.r8));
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
    READY.set(REQUEST.get().unwrap().read(&Memory { base: 0 }, node, effect, buffer, words.as_ptr() as usize));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    #[test]
    fn commands_keep_constants_and_device_resources_after_the_control_and_wrappers_are_gone() {
        use super::super::resources::TestResource;
        eu4_harmony_core_native::points::register_checked(&super::super::tests::declared());
        let m = Memory { base: 0 };
        let buffer = Object::new(4).u32(0, 28);
        let mut expected: [u32; 28] = std::array::from_fn(|i| i as u32);
        expected[24] = 15.25f32.to_bits();
        expected[25] = 10.5f32.to_bits();
        let texture = TestResource::new();
        let vertices = TestResource::new();
        let indices = TestResource::new();
        let packet = {
            let node = Object::new(0x300)
                .points_to(TextTexture::TEXTURE, Object::new(16).u64(0, texture.at() as u64))
                .u32(MESH, 4)
                .points_to(MESH + 0x10, Object::new(16).u64(0, vertices.at() as u64).u32(8, 20).u32(12, 4))
                .points_to(MESH + 0x18, Object::new(16).u64(0, indices.at() as u64).u32(8, 6))
                .u32(MESH + 0x20, 5);
            let words = expected;
            let graphics = Object::new(0x600);
            let request = Request { graphics: graphics.at(), transform: 0 };
            request.read(&m, node.at(), graphics.at() + 0x580, buffer.at(), words.as_ptr() as usize).unwrap()
        };
        assert_eq!(packet.constants, expected);
        assert!(matches!(&packet.geometry, Geometry::Text(Some(Mesh { topology: 5, indices: Some(_), .. }))));
        assert_eq!((texture.references(), vertices.references(), indices.references()), (2, 2, 2));
        drop(packet);
        assert_eq!((texture.references(), vertices.references(), indices.references()), (1, 1, 1));
    }

    #[test]
    fn empty_mesh_keeps_state_and_unexpected_constant_count_refuses_capture() {
        eu4_harmony_core_native::points::register_checked(&super::super::tests::declared());
        let m = Memory { base: 0 };
        let texture = super::super::resources::TestResource::new();
        let node = Object::new(0x300).points_to(TextTexture::TEXTURE, Object::new(16).u64(0, texture.at() as u64));
        let buffer = Object::new(4);
        let words = [42u32; 28];
        let graphics = Object::new(0x600);
        let read = |count: u32| {
            buffer.set(0, &count.to_le_bytes());
            Request { graphics: graphics.at(), transform: 0 }.read(&m, node.at(), graphics.at() + 0x580, buffer.at(), words.as_ptr() as usize)
        };
        assert!(read(29).is_none());
        assert!(read(27).is_none());
        let packet = read(28).unwrap();
        assert!(matches!(packet.geometry, Geometry::Text(None)));
        assert_eq!(packet.constants, words);
        assert_eq!(texture.references(), 2);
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
