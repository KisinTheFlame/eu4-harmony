//! Main-thread movement arrows. A unit ID owns the native route and its
//! animation while selected. The draw only borrows the completed mesh.
use super::*;
use crate::drawing::{
    publication::{PublicationRoot, PublishedUnitArrow},
    GRAPHICS_GLOBAL,
};
use eu4_harmony_core_native::{game_heap, game_string, objects::Map};
use std::collections::BTreeMap;

const LOOKUP: GameFunction<2> = GameFunction::at(0x14db870);
const CREATE: usize = 0x50;
const HALF_WIDTH: usize = 0x40;
const ADJUST: usize = 0x15a93f0;
const BUILD: GameFunction<2> = GameFunction::at(0x15aae30);
const MEASURE: usize = 0x15aa2f0;
pub(in crate::drawing) const POSITION: usize = 0x15a2040;
const SWEEP_RATE: usize = 0x233e9f0;
const PROGRESS_RATE: usize = 0x2463928;
const CAPACITY: usize = 0x10;
const LARGE: usize = 0x1000;
const EXTRA: usize = 0x27;
const ALIGN_MASK: usize = 0x1f;

pub(in crate::drawing::arrows) fn points() -> Vec<Point> {
    vec![
        Point::keep(LOOKUP, "48 89 5c 24 18 48 89 7c 24 20 41 56 48 83 ec 20", "look up a movement arrow style"),
        Point::keep(ADJUST, "48 8b c4 f3 0f 11 48 10 55 53 56 57 41 54 41 55", "adjust the movement arrow path"),
        Point::keep(BUILD, "40 55 41 56 41 57 48 83 ec 30 48 8d 6c 24 30", "build the movement arrow mesh"),
        Point::keep(MEASURE, "40 57 48 83 ec 30 48 8b f9 c6 81 84 00 00 00 00", "measure the movement arrow bounds"),
        Point::keep(POSITION, "48 89 5c 24 10 55 56 57 48 8d 6c 24 b9 48 81 ec d0 00 00 00", "position the movement arrow"),
        Point::keep(0x14480e4, "f3 0f 59 05 04 69 ef 00", "movement arrow sweep rate").uses(&[SWEEP_RATE]),
        Point::keep(0x144848c, "f3 0f 10 05 94 b4 01 01 f3 0f 10 4f 28 f3 41 0f 59 c3 f3 0f 58 47 24", "movement arrow progress per second")
            .uses(&[PROGRESS_RATE, CURRENT]),
        Point::keep(0x14486f3, "48 8b 06 ba 01 00 00 00 48 8b ce ff 10", "destroy a movement arrow through its first method"),
        Point::keep(
            0x1448715,
            "48 8b 1d 9c 0d f0 00 e8 9f f3 ff ff 48 8b d0 48 8b cb e8 44 31 09 00 48 8b c8 48 8b 10 ff 52 50",
            "create a movement arrow from its style",
        )
        .uses(&[GRAPHICS_GLOBAL, CREATE]),
        Point::keep(0x1448747, "48 8b 05 8a 77 ef 00 48 8d 56 68 66 0f 6e 70 28", "map width for wrapped arrows").uses(&[Map::GRID_WIDTH, PATH]),
        Point::keep(0x144876e, "48 8b 46 08 48 8d 4e 68 f3 0f 10 48 40 f3 0f 58 c9 f3 0f 59 0d 0d 16 95 00", "arrow style and half width")
            .uses(&[STYLE, PATH, HALF_WIDTH]),
        Point::keep(0x10a6de3, "0f b6 47 50 a8 02 75 0e 0c 02 48 8b cf 88 47 50 48 8b 07 ff 50 48", "activate movement arrows before submission")
            .uses(&[VISIBLE]),
        Point::keep(0x418a11, "48 8b 43 10", "capacity of the movement arrow path").uses(&[CAPACITY]),
        Point::keep(
            0x418a32,
            "48 81 fa 00 10 00 00 72 18 4c 8b 41 f8 48 83 c2 27 49 2b c8 48 8d 41 f8 48 83 f8 1f 77 1b 49 8b c8 e8 98 0a 32 01",
            "allocation and alignment of long movement paths",
        )
        .uses(&[LARGE, EXTRA, ALIGN_MASK]),
    ]
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Motion {
    sweep: f32,
    current: f32,
}

impl Motion {
    fn reconcile_route(&mut self, old_provinces: &[i32], old_total_len: u32, route: &PublishedUnitArrow) {
        if !route.provinces.is_empty() && old_provinces.ends_with(&route.provinces) {
            if old_provinces.len() > route.provinces.len() {
                let old_len = f32::from_bits(old_total_len).max(0.0);
                let new_len = f32::from_bits(route.total_len).max(0.0);
                self.current = (self.current - (old_len - new_len).max(0.0)).max(0.0);
            }
        } else {
            *self = Self::default();
        }
    }

    fn advance(&mut self, route: &PublishedUnitArrow, dt: f32, sweep_rate: f32, progress_rate: f32) -> Progress {
        let length = f32::from_bits(route.total_len).max(0.0);
        self.sweep = (self.sweep + dt * length * sweep_rate).clamp(0.0, length);
        let scale = |word| {
            let value = f32::from_bits(word);
            if self.sweep > 0.0 && route.at_origin {
                let offset = f32::from_bits(route.place_offset);
                (value / self.sweep) * (self.sweep - offset) + offset
            } else {
                value
            }
        };
        let target = scale(route.target_progress);
        // At the last step the game sets current and target together and
        // writes -100 to the advance field (0x1448444..0x1448465).
        if !route.at_origin && route.raw_advance == (-100.0f32).to_bits() {
            self.current = target;
        }
        let next = self.current + dt * progress_rate;
        self.current = if next < 0.0 { 0.0 } else { next.min(target) };
        Progress {
            first: self.sweep.to_bits(),
            current: self.current.to_bits(),
            secondary: route.place_offset,
            advance: scale(route.raw_advance).to_bits(),
            flag: route.flag,
            ..Default::default()
        }
    }
}

struct CachedArrow {
    m: Memory,
    address: usize,
    name: Box<[u8]>,
    provinces: Box<[i32]>,
    total_len: u32,
    path: Box<[[u32; 3]]>,
    anchor: [u32; 3],
    motion: Motion,
}

impl Drop for CachedArrow {
    fn drop(&mut self) {
        if let Err(error) = self.m.vslot(self.address, 0).and_then(|destroy| self.m.call(destroy, &[self.address, 1])) {
            log_once!("drawing: cannot release a movement arrow: {error}");
        }
    }
}

impl CachedArrow {
    fn create(m: &Memory, name: &[u8]) -> Result<Self> {
        let graphics = m.ptr(m.at(GRAPHICS_GLOBAL))?;
        let style = game_string::with_string(m, name, |text| LOOKUP.call(m, [graphics, text]))?;
        if style == 0 {
            return Err("missing movement arrow style".into());
        }
        let address = m.call(m.vslot(style, CREATE)?, &[style])?;
        if address == 0 {
            return Err("cannot create movement arrow".into());
        }
        Ok(Self { m: *m, address, name: name.into(), provinces: Box::default(), total_len: 0, path: Box::default(), anchor: [0; 3], motion: Motion::default() })
    }

    fn geometry(&mut self, route: &PublishedUnitArrow, style: usize) -> Result<()> {
        if self.path == route.path_points && self.anchor == route.anchor {
            return Ok(());
        }
        let m = &self.m;
        let map_width = Map::current(m)?.ok_or("missing movement arrow map")?.grid_width(m)? as f32;
        let half_width = f32::from_bits(m.u32(style + HALF_WIDTH)?);
        let vector = self.address + PATH;
        write_points(m, vector, &route.path_points)?;
        // These three methods take floating-point arguments in XMM registers.
        unsafe {
            let adjust: unsafe extern "C" fn(usize, f32) = std::mem::transmute(m.at(ADJUST));
            let measure: unsafe extern "C" fn(usize, f32) = std::mem::transmute(m.at(MEASURE));
            let position: unsafe extern "C" fn(usize, *const u32, f32, f32) = std::mem::transmute(m.at(POSITION));
            adjust(vector, half_width);
            BUILD.call(m, [self.address, vector])?;
            measure(self.address, map_width);
            position(self.address, route.anchor.as_ptr(), 0.0, 1.0);
        }
        self.path.clone_from(&route.path_points);
        self.anchor = route.anchor;
        Ok(())
    }
}

fn write_points(m: &Memory, vector: usize, points: &[[u32; 3]]) -> Result<()> {
    let old = [m.ptr(vector)?, m.ptr(vector + 8)?, m.ptr(vector + CAPACITY)?];
    let bytes = std::mem::size_of_val(points);
    let available = old[2].checked_sub(old[0]).ok_or("invalid movement arrow capacity")?;
    let mut start = old[0];
    if bytes > available {
        // The native vector owns the allocation. For large blocks its
        // destructor reads the original allocation just before the data.
        let block = game_heap::new(m, if bytes >= LARGE { bytes + EXTRA } else { bytes })?;
        if block == 0 {
            return Err("cannot allocate a movement arrow path".into());
        }
        start = block;
        if bytes >= LARGE {
            start = (block + EXTRA) & !ALIGN_MASK;
            unsafe { (start as *mut usize).sub(1).write(block) };
        }
        // This is the private, writable vector of the newly created arrow.
        unsafe { (vector as *mut [usize; 3]).write([start, start + bytes, start + bytes]) };
        game_heap::free_vector(m, old)?;
    } else {
        m.write(vector + 8, &(start + bytes).to_le_bytes())?;
    }
    if !points.is_empty() {
        unsafe { std::ptr::copy_nonoverlapping(points.as_ptr(), start as *mut [u32; 3], points.len()) };
    }
    Ok(())
}

pub(in crate::drawing::arrows) struct Cache {
    pub(in crate::drawing::arrows) generation: u64,
    idler: usize,
    root: PublicationRoot,
    arrows: HashMap<MapUnitId, CachedArrow>,
}

impl Cache {
    pub(in crate::drawing::arrows) fn new(generation: u64, idler: usize, root: PublicationRoot) -> Self {
        Self { generation, idler, root, arrows: HashMap::new() }
    }

    pub(in crate::drawing::arrows) fn matches(&self, generation: u64, idler: usize, root: PublicationRoot) -> bool {
        self.generation == generation && self.idler == idler && self.root.same_context(&root)
    }

    pub(in crate::drawing::arrows) fn reconcile(&mut self, m: &Memory, routes: &[PublishedUnitArrow], selected: &[MapUnitId], dt: f32) -> Result<Resident> {
        let mut frame = Frame::default();
        let mut meshes = Vec::new();
        if selected.is_empty() || routes.is_empty() {
            self.arrows.clear();
            return Ok(Resident::bind(frame, meshes));
        }
        let mut by_id: HashMap<_, _> = routes.iter().map(|route| (route.id, route)).collect();
        let mut groups = BTreeMap::new();
        let mut previous = std::mem::take(&mut self.arrows);
        let sweep_rate = f32::from_bits(m.u32(m.at(SWEEP_RATE))?);
        let progress_rate = f32::from_bits(m.u32(m.at(PROGRESS_RATE))?);
        for id in selected {
            let Some(route) = by_id.remove(id) else { continue };
            let mut cached = match previous.remove(id) {
                Some(mut arrow) if arrow.name == route.style_name => {
                    arrow.motion.reconcile_route(&arrow.provinces, arrow.total_len, route);
                    arrow
                }
                old => {
                    let mut arrow = CachedArrow::create(m, &route.style_name)?;
                    if let Some(old) = old {
                        arrow.motion = old.motion;
                        arrow.motion.reconcile_route(&old.provinces, old.total_len, route);
                    }
                    arrow
                }
            };
            cached.provinces.clone_from(&route.provinces);
            cached.total_len = route.total_len;
            let address = cached.address;
            let style = m.ptr(address + STYLE)?;
            let index = m.u16(style + STYLE_INDEX)? as i16;
            if index < 0 {
                return Err("invalid movement arrow style index".into());
            }
            cached.geometry(route, style)?;
            let progress = cached.motion.advance(route, dt, sweep_rate, progress_rate);
            let mut boxes = Boxes::default();
            unsafe { read_array(m, address + WRAPPED, std::slice::from_mut(&mut boxes))? };
            boxes.pad = [0; 3];
            let group = match groups.entry(index) {
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                std::collections::btree_map::Entry::Vacant(entry) => entry.insert(Group { style: Style::read(m, style)?, order: Vec::new() }),
            };
            group.order.push(frame.arrows.len());
            frame.arrows.push(Arrow { visible: m.u8(address + VISIBLE)? | 2, progress, boxes });
            meshes.push(m.ptr(address + MESH)?);
            self.arrows.insert(*id, cached);
        }
        let groups: Vec<_> = groups.into_values().collect();
        frame.views[0] = groups.clone();
        frame.views[1] = groups.clone();
        frame.views[2] = groups;
        Ok(Resident::bind(frame, meshes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{MapUnitKind, Revision, SessionId, Viewer, ViewerSerial, WorldIncarnation};
    use eu4_harmony_core_native::test_image::{Image, Object as Buffer};
    use eu4_harmony_core_world::Tag;

    fn route(kind: MapUnitKind) -> PublishedUnitArrow {
        PublishedUnitArrow {
            id: MapUnitId { id: 9, kind },
            style_name: b"moveArrow".as_slice().into(),
            provinces: Box::new([10, 20, 30]),
            path_points: Box::new([[1; 3], [2; 3], [3; 3], [4; 3]]),
            anchor: [1; 3],
            total_len: 100.0f32.to_bits(),
            place_offset: 5.0f32.to_bits(),
            at_origin: true,
            target_progress: 15.0f32.to_bits(),
            raw_advance: 10.0f32.to_bits(),
            flag: 1,
        }
    }

    #[test]
    fn route_tail_progression_preserves_sweep_while_redirect_resets_motion() {
        let mut motion = Motion { sweep: 100.0, current: 45.0 };
        let mut next = route(MapUnitKind::Army);
        next.provinces = Box::new([20, 30]);
        next.total_len = 65.0f32.to_bits();
        next.target_progress = 12.0f32.to_bits();
        next.at_origin = true;

        // Advancing along the remaining tail [20, 30] of [10, 20, 30] shifts
        // `current` by the completed 35.0 segment and keeps `sweep` full.
        motion.reconcile_route(&[10, 20, 30], 100.0f32.to_bits(), &next);
        assert_eq!(motion, Motion { sweep: 100.0, current: 10.0 });
        let step = motion.advance(&next, 0.1, 1.0, 10.0);
        assert_eq!(f32::from_bits(step.first), 65.0);
        assert!((f32::from_bits(step.current) - 11.0).abs() < 1e-4);

        // Redirecting to a different destination [20, 40], shortening [10, 20],
        // or extending [20, 30, 50] resets both `sweep` and `current` to 0.0.
        for replacement in [Box::new([20, 40]) as Box<[i32]>, Box::new([10, 20]), Box::new([20, 30, 50])] {
            let mut redirected = Motion { sweep: 65.0, current: 11.0 };
            next.provinces = replacement;
            redirected.reconcile_route(&[20, 30], 65.0f32.to_bits(), &next);
            assert_eq!(redirected, Motion::default());
        }
    }

    #[test]
    fn sweep_scales_progress_only_at_origin_and_stops_at_the_end() {
        let mut motion = Motion::default();
        let mut route = route(MapUnitKind::Army);
        let step = motion.advance(&route, 0.25, 1.0, 10.0);
        assert_eq!(step.values().map(f32::from_bits), [25.0, 2.5, 5.0, 13.0, 0.0, 25.0]);
        assert_eq!(motion.advance(&route, 2.0, 1.0, 10.0).values().map(f32::from_bits), [100.0, 19.25, 5.0, 14.5, 0.0, 100.0]);
        route.at_origin = false;
        route.flag = 0;
        assert_eq!(motion.advance(&route, 0.1, 1.0, 10.0).values().map(f32::from_bits), [100.0, 15.0, 5.0, 10.0, -1.0, -1.0]);
        route.raw_advance = (-100.0f32).to_bits();
        route.target_progress = 33.0f32.to_bits();
        assert_eq!(motion.advance(&route, 0.0, 1.0, 10.0).current, route.target_progress);
    }

    #[test]
    fn gui_selection_reuses_geometry_and_retires_missing_routes_across_all_map_cameras() {
        extern "C" fn lookup(graphics: usize, _: usize) -> usize {
            graphics
        }
        extern "C" fn create(style: usize) -> usize {
            unsafe { *((style + 16) as *const usize) }
        }
        extern "C" fn destroy(arrow: usize, release: usize) {
            unsafe { *((arrow + 16) as *mut usize) += release };
        }
        extern "C" fn build(arrow: usize, _: usize) {
            unsafe { *((arrow + 24) as *mut usize) += 1 };
        }
        extern "C" fn adjust(_: usize, _: f32) {}
        extern "C" fn position(arrow: usize, anchor: *const u32, _: f32, _: f32) {
            unsafe { *((arrow + BOUNDS) as *mut u32) = *anchor };
        }

        let image = Image::new();
        let m = image.memory();
        let style = Buffer::new(EFFECT + 4).points_to(0, Buffer::new(CREATE + 8).u64(CREATE, create as *const () as u64)).u32(STYLE_INDEX, 7).u32(EFFECT, 42);
        let path = Buffer::new(48);
        let arrow = Buffer::new(0xc0)
            .points_to(0, Buffer::new(8).u64(0, destroy as *const () as u64))
            .u64(STYLE, style.at() as u64)
            .u64(MESH, 73)
            .u8(VISIBLE, 1)
            .u64(PATH, path.at() as u64)
            .u64(PATH + CAPACITY, (path.at() + 48) as u64);
        style.set(16, &arrow.at().to_le_bytes());
        let map = Buffer::new(0x30).i32(Map::GRID_WIDTH, 5632);
        image
            .u64(eu4_harmony_core_native::objects::campaign::globals::MAP, map.at() as u64)
            .u64(GRAPHICS_GLOBAL, style.at() as u64)
            .i32(SWEEP_RATE, 1.0f32.to_bits() as i32)
            .i32(PROGRESS_RATE, 10.0f32.to_bits() as i32)
            .function(LOOKUP.rva(), lookup as *const ())
            .function(ADJUST, adjust as *const ())
            .function(BUILD.rva(), build as *const ())
            .function(MEASURE, adjust as *const ())
            .function(POSITION, position as *const ());
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(1)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        let mut cache = Cache::new(1, 1, root);
        let mut paths = [route(MapUnitKind::Army), route(MapUnitKind::Navy)];
        let id = paths[1].id;
        let first = cache.reconcile(m, &paths, &[id, id], 0.25).unwrap();
        assert_eq!(first.objects.len(), 1);
        assert_eq!(first.objects[0].mesh, 73);
        assert_eq!(first.objects[0].visible, 3);
        assert_eq!(first.frame.arrows[0].progress.first, 25.0f32.to_bits());
        for groups in &first.frame.views[..3] {
            assert_eq!(groups[0].style.effect, 42);
            assert_eq!(groups[0].order, [0]);
        }
        assert!(first.frame.views[3..].iter().all(Vec::is_empty));
        assert!(cache.arrows.contains_key(&id));
        let next = cache.reconcile(m, &paths, &[id], 0.25).unwrap();
        assert_eq!(next.frame.arrows[0].progress.first, 50.0f32.to_bits());
        assert_eq!(m.ptr(arrow.at() + 24).unwrap(), 1);
        paths[1].anchor = [2; 3];
        let changed = cache.reconcile(m, &paths, &[id], 0.0).unwrap();
        assert_eq!(changed.objects[0].boxes.primary[0], 2);
        assert_eq!(first.objects[0].boxes.primary[0], 1);
        assert_eq!(m.ptr(arrow.at() + 24).unwrap(), 2);
        assert!(cache.reconcile(m, &paths[..1], &[id], 0.25).unwrap().objects.is_empty());
        assert_eq!(m.ptr(arrow.at() + 16).unwrap(), 1);
        let again = cache.reconcile(m, &paths, &[id], 0.0).unwrap();
        assert_eq!(again.frame.arrows[0].progress.first, 0);
        assert!(cache.reconcile(m, &paths, &[], 0.0).unwrap().objects.is_empty());
        assert_eq!(m.ptr(arrow.at() + 16).unwrap(), 2);
    }
}
