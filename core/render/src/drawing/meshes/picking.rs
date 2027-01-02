//! Camera and static terrain only. The native terrain wrapper starts
//! with a world lookup, so use its projection and grid primitives directly.
use crate::{
    drawing::{
        icons::province::Frustum,
        map::{SHAPES, SHAPE_SIZE},
        panels::*,
        staged,
    },
    input::{FrameSize, GameCursor},
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        camera::functions::{LOOK_AT_POSITION, LOOK_FROM, VIEW_RAY},
        gui::globals::SCALE,
        Camera, CameraViews, InGameIdler, Map, ProvinceGeometry,
    },
    points::{GameFunction, Point},
};
use std::collections::{HashMap, HashSet};

const UNPROJECT: GameFunction<3> = GameFunction::at(0x1582060);
const LINE: GameFunction<6> = GameFunction::at(0x1570230);
pub(in crate::drawing) use eu4_harmony_core_native::objects::camera::functions::HEIGHT;
use eu4_harmony_core_native::objects::GuiScene;
pub(in crate::drawing) const HEIGHTS: usize = 0x1d8;
const CENTER: usize = 0x7c;

pub(in crate::drawing) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x129d0cc, "48 8b 00 8b 50 20 41 ff 90 78 02 00 00", "Outliner unit clicks target the location province"),
        Point::keep(0x80fe2e, "48 8b 42 28 4c 8b 89 00 12 00 00 8b 50 7c", "Province focus uses the signed map position").uses(&[CENTER]),
        Point::keep(UNPROJECT, "48 83 ec 28 0f 10 81 10 01 00 00 48 8b c2", "unproject a selection corner"),
        Point::keep(LINE, "40 55 56 57 41 55 41 56 41 57 4c 8b 7c 24 58", "trace terrain grid cells"),
        Point::keep(0x116fbde, "48 8b 05 d3 98 1d 01 48 8b 88 88 04 00 00", "selection viewport").uses(&[SCALE, GuiScene::VIEWPORT]),
        Point::keep(0x10a417e, "49 8b 4d 30 48 81 c1 d8 01 00 00 45 0f bf c3 0f bf d7 e8 ab c3 7e ff", "terrain height grid").uses(&[HEIGHTS]),
        Point::keep(0x10a3e16, "8b 42 28 44 3b c8 7d 1c 44 3b 42 2c 7d 16 41 0f af c0 41 8d 0c 01 48 8b 42 10 0f bf 04 48", "signed province bitmap lookup")
            .uses(&[Map::GRID_WIDTH, Map::GRID_HEIGHT, Map::GRID_IDS]),
        Point::keep(0x10a4fe1, "c7 45 cc 00 00 80 3e", "inset selection bounds by a quarter"),
        Point::keep(0x1dc1540, "cd cc 4c 3e", "height scale"),
        Point::keep(0x1dc1860, "00 00 f0 41", "map drag threshold"),
    ]
}

type Vec3 = [f32; 3];
#[derive(Clone, Copy)]
pub(in crate::drawing) struct Model {
    pub province: ProvinceId,
    pub bounds: Bounds,
}

#[derive(Clone, Copy)]
pub(in crate::drawing) struct Bounds {
    pub world: [f32; 6],
    pub local: Option<OrientedBox>,
}

// The 0x90 method writes a center, three orthonormal axes and half sizes.
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub(in crate::drawing) struct OrientedBox {
    center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
}
const _: () = assert!(size_of::<OrientedBox>() == 0x3c);
impl OrientedBox {
    fn hits(&self, ray: &Ray) -> bool {
        let origin = sub(ray.eye, self.center);
        let local = Ray { eye: self.axes.map(|axis| dot(origin, axis)), dir: self.axes.map(|axis| dot(ray.dir, axis)) };
        let [x, y, z] = self.half;
        local.hits([-x, -y, -z, x, y, z])
    }
}
pub(in crate::drawing) type Models = HashMap<MapUnitId, Model>;

struct Ray {
    eye: Vec3,
    dir: Vec3,
}
impl Ray {
    fn hits(&self, b: [f32; 6]) -> bool {
        let mut near = 0f32;
        let mut far = f32::INFINITY;
        for i in 0..3 {
            if self.dir[i] == 0. {
                if self.eye[i] < b[i] || self.eye[i] > b[i + 3] {
                    return false;
                }
            } else {
                let a = (b[i] - self.eye[i]) / self.dir[i];
                let z = (b[i + 3] - self.eye[i]) / self.dir[i];
                near = near.max(a.min(z));
                far = far.min(a.max(z));
            }
        }
        near <= far
    }
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn frustum(corners: [Vec3; 8]) -> Frustum {
    let center = std::array::from_fn(|i| (corners[0][i] + corners[6][i]) * 0.5);
    let planes = std::array::from_fn(|i| {
        let p = corners[i];
        let [a, b, c] = sub(corners[(i + 1) % 4], p);
        let [x, y, z] = sub(corners[i + 4], p);
        let mut n = [b * z - c * y, c * x - a * z, a * y - b * x];
        if dot(n, sub(center, p)) > 0. {
            n = n.map(|v| -v);
        }
        [n[0], n[1], n[2], -dot(n, p)]
    });
    Frustum { planes, ..Default::default() }
}

fn inset(f: &Frustum, b: [f32; 6]) -> bool {
    let q: Vec3 = std::array::from_fn(|i| (b[i + 3] - b[i]) * 0.25);
    f.intersects_box([b[0] + q[0], b[1], b[2] + q[2]], [b[3] - q[0], b[4] - q[1], b[5] - q[2]])
}

struct CameraSet {
    views: Vec<usize>,
    size: FrameSize,
}
impl CameraSet {
    fn read(m: &Memory, idler: usize) -> Result<Self> {
        let views = CameraViews::read(m, m.ptr(idler + InGameIdler::CAMERA)?)?;
        let views = [Some(views.main), views.left_active.then_some(views.left), views.right_active.then_some(views.right)].into_iter().flatten().collect();
        let raw = m.u64(m.ptr(m.at(SCALE))? + GuiScene::VIEWPORT)?;
        let size = FrameSize::new(raw as u32, (raw >> 32) as u32);
        if size.is_empty() {
            return Err("empty map viewport".into());
        }
        Ok(Self { views, size })
    }
    fn ndc(&self, x: i32, y: i32, z: f32) -> Vec3 {
        [2. * x as f32 / self.size.width as f32 - 1., 1. - 2. * y as f32 / self.size.height as f32, z]
    }
    fn rays(&self, m: &Memory, pos: GameCursor) -> Result<Vec<Ray>> {
        let [x, y] = pos.xy();
        let point = self.ndc(x, y, 0.);
        self.views
            .iter()
            .map(|&view| {
                let mut ray = Ray { eye: [0.; 3], dir: [0.; 3] };
                VIEW_RAY.call(m, [view, point.as_ptr() as usize, ray.dir.as_mut_ptr() as usize, ray.eye.as_mut_ptr() as usize])?;
                Ok(ray)
            })
            .collect()
    }
    fn planes(&self, m: &Memory, start: GameCursor, end: GameCursor) -> Result<Vec<Frustum>> {
        let [x, y] = start.xy();
        let [u, v] = end.xy();
        let (l, t) = (x.min(u), y.min(v));
        // A perfectly horizontal or vertical gesture still has two opposing planes.
        let r = x.max(u).max(l.saturating_add(1));
        let b = y.max(v).max(t.saturating_add(1));
        self.views
            .iter()
            .map(|&view| {
                let mut corners = [[0f32; 3]; 8];
                for (i, out) in corners.iter_mut().enumerate() {
                    let [x, y] = [[l, t], [r, t], [r, b], [l, b]][i % 4];
                    let point = self.ndc(x, y, (i / 4) as f32);
                    UNPROJECT.call(m, [view, out.as_mut_ptr() as usize, point.as_ptr() as usize])?;
                }
                Ok(frustum(corners))
            })
            .collect()
    }
}

pub(in crate::drawing) fn province(m: &Memory, idler: usize, pos: GameCursor) -> Result<Option<ProvinceId>> {
    let rays = CameraSet::read(m, idler)?.rays(m, pos)?;
    let map = Map::current(m)?.ok_or("missing province grid")?;
    let width = map.grid_width(m)?;
    let height = map.grid_height(m)?;
    if !(1..=32768).contains(&width) || !(1..=32768).contains(&height) {
        return Ok(None);
    }
    let Some(ground) = rays.iter().find_map(|ray| {
        let k = if ray.dir[1].abs() < 0.0001 { 4000. } else { (ray.eye[1] / ray.dir[1]).abs() };
        let p = [ray.eye[0] + k * ray.dir[0], 0., ray.eye[2] + k * ray.dir[2]];
        (p[0] >= 0. && p[0] <= width as f32 && p[2].is_finite()).then_some(p)
    }) else {
        return Ok(None);
    };
    let distance = |eye| {
        let d = sub(eye, ground);
        dot(d, d)
    };
    let Some(eye) = rays.iter().map(|ray| ray.eye).min_by(|&a, &b| distance(a).total_cmp(&distance(b))) else { return Ok(None) };
    let mut cells = vec![[0i32; 2]; 5 * width.max(height) as usize];
    let len = LINE.call(
        m,
        [eye[0] as i32 as usize, eye[2] as i32 as usize, ground[0] as i32 as usize, ground[2] as i32 as usize, cells.as_mut_ptr() as usize, cells.len()],
    )? as u32 as usize;
    if len > cells.len() {
        return Ok(None);
    }
    cells.truncate(len);
    let dist = |[x, z]: [i32; 2]| (x as f32 - eye[0]).powi(2) + (z as f32 - eye[2]).powi(2);
    if len > 1 && dist(cells[0]) > dist(cells[len - 1]) {
        cells.reverse();
    }
    let valid = |x, z| (0..width).contains(&x) && (0..height).contains(&z);
    let mut hit = [ground[0] as i32, ground[2] as i32];
    let mut y = eye[1];
    for [x, z] in cells {
        if valid(x, z) {
            let ptr = HEIGHT.call(m, [map.addr() + HEIGHTS, x as usize, z as usize])?;
            if y <= (m.u8(ptr)? as f32 * 0.2).max(19.) {
                hit = [x, z];
                break;
            }
        }
        y -= eye[1] / len as f32;
    }
    let [x, z] = hit;
    if !valid(x, z) {
        return Ok(None);
    }
    let raw = m.u16(map.grid_ids(m)? + 2 * (z * width + x) as usize)? as i16;
    Ok(u32::try_from(raw).ok().and_then(ProvinceId::new))
}

fn shape(m: &Memory, id: ProvinceId) -> Result<ProvinceGeometry> {
    let map = Map::current(m)?.ok_or("missing map")?;
    let base = m.ptr(map.addr() + SHAPES)?;
    let address = base + id.get() as usize * SHAPE_SIZE;
    if base == 0 || address + SHAPE_SIZE > m.ptr(map.addr() + SHAPES + 8)? {
        return Err("unknown province shape".into());
    }
    ProvinceGeometry::from_addr(address).ok_or("missing province shape".into())
}
/// Home uses the raw province center and preserves the camera's goal height.
pub(in crate::drawing) fn home(m: &Memory, idler: usize, id: ProvinceId) -> Result<()> {
    let Some(camera) = Camera::from_addr(m.ptr(idler + InGameIdler::CAMERA)?) else { return Ok(()) };
    let packed = m.u32(shape(m, id)?.addr() + CENTER)?;
    let [_, height, _] = camera.goal_position().read_array(m)?;
    let goal = [packed as i16 as f32, height, (packed >> 16) as i16 as f32];
    LOOK_FROM.call(m, [camera.addr(), goal.as_ptr() as usize])?;
    Ok(())
}

/// The world-free equivalent of 0x80fd30 -> 0x80fe20. LOOK_AT_POSITION
/// applies the same wrap adjustment and glides at the current goal height.
pub(in crate::drawing) fn center(m: &Memory, idler: usize, id: ProvinceId) -> Result<()> {
    let packed = m.u32(shape(m, id)?.addr() + CENTER)?;
    LOOK_AT_POSITION.call(m, [idler, packed as i16 as usize, (packed >> 16) as i16 as usize])?;
    Ok(())
}
pub(in crate::drawing) fn landing(m: &Memory, from: ProvinceId, to: ProvinceId) -> Result<bool> {
    let origin = shape(m, from)?;
    if origin.terrain(m)? & (ProvinceGeometry::LAND | ProvinceGeometry::LAKE) != 0 || shape(m, to)?.terrain(m)? & ProvinceGeometry::LAND == 0 {
        return Ok(false);
    }
    for edge in origin.adjacent().read(m, eu4_harmony_core_native::containers::MOST)? {
        if edge.to(m)? as u32 == to.get() || edge.from(m)? as u32 == to.get() {
            return Ok(true);
        }
    }
    Ok(false)
}
pub(in crate::drawing) fn hits(
    m: &Memory,
    idler: usize,
    start: GameCursor,
    end: GameCursor,
    drag: bool,
    p: &Publication,
) -> Result<Option<HashSet<MapUnitId>>> {
    let Some(models) = staged::picking_models(idler, p.root()) else { return Ok(None) };
    let views = CameraSet::read(m, idler)?;
    let (rays, planes) = if drag { (vec![], views.planes(m, start, end)?) } else { (views.rays(m, end)?, vec![]) };
    Ok(Some(
        p.map_units()
            .iter()
            .filter_map(|unit| {
                let id = unit.id;
                let model = models.get(&id).filter(|model| model.province == unit.province)?;
                let bounds = &model.bounds;
                let hit = rays.iter().any(|r| bounds.local.as_ref().map_or_else(|| r.hits(bounds.world), |b| b.hits(r)));
                (hit || planes.iter().any(|f| inset(f, bounds.world))).then_some(id)
            })
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unit_focus_uses_the_province_look_at_position_without_a_world() {
        use eu4_harmony_core_native::{
            objects::campaign::globals::MAP,
            test_image::{Image, Object},
        };
        extern "C" fn look_at(out: *mut [i32; 2], x: i32, z: i32) {
            unsafe { *out = [x, z] };
        }
        let image = Image::new();
        let shapes = Object::new(2 * SHAPE_SIZE).u32(SHAPE_SIZE + CENTER, 0x1234_fffe);
        let map = Object::new(SHAPES + 16).u64(SHAPES, shapes.at() as u64).u64(SHAPES + 8, (shapes.at() + 2 * SHAPE_SIZE) as u64);
        image.u64(MAP, map.at() as u64).function(LOOK_AT_POSITION.rva(), look_at as *const ());
        let mut focus = [0i32; 2];
        center(image.memory(), &raw mut focus as usize, ProvinceId::new(1).unwrap()).unwrap();
        assert_eq!(focus, [-2, 0x1234]);
    }
    #[test]
    fn map_side_planes_clip_the_box_and_ray_handles_parallel_faces() {
        let f = frustum([[-1., 1., 0.], [1., 1., 0.], [1., -1., 0.], [-1., -1., 0.], [-2., 2., 1.], [2., 2., 1.], [2., -2., 1.], [-2., -2., 1.]]);
        assert!(inset(&f, [1., 0., 0., 2., 1., 1.]));
        assert!(!inset(&f, [3., 0., 0., 4., 1., 1.]));
        let obb = OrientedBox { center: [3., 0., 0.], axes: [[0., 1., 0.], [-1., 0., 0.], [0., 0., 1.]], half: [1., 0.1, 0.5] };
        assert!(obb.hits(&Ray { eye: [3., 0.8, -1.], dir: [0., 0., 1.] }));
        assert!(!obb.hits(&Ray { eye: [3.5, 0., -1.], dir: [0., 0., 1.] }));
        let ray = Ray { eye: [0., 0., -1.], dir: [0., 0., 1.] };
        assert!(ray.hits([-1., -1., 0., 1., 1., 1.]));
        assert!(!ray.hits([1., -1., 0., 2., 1., 1.]));
    }

    #[test]
    fn map_wrap_views_trace_the_signed_terrain_grid_without_a_world() {
        use eu4_harmony_core_native::{
            objects::{campaign::globals::MAP, Camera},
            test_image::{Image, Object},
        };
        extern "C" fn ray(view: *const f32, _point: usize, dir: *mut Vec3, eye: *mut Vec3) -> usize {
            unsafe {
                *dir = [0., -1., 0.];
                *eye = [*view, 20., 2.];
            }
            0
        }
        extern "C" fn line(x: i32, z: i32, _: i32, _: i32, cells: *mut [i32; 2], _: usize) -> usize {
            unsafe {
                cells.write([x, z]);
                cells.add(1).write([x, z - 1]);
            }
            2
        }
        extern "C" fn height(_: usize, _x: usize, _z: usize) -> usize {
            static SEA: u8 = 0;
            std::ptr::from_ref(&SEA) as usize
        }
        extern "C" fn unproject(view: *const f32, out: *mut Vec3, point: *const Vec3) -> usize {
            unsafe {
                *out = *point;
                (*out)[0] += *view;
            }
            out as usize
        }
        let image = Image::new();
        let m = image.memory();
        let graphics = Object::new(GuiScene::VIEWPORT + 8).u64(GuiScene::VIEWPORT, 100 | (100 << 32));
        let camera = Object::new(0x800)
            .u8(Camera::WRAPS, 1)
            .u8(Camera::LEFT_WRAP_ACTIVE, 1)
            .u8(Camera::RIGHT_WRAP_ACTIVE, 1)
            .u32(Camera::MAIN_VIEW, (-9f32).to_bits())
            .u32(Camera::LEFT_WRAP_VIEW, 12f32.to_bits())
            .u32(Camera::RIGHT_WRAP_VIEW, 2f32.to_bits());
        let idler = Object::new(0x2000).u64(InGameIdler::CAMERA, camera.at() as u64);
        let grid = Object::new(32);
        grid.set(12, &17i16.to_le_bytes());
        let map = Object::new(0x200).i32(Map::GRID_WIDTH, 4).i32(Map::GRID_HEIGHT, 4).u64(Map::GRID_IDS, grid.at() as u64);
        image
            .u64(SCALE, graphics.at() as u64)
            .u64(MAP, map.at() as u64)
            .function(VIEW_RAY.rva(), ray as *const ())
            .function(UNPROJECT.rva(), unproject as *const ())
            .function(LINE.rva(), line as *const ())
            .function(HEIGHT.rva(), height as *const ());
        let cursor = GameCursor::from_raw;
        let views = CameraSet::read(m, idler.at()).unwrap();
        let planes = views.planes(m, cursor([80, 80]), cursor([20, 20])).unwrap();
        assert_eq!(planes.len(), 3);
        for (index, x) in [-9., 12., 2.].into_iter().enumerate() {
            for (j, f) in planes.iter().enumerate() {
                assert_eq!(inset(f, [x - 0.1, 0., 0., x + 0.1, 0.2, 0.5]), index == j);
            }
        }
        assert_eq!(province(m, idler.at(), cursor([50, 50])).unwrap(), ProvinceId::new(17));
        grid.set(12, &(-1i16).to_le_bytes());
        assert_eq!(province(m, idler.at(), cursor([50, 50])).unwrap(), None);
    }
}
