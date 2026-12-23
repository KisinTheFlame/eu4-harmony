//! Collect province candidates before the camera can discard a marker.
//! Keep the native fog, discovery, stack selection and retirement paths.
//! Repeated draws select a view from the same geometry for meshes and icons.
use super::super::map::{SHAPES, SHAPE_SIZE};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    mid_hook::MidContext,
    objects::{Province as NativeProvince, ProvinceGeometry, World},
    points::Point,
};

const MAP_DATA: usize = 0x30;
const FRAME_SHAPES: usize = 0xd0;
const FRAME_WORLD: usize = 0xd8;
const FRAME_CITIES: usize = 0x168;
const CITY_ARGUMENT: usize = 0x40;
const FOG_ARGUMENT: usize = 0x38;
pub(in crate::drawing) const CITY_SETTING: usize = 0x142;
pub(in crate::drawing) const MARKERS: usize = 0x70;
pub(in crate::drawing) const MARKER_COUNT: usize = 0x7c;
pub(in crate::drawing) const MARKER_SIZE: usize = 0x1400;
pub(in crate::drawing) const MARKER_STATE: usize = 0x13f8;
pub(in crate::drawing) const FIRST_ENTITY: usize = 8;
pub(in crate::drawing) const UNITS: usize = 0x1e0;
pub(in crate::drawing) const UNIT_COUNT: usize = 21;
pub(in crate::drawing) const SELECTION: usize = 0x288;
const ENTITY_COUNT: usize = (UNITS - FIRST_ENTITY) / 8 + UNIT_COUNT;
const SPECIAL_ICON: u8 = 0x20;
const CENTER: usize = 0xa0;
const BOUNDS: usize = 0x154;
const EYE: usize = 0x180;
const PLANES: usize = 0x1b8;
const HEIGHT: usize = 0x1dc18ac;
const REFERENCE: usize = 0x1dc1840;
const RANGE: usize = 0x1dc1994;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10a7abf,"48 8b 05 b2 83 29 01 48 89 84 24 d8 00 00 00","world retained by the marker pass").uses(&[FRAME_WORLD]),
        Point::keep(0x10a7b65,"0f b6 80 42 01 00 00 88 84 24 68 01 00 00","city setting in the marker pass").uses(&[CITY_SETTING,FRAME_CITIES]),
        Point::keep(0x10a7dc3,"48 8b 46 30 48 05 c0 06 00 00 48 89 84 24 d0 00 00 00","marker projection shape vector").uses(&[MAP_DATA,SHAPES,FRAME_SHAPES]),
        Point::keep(0x10a7dfb,"48 63 46 7c","number of province markers").uses(&[MARKER_COUNT]),
        Point::keep(0x10a7e18,"45 8b c1 4c 89 4c 24 78 48 c7 84 24 88 00 00 00 30 02 00 00 b9 00 14 00 00","province index, shape and marker strides").uses(&[SHAPE_SIZE,MARKER_SIZE]),
        Point::keep(0x10a7e40,"47 0f b6 6c c4 06 45 84 ed 74 0d 43 80 7c c4 05 00 75 05 41 b7 01 eb 03 45 32 ff","province marker visibility and distance flags"),
        Point::keep(0x10a7e5b,"4c 8b 76 70 4c 03 f1","province marker base and offset").uses(&[MARKERS]),
        Point::mid_hook(0x10a7e62,"41 8b 8e f8 13 00 00","collect province candidates before camera rejection",&SHAPE).uses(&[MARKER_STATE]),
        Point::keep(0x10a7e69,"8b c1 c1 e8 06 24 01 c1 e9 05 80 e1 01 44 0a f8","forced province marker update from bit six"),
        Point::keep(0x10a7ec8,"48 8b 84 24 d0 00 00 00 48 8b 00 48 8b 8c 24 88 00 00 00","province shape base and offset"),
        Point::keep(0x10a7edb,"0f b6 94 01 28 02 00 00","province fog byte").uses(&[ProvinceGeometry::TERRAIN]),
        Point::keep(0x10a7ee3,"c0 ea 02 80 e2 01 f3 43 0f 10 04 c4 43 0f b6 44 c4 04 48 8b ac c4 b8 00 00 00","province marker's chosen camera view"),
        Point::keep(0x10a7f22,"49 63 c1 4c 69 c8 10 2e 00 00 48 8b 84 24 d8 00 00 00 4c 03 88 a8 1c 00 00","province storage indexed in marker order").uses(&[NativeProvince::SIZE,FRAME_WORLD,World::PROVINCES]),
        Point::keep(0x10a7f4a,"48 89 6c 24 58","pass the view to the province marker update"),
        Point::mid_hook(0x10a7f61,"88 4c 24 40 88 54 24 38","prepare city detail independently of distance and preserve fog",&CITY).uses(&[CITY_ARGUMENT,FOG_ARGUMENT]),
        Point::keep(0x10a7f6f,"44 88 7c 24 28 48 89 5c 24 20 4c 8b c6 48 8b d0 49 8b ce e8 f9 98 27 00","pass marker activity to the province update"),
        Point::keep(0x10a7f87,"49 8d 7e 08 be 3b 00 00 00","first 59 marker entities").uses(&[FIRST_ENTITY, ENTITY_COUNT - UNIT_COUNT]),
        Point::keep(0x10a7fab,"49 8b 86 90 02 00 00 49 2b 86 88 02 00 00","marker selection vector").uses(&[SELECTION,SELECTION+8]),
        Point::keep(0x1327095,"49 8b 88 50 03 00 00","unit list for land and naval stacks").uses(&[NativeProvince::UNITS]),
        Point::keep(0x13271a8,"49 8d 9c 24 e0 01 00 00 41 be 15 00 00 00","unit entities cleared under fog").uses(&[UNITS,UNIT_COUNT]),
        Point::keep(0x1329da9,"f6 81 28 02 00 00 08","land eligible for trade good icons").uses(&[ProvinceGeometry::TERRAIN, ProvinceGeometry::LAND as usize]),
        Point::keep(0x132b56c,"f6 81 28 02 00 00 20","other terrain eligible for province icons").uses(&[ProvinceGeometry::TERRAIN, SPECIAL_ICON as usize]),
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
    SHAPE(ctx) -> Native = 0x10a7e69 => {
        // Replay mov ecx, [r14+0x13f8]. The native code still consumes
        // the forced (6) and previously active (5) bits itself.
        ctx.rcx = unsafe { ((ctx.r14 + MARKER_STATE) as *const u32).read_unaligned() as usize };
        if super::super::on_main() && super::super::recording_icons() {
            collect(ctx);
        }
        Exit::Native
    }
}

// The shape job has joined. Its arrays, and the marker and province at
// this same index, live for the entire native loop on the world owner.
fn collect(ctx: &mut MidContext) {
    let mut state = super::state();
    let Some(capture) = state.capture.as_mut() else { return };
    let index = ctx.r8;
    let shape = unsafe {
        let shapes = *(ctx.stack_addr(FRAME_SHAPES as isize) as *const usize);
        *(shapes as *const usize) + index * SHAPE_SIZE
    };
    let province = unsafe {
        Province {
            center: ((shape + CENTER) as *const [i16; 2]).read_unaligned(),
            bounds: ((shape + BOUNDS) as *const [i32; 4]).read_unaligned(),
            forced: ctx.rcx & 0x40 != 0,
        }
    };
    capture.province = Some(province);
    if index == 1 {
        state.provinces.clear();
        state.provinces.push(Province::default());
    }
    state.provinces.push(province);
    if ctx.r15 as u8 == 0 && !province.forced {
        // Never qualify a unit here. Even under fog the original pass
        // must inspect routes, the viewer, selection and combat, and
        // retire stale representatives after the last unit has left.
        let flags = unsafe { *((shape + ProvinceGeometry::TERRAIN) as *const u8) };
        let world = unsafe { *(ctx.stack_addr(FRAME_WORLD as isize) as *const usize) };
        let provinces = unsafe { *((world + World::PROVINCES) as *const usize) };
        if flags & (ProvinceGeometry::LAND | SPECIAL_ICON) != 0 || unsafe { has_units_or_graphics(provinces + index * NativeProvince::SIZE, ctx.r14) } {
            ctx.r15 = (ctx.r15 & !0xff) | 1;
        }
    }
}

// SAFETY: called only at the checked marker loop with its current index.
unsafe fn has_units_or_graphics(province: usize, marker: usize) -> bool {
    unsafe {
        *((province + NativeProvince::UNITS) as *const usize) != 0
            || *((marker + SELECTION) as *const usize) != *((marker + SELECTION + 8) as *const usize)
            || std::slice::from_raw_parts((marker + FIRST_ENTITY) as *const usize, ENTITY_COUNT).iter().any(|&ptr| ptr != 0)
    }
}

mid_hook! {
    CITY(ctx) -> Native = 0x10a7f69 => {
        // Keep the settings gate and the native land, discovery and map
        // mode checks in 0x1321880. Only the city detail request changes.
        let mut detail = ctx.rcx as u8;
        if detail == 0 && ctx.r15 as u8 != 0 && super::super::on_main() && super::super::recording_icons() && super::state().capture.is_some() {
            detail = unsafe { *(ctx.stack_addr(FRAME_CITIES as isize) as *const u8) };
        }
        unsafe {
            *(ctx.stack_addr(CITY_ARGUMENT as isize) as *mut u8) = detail;
            *(ctx.stack_addr(FOG_ARGUMENT as isize) as *mut u8) = ctx.rdx as u8;
        }
        Exit::Native
    }
}

pub(in crate::drawing) fn refresh_provinces_from_map(m: &Memory, map: usize) -> Result<Vec<Province>> {
    let count = m.u32(map + MARKER_COUNT)? as usize;
    if count > eu4_harmony_core_native::containers::MOST {
        return Err("too many province markers".into());
    }
    let mut values = vec![Province::default(); count];
    for (i, p) in values.iter_mut().enumerate().skip(1) {
        *p = Province::read(m, map, i)?;
    }
    super::state().provinces.clone_from(&values);
    Ok(values)
}
pub(in crate::drawing) fn marker_provinces() -> Vec<Province> {
    std::mem::take(&mut super::state().provinces)
}

#[derive(Clone, Copy, Debug, Default)]
pub(in crate::drawing) struct Province {
    pub center: [i16; 2],
    pub bounds: [i32; 4],
    pub forced: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(in crate::drawing) struct Frustum {
    pub eye: [f32; 3],
    pub planes: [[f32; 4]; 4],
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
        self.intersects_box([x as f32, 0., z as f32], [x.wrapping_add(w) as f32, 70., z.wrapping_add(h) as f32])
    }

    pub fn intersects_box(&self, min: [f32; 3], max: [f32; 3]) -> bool {
        self.planes.iter().all(|&[nx, ny, nz, d]| {
            let px = if nx > 0.0 { min[0] } else { max[0] };
            let py = if ny > 0.0 { min[1] } else { max[1] };
            let pz = if nz > 0.0 { min[2] } else { max[2] };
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::drawing) struct Projection {
    pub view: usize,
    pub intersects: bool,
    pub near: bool,
    pub distance_squared: f32,
}

impl Province {
    pub fn read(m: &Memory, map: usize, index: usize) -> Result<Self> {
        if index == 0 || index >= m.i32(map + MARKER_COUNT)?.max(0) as usize {
            return Err("invalid province marker index".into());
        }
        let shape = m.ptr(m.ptr(map + MAP_DATA)? + SHAPES)? + index * SHAPE_SIZE;
        let marker = m.ptr(map + MARKERS)? + index * MARKER_SIZE;
        let center = m.u32(shape + CENTER)?;
        let mut bytes = [0; 16];
        m.read_into(shape + BOUNDS, &mut bytes)?;
        Ok(Self {
            center: [center as i16, (center >> 16) as i16],
            bounds: std::array::from_fn(|i| i32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap())),
            forced: m.u8(marker + MARKER_STATE)? & 0x40 != 0,
        })
    }

    // Mirror 0x10a77a0. Distance starts with the first active view, even
    // if clipped. Once a visible view is found only a closer visible view
    // replaces it. Passing the range test latches for the entire job.
    pub fn project<'a>(&self, views: impl Iterator<Item = (usize, &'a Frustum)>) -> Projection {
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
        Projection { view: best.unwrap_or(0), intersects: best.is_some(), near, distance_squared: distance }
    }

    pub fn choose<'a>(&self, views: impl Iterator<Item = (usize, &'a Frustum)>) -> Option<usize> {
        let projection = self.project(views);
        (self.forced || (projection.near && projection.intersects)).then_some(projection.view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sea_candidates_include_new_fleets_and_the_last_stale_model_or_ring() {
        let mut province = vec![0usize; NativeProvince::SIZE / 8];
        let mut marker = vec![0usize; MARKER_SIZE / 8];
        let needed = |province: &[usize], marker: &[usize]| unsafe { has_units_or_graphics(province.as_ptr() as usize, marker.as_ptr() as usize) };
        assert!(!needed(&province, &marker));
        province[NativeProvince::UNITS / 8] = 1;
        assert!(needed(&province, &marker));
        province[NativeProvince::UNITS / 8] = 0;
        for offset in [FIRST_ENTITY, UNITS, UNITS + 8 * (UNIT_COUNT - 1), SELECTION + 8] {
            marker[offset / 8] = 1;
            assert!(needed(&province, &marker));
            marker[offset / 8] = 0;
        }
        marker[SELECTION / 8] = 1;
        marker[SELECTION / 8 + 1] = 1;
        assert!(!needed(&province, &marker));
    }

    #[test]
    fn shape_read_for_an_early_map_icon_keeps_the_marker_index_and_signed_coordinates() {
        let mut shapes = vec![0u8; SHAPE_SIZE * 2];
        let mut markers = vec![0u8; MARKER_SIZE * 2];
        let mut map = [0usize; 16];
        let mut data = vec![0usize; SHAPES / 8 + 1];
        data[SHAPES / 8] = shapes.as_ptr() as usize;
        map[MAP_DATA / 8] = data.as_ptr() as usize;
        map[MARKERS / 8] = markers.as_ptr() as usize;
        map[MARKER_COUNT / 8] = 2usize << 32;
        let map = map.as_ptr() as usize;
        let m = Memory { base: 0 };
        shapes[SHAPE_SIZE + CENTER..SHAPE_SIZE + CENTER + 4].copy_from_slice(&[0xf9, 0xff, 18, 0]);
        shapes[SHAPE_SIZE + BOUNDS..SHAPE_SIZE + BOUNDS + 4].copy_from_slice(&(-13i32).to_le_bytes());
        markers[MARKER_SIZE + MARKER_STATE] = 1 << 6;
        let shape = Province::read(&m, map, 1).unwrap();
        assert_eq!(shape.center, [-7, 18]);
        assert_eq!(shape.bounds, [-13, 0, 0, 0]);
        assert!(shape.forced);
        assert!(Province::read(&m, map, 0).is_err());
        assert!(Province::read(&m, map, 2).is_err());
    }

    #[test]
    fn a_jump_to_the_right_copy_recomputes_distance_without_changing_the_candidate() {
        let shape = Province { center: [4, 10], bounds: [0, 0, 8, 20], forced: false };
        let mut main = Frustum { eye: [5600., 19., 10.], ..Default::default() };
        main.planes[0] = [-1., 0., 0., 9.];
        let right = Frustum { eye: [7., 27., 10.], ..Default::default() };
        assert_eq!(shape.choose([(0, &main)].into_iter()), None);
        let result = shape.project([(0, &main), (2, &right)].into_iter());
        assert_eq!(result, Projection { view: 2, intersects: true, near: true, distance_squared: 25. });
        assert_eq!(shape.choose([(0, &main)].into_iter()), None);
    }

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
