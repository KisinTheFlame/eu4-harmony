//! Ordinary GUI sprites. The type is shared scratch: even a later native
//! draw can depend on the scale, color, frame and quad left by this one.
//! Finish those writes during capture. Only the renderer handles survive
//! until this batch is drained, before the next native draw or reset.
use super::{backend::Backend, Pose, Target, ICON, NO_OP, SPRITE};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;

const TYPE: usize = 0x1d952d8;
const REBUILD: usize = 0x156dd10;
const DEFAULT_EFFECT: usize = 0x242b828;
const QUAD: usize = 0x23495b0;
const CONSTANTS: usize = 0x23495c0;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::method(SPRITE, 0x90, 0x15bd7e0, "restart sprite animation"),
        Point::keep(0x15bd7e0, "f3 0f 11 89 e0 01 00 00 c3", "sprite animation origin").uses(&[0x1e0]),
        Point::keep(0x8d190, "48 8d 41 38 c3", "sprite color getter").uses(&[0x38]),
        Point::keep(0x15bd554, "80 b9 f2 01 00 00 00", "sprite visual state changed").uses(&[0x1f2]),
        Point::keep(0x15bd578, "f3 0f 10 8a b8 25 03 00 ff 90 90 00 00 00", "restart at the graphics clock").uses(&[0x325b8]),
        Point::keep(0x15bd5b3, "48 8b 8f b8 01 00 00 f3 0f 10 8f a8 01 00 00 f3 0f 10 81 a4 00 00 00", "sprite type and rotation").uses(&[0x1b8, 0x1a8, 0xa4]),
        Point::keep(0x15bd5d1, "f3 0f 11 89 a4 00 00 00 c6 81 48 01 00 00 01 48 8b 8f b8 01 00 00 8b 87 e4 01 00 00 89 81 60 02 00 00", "rotation dirties the quad and the node supplies opacity").uses(&[0x148, 0x1e4, 0x260]),
        Point::keep(0x15bd606, "8b 48 08 89 8b c0 00 00 00 0f 10 40 10 0f 11 83 c8 00 00 00 0f b6 40 20 88 83 d8 00 00 00", "copy the node color into the sprite type").uses(&[8, 0xc0, 0x10, 0xc8, 0x20, 0xd8]),
        Point::keep(0x15bd62b, "f3 0f 10 97 ac 01 00 00 f3 0f 10 8f b0 01 00 00", "sprite stretch").uses(&[0x1ac, 0x1b0]),
        Point::keep(0x15bd661, "f3 0f 11 90 34 01 00 00 f3 0f 11 88 38 01 00 00 c6 80 48 01 00 00 01 80 bf fc 01 00 00 00", "stretch dirties the quad before the animation test").uses(&[0x134, 0x138, 0x1fc]),
        Point::keep(0x15bd6a9, "f3 0f 10 87 44 01 00 00", "node scale").uses(&[0x144]),
        Point::keep(0x15bd75c, "8b 47 64", "sprite frame override").uses(&[0x64]),
        Point::keep(0x15bd7b7, "88 87 fd 01 00 00", "remember the previous animation mode").uses(&[0x1fd]),
        Point::keep(0x15bd7c8, "c7 80 60 02 00 00 00 00 80 3f", "restore type opacity").uses(&[0x260]),
        Point::keep(0x1558bc2, "48 8b 8f b0 01 00 00", "image sprite type").uses(&[0x1b0]),
        Point::keep(0x1558bf6, "8b 87 e8 01 00 00 89 81 60 02 00 00", "image opacity").uses(&[0x1e8]),
        Point::keep(0x1558c53, "48 8b 87 18 02 00 00", "image texture override").uses(&[0x218]),
        Point::keep(0x156bab7, "48 8d 05 1a 98 82 00", "ordinary sprite type").uses(&[TYPE]),
        Point::method(TYPE, 0xb8, 0x156cab0, "ordinary sprite effect selection"),
        Point::method(TYPE, 0xe0, REBUILD, "refresh the ordinary sprite quad"),
        Point::keep(REBUILD, "48 8b c4 53 48 81 ec a0 00 00 00 44 8b 99 a8 00 00 00", "rebuild positions and UVs"),
        Point::keep(0x156df24, "f3 41 0f 11 89 40 01 00 00 f3 41 0f 58 d1 f3 41 0f 11 81 44 01 00 00", "store the refreshed UV step").uses(&[0x140, 0x144]),
        Point::keep(0x156e01f, "ff 15 fb 31 a6 00", "check half-pixel offset without changing device state").uses(&[0x1fd1220]),
        Point::keep(0x156caca, "44 8b 99 a0 01 00 00", "default effect index").uses(&[0x1a0]),
        Point::keep(0x156caf3, "44 8b 9b ac 01 00 00 eb 2b 44 8b 9b a4 01 00 00 eb 22 44 8b 9b a8 01 00 00 eb 19 44 8b 9b b0 01 00 00 eb 10 44 8b 9b b8 01 00 00 eb 07 44 8b 9b b4 01 00 00", "sprite effects for states two through seven").uses(&[0x1ac, 0x1a4, 0x1a8, 0x1b0, 0x1b8, 0x1b4]),
        Point::keep(0x156cb94, "f3 ca 56 01 fc ca 56 01 05 cb 56 01 0e cb 56 01 17 cb 56 01 20 cb 56 01", "sprite effect jump table"),
        Point::keep(0x156cb2f, "4c 8d 82 80 05 00 00 48 6b c8 38 4c 03 c1 eb 07 4c 8d 05 e2 ec eb 00", "graphics effect records and fallback").uses(&[0x580, 0x38, DEFAULT_EFFECT]),
        Point::keep(0x156bfea, "80 b9 8c 02 00 00 00 0f 84 86 00 00 00 83 b9 58 02 00 00 ff", "leave lazy load diagnostics to the game").uses(&[0x28c, 0x258]),
        Point::keep(0x156c084, "f3 0f 10 43 3c 80 bf 48 01 00 00 00 75 0b 0f 2e 87 30 01 00 00 7a 02 74 17 f3 0f 11 87 30 01 00 00 48 8b 07 48 8b d6 48 8b cf ff 90 e0 00 00 00", "refresh the quad when dirty or resized").uses(&[0x130, 0x148]),
        Point::keep(0x156c0be, "ff c8 45 33 e4 3b 8f 90 00 00 00 41 0f 43 c4 89 87 3c 01 00 00 8b 85 50 04 00 00 85 c0 75 09 44 89 a7 3c 01 00 00 eb 0a 7e 08 ff c8 89 87 3c 01 00 00", "select and override the sprite frame").uses(&[0x90, 0x13c]),
        Point::keep(0x156c113, "0f 10 4b 30 0f 11 4d 70 f3 0f 10 05 e1 54 85 00 f3 0f 11 45 7c 48 8d 55 40 48 8d 8d d0 01 00 00 e8 f8 82 cc ff", "replace scale with one before transposing the transform"),
        Point::keep(0x156c152, "48 8b 57 48 48 81 c2 98 04 00 00", "sprite projection matrix").uses(&[0x48, 0x498]),
        Point::keep(0x156c138, "f3 0f 10 8f a4 00 00 00 0f 57 c0 0f 2e c8 0f 8a 5e 01 00 00 0f 85 58 01 00 00", "rotation selects a different matrix product").uses(&[0xa4]),
        Point::keep(0x12343c0, "48 8b 41 20 4c 8b 51 10 f3 42 0f 10 5c 88 10 43 0f 10 44 82 10 f3 42 0f 10 0c 88 f3 42 0f 10 54 88 20 0f c6 db 00 0f 59 d8 43 0f 10 04 82 0f c6 c9 00 0f 59 c8 43 0f 10 44 82 20 0f c6 d2 00 0f 58 d9 0f 59 d0 f3 42 0f 10 4c 88 30 48 8b c2 43 0f 10 44 82 30 0f c6 c9 00 0f 58 da 0f 59 c8 0f 58 d9 0f 11 1a c3", "unrotated matrix product and addition order"),
        Point::keep(0x156c7e0, "4c 8d 87 d8 01 00 00 49 83 38 00 0f 84 8d 02 00 00", "default texture or no draw").uses(&[0x1d8]),
        Point::keep(0x156c7f9, "49 8b 46 20 48 89 44 24 28 44 89 64 24 20 48 8b ce ff 15 e0 49 a6 00", "sprite sampler array").uses(&[0x20]),
        Point::keep(0x156c810, "4c 8d 87 e0 01 00 00 49 83 38 00 74 26 49 8b 46 20 48 83 c0 28 48 89 44 24 28 c7 44 24 20 05 00 00 00 ba 01 00 00 00 44 8b ca 48 8b ce ff 15 ad 49 a6 00", "optional texture at sampler five").uses(&[0x1e0, 0x28]),
        Point::keep(0x156c843, "f3 0f 10 9f d4 00 00 00 f3 0f 59 9f 60 02 00 00", "multiply alpha by node opacity").uses(&[0xd4, 0x260]),
        Point::keep(0x156c8b3, "48 8d 8f 40 01 00 00", "frame UV step").uses(&[0x140]),
        Point::keep(0x156c99f, "f3 41 0f 10 87 b8 25 03 00 f3 0f 11 85 e0 00 00 00 f3 0f 10 8d 38 04 00 00 f3 0f 11 8d e4 00 00 00", "current and animation start times"),
        Point::keep(0x14dc765, "ba 70 00 00 00 48 89 05 d7 cd e6 00 48 8b 05 a0 4a af 00 ff d0 48 8b 8f 88 00 00 00 ba a0 00 00 00 48 89 05 33 ce e6 00", "sprite constant buffer size").uses(&[0x70, CONSTANTS]),
        Point::keep(0x156e8d3, "41 b9 14 00 00 00 c6 44 24 20 01 48 8b 88 88 00 00 00 45 8d 41 f0 41 ff d2 48 89 05 bd ac dd 00", "sprite quad allocation").uses(&[0x14, QUAD]),
        Point::keep(0x156c9cd, "48 8b 15 ec cb dd 00 48 8b ce ff 15 f3 47 a6 00", "fill shared sprite constants").uses(&[CONSTANTS]),
        Point::keep(0x156ca3f, "48 8b 15 6a cb dd 00", "update the shared sprite quad").uses(&[QUAD]),
        Point::keep(0x156ca01, "49 8b 56 08 48 8b ce ff 15 ca 47 a6 00 49 8b 16 48 8b ce ff 15 86 47 a6 00 ba 04 00 00 00 48 8b ce ff 15 48 47 a6 00 4c 8d 87 e0 00 00 00", "sprite effect, topology and vertices").uses(&[8, 0xe0]),
    ];
    for class in [SPRITE, ICON] {
        points.push(Point::method(class, 0xc0, NO_OP, "empty pre-draw sprite method"));
        points.push(Point::method(class, 0x1f8, 0x8d190, "node color for a sprite"));
    }
    points
}

struct Texture {
    handle: usize,
    sampler: usize,
}

pub(super) struct Packet {
    texture: Texture,
    secondary: Texture,
    shader: usize,
    blend: usize,
    buffer: usize,
    quad: usize,
    constants: [u32; 28],
    vertices: [u32; 20],
}

impl Packet {
    pub(super) fn submit(&self, device: &Backend) {
        device.texture(self.texture.handle, 0, self.texture.sampler);
        if self.secondary.handle != 0 {
            device.texture(self.secondary.handle, 5, self.secondary.sampler);
        }
        device.constants(self.buffer, &self.constants);
        device.states(self.blend, self.shader);
        device.topology(4);
        device.upload(self.quad, &self.vertices);
        device.vertices(self.quad);
        device.draw();
    }
}

fn effect_offset(state: u16) -> usize {
    match state {
        2 => 0x1ac,
        3 => 0x1a4,
        4 => 0x1a8,
        5 => 0x1b0,
        6 => 0x1b8,
        7 => 0x1b4,
        _ => 0x1a0,
    }
}

fn frame(state: u16, count: u32, explicit: i32) -> i32 {
    match explicit {
        0 => 0,
        1.. => explicit - 1,
        _ => {
            let index = u32::from(state).wrapping_sub(1);
            if index < count {
                index as i32
            } else {
                0
            }
        }
    }
}

// 0x1234430 transposes the transform, then 0x12343c0 broadcasts one
// column at a time. Keep the four mulps and three addps in native order.
fn project(mut world: [f32; 16], projection: [f32; 16]) -> [u32; 16] {
    world[15] = 1.0;
    std::array::from_fn(|i| {
        let row = i & !3;
        let col = i & 3;
        (world[row + 1] * projection[col + 4] + world[row] * projection[col] + world[row + 2] * projection[col + 8] + world[row + 3] * projection[col + 12])
            .to_bits()
    })
}

struct Sources {
    buffer: usize,
    quad: usize,
    default_effect: usize,
    rebuild: unsafe extern "C" fn(usize, usize),
}

pub(super) fn capture(m: &Memory, node: usize, target: &Target, pose: &Pose) -> Option<Packet> {
    let sources = Sources {
        buffer: m.ptr(m.at(CONSTANTS)).ok()?,
        quad: m.ptr(m.at(QUAD)).ok()?,
        default_effect: m.at(DEFAULT_EFFECT),
        rebuild: unsafe { std::mem::transmute::<usize, unsafe extern "C" fn(usize, usize)>(m.at(REBUILD)) },
    };
    // This is the game's current draw list entry. Like the original +0x58
    // method we own the node and its writable type for this invocation.
    unsafe { sources.extract(m, node, target, pose) }
}

impl Sources {
    unsafe fn extract(&self, m: &Memory, node: usize, target: &Target, pose: &Pose) -> Option<Packet> {
        // Reject before changing either object. The image class has no
        // stretch or animation flags and can supply its own texture.
        let class = m.ptr(node).ok()?.checked_sub(m.base)?;
        let sprite = match class {
            SPRITE if m.u8(node + 0x1fc).ok()? == 0 => m.ptr(node + 0x1b8).ok()?,
            ICON => m.ptr(node + 0x1b0).ok()?,
            _ => return None,
        };
        if m.ptr(sprite).ok()?.checked_sub(m.base)? != TYPE
            || f32::from_bits(m.u32(node + 0x1a8).ok()?) != 0.0
            || (m.u8(sprite + 0x28c).ok()? != 0 && m.i32(sprite + 0x258).ok()? == -1)
        {
            return None;
        }
        let override_texture = if class == ICON { m.ptr(node + 0x218).ok()? } else { 0 };
        let handle = if override_texture != 0 { override_texture } else { m.ptr(sprite + 0x1d8).ok()? };
        if handle == 0 || m.u32(self.buffer).ok()? != 28 || super::super::vertices::capacity(m, self.quad, 20).ok()? != 80 {
            return None;
        }
        let index = m.i32(sprite + effect_offset(pose.state)).ok()?;
        let effect = if index < 0 { self.default_effect } else { target.graphics + 0x580 + index as usize * 0x38 };
        let secondary = m.ptr(sprite + 0x1e0).ok()?;
        let samplers = m.ptr(effect + 0x20).ok()?;
        if secondary != 0 && samplers == 0 {
            return None;
        }
        let texture = Texture { handle, sampler: if samplers == 0 { 0 } else { m.ptr(samplers).ok()? } };
        let secondary = Texture { handle: secondary, sampler: if secondary == 0 { 0 } else { m.ptr(samplers.checked_add(0x28)?).ok()? } };
        let shader = m.ptr(effect).ok()?;
        let blend = m.ptr(effect + 8).ok()?;
        let graphics = m.ptr(sprite + 0x48).ok()?;
        let mut matrix = [0; 64];
        m.read_into(graphics + 0x498, &mut matrix).ok()?;
        let projection = std::array::from_fn(|i| f32::from_le_bytes(matrix.as_chunks::<4>().0[i]));
        let now = f32::from_bits(m.u32(target.graphics + 0x325b8).ok()?);
        let frame = frame(pose.state, m.u32(sprite + 0x90).ok()?, m.i32(node + 0x64).ok()?);
        // The native 112-byte upload writes through the two times at
        // +0x60 and +0x64. Zero the final two uninitialized stack words.
        let mut constants = [0; 28];
        constants[..16].copy_from_slice(&project(pose.transform, projection));

        // The remaining accesses exactly cover the live node and type's
        // draw fields. No fallible checks or fallback past the first store.
        // The checked +0xe0 method only rebuilds this type's quad and UVs.
        unsafe {
            let mut time = pose.time;
            if class == SPRITE {
                if *((node + 0x1f2) as *const u8) != 0 {
                    time = now;
                    *((node + 0x1e0) as *mut f32) = now;
                    *((node + 0x1f2) as *mut u8) = 0;
                }
                *((node + 0x1fd) as *mut u8) = 0;
                let stretch = *((node + 0x1ac) as *const [f32; 2]);
                if *((sprite + 0x134) as *const [f32; 2]) != stretch {
                    *((sprite + 0x134) as *mut [f32; 2]) = stretch;
                    *((sprite + 0x148) as *mut u8) = 1;
                }
            }
            if *((sprite + 0xa4) as *const f32) != 0.0 {
                *((sprite + 0xa4) as *mut f32) = *((node + 0x1a8) as *const f32);
                *((sprite + 0x148) as *mut u8) = 1;
            }
            let color = node + 0x38;
            let rgba = *((color + 0x10) as *const [f32; 4]);
            *((sprite + 0xc0) as *mut u32) = *((color + 8) as *const u32);
            *((sprite + 0xc8) as *mut [f32; 4]) = rgba;
            *((sprite + 0xd8) as *mut u8) = *((color + 0x20) as *const u8);
            // The quad builder never reads opacity. Apply it only to
            // the captured alpha and leave the shared type at 1.0.
            let opacity = *((node + if class == ICON { 0x1e8 } else { 0x1e4 }) as *const f32);
            *((sprite + 0x260) as *mut f32) = 1.0;
            let scale = *((node + 0x144) as *const f32);
            if *((sprite + 0x148) as *const u8) != 0 || *((sprite + 0x130) as *const f32) != scale {
                *((sprite + 0x130) as *mut f32) = scale;
                (self.rebuild)(sprite, target.context);
            }
            *((sprite + 0x13c) as *mut i32) = frame;
            let [u, v] = *((sprite + 0x140) as *const [f32; 2]);
            let next = frame.wrapping_add(1) as f32;
            let frame = frame as f32;
            constants[16..20].copy_from_slice(&rgba.map(f32::to_bits));
            constants[19] = (rgba[3] * opacity).to_bits();
            constants[20..26].copy_from_slice(&[frame * u, frame * v, next * u, next * v, now, time].map(f32::to_bits));
            let vertices = *((sprite + 0xe0) as *const [u32; 20]);
            Some(Packet { texture, secondary, shader, blend, buffer: self.buffer, quad: self.quad, constants, vertices })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_chooses_effect_independently_of_explicit_frame() {
        assert_eq!([0, 1, 2, 3, 4, 5, 6, 7, 8].map(effect_offset), [0x1a0, 0x1a0, 0x1ac, 0x1a4, 0x1a8, 0x1b0, 0x1b8, 0x1b4, 0x1a0]);
        assert_eq!([0, 1, 2, 3, 4].map(|state| frame(state, 3, -1)), [0, 0, 1, 2, 0]);
        assert_eq!([-2, -1, 0, 1, 7].map(|explicit| frame(3, 3, explicit)), [2, 2, 0, 0, 6]);
    }

    #[test]
    fn projection_preserves_translation_and_native_rounding_order() {
        let world = [1., 1., 1., 1., 0., 1., 0., 0., 0., 0., 1., 0., 10., 8., 0., 2.];
        let matrix = [1e20, 2., 3., 4., -1e20, 6., 7., 8., 0.25, 10., 11., 12., 1., 14., 15., 16.];
        let projected = project(world, matrix).map(f32::from_bits);
        // The first two terms cancel before the smaller ones are added.
        assert_eq!(&projected[..12], &[1.25, 32., 36., 40., -1e20, 6., 7., 8., 0.25, 10., 11., 12.]);
        assert_eq!(&projected[13..], &[82., 101., 120.]);
    }

    unsafe extern "C" fn rebuild(sprite: usize, context: usize) {
        unsafe {
            *((sprite + 0x148) as *mut u8) = 0;
            *((sprite + 0xe0) as *mut [u32; 20]) = [context as u32; 20];
            *((sprite + 0x140) as *mut [f32; 2]) = [0.25, 0.0];
        }
    }

    #[test]
    fn capture_writes_back_once_and_owns_the_quad_across_reuse_by_an_icon() {
        let m = Memory { base: 0 };
        let mut node_data = [0usize; 0x220 / 8];
        let mut type_data = [0usize; 0x290 / 8];
        let mut graphics = vec![0usize; 0x325c0 / 8];
        let node = node_data.as_mut_ptr() as usize;
        let sprite = type_data.as_mut_ptr() as usize;
        let target = Target { graphics: graphics.as_mut_ptr() as usize, context: 7 };
        let samplers = [30usize, 0, 0, 0, 0, 35];
        let quad = [1usize, 20 | (4 << 32)];
        let count = 28u32;
        let sources = Sources { buffer: (&raw const count) as usize, quad: quad.as_ptr() as usize, default_effect: 0, rebuild };
        let pose = Pose { transform: [0.; 16], time: 13., state: 3 };
        let capture = || unsafe { sources.extract(&m, node, &target, &pose) };
        let word = |address, value: usize| m.write(address, &value.to_le_bytes()).unwrap();
        let float = |address, value: f32| m.write(address, &value.to_le_bytes()).unwrap();
        word(node, SPRITE);
        word(node + 0x1b8, sprite);
        word(sprite, TYPE);
        word(sprite + 0x48, target.graphics);
        word(sprite + 0x90, 4);
        word(sprite + 0x1d8, 11);
        word(sprite + 0x1e0, 22);
        word(target.graphics + 0x580 + 0x20, samplers.as_ptr() as usize);
        float(target.graphics + 0x325b8, 17.);
        float(node + 0x54, 0.75);
        float(node + 0x1e4, 0.5);
        float(node + 0x144, 1.5);
        float(node + 0x1ac, 2.);
        m.write(node + 0x64, &(-1i32).to_le_bytes()).unwrap();
        m.write(node + 0x1f2, &[1]).unwrap();
        m.write(node + 0x1fc, &[1, 1]).unwrap();
        assert!(capture().is_none());
        m.write(node + 0x1fc, &[0]).unwrap();
        float(node + 0x1a8, 0.5);
        assert!(capture().is_none());
        assert_eq!(m.u8(node + 0x1f2).unwrap(), 1);
        assert_eq!(m.u8(node + 0x1fd).unwrap(), 1);
        assert_eq!(m.u32(sprite + 0x130).unwrap(), 0);
        float(node + 0x1a8, 0.);
        let first = capture().unwrap();
        assert_eq!(m.u8(node + 0x1f2).unwrap(), 0);
        assert_eq!(m.u8(node + 0x1fd).unwrap(), 0);
        assert_eq!(m.u32(node + 0x1e0).unwrap(), 17f32.to_bits());
        assert_eq!(m.u32(sprite + 0x134).unwrap(), 2f32.to_bits());
        assert_eq!(m.u32(sprite + 0x13c).unwrap(), 2);
        assert_eq!(m.u32(sprite + 0x260).unwrap(), 1f32.to_bits());
        word(node, ICON);
        word(node + 0x1b0, sprite);
        word(node + 0x218, 33);
        float(node + 0x1e8, 1.);
        float(sprite + 0xe0, 9.);
        let second = capture().unwrap();
        assert_eq!(second.vertices[0], 9f32.to_bits());
        assert_eq!(second.texture.handle, 33);
        assert_eq!(second.constants[19], 0.75f32.to_bits());
        assert_eq!(second.constants[25], 13f32.to_bits());
        assert_eq!(first.vertices, [7; 20]);
        assert_eq!((first.texture.handle, first.texture.sampler), (11, 30));
        assert_eq!((first.secondary.handle, first.secondary.sampler), (22, 35));
        assert_eq!(&first.constants[19..26], &[0.375, 0.5, 0., 0.75, 0., 17., 17.].map(f32::to_bits));
    }
}
