//! Walk the same spatial lists as the map's entity pass. Calling that
//! pass again would advance events, create children and enqueue sounds.
//! The two sphere functions and the state predicate have no such effects.
use super::*;
use eu4_harmony_core_native::{
    containers::{self, MOST},
    points::GameFunction,
};
use std::{collections::HashMap, ops::Range};

const TREES: usize = 0x18;
const TREE_SIZE: usize = 0x28;
const NODES: usize = 0x10;
const CHILDREN: [usize; 2] = [0xa8, 0xc0];
const VISIBLE: usize = 0xe8;
const FINISHING: usize = 0xe9;
const MESH: usize = 0x10;
pub(super) const FLAGS: usize = 0x50;
const MESH_CLASS: usize = 0x1d92408;
const EMPTY_CLASS: usize = 0x1da1c68;
const DISTANCE: usize = 0x34;
const TRANSPARENT: usize = 0x158;
const OPAQUE: usize = 0x159;
const THRESHOLDS: usize = 0x120;
const SPHERE: GameFunction<2> = GameFunction::at(0x153feb0);
const EMPTY_SPHERE: GameFunction<2> = GameFunction::at(0x15f3220);
const PLAYING: GameFunction<1> = GameFunction::at(0x14fcd70);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x132738c,"e8 cf f8 ff ff","classify a unit before comparing stack representatives"),
        Point::mid_hook_after_call(0x1327391,"89 44 24 68 48 8b 8e e8 00 00 00","associate the unit with its marker slot",&STACK_SLOT).uses(&[0x68,Unit::LOCATION]),
        Point::keep(0x10a4f2e,"e8 2d 1d 28 00 48 8b 8f e8 00 00 00 48 63 51 20","selection uses the same stack classifier").uses(&[Unit::LOCATION,Province::ID]),
        Point::keep(0x10a4f46,"48 8d 14 92 48 c1 e2 07 48 98 48 03 d0 49 8b 45 70 48 8b 8c d0 e0 01 00 00","marker and unit slot stride").uses(&[0x1400,0x70,0x1e0]),
        Point::keep(0x10a4f84,"48 8b 49 10 48 85 c9 0f 84 f1 01 00 00 48 8b 41 08 81 78 08 80 01 00 00 0f 85 e0 01 00 00 48 8b 01 41 b0 01 48 8d 54 24 20 ff 90 88 00 00 00","read the mesh world bounds").uses(&[MESH,8,0x180,0x88]),
        Point::method(MESH_CLASS, 0x88, 0x153fe30, "transformed unit bounds"),
        Point::method(MESH_CLASS, 0x90, 0x153fc90, "oriented unit bounds"),
        Point::keep(0x10ae796, "81 78 08 80 01 00 00 0f 85 b7 01 00 00 48 8b 01 41 b0 01 48 8d 54 24 70 ff 90 90 00 00 00", "unit ray uses the oriented box").uses(&[0x90]),
        Point::keep(0x10ae83c, "48 8d 55 94 48 8d 4c 24 50 e8 06 64 fd ff 0f 28 f8 48 8d 55 88 48 8d 4c 24 50 e8 f5 63 fd ff 0f 28 f0 48 8d 54 24 7c 48 8d 4c 24 50 e8 e3 63 fd ff", "project the relative eye onto each axis"),
        Point::keep(0x153fd02, "4c 8d 43 10 48 8b cf 48 8d 54 24 20 e8 7d db ff ff", "build the box with the mesh transform"),

        Point::keep(0x81585c, "48 8b 15 b5 3c b3 01", "in-game entity manager").uses(&[MANAGER]),
        Point::keep(0x14f81b8, "48 8b 49 20 48 8b c1 48 2b 46 18", "spatial trees").uses(&[TREES, TREES + 8]),
        Point::keep(0x14f81eb, "8d 47 01 33 c9 48 8d 14 80 48 8b 46 18 4c 8d 04 d0", "view i selects spatial tree i + 1"),
        Point::keep(0x14f5c87, "8b c1 4c 8d 2c 40 49 c1 e5 04 4d 03 68 10", "index a spatial node").uses(&[NODES]),
        Point::keep(0x14f2e6b, "4b 8b 4c f0 18 42 8d 04 a5 01 00 00 00 49 2b c9 48 c1 f9 04 49 0f af ca 3b c1", "spatial node vector end and first child")
            .uses(&[NODES + 8]),
        Point::keep(0x14f2e42, "f3 0f 10 52 0c f3 0f 10 1a", "minimum and maximum corners of a spatial node"),
        Point::keep(0x14f5f57, "f3 0f 59 73 f8 f3 0f 59 7b fc f3 0f 58 f7 f3 0f 59 03 f3 0f 58 f0 f3 0f 58 73 04 41 0f 2f f0 77 15", "node box plane test"),
        Point::keep(0x14f5f93, "44 39 bd 68 0e 00 00 74 04 32 d2 eb 02 b2 01", "tree root ignores clipping"),
        Point::keep(0x14f5fa8, "49 8b 45 20 49 2b 45 18 48 c1 f8 03 83 e8 01", "visit node members in reverse"),
        Point::keep(0x14f80d6, "41 3b 1e 73 5c 8b bd 60 0e 00 00 8d 3c bd 01 00 00 00", "tree depth and first child"),
        Point::keep(0x14f7f19, "41 39 85 f0 00 00 00 0f 84 88 01 00 00", "skip roots submitted to an earlier view"),
        Point::keep(0x14f7f26, "41 80 bd e8 00 00 00 00 0f 84 7a 01 00 00 49 8b 4d 10", "entity visibility and mesh").uses(&[VISIBLE, MESH]),
        Point::keep(0x14f7f56, "41 80 bd e9 00 00 00 00 74 18 49 8b 55 08", "stop submitting a finished entity").uses(&[FINISHING]),
        Point::keep(0x14f7ff7, "49 8b 85 b0 00 00 00 49 2b 85 a8 00 00 00", "first attached entity list").uses(&[CHILDREN[0], CHILDREN[0] + 8]),
        Point::keep(0x14f804a, "49 8b 85 c8 00 00 00 49 2b 85 c0 00 00 00", "second attached entity list").uses(&[CHILDREN[1], CHILDREN[1] + 8]),
        Point::keep(PLAYING, "48 8b 51 08 48 85 d2 75 03 32 c0", "test whether an entity state is still playing"),
        Point::keep(0x153e288, "48 8d 05 79 41 85 00", "mesh class").uses(&[MESH_CLASS]),
        Point::keep(0x15f334a, "48 8d 05 17 e9 7a 00", "entity without geometry").uses(&[EMPTY_CLASS]),
        Point::keep(SPHERE, "48 89 5c 24 08 57 48 81 ec 80 00 00 00 48 8b 41 58", "compute a mesh sphere without changing the cache"),
        Point::keep(EMPTY_SPHERE, "48 8b c4 48 89 58 08 57 48 81 ec 80 00 00 00", "sphere of an entity without geometry"),
        Point::keep(0x15a1f5b, "f3 0f 10 40 34 0f 2f c1 76 53", "mesh distance limit").uses(&[DISTANCE]),
        Point::keep(
            0x15a1f80,
            "0f 28 d5 0f 28 c6 f3 0f 59 50 fc 0f 28 cc f3 0f 59 40 f8 f3 0f 59 08 f3 0f 58 d0 f3 0f 58 d1 f3 0f 58 50 04 0f 2f d3 77 0f 48 ff c1 48 83 c0 10 48 83 f9 04 7c ca",
            "test a sphere against four planes",
        ),
        Point::keep(0x15400a0, "4c 8b dc 49 89 5b 10 49 89 73 18 49 89 7b 20 55 49 8d 6b a1 48 81 ec 90 00 00 00 f6 41 50 01", "submit an enabled mesh")
            .uses(&[FLAGS]),
        Point::keep(0x1540108, "0f 10 41 10", "instance matrix").uses(&[TRANSFORM]),
        Point::keep(0x154018c, "48 8b 97 20 01 00 00 48 8b 8f 28 01 00 00 48 2b ca", "detail thresholds").uses(&[THRESHOLDS, THRESHOLDS + 8]),
        Point::keep(0x15401a1, "48 c1 f9 02 83 e9 01 f3 0f 58 e3 78 12 66 90 0f 2f 24 8a 73 07 83 e9 01 79 f5 eb 03 89 4d 07", "last eligible detail level"),
        Point::keep(0x15401c0, "80 bf 58 01 00 00 00", "type has transparent parts").uses(&[TRANSPARENT]),
        Point::keep(0x1540237, "80 bf 59 01 00 00 00", "type casts a shadow").uses(&[OPAQUE]),
    ]
}

#[derive(Default)]
pub(super) struct Scene {
    models: std::sync::Arc<Models>,
    pub roots: Vec<Root>,
    pub direct: usize,
    pub trees: [Vec<Node>; MESH_VIEW_COUNT],
    pub members: Vec<usize>,
    pub kinds: Vec<Kind>,
    pub thresholds: Vec<f32>,
}

pub(super) struct Kind {
    pub thresholds: Range<usize>,
    pub transparent: bool,
    pub opaque: bool,
}

pub(super) struct Node {
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub members: Range<usize>,
    pub after: usize,
}

pub(super) struct Root {
    pub owner: Option<markers::Owner>,
    pub bucket: Option<ambient::Bucket>,
    pub sphere: Option<Sphere>,
    pub slots: Range<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct Sphere {
    pub center: [f32; 3],
    pub radius: f32,
    pub distance_squared: f32,
}

impl Scene {
    fn clear(&mut self) {
        self.roots.clear();
        self.members.clear();
        self.kinds.clear();
        self.thresholds.clear();
        self.trees.iter_mut().for_each(Vec::clear);
    }

    #[cfg(feature = "dev")]
    pub fn bytes(&self) -> usize {
        use std::mem::size_of_val;
        self.models.capacity() * size_of::<(MapUnitId, Model)>()
            + size_of_val(&*self.roots)
            + size_of_val(&*self.members)
            + size_of_val(&*self.kinds)
            + size_of_val(&*self.thresholds)
            + self.trees.iter().map(|tree| size_of_val(&**tree)).sum::<usize>()
    }
}

// The tree's first node is the catch-all. Its children and all deeper
// nodes use the same box test as province shapes. Keep native parent-first
// order and the index after each subtree so drawing can skip it in one step.
#[derive(Default, Clone, Copy)]
#[repr(C)]
struct SpatialNode {
    min: [f32; 3],
    max: [f32; 3],
    members: Span,
}
const _: () = assert!(size_of::<SpatialNode>() == 0x30);

struct Capture<'a> {
    m: &'a Memory,
    markers: markers::Markers,
    buckets: ambient::Buckets,
    roots: HashMap<usize, Option<usize>>,
    kinds: HashMap<usize, usize>,
    bound: &'a mut Resident,
    values: &'a mut Values,
    visited: usize,
}

pub(super) fn capture(m: &Memory, map: usize, bound: &mut Resident, values: &mut Values) -> Result<()> {
    bound.clear(values);
    values.scene.clear();
    let manager = m.ptr(m.at(MANAGER))?;
    let trees = m.ptr(manager + TREES)?;
    let count = containers::span(trees, m.ptr(manager + TREES + 8)?, TREE_SIZE, MOST)?;
    if count < 1 + MESH_VIEW_COUNT {
        return Err("missing map entity trees".into());
    }
    let markers = markers::Markers::capture(m, map)?;
    values.scene.models = std::sync::Arc::new(capture_models(m, map, &markers)?);
    let buckets = ambient::Buckets::capture(m, map)?;
    let mut capture = Capture { m, markers, buckets, roots: HashMap::new(), kinds: HashMap::new(), bound, values, visited: 0 };
    for (mesh, owner) in capture.markers.take_rings() {
        capture.direct(mesh, owner)?;
    }
    capture.values.scene.direct = capture.values.scene.roots.len();
    let mut nodes = Vec::new();
    for view in 0..MESH_VIEW_COUNT {
        let tree = trees + (view + 1) * TREE_SIZE;
        let depth = m.u32(tree)? as usize;
        let base = m.ptr(tree + NODES)?;
        let count = containers::span(base, m.ptr(tree + NODES + 8)?, size_of::<SpatialNode>(), MOST)?;
        if count == 0 || depth > 16 {
            return Err("invalid mesh tree dimensions".into());
        }
        nodes.resize(count, SpatialNode::default());
        // SpatialNode consists entirely of floats and integers without padding.
        unsafe { read(m, base, &mut nodes)? };
        capture.tree(&nodes, view, depth)?;
    }
    capture.bound.particles.finish(m)
}

impl Capture<'_> {
    fn tree(&mut self, nodes: &[SpatialNode], view: usize, depth: usize) -> Result<()> {
        // One root can belong to all three trees. Count each tree's native
        // pointers separately, including entries rejected by visibility.
        let mut remaining = MOST;
        self.node(nodes, view, 0, depth, &mut remaining)
    }

    fn node(&mut self, nodes: &[SpatialNode], view: usize, index: usize, depth: usize, remaining: &mut usize) -> Result<()> {
        let node = nodes.get(index).ok_or("invalid spatial tree depth")?;
        let start = self.values.scene.members.len();
        let count = node.members.count::<usize>(*remaining)?;
        *remaining -= count;
        for offset in (0..count).rev() {
            let entity = self.m.ptr(node.members.start + offset * 8)?;
            let id = match self.roots.get(&entity) {
                Some(id) => *id,
                None => {
                    if self.roots.len() >= MOST {
                        return Err("too many entity roots".into());
                    }
                    let id = self.root(entity)?;
                    self.roots.insert(entity, id);
                    id
                }
            };
            if let Some(id) = id {
                self.values.scene.members.push(id)
            }
        }
        let scene = &mut self.values.scene;
        let at = scene.trees[view].len();
        scene.trees[view].push(Node { min: node.min, max: node.max, members: start..scene.members.len(), after: 0 });
        if depth > 1 {
            for child in 1..=4 {
                self.node(nodes, view, index * 4 + child, depth - 1, remaining)?;
            }
        }
        let tree = &mut self.values.scene.trees[view];
        tree[at].after = tree.len();
        Ok(())
    }

    fn direct(&mut self, mesh: usize, owner: markers::Owner) -> Result<()> {
        let id = self.values.scene.roots.len();
        if id >= MOST {
            return Err("too many direct marker graphics".into());
        }
        let first = self.values.placements.len();
        let sphere = if self.m.ptr(mesh)? == self.m.at(MESH_CLASS) {
            let raw = Object::read(self.m, mesh)?;
            let sphere = if owner.is_capital() {
                // The capital has a camera-dependent uniform scale. Ask
                // the native function for its unit-scale, untranslated sphere.
                let mut local = raw;
                local.transform = [0; 16];
                for index in [0, 5, 10, 15] {
                    local.transform[index] = 1f32.to_bits();
                }
                self.sphere(std::ptr::from_ref(&local) as usize, SPHERE)?
            } else {
                self.sphere(mesh, SPHERE)?
            };
            self.placement(mesh, raw, owner.is_capital())?;
            Some(sphere)
        } else {
            // Floating text has its own native submission lists.
            return Ok(());
        };
        self.values.scene.roots.push(Root { owner: Some(owner), bucket: None, sphere, slots: first..self.values.placements.len() });
        Ok(())
    }

    fn root(&mut self, entity: usize) -> Result<Option<usize>> {
        let owner = self.markers.get(entity);
        let bucket = self.buckets.get(entity);
        let hidden = self.m.u8(entity + VISIBLE)? == 0;
        if hidden && bucket.is_none() && owner.is_none_or(|o| o.is_unit()) {
            return Ok(None);
        }
        let mesh = self.m.ptr(entity + MESH)?;
        if mesh == 0 {
            return Ok(None);
        }
        let class = self.m.ptr(mesh)?;
        let sphere = if class == self.m.at(MESH_CLASS) {
            Some(self.sphere(mesh, SPHERE)?)
        } else if class == self.m.at(EMPTY_CLASS) {
            Some(self.sphere(mesh, EMPTY_SPHERE)?)
        } else {
            None
        };
        let id = self.values.scene.roots.len();
        if id >= MOST {
            return Err("too many mesh roots".into());
        }
        let first = self.values.placements.len();
        self.attach(entity, id, 0, hidden)?;
        self.values.scene.roots.push(Root { owner, bucket, sphere, slots: first..self.values.placements.len() });
        Ok(Some(id))
    }

    fn sphere(&self, mesh: usize, function: GameFunction<2>) -> Result<Sphere> {
        let mut sphere = [0f32; 4];
        function.call(self.m, [mesh, sphere.as_mut_ptr() as usize])?;
        let [x, y, z, radius] = sphere;
        let distance_squared = f32::from_bits(self.m.u32(self.m.ptr(mesh + KIND)? + DISTANCE)?);
        Ok(Sphere { center: [x, y, z], radius, distance_squared })
    }

    fn attach(&mut self, entity: usize, root: usize, depth: usize, camera_visibility: bool) -> Result<()> {
        self.visited += 1;
        if depth >= 64 || self.visited > MOST {
            return Err("entity attachments exceed scene bounds".into());
        }
        let mesh = self.m.ptr(entity + MESH)?;
        if mesh != 0 && self.m.ptr(mesh)? == self.m.at(MESH_CLASS) && (self.m.u8(entity + FINISHING)? == 0 || PLAYING.call(self.m, [entity])? as u8 != 0) {
            self.placement(mesh, Object::read(self.m, mesh)?, false)?;
        }
        // A finished parent may still have particles and live children.
        self.bound.particles.capture(self.m, entity, root, camera_visibility)?;
        for children in CHILDREN {
            let base = self.m.ptr(entity + children)?;
            let count = containers::span(base, self.m.ptr(entity + children + 8)?, 8, MOST - self.visited)?;
            for i in 0..count {
                self.attach(self.m.ptr(base + i * 8)?, root, depth + 1, false)?;
            }
        }
        Ok(())
    }

    fn placement(&mut self, mesh: usize, raw: Object, capital: bool) -> Result<()> {
        if (!capital && raw.flags & 1 == 0) || raw.levels.start == raw.levels.end {
            return Ok(());
        }
        let kind = if let Some(&kind) = self.kinds.get(&raw.kind) {
            kind
        } else {
            let scene = &mut self.values.scene;
            let start = scene.thresholds.len();
            let base = self.m.ptr(raw.kind + THRESHOLDS)?;
            let count = containers::span(base, self.m.ptr(raw.kind + THRESHOLDS + 8)?, 4, MOST - start)?;
            scene.thresholds.resize(start + count, 0.);
            unsafe { read(self.m, base, &mut scene.thresholds[start..])? }
            let kind = scene.kinds.len();
            scene.kinds.push(Kind {
                thresholds: start..start + count,
                opaque: self.m.u8(raw.kind + OPAQUE)? != 0,
                transparent: self.m.u8(raw.kind + TRANSPARENT)? != 0,
            });
            self.kinds.insert(raw.kind, kind);
            kind
        };
        self.bound.capture_object(self.m, self.values, mesh, raw, kind)
    }
}

#[test]
fn spatial_membership_limit_is_per_tree_but_root_identity_is_shared() {
    let m = Memory { base: 0 };
    let map = [0usize; 256];
    let mut bound = Resident::default();
    let mut values = Values::default();
    let entities: Vec<_> = (1..=MOST / MESH_VIEW_COUNT + 1).collect();
    let mut capture = Capture {
        m: &m,
        markers: markers::Markers::default(),
        buckets: ambient::Buckets::capture(&m, map.as_ptr() as usize).unwrap(),
        roots: entities.iter().map(|&entity| (entity, Some(entity - 1))).collect(),
        kinds: HashMap::new(),
        bound: &mut bound,
        values: &mut values,
        visited: 0,
    };
    let node = SpatialNode { members: Span::of(&entities), ..Default::default() };
    for view in 0..MESH_VIEW_COUNT {
        capture.tree(&[node], view, 1).unwrap();
    }
    let scene = &capture.values.scene;
    assert!(scene.members.len() > MOST);
    for nodes in &scene.trees {
        assert!(scene.members[nodes[0].members.clone()].iter().copied().eq((0..entities.len()).rev()));
    }
    assert!(capture.tree(&[node; 5], 0, 2).is_err());
}

// The native marker walk alone decides the stack slot. It has already
// resolved battle, port and graphical route state here. Carry no unit
// pointer out of this instruction, even for a non-representative army.
use crate::drawing::{
    interaction::picking::{Bounds, Model, Models, OrientedBox},
    panels::{MapUnitId, MapUnitKind, ProvinceId},
};
use eu4_harmony_core_native::objects::{campaign::classes, Province, Unit};
struct StackMember {
    id: MapUnitId,
    province: ProvinceId,
    slot: usize,
}
thread_local! {
    static MEMBERS: std::cell::RefCell<Vec<StackMember>> = const { std::cell::RefCell::new(Vec::new()) };
}

eu4_harmony_core_native::mid_hook! {
    STACK_SLOT(ctx) -> Resume = 0x132739c => {
        let slot = ctx.rax as u32;
        // Replay both displaced instructions in the marker's own lifetime.
        unsafe {
            (ctx.stack_addr(0x68) as *mut u32).write_unaligned(slot);
            ctx.rcx = ((ctx.rsi + Unit::LOCATION) as *const usize).read_unaligned();
        }
        if slot < crate::drawing::icons::province::UNIT_COUNT as u32 && ctx.rcx != 0
            && crate::drawing::drawing_on() && crate::drawing::on_main()
        {
            // SAFETY: RSI was just passed to the classifier. The following
            // instruction dereferences this same live province in RCX.
            unsafe { remember_member(ctx.rsi, ctx.rcx, slot as usize) };
        }
        Exit::Resume
    }
}

unsafe fn remember_member(unit: usize, location: usize, slot: usize) {
    let m = eu4_harmony_core_native::hooked_memory();
    let class = unsafe { *(unit as *const usize) };
    let kind = if class == m.at(classes::ARMY) {
        MapUnitKind::Army
    } else if class == m.at(classes::FLEET) {
        MapUnitKind::Navy
    } else {
        return;
    };
    let id = MapUnitId { kind, id: unsafe { *((unit + Unit::ID) as *const u64) } };
    if let Some(province) = ProvinceId::new(unsafe { *((location + Province::ID) as *const u32) }) {
        MEMBERS.with_borrow_mut(|members| {
            if members.len() < MOST {
                members.push(StackMember { id, province, slot });
            }
        });
    }
}

fn capture_models(m: &Memory, map: usize, markers: &markers::Markers) -> Result<Models> {
    use crate::drawing::icons::province::{MARKERS, MARKER_COUNT, MARKER_SIZE, UNITS};
    let members = MEMBERS.take();
    let base = m.ptr(map + MARKERS)?;
    let count = m.u32(map + MARKER_COUNT)?;
    let mut models = Models::default();
    let mut boxes = HashMap::new();
    for member in members {
        if member.province.get() >= count {
            continue;
        }
        let address = base + member.province.get() as usize * MARKER_SIZE + UNITS + member.slot * 8;
        let bounds = boxes.entry(address).or_insert_with(|| model_bounds(m, address, markers).ok().flatten());
        if let Some(bounds) = *bounds {
            models.insert(member.id, Model { province: member.province, bounds });
        }
    }
    Ok(models)
}

fn model_bounds(m: &Memory, address: usize, markers: &markers::Markers) -> Result<Option<Bounds>> {
    let entity = m.ptr(address)?;
    if !markers.get(entity).is_some_and(|owner| owner.is_unit()) || m.u8(entity + VISIBLE)? == 0 {
        return Ok(None);
    }
    let mesh = m.ptr(entity + MESH)?;
    if mesh == 0 || m.ptr(mesh)? != m.at(MESH_CLASS) || m.u32(m.ptr(mesh + 8)? + 8)? != 0x180 {
        return Ok(None);
    }
    let mut bounds = [f32::MAX, f32::MAX, f32::MAX, f32::MIN, f32::MIN, f32::MIN];
    if m.call(m.vslot(mesh, 0x88)?, &[mesh, bounds.as_mut_ptr() as usize, 1])? as u8 == 0 {
        return Ok(None);
    }
    if !(0..3).all(|i| bounds[i].is_finite() && bounds[i + 3].is_finite() && bounds[i] <= bounds[i + 3]) {
        return Ok(None);
    }
    let mut local = OrientedBox::default();
    let valid = m.call(m.vslot(mesh, 0x90)?, &[mesh, std::ptr::from_mut(&mut local) as usize, 1])? as u8 != 0;
    Ok(Some(Bounds { world: bounds, local: valid.then_some(local) }))
}

impl Snapshot {
    pub(in crate::drawing) fn reset_models() {
        MEMBERS.take();
    }
    pub(in crate::drawing) fn models() -> Option<std::sync::Arc<Models>> {
        Some(store().usable()?.values.scene.models.clone())
    }
}
