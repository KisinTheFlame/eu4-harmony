//! Camera-only selection, with no native scene pointers to follow. The
//! prepared and repeated draws use the same traversal and the same stamps.
use super::*;
use eu4_harmony_core_native::objects::CameraViews;
use scene::{Kind, Root, Sphere};

type Views = [Option<Frustum>; MESH_VIEW_COUNT];

pub(in crate::drawing) fn views(m: &Memory, camera: usize) -> Result<Views> {
    let camera = CameraViews::read(m, camera)?;
    Ok([
        Some(Frustum::read(m, camera.main)?),
        camera.left_active.then(|| Frustum::read(m, camera.left)).transpose()?,
        camera.right_active.then(|| Frustum::read(m, camera.right)).transpose()?,
    ])
}

impl Sphere {
    fn visible(self, view: &Frustum) -> bool {
        let [x, y, z] = self.center;
        let dx = x - view.eye[0];
        let dy = y - view.eye[1];
        let dz = z - view.eye[2];
        dy * dy + dz * dz + dx * dx < self.distance_squared && view.planes.iter().all(|&[nx, ny, nz, d]| y * ny + x * nx + z * nz + d <= self.radius)
    }

    fn transformed(self, transform: [u32; 16]) -> Self {
        let scale = f32::from_bits(transform[0]);
        Self { center: std::array::from_fn(|i| self.center[i] * scale + f32::from_bits(transform[i + 12])), radius: self.radius * scale, ..self }
    }
}

impl Kind {
    fn detail(&self, view: &Frustum, transform: &[u32; 16], levels: usize, thresholds: &[f32]) -> Result<u32> {
        let dx = f32::from_bits(transform[12]) - view.eye[0];
        let dy = f32::from_bits(transform[13]) - view.eye[1];
        let dz = f32::from_bits(transform[14]) - view.eye[2];
        // 0x15401b0 searches backward. When no threshold passes, the
        // original fallback is the last geometry level.
        let squared = dz * dz + dy * dy + dx * dx;
        let level = thresholds[self.thresholds.clone()].iter().rposition(|&d| squared >= d).unwrap_or(levels - 1);
        if level >= levels {
            return Err("mesh detail level outside material table".into());
        }
        Ok(level as u32)
    }
}

#[derive(Default)]
pub(super) struct Projected {
    pub headers: [[Span; MESH_VIEW_COUNT]; 3],
    pub draws: [[Vec<Draw>; MESH_VIEW_COUNT]; 3],
    pub roots: Vec<Option<usize>>,
    pub visible: Vec<bool>,
    #[cfg(feature = "dev")]
    pub units: usize,
    #[cfg(feature = "dev")]
    pub models: usize,
}

impl Projected {
    pub fn select(&mut self, bound: &Resident, views: &Views, selected: &[rings::Ring]) -> Result<()> {
        let scene = &bound.values.scene;
        for list in self.draws.iter_mut().flatten() {
            list.clear()
        }
        self.roots.clear();
        self.roots.resize(scene.roots.len(), None);
        self.visible.clear();
        self.visible.resize(bound.objects.len(), false);
        #[cfg(feature = "dev")]
        {
            self.units = 0;
            self.models = 0;
        }

        // Marker meshes use the province's winning camera only, before
        // the entity system even starts walking its first tree.
        for (id, root) in scene.roots[..scene.direct].iter().enumerate() {
            let owner = root.owner.unwrap();
            let Some(view) = owner.view(views) else { continue };
            let Some(camera) = &views[view] else { continue };
            if root.slots.is_empty() {
                continue;
            }
            let transform = owner.transform(camera, bound.values.placements[root.slots.start].transform);
            let sphere = root.sphere.unwrap();
            let sphere = if owner.is_capital() { sphere.transformed(transform) } else { sphere };
            if sphere.visible(camera) {
                self.roots[id] = Some(view);
                self.submit(bound, root, view, camera, Some(transform))?;
            }
        }

        for ring in selected {
            let Some(province) = scene.provinces.get(ring.province.get() as usize) else { continue };
            let Some(view) = province.choose(views.iter().enumerate().filter_map(|(i, v)| Some((i, v.as_ref()?)))) else { continue };
            let Some(camera) = &views[view] else { continue };
            let index = usize::from(ring.kind == crate::drawing::publication::MapUnitKind::Navy);
            let Some(root) = &bound.rings[index] else { continue };
            let transform = rings::transform(ring.pos);
            if root.sphere.is_some_and(|sphere| sphere.transformed(transform).visible(camera)) {
                self.submit(bound, root, view, camera, Some(transform))?;
            }
        }

        for (view, camera) in views.iter().enumerate() {
            let Some(camera) = camera else { continue };
            let tree = &scene.trees[view];
            let mut i = 0;
            while let Some(node) = tree.get(i) {
                if i != 0 && !camera.intersects_box(node.min, node.max) {
                    i = node.after;
                    continue;
                }
                for &id in &scene.members[node.members.clone()] {
                    if self.roots[id].is_some() {
                        continue;
                    }
                    let root = &scene.roots[id];
                    if root.owner.is_some_and(|owner| !owner.visible(views))
                        || root.bucket.is_some_and(|bucket| !bucket.intersects(views.iter().flatten()))
                        || root.sphere.is_some_and(|sphere| !sphere.visible(camera))
                    {
                        continue;
                    }
                    self.roots[id] = Some(view);
                    self.submit(bound, root, view, camera, None)?;
                }
                i += 1;
            }
        }
        for (headers, lists) in self.headers.iter_mut().zip(&self.draws) {
            for (header, list) in headers.iter_mut().zip(lists) {
                *header = Span::of(list);
            }
        }
        Ok(())
    }

    fn submit(&mut self, bound: &Resident, root: &Root, view: usize, camera: &Frustum, transform: Option<[u32; 16]>) -> Result<()> {
        let values = &bound.values;
        for slot in root.slots.clone() {
            let placement = &values.placements[slot];
            let kind = &values.scene.kinds[placement.kind];
            let transform = transform.unwrap_or(placement.transform);
            let level = kind.detail(camera, &transform, placement.levels.len(), &values.scene.thresholds)?;
            let draw = Draw { level, padding: 0, object: std::ptr::from_ref(&bound.objects[slot]) as usize, transform };
            if kind.opaque && placement.translucent == 0 {
                self.draws[0][view].push(draw)
            }
            if kind.transparent || placement.translucent != 0 {
                self.draws[1][view].push(draw)
            }
            if kind.opaque {
                self.draws[2][view].push(draw)
            }
            self.visible[slot] = true;
            #[cfg(feature = "dev")]
            {
                self.models += 1;
                if root.owner.is_some_and(|owner| owner.is_unit()) {
                    self.units += 1
                }
            }
        }
        Ok(())
    }
}
