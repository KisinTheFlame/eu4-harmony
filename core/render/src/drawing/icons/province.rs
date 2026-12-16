//! The marker job chooses a camera for a province before the unit update.
//! Keep only that shape's input values. A repeated frame can cross the
//! seam without a province pointer, marker pointer or live visibility list.
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{memory::Memory, points::Point};

const CENTER: usize = 0xa0;
const BOUNDS: usize = 0x154;
const FLAGS: usize = 0x228;
const MARKER_STATE: usize = 0x13f8;
const EYE: usize = 0x180;
const PLANES: usize = 0x1b8;
const HEIGHT: usize = 0x1dc18ac;
const REFERENCE: usize = 0x1dc1840;
const RANGE: usize = 0x1dc1994;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10a7e40,"47 0f b6 6c c4 06 45 84 ed 74 0d 43 80 7c c4 05 00 75 05 41 b7 01 eb 03","province marker visibility and distance flags"),
        Point::keep(0x10a7e5b,"4c 8b 76 70 4c 03 f1 41 8b 8e f8 13 00 00 8b c1 c1 e8 06 24 01 c1 e9 05 80 e1 01 44 0a f8","forced province marker update from bit six").uses(&[MARKER_STATE]),
        Point::keep(0x10a7ec8,"48 8b 84 24 d0 00 00 00 48 8b 00 48 8b 8c 24 88 00 00 00","province shape base and offset"),
        Point::mid_hook(0x10a7edb,"0f b6 94 01 28 02 00 00","capture province shape before updating its map icons",&SHAPE).uses(&[FLAGS]),
        Point::keep(0x10a7ee3,"c0 ea 02 80 e2 01 f3 43 0f 10 04 c4 43 0f b6 44 c4 04 48 8b ac c4 b8 00 00 00","province marker's chosen camera view"),
        Point::keep(0x10a7f4a,"48 89 6c 24 58","pass the view to the province marker update"),
        Point::keep(0x10a7f6f,"44 88 7c 24 28 48 89 5c 24 20 4c 8b c6 48 8b d0 49 8b ce e8 f9 98 27 00","pass marker activity to the province update"),
        Point::keep(0x1323470,"80 bd b8 01 00 00 00 74 39","unit updates require an active province marker"),
        Point::keep(HEIGHT,"00 00 8c 42","province culling height"),
        Point::keep(REFERENCE,"00 00 98 41","province distance reference height"),
        Point::keep(RANGE,"80 82 93 48","province marker distance limit squared"),
        Point::keep(0x10a77d1,"f3 44 0f 10 05 d2 a0 d1 00 45 8b df","province culling height and default view").uses(&[HEIGHT]),
        Point::keep(0x10a781a,"f3 44 0f 10 35 71 a1 d1 00 44 0f 29 7c 24 20 f3 44 0f 10 3d 0e a0 d1 00","province marker distance and reference height").uses(&[RANGE,REFERENCE]),
        Point::keep(0x10a7866,"8b 97 54 01 00 00 8b 8f 58 01 00 00 8b 87 5c 01 00 00 03 c2","province shape rectangle and right edge").uses(&[BOUNDS,BOUNDS+4,BOUNDS+8]),
        Point::keep(0x10a788f,"8b 87 60 01 00 00 03 c1","province shape rectangle height").uses(&[BOUNDS+12]),
        Point::keep(0x10a78bd,"0f bf 87 a0 00 00 00 0f 57 c0 f3 0f 10 91 80 01 00 00 49 8b 0c 1a f3 0f 2a c0 0f bf 87 a2 00 00 00 f3 44 0f 10 a1 84 01 00 00 f3 0f 10 89 88 01 00 00 f3 45 0f 5c e7 f3 0f 5c d0 48 81 c1 bc 01 00 00","province center, camera eye and first culling plane").uses(&[CENTER,CENTER+2,EYE,EYE+4,EYE+8,PLANES+4]),
        Point::keep(0x10a7909,"f3 44 0f 59 25 82 24 cf 00 f3 0f 5c c8 f3 0f 59 d2 f3 45 0f 59 e4 f3 0f 59 c9 f3 44 0f 58 e2 f3 44 0f 58 e1","squared province distance with half-height weight"),
        Point::keep(0x10a7930,"f3 44 0f 10 49 fc 44 0f 2f cb f3 0f 10 29 f3 0f 10 49 04","province plane normal starts four bytes before the plane cursor"),
        Point::keep(0x10a79b1,"f3 0f 59 c5 f3 41 0f 59 e1 f3 0f 59 d1 f3 0f 58 c4 f3 0f 58 c2 f3 0f 58 41 08 0f 2f c3 77 2c 48 ff c0 48 83 c1 10 48 83 f8 04 0f 8c 4f ff ff ff","cull a province against four view planes"),
        Point::keep(0x10a79ee,"45 0f 2f dc 76 12 41 b1 01 44 8b da eb 06 41 0f 2f db 76 04 45 0f 28 dc 45 0f 2f f3 45 0f b6 c0 45 0f 43 c7 ff c2 49 83 c2 08 83 fa 03","retain first view on equal province distance"),
        Point::keep(0x10a7a3b,"44 88 5c e9 04","chosen view in the province result"),
    ]
}

mid_hook! {
    SHAPE(ctx) -> Native = 0x10a7ee3 => {
        let shape = ctx.rcx + ctx.rax;
        // Replay movzx edx, byte ptr [rcx+rax+0x228].
        ctx.rdx = unsafe { *((shape + FLAGS) as *const u8) as usize };
        if super::super::on_main() && super::super::recording_icons() {
            if let Some(capture) = super::state().capture.as_mut() {
                // The marker loop has already read this marker and the worker
                // has projected this same shape. Only the producer borrows them.
                capture.province = Some(unsafe {
                    Province {
                        center: ((shape + CENTER) as *const [i16; 2]).read_unaligned(),
                        bounds: ((shape + BOUNDS) as *const [i32; 4]).read_unaligned(),
                        forced: *((ctx.r14 + MARKER_STATE) as *const u8) & 0x40 != 0,
                    }
                });
            }
        }
        Exit::Native
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Province {
    center: [i16; 2],
    bounds: [i32; 4],
    forced: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Frustum {
    eye: [f32; 3],
    planes: [[f32; 4]; 4],
}

impl Frustum {
    pub fn read(m: &Memory, view: usize) -> Result<Self> {
        let mut bytes = [0; PLANES - EYE + 64];
        m.read_into(view + EYE, &mut bytes)?;
        let value = |i: usize| f32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        Ok(Self { eye: std::array::from_fn(|i| value(i * 4)), planes: std::array::from_fn(|r| std::array::from_fn(|c| value(PLANES - EYE + r * 16 + c * 4))) })
    }

    fn intersects(&self, province: &Province) -> bool {
        let [x, z, w, h] = province.bounds;
        self.planes.iter().all(|&[nx, ny, nz, d]| {
            let px = if nx > 0.0 { x } else { x.wrapping_add(w) } as f32;
            let py = if ny > 0.0 { 0.0 } else { 70.0 };
            let pz = if nz > 0.0 { z } else { z.wrapping_add(h) } as f32;
            py * ny + px * nx + pz * nz + d <= 0.0
        })
    }

    fn distance(&self, province: &Province) -> f32 {
        let dx = self.eye[0] - province.center[0] as f32;
        let dy = (self.eye[1] - 19.0) * 0.5;
        let dz = self.eye[2] - province.center[1] as f32;
        dy * dy + dx * dx + dz * dz
    }
}

impl Province {
    // Mirror 0x10a77a0. Distance starts with the first active view, even
    // if clipped. Once a visible view is found only a closer visible view
    // replaces it. Passing the range test latches for the entire job.
    pub fn choose<'a>(&self, views: impl Iterator<Item = (usize, &'a Frustum)>) -> Option<usize> {
        let mut best = None;
        let mut distance = -1.;
        let mut near = false;
        for (index, view) in views {
            let d = view.distance(self);
            if view.intersects(self) {
                if best.is_none() || d < distance {
                    best = Some(index);
                    distance = d;
                }
            } else if distance < 0. {
                distance = d;
            }
            near |= distance <= 302_100.;
        }
        if self.forced {
            Some(best.unwrap_or(0))
        } else if near {
            best
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sided_wrap_uses_province_distance_after_clipping_and_keeps_the_first_tie() {
        let province = Province { center: [12, 22], bounds: [10, 20, 4, 4], forced: false };
        let left = Frustum { eye: [-8., 19., 22.], ..Default::default() };
        let right = Frustum { eye: [32., 19., 22.], ..Default::default() };
        let mut main = Frustum { eye: [12., 19., 22.], ..Default::default() };
        main.planes[3] = [-1., -1., -1., 108.];
        assert_eq!(province.choose([&main, &left, &right].into_iter().enumerate()), Some(0));
        main.planes[3][3] += 1.;
        assert_eq!(province.choose([&main, &left, &right].into_iter().enumerate()), Some(1));
        main.planes[3] = [1., 1., 1., -29.];
        assert_eq!(province.choose([(0, &main), (2, &right)].into_iter()), Some(2));
        assert_eq!(province.choose([(0, &main)].into_iter()), None);
        assert_eq!(Province { forced: true, ..province }.choose([(0, &main)].into_iter()), Some(0));
    }

    #[test]
    fn a_forced_marker_keeps_the_native_default_and_distance_latches_across_views() {
        let province = Province::default();
        let far = Frustum { eye: [550., 19., 0.], ..Default::default() };
        let mut near = Frustum::default();
        near.planes[0][3] = 1.;
        assert_eq!(province.choose([&far].into_iter().enumerate()), None);
        assert_eq!(province.choose([&near, &far].into_iter().enumerate()), Some(1));
        assert_eq!(Province { forced: true, ..province }.choose([&far].into_iter().enumerate()), Some(0));
    }
}
