use super::*;
use crate::drawing::publication::PublicationSeq;
use eu4_harmony_core_native::objects::application::globals::SETTINGS;
use units::UnitAnimState;
mod direct;
mod moving;
#[cfg(feature = "dev")]
pub(in crate::drawing) use direct::has_pending_floating_text;
pub(in crate::drawing) use direct::{step_floating_texts_on_draw, FloatingMapTextItem, FloatingMapTextQueue};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ProvinceViewState {
    active: bool,
    show: bool,
    detail: bool,
}

#[derive(Default)]
struct State {
    lifetime: Option<Lifetime>,
    sequence: Option<PublicationSeq>,
    cities: Option<bool>,
    views: Option<[Option<Frustum>; 3]>,
    province_views: Vec<ProvinceViewState>,
    route_views: Vec<bool>,
    flags: flags::Snapshot,
    markers: Vec<Marker>,
    trips: HashMap<EnvoyTripKey, moving::Tracker>,
    caravans: HashMap<usize, moving::Caravan>,
    owners: HashMap<usize, Tag>,
}
#[derive(Default)]
struct Marker {
    city: Option<Arc<[CityEntitySpec]>>,
    smoke: Option<Smoke>,
    unit_anims: [Option<(usize, UnitAnimState, UnitAnimState)>; UNIT_COUNT],
}
static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
pub(super) fn reset() {
    direct::clear();
    let mut state = STATE.lock().unwrap();
    let mut old = std::mem::take(&mut *state);
    if !super::super::on_main() {
        // Only the GUI can retire entities. Its next reset or first frame
        // consumes these trackers before using the new lifetime.
        state.trips = std::mem::take(&mut old.trips);
        return;
    }
    drop(state);
    if !old.trips.is_empty() {
        old.release(&eu4_harmony_core_native::hooked_memory());
    }
}
impl State {
    fn release(self, m: &Memory) {
        for tracker in self.trips.into_values() {
            if let Err(e) = destroy(m, tracker.entity) {
                log_once!("drawing: could not retire an envoy: {e}");
            }
        }
    }
}
struct Frame<'a> {
    m: &'a Memory,
    map: usize,
    data: usize,
    scene: &'a PublishedScene,
    sequence: PublicationSeq,
    flags: &'a flags::Snapshot,
    previous: &'a flags::Snapshot,
    views: [Option<Frustum>; 3],
    dt: f32,
}
pub(in crate::drawing) fn reconcile_published_scene(
    m: &Memory,
    idler: usize,
    publication: &Publication,
    flags: &flags::Snapshot,
    dt: f32,
) -> Result<crate::drawing::snapshot::WorldSnapshot> {
    assert!(panels::on_gui_thread());
    let settings = m.ptr(m.at(SETTINGS))?;
    let app = m.ptr(m.at(crate::drawing::APP))?;
    if settings != 0 && app != 0 {
        let graphics = m.ptr(app + 0x348)?;
        if graphics != 0 {
            let target = m.ptr(graphics + 0x28)?;
            if target != 0 {
                m.write(target + 0xa0, &[m.u8(settings + 0x147)?])?;
            }
        }
    }
    let scene = publication.scene.as_deref().ok_or("missing scene publication")?;
    let map = m.ptr(m.ptr(idler + 0x330)? + 0x360)?;
    let camera = m.ptr(idler + 0x1200)?;
    let views = meshes::projection::views(m, camera)?;
    if scene.rnw_generating || m.u32(map + MARKER_COUNT)? as usize != scene.provinces.len() {
        return Err("scene geometry changed".into());
    }
    crate::drawing::prepare::CLEAR_LISTS.call(m, [])?;
    let geometry = &scene.icons.geometry;
    if geometry.len() != scene.provinces.len() {
        return Err("incomplete province geometry".into());
    }
    install_published_geometry(geometry);
    let data = m.ptr(map + 0x30)?;
    let mut state = std::mem::take(&mut *STATE.lock().unwrap());
    let lifetime = Lifetime::from(publication.root());
    if state.lifetime != Some(lifetime) {
        state.release(m);
        state = State { lifetime: Some(lifetime), ..Default::default() };
    }
    let previous = state.flags.clone();
    let frame = Frame { m, map, data, scene, sequence: publication.sequence(), flags, previous: &previous, views, dt: dt.clamp(0., 0.1) };
    let result = frame.apply(idler, geometry, &mut state, publication.map_units());
    if result.is_ok() {
        state.sequence = Some(frame.sequence);
        state.views = Some(views);
        state.flags = flags.clone();
    }
    *STATE.lock().unwrap() = state;
    result
}

pub(in crate::drawing) fn needs_camera_reconcile(m: &Memory, idler: usize, publication: &Publication) -> bool {
    assert!(panels::on_gui_thread());
    let Some(scene) = publication.scene.as_deref() else { return false };
    if scene.rnw_generating {
        return false;
    }
    let check = || -> Result<bool> {
        let map = m.ptr(m.ptr(idler + 0x330)? + 0x360)?;
        let camera = m.ptr(idler + 0x1200)?;
        let views = meshes::projection::views(m, camera)?;
        let cities = m.u8(m.ptr(m.at(SETTINGS))? + CITY_SETTING)? != 0;
        let range = float(m, m.at(meshes::DETAIL_RANGE))?;
        let range_sq = range * range;
        let geometry = &scene.icons.geometry;
        if geometry.len() != scene.provinces.len() || m.u32(map + MARKER_COUNT)? as usize != scene.provinces.len() {
            return Ok(false);
        }
        let lifetime = Lifetime::from(publication.root());
        let sequence = publication.sequence();
        let mut state = STATE.lock().unwrap();
        if state.lifetime != Some(lifetime) || state.sequence != Some(sequence) || state.cities != Some(cities) || state.province_views.len() != geometry.len()
        {
            return Ok(true);
        }
        if state.views.as_ref() == Some(&views) {
            return Ok(false);
        }
        for (i, geom) in geometry.iter().enumerate().skip(1) {
            let proj = geom.project(views.iter().enumerate().filter_map(|(idx, v)| Some((idx, v.as_ref()?))));
            let current = ProvinceViewState {
                active: proj.intersects,
                show: proj.intersects || !scene.provinces[i].units.is_empty(),
                detail: proj.distance_squared < range_sq,
            };
            if state.province_views[i] != current {
                return Ok(true);
            }
        }
        let routes = containers::pointers(m, map + 0x4b8, containers::MOST)?;
        if !routes.is_empty() && routes.len() != scene.routes.len() {
            return Ok(true);
        }
        if state.route_views.len() != routes.len() {
            return Ok(true);
        }
        for ((&route, value), &prior) in routes.iter().zip(&scene.routes).zip(&state.route_views) {
            let advance = if route == 0 {
                false
            } else {
                let bounds = routes::Bounds::read(m, route)?;
                value.visible && value.mode != 0 && views.iter().flatten().any(|v| bounds.intersects(v))
            };
            if advance != prior {
                return Ok(true);
            }
        }
        state.views = Some(views);
        Ok(false)
    };
    check().unwrap_or(true)
}
fn destroy(m: &Memory, entity: usize) -> Result<()> {
    if entity != 0 {
        GameFunction::at(points::DESTROY_ENTITY).call(m, [entity])?;
        game_heap::delete(m, entity, 0x118)?;
    }
    Ok(())
}
fn visible(m: &Memory, entity: usize, show: bool) -> Result<()> {
    if entity != 0 {
        GameFunction::at(points::SHOW_ENTITY).call(m, [entity, show as usize])?;
    }
    Ok(())
}
fn create(m: &Memory, desc: Address) -> Result<usize> {
    let entity = GameFunction::at(points::CREATE_ENTITY).call(m, [desc.get(), 7, 0])?;
    if entity == 0 {
        return Err("could not create scene entity".into());
    }
    Ok(entity)
}
const IDENTITY_4X4: [f32; 16] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
const ENTITY_MESH: usize = 0x10;
const ENTITY_CHILDREN: [usize; 2] = [0xa8, 0xc0];
const MESH_SKELETON: usize = 0x58;
const ANIM_SKELETON_DEF: usize = 0x08;
const ANIM_LOCAL_BONES: usize = 0x10;
const ANIM_SKINNING_BONES: usize = 0x18;
const ANIM_POSE_VISIBLE: usize = 0x20;
const ANIM_ACTIVE_CLIP: usize = 0x48;
const MAX_POSE_BONES: usize = 256;
const MAX_ENTITY_DEPTH: usize = 16;

fn refresh_pose(m: &Memory, entity: usize) -> Result<()> {
    refresh_pose_tree(m, entity, 0)
}

fn refresh_pose_tree(m: &Memory, entity: usize, depth: usize) -> Result<()> {
    if entity == 0 || depth >= MAX_ENTITY_DEPTH {
        return Ok(());
    }
    let mesh = m.ptr(entity + ENTITY_MESH)?;
    if mesh != 0 && m.ptr(mesh)? == m.at(meshes::MESH_CLASS) {
        let anim = m.ptr(mesh + MESH_SKELETON)?;
        if anim != 0 {
            if m.ptr(anim + ANIM_ACTIVE_CLIP)? != 0 {
                let latch = anim + ANIM_POSE_VISIBLE;
                let old = m.u8(latch)?;
                if old == 0 {
                    m.write(latch, &[1])?;
                }
                let result = GameFunction::at(crate::drawing::animations::ANIM_UPDATED_NOW).call(m, [anim]);
                if old == 0 {
                    let _ = m.write(latch, &[0]);
                }
                result?;
            } else {
                let skel = m.ptr(anim + ANIM_SKELETON_DEF)?;
                let count = if skel != 0 { m.i32(skel)?.clamp(0, MAX_POSE_BONES as i32) as usize } else { 0 };
                let bytes: &[u8] = unsafe { std::slice::from_raw_parts(IDENTITY_4X4.as_ptr().cast(), std::mem::size_of_val(&IDENTITY_4X4)) };
                for table in [ANIM_LOCAL_BONES, ANIM_SKINNING_BONES] {
                    let base = m.ptr(anim + table)?;
                    if base != 0 {
                        for bone in 0..count {
                            m.write(base + bone * 64, bytes)?;
                        }
                    }
                }
            }
        }
    }
    for list in ENTITY_CHILDREN {
        for slot in span(m, entity + list, 8)? {
            refresh_pose_tree(m, m.ptr(slot)?, depth + 1)?;
        }
    }
    Ok(())
}

fn transform(m: &Memory, entity: usize, pos: [f32; 3], yaw: f32) -> Result<()> {
    transform_scaled(m, entity, pos, yaw, 1.)
}
fn transform_scaled(m: &Memory, entity: usize, pos: [f32; 3], yaw: f32, scale: f32) -> Result<()> {
    let (s, c) = yaw.sin_cos();
    let s = s * scale;
    let c = c * scale;
    let [x, y, z] = pos;
    let matrix = [c, 0., s, 0., 0., scale, 0., 0., -s, 0., c, 0., x, y, z, 1.];
    GameFunction::at(points::SET_TRANSFORM).call(m, [entity, matrix.as_ptr() as usize])?;
    let has_children = ENTITY_CHILDREN.into_iter().any(|list| m.ptr(entity + list).ok() != m.ptr(entity + list + 8).ok());
    if has_children {
        GameFunction::at(points::UPDATE_WORLD_TRANSFORM).call(m, [entity, IDENTITY_4X4.as_ptr() as usize])?;
    }
    Ok(())
}
impl UnitAnimState {
    fn name(self) -> &'static std::ffi::CStr {
        match self {
            Self::Idle => c"idle",
            Self::Walk => c"walk",
            Self::Move => c"move",
            Self::Retreat => c"retreat",
            Self::Attack => c"attack",
            // The siege pair at 0x1327830 names attack and idle.
            Self::Siege => c"attack",
        }
    }
}
fn animate(m: &Memory, entity: usize, name: usize, phase: f32) -> Result<bool> {
    let options = [0u32, 1f32.to_bits(), phase.to_bits(), 0, 0, 0x101];
    let hash = GameFunction::at(points::ANIMATION_NAME).call(m, [name])?;
    Ok(GameFunction::at(points::PLAY_ANIMATION).call(m, [entity, hash, options.as_ptr() as usize])? as u8 != 0)
}
fn play(m: &Memory, entity: usize, anim: UnitAnimState, phase: f32) -> Result<bool> {
    animate(m, entity, anim.name().as_ptr() as usize, phase)
}
impl Frame<'_> {
    fn apply(
        &self,
        idler: usize,
        geometry: &[super::super::icons::province::Province],
        state: &mut State,
        units: &[crate::drawing::publication::PublishedMapUnit],
    ) -> Result<crate::drawing::snapshot::WorldSnapshot> {
        let m = self.m;
        let markers = m.ptr(self.map + MARKERS)?;
        let range = float(m, m.at(meshes::DETAIL_RANGE))?;
        let cities = m.u8(m.ptr(m.at(SETTINGS))? + CITY_SETTING)? != 0;
        let mut owners = HashMap::new();
        let mut active = vec![false; geometry.len()];
        let mut route_views = Vec::new();
        let routes = self.caravans(&mut state.caravans, &state.owners, &mut owners, &mut route_views)?;
        let mut province_views = vec![ProvinceViewState::default(); geometry.len()];
        state.markers.resize_with(geometry.len(), Marker::default);
        direct::drain(m, markers, idler, geometry.len(), state.lifetime.unwrap())?;
        for (i, geom) in geometry.iter().enumerate().skip(1) {
            let proj = geom.project(self.views.iter().enumerate().filter_map(|(i, v)| Some((i, v.as_ref()?))));
            let forced = geom.forced && state.sequence != Some(self.sequence);
            active[i] = proj.intersects || forced;
            let detail = proj.distance_squared < range * range;
            let marker = markers + i * MARKER_SIZE;
            // 0x13218c6 consumes the request once. A repaint of this
            // publication must leave a later request for the next capture.
            if forced {
                GameFunction::at(points::SET_MARKER_BIT).call(m, [marker + MARKER_STATE, 6, 0])?;
            }
            let id = ProvinceId::new(i as u32).ok_or("invalid marker id")?;
            let p = &self.scene.provinces[i];
            let cached = &mut state.markers[i];
            // A held publication can cross a seam before the next world update.
            // Mesh submission performs the per-view sphere and province tests.
            let show = active[i] || !p.units.is_empty();
            province_views[i] = ProvinceViewState { active: active[i], show, detail };
            let mut bind = |offset, desc, owner| self.bind(marker + offset, desc, owner, &state.owners, &mut owners);
            let flag = bind(8, self.scene.flag.filter(|_| p.flag_owner.is_some()), p.flag_owner)?;
            if flag.entity != 0 && flag.created {
                let mut pos = position(m, marker + 0x2e8)?;
                pos[0] -= 0.8;
                pos[2] += 0.8;
                play(m, flag.entity, UnitAnimState::Idle, 0.)?;
                refresh_pose(m, flag.entity)?;
                transform(m, flag.entity, pos, 0.)?;
            }
            for (offset, desc, anchor, rotation) in
                [(0x10, p.port_desc, 0x2f4, 0x5b0), (0xb8, p.tradepost_desc, 0x3f0, 0x604), (0xd0, p.trade_node_desc, 0x414, 0)]
            {
                let model = bind(offset, desc.filter(|_| show), None)?;
                if model.created {
                    play(m, model.entity, UnitAnimState::Idle, 0.)?;
                }
                let mut smoke_changed = false;
                if offset == 0x10 {
                    if model.entity == 0 {
                        cached.smoke = None;
                    } else if model.created || cached.smoke != Some(p.smoke) {
                        smoke(m, model.entity, p.smoke)?;
                        cached.smoke = Some(p.smoke);
                        smoke_changed = true;
                    }
                }
                if model.created || smoke_changed {
                    refresh_pose(m, model.entity)?;
                }
                if model.created {
                    let yaw = match rotation {
                        0 => 0.,
                        0x5b0 => -city_yaw(m, marker, id)?,
                        _ => -float(m, marker + rotation)?,
                    };
                    transform(m, model.entity, position(m, marker + anchor)?, yaw)?;
                }
            }
            self.city(cached, marker, p, show && cities, detail)?;
            self.direct(marker, i, p, show, detail, proj.view)?;
            let mut slots = self.scene.unit_slots(id).iter().peekable();
            for slot in 0..UNIT_COUNT {
                let unit = slots.next_if(|u| u.slot as usize == slot).filter(|_| show);
                let model = bind(UNITS + slot * 8, unit.and_then(|u| u.entity_desc), unit.map(|u| u.owner))?;
                if let Some(unit) = unit.filter(|_| model.entity != 0) {
                    let desired = (model.entity, unit.primary_anim, unit.fallback_anim);
                    let needs_play = model.created || cached.unit_anims[slot] != Some(desired) || meshes::PLAYING.call(m, [model.entity])? as u8 == 0;
                    if needs_play {
                        let mut sample = 0i32;
                        if (9..=10).contains(&slot) {
                            GameFunction::at(points::BATTLE_PHASE).call(m, [marker + 0xa28, std::ptr::from_mut(&mut sample) as usize])?;
                        }
                        let phase = sample as f32 / 1000. * 2.;
                        if !play(m, model.entity, unit.primary_anim, phase)? {
                            play(m, model.entity, unit.fallback_anim, phase)?;
                        }
                        refresh_pose(m, model.entity)?;
                        cached.unit_anims[slot] = Some(desired);
                    }
                    let scale = if slot == 19 { float(m, m.at(points::NAVAL_SCALE))? } else { 1. };
                    transform_scaled(m, model.entity, unit.pos, unit.facing, scale)?;
                } else {
                    cached.unit_anims[slot] = None;
                }
            }
            for offset in (FIRST_ENTITY..UNITS).step_by(8) {
                visible(m, m.ptr(marker + offset)?, show)?;
            }
            GameFunction::at(points::SET_MARKER_BIT).call(m, [marker + MARKER_STATE, 5, show as usize])?;
        }
        self.envoys(&mut state.trips, &active)?;
        state.owners = owners;
        state.cities = Some(cities);
        state.province_views = province_views;
        state.route_views = route_views;
        GameFunction::at(points::UPDATE_AMBIENT).call(m, [self.map])?;
        let mut meshes = meshes::Snapshot::default();
        meshes.capture_reconciled(m, self.map, units)?;
        Ok(crate::drawing::snapshot::WorldSnapshot::reconciled(meshes, routes))
    }
    fn material(&self, tag: Tag, entity: usize) -> Result<()> {
        flags::apply_entity_material(self.m, self.flags.values(), self.map, tag, entity)
    }
    fn bind(&self, slot: usize, desc: Option<Address>, owner: Option<Tag>, prior: &HashMap<usize, Tag>, owners: &mut HashMap<usize, Tag>) -> Result<Model> {
        let m = self.m;
        let old = m.ptr(slot)?;
        let mut entity = old;
        if old != 0 && Some(m.ptr(old)?) != desc.map(Address::get) {
            m.write(slot, &0usize.to_le_bytes())?;
            destroy(m, old)?;
            entity = 0;
        }
        let created = entity == 0 && desc.is_some();
        if let Some(desc) = desc.filter(|_| created) {
            entity = create(m, desc)?;
            m.write(slot, &entity.to_le_bytes())?;
        }
        if let Some(tag) = owner.filter(|_| entity != 0) {
            if created || prior.get(&slot) != Some(&tag) || self.flags.changed(self.previous, tag) {
                self.material(tag, entity)?;
            }
            owners.insert(slot, tag);
        }
        Ok(Model { entity, created })
    }
    fn city(&self, cached: &mut Marker, marker: usize, p: &PublishedProvinceScene, show: bool, detail: bool) -> Result<()> {
        let m = self.m;
        let desired = show.then_some(&p.city_entities);
        let changed = match (&cached.city, desired) {
            (Some(a), Some(b)) => !Arc::ptr_eq(a, b) || p.owner.is_some_and(|tag| self.flags.changed(self.previous, tag)),
            (None, None) => false,
            _ => true,
        };
        let lists = marker + 0x728;
        for i in 0..5 {
            let list = lists + i * 24;
            if changed || !show {
                for slot in span(m, list, 8)?.rev() {
                    let entity = m.ptr(slot)?;
                    m.write(list + 8, &slot.to_le_bytes())?;
                    destroy(m, entity)?;
                }
            }
        }
        if changed {
            cached.city = None;
            if let Some(items) = desired {
                for spec in items.iter() {
                    let entity = create(m, spec.desc)?;
                    let list = lists + spec.list as usize * 24;
                    if let Err(e) = GameFunction::at(points::APPEND_ENTITY).call(m, [list, std::ptr::from_ref(&entity) as usize]) {
                        destroy(m, entity)?;
                        return Err(e);
                    }
                    if spec.apply_owner_flag {
                        self.material(p.owner.unwrap_or_default(), entity)?;
                    }
                    if spec.play_idle {
                        play(m, entity, UnitAnimState::Idle, 0.)?;
                    }
                    refresh_pose(m, entity)?;
                    transform(m, entity, spec.pos, spec.yaw)?;
                }
                cached.city = Some(items.clone());
            }
        }
        for i in 0..5 {
            for slot in span(m, lists + i * 24, 8)? {
                visible(m, m.ptr(slot)?, show && detail)?;
            }
        }
        Ok(())
    }
}
struct Model {
    entity: usize,
    created: bool,
}
fn smoke(m: &Memory, entity: usize, state: Smoke) -> Result<()> {
    let name = match state.siege {
        1 => c"siege_1",
        2 => c"siege_2",
        3 => c"siege_3",
        4 => c"siege_4",
        5 => c"siege_breach",
        _ => c"idle",
    };
    animate(m, entity, name.as_ptr() as usize, 0.)?;
    if let Some(name) = state.devastation {
        animate(m, entity, name.get(), 0.)?;
    }
    if state.white {
        animate(m, entity, c"white_smoke".as_ptr() as usize, 0.)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{
        map::{SHAPES, SHAPE_SIZE},
        APP, WORLD,
    };
    use eu4_harmony_core_native::test_image::{Image, Object};
    extern "C" fn noop() -> usize {
        1
    }
    extern "C" fn make(desc: usize) -> usize {
        desc
    }
    extern "C" fn material(entity: usize, data: *const u8, size: usize) -> usize {
        unsafe {
            *((entity + 8) as *mut usize) += 1;
            std::ptr::copy_nonoverlapping(data, (entity + 0x120) as *mut u8, size);
        }
        0
    }
    extern "C" fn pose(entity: usize, data: *const f32) -> usize {
        unsafe {
            std::ptr::copy_nonoverlapping(data, (entity + 0x170) as *mut f32, 16);
        }
        0
    }
    extern "C" fn show(entity: usize, value: u8) -> usize {
        unsafe {
            *((entity + 0xe8) as *mut u8) = value;
        }
        0
    }
    extern "C" fn set_bit(bits: *mut u32, bit: u32, value: u32) -> usize {
        unsafe {
            *bits = (*bits & !(1 << bit)) | (value << bit);
        }
        0
    }
    extern "C" fn ground(_: usize, _: f32, _: f32) -> f32 {
        100.
    }
    #[test]
    fn reconcile_flag_port_unit_and_envoy_without_world_or_country_manager() {
        let _lock = panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let nodes = Object::new(48);
        let trees = Object::new(4 * 40);
        for i in 1..4 {
            trees.set(i * 40 + 16, &nodes.at().to_le_bytes());
            trees.set(i * 40 + 24, &(nodes.at() + 48).to_le_bytes());
        }
        let manager = Object::new(64).u64(24, trees.at() as u64).u64(32, (trees.at() + 160) as u64);
        let settings = Object::new(0x150).u8(CITY_SETTING, 1).u8(0x147, 7);
        let shapes = Object::new(2 * SHAPE_SIZE);
        let markers = Object::new(2 * MARKER_SIZE).u64(MARKER_SIZE + 0x2c8, (shapes.at() + SHAPE_SIZE) as u64);
        let data = Object::new(SHAPES + 24).points_to(0x10, Object::new(8).i32(0, 1)).i32(0x28, 1).i32(0x2c, 1).u64(SHAPES, shapes.at() as u64);
        let caravan = Object::new(0x90).i32(0x80, 1).i32(0x84, 1).i32(0x68, 1);
        let route = Object::new(0x100)
            .u64(0, m.at(routes::CLASS) as u64)
            .points_to(8, Object::new(0x130))
            .u64(0x60, 1234)
            .vector(0x88, &[0; 6])
            .u64(0xa0, caravan.at() as u64)
            .u64(0xa8, (caravan.at() + 0x90) as u64);
        let map = Object::new(0x700).vector(0x4b8, &[route.at() as u64]).u64(0x30, data.at() as u64).u64(MARKERS, markers.at() as u64).u32(MARKER_COUNT, 2);
        let graphics = Object::new(0xa8);
        let app = Object::new(0x368).points_to(0x348, Object::new(0x30).u64(0x28, graphics.at() as u64)).u64(0x360, map.at() as u64);
        let idler = Object::new(0x1208).u64(0x330, app.at() as u64).points_to(0x1200, Object::new(0x800));
        image
            .u64(WORLD, 0)
            .u64(panels::scripted::FLAG_PATTERN_CATALOG, 0)
            .u64(0x233d8d0, 0)
            .u64(APP, app.at() as u64)
            .u64(SETTINGS, settings.at() as u64)
            .u64(0x2349518, manager.at() as u64)
            .u64(0x2367f40, 0)
            .i32(0x233ea7c, 100f32.to_bits() as i32)
            .i32(0x233ea1c, 1f32.to_bits() as i32);
        for rva in [0x10a69e0, 0x13290d0, 0x13290f0, 0x158b590, 0x14fbc80, 0x14fcd70, 0x14f2f70, 0x10a8180, 0x1094f10, 0x14f0c90, 0x17394f0] {
            image.function(rva, noop as *const ());
        }
        image
            .function(0x14fa340, make as *const ())
            .function(0x14fc0b0, material as *const ())
            .function(0x14fb200, pose as *const ())
            .function(0x14fc550, show as *const ())
            .function(0x10afea0, set_bit as *const ())
            .function(0x8905b0, ground as *const ());
        let entity = || {
            let e = Object::new(0x1b0);
            e.set(0, &e.at().to_le_bytes());
            e
        };
        let flag = entity();
        let port = entity();
        let unit = entity();
        let envoy = entity();
        let merchant = entity();
        let design = flags::Snapshot::with_test_colony(1);
        let owner = design.test_colony();
        let p = PublishedProvinceScene {
            owner: Some(owner),
            flag_owner: Some(owner),
            port_desc: Address::new(port.at()),
            caravan: Models { land: Address::new(merchant.at()), naval: None },
            land: true,
            discovered: true,
            units: vec![PublishedUnitSlot {
                slot: 20,
                owner,
                entity_desc: Address::new(unit.at()),
                pos: [3., 4., 5.],
                facing: 0.,
                primary_anim: UnitAnimState::Walk,
                fallback_anim: UnitAnimState::Move,
                strengths: [0; 4],
            }],
            ..Default::default()
        };
        let mut publication = Publication::new_placeholder(test_root(), PublicationSeq::new(1));
        publication.scene = Some(Arc::new(PublishedScene {
            icons: crate::drawing::icons::values::PublishedMapIcons { geometry: vec![Default::default(); 2], ..Default::default() },
            in_game_world: true,
            rnw_generating: false,
            map_mode: 0,
            speed: GameSpeedStep::new(2),
            trade_nodes_enabled: false,
            papal_smoke_province: None,
            flag: Address::new(flag.at()),
            provinces: vec![Default::default(), p],
            envoys: vec![travel::trip(owner, ProvinceId::new(1).unwrap(), Address::new(envoy.at()).unwrap())],
            routes: vec![PublishedTradeRoute { visible: true, mode: 1, constants: 42 }],
        }));
        Arc::get_mut(publication.scene.as_mut().unwrap()).unwrap().icons.geometry[1].forced = true;
        markers.set(MARKER_SIZE + MARKER_STATE, &[0x40]);
        let flags = flags::Snapshot::default();
        let run = |p: &Publication| reconcile_published_scene(m, idler.at(), p, &flags, 0.05).unwrap();
        run(&publication);
        assert_eq!(m.u8(graphics.at() + 0xa0).unwrap(), 7);
        assert_eq!(m.u8(markers.at() + MARKER_SIZE + MARKER_STATE).unwrap() & 0x40, 0);
        markers.set(MARKER_SIZE + MARKER_STATE, &[0x40]);
        run(&publication);
        let marker = markers.at() + MARKER_SIZE;
        assert_eq!(m.u8(marker + MARKER_STATE).unwrap() & 0x40, 0x40);
        assert_eq!(m.ptr(marker + 8).unwrap(), flag.at());
        assert_eq!(m.ptr(marker + 16).unwrap(), port.at());
        assert_eq!(m.ptr(marker + UNITS + 160).unwrap(), unit.at());
        assert_eq!(position(m, unit.at() + 0x1a0).unwrap(), [3., 4., 5.]);
        assert_eq!(m.ptr(caravan.at() + 0x78).unwrap(), merchant.at());
        assert_eq!(m.u8(caravan.at() + 0x89).unwrap(), 0);
        assert_eq!(m.u8(route.at() + 0x50).unwrap(), 0);
        assert_eq!(m.u32(route.at() + 0x58).unwrap(), 0);
        assert_eq!(m.u64(route.at() + 0x70).unwrap(), 0);
        assert_eq!(float(m, caravan.at() + 0x58).unwrap(), 0.);
        assert_eq!(STATE.lock().unwrap().caravans[&caravan.at()].progress(), 0.1);
        for e in [&flag, &unit, &envoy, &merchant] {
            assert_eq!(m.ptr(e.at() + 8).unwrap(), 1);
            assert_eq!(float(m, e.at() + 0x120).unwrap(), 1.);
        }
        assert_eq!(m.u8(envoy.at() + 0xe8).unwrap(), 1);
        assert_eq!(m.u8(port.at() + 0xe8).unwrap(), 1);
        reconcile_published_scene(m, idler.at(), &publication, &design, 0.05).unwrap();
        for e in [&flag, &unit, &envoy, &merchant] {
            assert_eq!(m.ptr(e.at() + 8).unwrap(), 2);
            assert_eq!(m.u32(e.at() + 0x120 + 0x40).unwrap(), 1);
        }
        let scene = Arc::get_mut(publication.scene.as_mut().unwrap()).unwrap();
        scene.envoys.clear();
        scene.provinces[1] = Default::default();
        run(&publication);
        assert_eq!(m.ptr(marker + UNITS + 160).unwrap(), 0);
        assert_eq!(m.ptr(marker + 8).unwrap(), 0);
        assert_eq!(m.ptr(marker + 16).unwrap(), 0);
        assert!(STATE.lock().unwrap().trips.is_empty());
        let weak = Arc::downgrade(publication.scene.as_ref().unwrap());
        publication.recycle();
        assert!(weak.upgrade().is_none());
        reset();
        assert!(STATE.lock().unwrap().caravans.is_empty());
        routes::reset();
        meshes::reset();
    }

    #[test]
    fn refresh_pose_evaluates_skeleton_before_child_attachment_transform_and_restores_visibility_latch() {
        static EVENTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
        extern "C" fn update_now(anim: usize) -> usize {
            let visible = unsafe { *((anim + ANIM_POSE_VISIBLE) as *const u8) };
            assert_eq!(visible, 1);
            EVENTS.lock().unwrap().push("update_now");
            0
        }
        extern "C" fn set_transform(_: usize, _: usize) -> usize {
            EVENTS.lock().unwrap().push("set_transform");
            0
        }
        extern "C" fn update_world(_: usize, _: usize) -> usize {
            EVENTS.lock().unwrap().push("update_world");
            0
        }
        let image = Image::new();
        let m = image.memory();
        image
            .function(crate::drawing::animations::ANIM_UPDATED_NOW, update_now as *const ())
            .function(points::SET_TRANSFORM, set_transform as *const ())
            .function(points::UPDATE_WORLD_TRANSFORM, update_world as *const ());
        let child = Object::new(0x118);
        let anim = Object::new(0xa8).u8(ANIM_POSE_VISIBLE, 0).u64(ANIM_ACTIVE_CLIP, 0x9000);
        let mesh = Object::new(0xf0).u64(0, m.at(meshes::MESH_CLASS) as u64).u64(MESH_SKELETON, anim.at() as u64);
        let parent = Object::new(0x118).u64(ENTITY_MESH, mesh.at() as u64).vector(ENTITY_CHILDREN[0], &[child.at() as u64]);

        EVENTS.lock().unwrap().clear();
        refresh_pose(m, parent.at()).unwrap();
        transform_scaled(m, parent.at(), [1., 2., 3.], 0., 1.).unwrap();
        assert_eq!(m.u8(anim.at() + ANIM_POSE_VISIBLE).unwrap(), 0);
        assert_eq!(&*EVENTS.lock().unwrap(), &["update_now", "set_transform", "update_world"]);
    }

    #[test]
    fn transform_scaled_matches_clausewitz_y_rotation_and_travel_heading() {
        let image = Image::new();
        let m = image.memory();
        image.function(points::SET_TRANSFORM, pose as *const ());
        let entity = Object::new(0x1b0);

        let yaw = -std::f32::consts::FRAC_PI_4;
        let scale = 2.0f32;
        transform_scaled(m, entity.at(), [3., 4., 5.], yaw, scale).unwrap();
        let read_row = |row: usize| -> [f32; 4] { std::array::from_fn(|col| float(m, entity.at() + 0x170 + (row * 4 + col) * 4).unwrap()) };
        let (s, c) = yaw.sin_cos();
        let assert_close = |actual: [f32; 4], expected: [f32; 4]| {
            for (a, e) in actual.into_iter().zip(expected) {
                assert!((a - e).abs() < 1e-6, "matrix mismatch: actual {actual:?} vs expected {expected:?}");
            }
        };
        assert_close(read_row(0), [c * scale, 0., s * scale, 0.]);
        assert_close(read_row(1), [0., scale, 0., 0.]);
        assert_close(read_row(2), [-s * scale, 0., c * scale, 0.]);
        assert_close(read_row(3), [3., 4., 5., 1.]);

        // Both unit facing (`atan2(dz, dx) + FRAC_PI_2` at 0x14490d0) and caravan/envoy
        // heading (`atan2(dx, -dz)` matching 0x1095aa0 on `[-dx, 0, -dz]`) orient the
        // entity's local -Z forward axis along `[dx, 0, dz]`.
        let (dx, dz) = (3.0f32, 4.0f32);
        let len = dx.hypot(dz);
        let unit_yaw = dz.atan2(dx) + std::f32::consts::FRAC_PI_2;
        let travel_yaw = moving::heading_yaw(dx, dz);
        let caravan_seed_yaw = moving::native_caravan_yaw(dz.atan2(dx) + std::f32::consts::PI);
        for heading in [unit_yaw, travel_yaw, caravan_seed_yaw] {
            transform_scaled(m, entity.at(), [0., 0., 0.], heading, 1.0).unwrap();
            assert_close(read_row(0), [-dz / len, 0., dx / len, 0.]);
            assert_close(read_row(2), [-dx / len, 0., -dz / len, 0.]);
        }
    }

    #[test]
    fn camera_pan_and_zoom_on_a_held_publication_materialize_flags_ports_and_cities_on_demand() {
        extern "C" fn append_entity(list: usize, item: *const usize) -> usize {
            unsafe {
                let slot = *((list + 8) as *const usize);
                *(slot as *mut usize) = *item;
                *((list + 8) as *mut usize) = slot + 8;
            }
            0
        }
        let _lock = panels::test_publication_lock();
        reset();
        routes::reset();
        meshes::reset();
        let image = Image::new();
        let m = image.memory();
        let nodes = Object::new(48);
        let trees = Object::new(4 * 40);
        for i in 1..4 {
            trees.set(i * 40 + 16, &nodes.at().to_le_bytes());
            trees.set(i * 40 + 24, &(nodes.at() + 48).to_le_bytes());
        }
        let manager = Object::new(64).u64(24, trees.at() as u64).u64(32, (trees.at() + 160) as u64);
        let settings = Object::new(0x150).u8(CITY_SETTING, 1).u8(0x147, 7);
        let shapes = Object::new(3 * SHAPE_SIZE);
        let city_buf_1 = Object::new(16);
        let city_buf_2 = Object::new(16);
        let house_list_off = 0x728 + city::CityEntityList::House as usize * 24;
        let markers = Object::new(3 * MARKER_SIZE)
            .u64(MARKER_SIZE + 0x2c8, (shapes.at() + SHAPE_SIZE) as u64)
            .u64(MARKER_SIZE + house_list_off, city_buf_1.at() as u64)
            .u64(MARKER_SIZE + house_list_off + 8, city_buf_1.at() as u64)
            .u64(MARKER_SIZE + house_list_off + 16, (city_buf_1.at() + 16) as u64)
            .u64(2 * MARKER_SIZE + 0x2c8, (shapes.at() + 2 * SHAPE_SIZE) as u64)
            .u64(2 * MARKER_SIZE + house_list_off, city_buf_2.at() as u64)
            .u64(2 * MARKER_SIZE + house_list_off + 8, city_buf_2.at() as u64)
            .u64(2 * MARKER_SIZE + house_list_off + 16, (city_buf_2.at() + 16) as u64);
        let data = Object::new(SHAPES + 24).points_to(0x10, Object::new(8).i32(0, 1)).i32(0x28, 1).i32(0x2c, 1).u64(SHAPES, shapes.at() as u64);
        let map = Object::new(0x700).u64(0x30, data.at() as u64).u64(MARKERS, markers.at() as u64).u32(MARKER_COUNT, 3);
        let graphics = Object::new(0xa8);
        let app = Object::new(0x368).points_to(0x348, Object::new(0x30).u64(0x28, graphics.at() as u64)).u64(0x360, map.at() as u64);
        let camera = Object::new(0x800);
        let idler = Object::new(0x1208).u64(0x330, app.at() as u64).u64(0x1200, camera.at() as u64);
        image
            .u64(WORLD, 0)
            .u64(panels::scripted::FLAG_PATTERN_CATALOG, 0)
            .u64(0x233d8d0, 0)
            .u64(APP, app.at() as u64)
            .u64(SETTINGS, settings.at() as u64)
            .u64(0x2349518, manager.at() as u64)
            .u64(0x2367f40, 0)
            .i32(0x233ea7c, 100f32.to_bits() as i32)
            .i32(0x233ea1c, 1f32.to_bits() as i32);
        for rva in [0x10a69e0, 0x13290d0, 0x13290f0, 0x158b590, 0x14fbc80, 0x14fcd70, 0x14f2f70, 0x10a8180, 0x1094f10, 0x14f0c90, 0x17394f0] {
            image.function(rva, noop as *const ());
        }
        image
            .function(0x14fa340, make as *const ())
            .function(0x14fc0b0, material as *const ())
            .function(0x14fb200, pose as *const ())
            .function(0x14fc550, show as *const ())
            .function(0x10afea0, set_bit as *const ())
            .function(points::APPEND_ENTITY, append_entity as *const ())
            .function(0x8905b0, ground as *const ());

        let set_frustum = |xmin: f32, xmax: f32, zmin: f32, zmax: f32, eye_y: f32| {
            let eye = [(xmin + xmax) * 0.5, eye_y, (zmin + zmax) * 0.5];
            let planes: [[f32; 4]; 4] = [[-1., 0., 0., xmin], [1., 0., 0., -xmax], [0., 0., -1., zmin], [0., 0., 1., -zmax]];
            for (i, v) in eye.into_iter().enumerate() {
                camera.set(0x30 + 0x180 + i * 4, &v.to_bits().to_le_bytes());
            }
            for (r, plane) in planes.into_iter().enumerate() {
                for (c, v) in plane.into_iter().enumerate() {
                    camera.set(0x30 + 0x1b8 + (r * 4 + c) * 4, &v.to_bits().to_le_bytes());
                }
            }
        };

        let entity = || {
            let e = Object::new(0x1b0);
            e.set(0, &e.at().to_le_bytes());
            e
        };
        let flag_desc = entity();
        let port_1 = entity();
        let port_2 = entity();
        let house_1 = entity();
        let house_2 = entity();
        let design = flags::Snapshot::with_test_colony(1);
        let owner = design.test_colony();
        let make_prov = |port: &Object, house: &Object, pos: [f32; 3]| PublishedProvinceScene {
            owner: Some(owner),
            flag_owner: Some(owner),
            port_desc: Address::new(port.at()),
            city_entities: Arc::from([CityEntitySpec {
                list: city::CityEntityList::House,
                desc: Address::new(house.at()).unwrap(),
                pos,
                yaw: 0.,
                apply_owner_flag: false,
                play_idle: false,
            }]),
            land: true,
            discovered: true,
            under_fog: true,
            ..Default::default()
        };
        let geom_1 = crate::drawing::icons::province::Province { center: [150, 150], bounds: [100, 100, 100, 100], forced: false };
        let geom_2 = crate::drawing::icons::province::Province { center: [1050, 1050], bounds: [1000, 1000, 100, 100], forced: false };
        let mut publication = Publication::new_placeholder(test_root(), PublicationSeq::new(1));
        publication.scene = Some(Arc::new(PublishedScene {
            icons: crate::drawing::icons::values::PublishedMapIcons { geometry: vec![Default::default(), geom_1, geom_2], ..Default::default() },
            in_game_world: true,
            rnw_generating: false,
            map_mode: 0,
            speed: GameSpeedStep::new(0),
            trade_nodes_enabled: false,
            papal_smoke_province: None,
            flag: Address::new(flag_desc.at()),
            provinces: vec![Default::default(), make_prov(&port_1, &house_1, [150., 19., 150.]), make_prov(&port_2, &house_2, [1050., 19., 1050.])],
            envoys: vec![],
            routes: vec![],
        }));

        // Start paused looking at Province 1 close-up (`eye_y = 80`, below `DETAIL_RANGE = 100`).
        set_frustum(50., 250., 50., 250., 80.);
        assert!(needs_camera_reconcile(m, idler.at(), &publication));
        reconcile_published_scene(m, idler.at(), &publication, &design, 0.016).unwrap();
        assert!(!needs_camera_reconcile(m, idler.at(), &publication));

        let marker_1 = markers.at() + MARKER_SIZE;
        let marker_2 = markers.at() + 2 * MARKER_SIZE;
        assert_eq!(m.u8(marker_1 + MARKER_STATE).unwrap() & 0x20, 0x20);
        assert_eq!(m.ptr(marker_1 + 0x10).unwrap(), port_1.at());
        assert_eq!(m.ptr(marker_1 + house_list_off + 8).unwrap(), city_buf_1.at() + 8);
        assert_eq!(m.u8(house_1.at() + 0xe8).unwrap(), 1);
        assert_eq!(m.u8(marker_2 + MARKER_STATE).unwrap() & 0x20, 0);
        assert_eq!(m.ptr(marker_2 + 0x10).unwrap(), 0);
        assert_eq!(m.ptr(marker_2 + house_list_off + 8).unwrap(), city_buf_2.at());

        // Intra-province pan that keeps only Province 1 in view and below `DETAIL_RANGE` does not force a reconcile.
        set_frustum(55., 255., 55., 255., 80.);
        assert!(!needs_camera_reconcile(m, idler.at(), &publication));

        // Panning on the same held `PublicationSeq(1)` to Province 2 zoomed out (`eye_y = 400`, above `DETAIL_RANGE`)
        // triggers reconciliation, activating Province 2's flag & port and creating its city entities hidden.
        set_frustum(950., 1150., 950., 1150., 400.);
        assert!(needs_camera_reconcile(m, idler.at(), &publication));
        reconcile_published_scene(m, idler.at(), &publication, &design, 0.016).unwrap();
        assert!(!needs_camera_reconcile(m, idler.at(), &publication));
        assert_eq!(m.u8(marker_1 + MARKER_STATE).unwrap() & 0x20, 0);
        assert_eq!(m.ptr(marker_1 + 0x10).unwrap(), 0);
        assert_eq!(m.u8(marker_2 + MARKER_STATE).unwrap() & 0x20, 0x20);
        assert_eq!(m.ptr(marker_2 + 8).unwrap(), flag_desc.at());
        assert_eq!(m.ptr(marker_2 + 0x10).unwrap(), port_2.at());
        assert_eq!(m.u8(port_2.at() + 0xe8).unwrap(), 1);
        assert_eq!(m.ptr(marker_2 + house_list_off + 8).unwrap(), city_buf_2.at() + 8);
        assert_eq!(m.u8(house_2.at() + 0xe8).unwrap(), 0);

        // Zooming in on Province 2 below `DETAIL_RANGE` on the same held `PublicationSeq(1)` reveals its 3D city models.
        set_frustum(950., 1150., 950., 1150., 80.);
        assert!(needs_camera_reconcile(m, idler.at(), &publication));
        reconcile_published_scene(m, idler.at(), &publication, &design, 0.016).unwrap();
        assert!(!needs_camera_reconcile(m, idler.at(), &publication));
        assert_eq!(m.u8(house_2.at() + 0xe8).unwrap(), 1);

        reset();
        routes::reset();
        meshes::reset();
    }
}
