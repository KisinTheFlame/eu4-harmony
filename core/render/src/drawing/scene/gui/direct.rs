use super::*;
use crate::drawing;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::{
    objects::CameraViews,
    points::{Function, Point},
};
use std::collections::{BTreeSet, VecDeque};

const MAP_TEXT: usize = 0x6e9860;
type MapText = unsafe extern "C" fn(usize, u32, usize, usize, usize, usize) -> usize;
static ORIGINAL_MAP_TEXT: Function<MapText> = Function::new();

impl FloatingMapTextQueue {
    pub(in crate::drawing) fn points() -> [Point; 2] {
        [
            Point::replace(MAP_TEXT, "48 89 5c 24 10 4c 89 4c 24 20", "a text floating on the map", map_text as MapText, &ORIGINAL_MAP_TEXT),
            // mov rcx, rsi; call string destructor: the text's type destroyed.
            Point::keep(0x6e9f68, "48 8b ce e8 f0 b6 9a ff 90 48 8b 8d a8 00 00 00", "a floating text's strings destroyed"),
        ]
    }

    pub(in crate::drawing) fn guarded_rvas() -> &'static [u32] {
        &[MAP_TEXT as u32]
    }

    pub(in crate::drawing) fn guarded_ranges() -> &'static [(u32, u32)] {
        &[]
    }
}

// The game passes both strings by value. Consume them even if the scene
// has expired or the queue refuses the text.
#[called_by_game]
unsafe extern "C" fn map_text(idler: usize, province: u32, kind: usize, text: usize, number: usize, last: usize) -> usize {
    if !drawing::on_sim_work() {
        if let Some(id) = ProvinceId::new(province) {
            FloatingMapTextQueue::note_active_province(id.get());
        }
        return unsafe { ORIGINAL_MAP_TEXT.get()(idler, province, kind, text, number, last) };
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let strings = (game_string::read(&m, kind), game_string::read(&m, text));
    let destroy: unsafe extern "C" fn(usize) = unsafe { std::mem::transmute(m.at(game_string::DESTROY_AT.rva())) };
    unsafe {
        destroy(kind);
        destroy(text);
    }
    match strings {
        (Ok(kind), Ok(text)) => {
            if let Some((ctx, province)) = drawing::WORLD_EXECUTOR.active_context().zip(ProvinceId::new(province)) {
                let item = drawing::scene::FloatingMapTextItem { province, kind, text, number, last: last as u32 };
                if !FloatingMapTextQueue::push(ctx.root(), item) {
                    log_once!("drawing: floating map text exceeded its limits");
                }
            }
        }
        (kind, text) => log_once!("drawing: cannot read floating map text (kind={:?}, text={:?})", kind.err(), text.err()),
    }
    0
}

const LIMIT: usize = 1024;
pub(in crate::drawing) struct FloatingMapTextItem {
    pub province: ProvinceId,
    pub kind: Vec<u8>,
    pub text: Vec<u8>,
    pub number: usize,
    pub last: u32,
}
#[derive(Default)]
pub(in crate::drawing) struct FloatingMapTextQueue {
    lifetime: Option<Lifetime>,
    items: VecDeque<FloatingMapTextItem>,
    active_provinces: BTreeSet<u32>,
}
static TEXTS: LazyLock<Mutex<FloatingMapTextQueue>> = LazyLock::new(Default::default);
#[cfg(feature = "dev")]
pub(in crate::drawing) fn has_pending_floating_text() -> bool {
    !TEXTS.lock().unwrap().items.is_empty()
}
pub(super) fn clear() {
    *TEXTS.lock().unwrap() = Default::default();
}
impl FloatingMapTextQueue {
    pub(super) fn note_active_province(province: u32) {
        if province != 0 {
            TEXTS.lock().unwrap().active_provinces.insert(province);
        }
    }
    pub(in crate::drawing) fn push(root: PublicationRoot, mut item: FloatingMapTextItem) -> bool {
        let mut queue = TEXTS.lock().unwrap();
        if queue.lifetime != Some(root.into()) {
            queue.items.clear();
            queue.active_provinces.clear();
            queue.lifetime = Some(root.into());
        }
        if queue.items.len() >= LIMIT || item.kind.len() > 256 || item.text.len() > 4096 {
            return false;
        }
        item.kind.shrink_to_fit();
        item.text.shrink_to_fit();
        queue.active_provinces.insert(item.province.get());
        queue.items.push_back(item);
        true
    }
    fn advance(m: &Memory, text: usize, speed: GameSpeedStep, dt: f32) -> Result<bool> {
        let rate = float(m, m.ptr(text + 8)? + 0x40)?;
        let end = float(m, text + 0xf4)?;
        let step = dt.clamp(0.0, 0.1) * 60.0 * (f32::from(speed.get()) + 1.0) * rate;
        let progress = (float(m, text + 0xf0)? + step).max(0.).min(end);
        m.write(text + 0xf0, &progress.to_le_bytes())?;
        Ok(progress < end)
    }
    fn discard_queued(m: &Memory, marker: usize) -> Result<()> {
        let mut node = m.ptr(marker + 0x2d0)?;
        if node != 0 && m.u8(marker + 0x2e4)? != 0 {
            return Err("text list is being traversed".into());
        }
        while node != 0 {
            let text = m.ptr(node)?;
            let next = m.ptr(node + 16)?;
            m.write(marker + 0x2d0, &next.to_le_bytes())?;
            if next == 0 {
                m.write(marker + 0x2d8, &0usize.to_le_bytes())?;
            } else {
                m.write(next + 8, &0usize.to_le_bytes())?;
            }
            let count = m.u32(marker + 0x2e0)?.checked_sub(1).ok_or("invalid text count")?;
            m.write(marker + 0x2e0, &count.to_le_bytes())?;
            game_heap::delete(m, node, 32)?;
            if text != 0 {
                m.call(m.vslot(text, 0)?, &[text, 1])?;
            }
            node = next;
        }
        Ok(())
    }
    /// Steps one province's queued and active floating map texts on a GUI draw frame.
    /// Returns `(still_has_texts, needs_remove_inactive)`.
    fn step_province(m: &Memory, marker: usize, eligible: bool, speed: GameSpeedStep, dt: f32) -> Result<(bool, bool)> {
        if !eligible {
            Self::discard_queued(m, marker)?;
            let mut deactivated = false;
            for entry in span(m, marker + SELECTION, 48)? {
                if m.u32(entry)? == 7 {
                    m.write(entry + 0x28, &[0])?;
                    deactivated = true;
                }
            }
            return Ok((false, deactivated));
        }
        let node = m.ptr(marker + 0x2d0)?;
        if node != 0 {
            if m.u8(marker + 0x2e4)? != 0 {
                return Err("text list is being traversed".into());
            }
            let text = m.ptr(node)?;
            let next = m.ptr(node + 16)?;
            m.write(marker + 0x2d0, &next.to_le_bytes())?;
            if next == 0 {
                m.write(marker + 0x2d8, &0usize.to_le_bytes())?;
            } else {
                m.write(next + 8, &0usize.to_le_bytes())?;
            }
            let count = m.u32(marker + 0x2e0)?.checked_sub(1).ok_or("invalid text count")?;
            m.write(marker + 0x2e0, &count.to_le_bytes())?;
            game_heap::delete(m, node, 32)?;
            let anchor = marker + 12 * (0x3e + m.u32(text + 0xf8)? as usize);
            let point = [float(m, anchor)? + m.i32(text + 0xd8)? as f32, float(m, anchor + 8)? + m.i32(text + 0xdc)? as f32];
            GameFunction::at(points::APPEND_TERRAIN)
                .call(m, [marker, 7, m.ptr(m.ptr(marker + 0x2c8)? + 0x38)?, text, point.as_ptr() as usize, 0, 1f32.to_bits() as usize])?;
        }
        let mut has_alive = m.ptr(marker + 0x2d0)? != 0;
        let mut expired = false;
        for entry in span(m, marker + SELECTION, 48)? {
            if m.u32(entry)? == 7 {
                let alive = Self::advance(m, m.ptr(entry + 0x20)?, speed, dt)?;
                m.write(entry + 0x28, &[alive as u8])?;
                has_alive |= alive;
                expired |= !alive;
            }
        }
        Ok((has_alive, expired))
    }
}
fn clear_floating_text_view_lists(m: &Memory) -> Result<()> {
    for view in 0..crate::drawing::prepare::MESH_VIEW_COUNT {
        let header = m.at(points::FLOATING_TEXT_VIEW_LISTS) + view * 0x18;
        let begin = m.ptr(header)?;
        let end = m.ptr(header + 8)?;
        if begin == 0 || end < begin {
            continue;
        }
        for bucket in (begin..end).step_by(0x20) {
            let list_begin = m.ptr(bucket + 8)?;
            m.write(bucket + 0x10, &list_begin.to_le_bytes())?;
        }
    }
    Ok(())
}
pub(in crate::drawing) fn step_floating_texts_on_draw(m: &Memory, idler: usize, publication: &Publication, dt: f32) -> Result<()> {
    clear_floating_text_view_lists(m)?;
    let Some(scene) = publication.scene.as_deref() else { return Ok(()) };
    if scene.rnw_generating {
        return Ok(());
    }
    let lifetime = Lifetime::from(publication.root());
    let map = m.ptr(m.ptr(idler + 0x330)? + 0x360)?;
    let markers = m.ptr(map + MARKERS)?;
    let marker_count = m.u32(map + MARKER_COUNT)? as usize;
    let count = scene.provinces.len().min(scene.icons.geometry.len()).min(marker_count);
    drain(m, markers, idler, count, lifetime)?;
    let active: Vec<u32> = TEXTS.lock().unwrap().active_provinces.iter().copied().collect();
    if active.is_empty() {
        return Ok(());
    }
    let range = float(m, m.at(meshes::DETAIL_RANGE))?;
    let camera = m.ptr(idler + 0x1200)?;
    let views = meshes::projection::views(m, camera)?;
    let addresses = CameraViews::read(m, camera)?.all_addrs();
    let mut finished = Vec::new();
    for prov_id in active {
        let i = prov_id as usize;
        if i == 0 || i >= count {
            finished.push(prov_id);
            continue;
        }
        let geom = &scene.icons.geometry[i];
        let proj = geom.project(views.iter().enumerate().filter_map(|(idx, v)| Some((idx, v.as_ref()?))));
        let show = proj.intersects;
        let detail = proj.distance_squared < range * range;
        let p = &scene.provinces[i];
        let marker = markers + i * MARKER_SIZE;
        let terrain = m.ptr(marker + 0x2c8)?;
        let eligible = show && detail && p.discovered && !p.under_fog && terrain != 0 && (m.u8(terrain + 0x228)? & 4 == 0);
        let (still_active, expired) = FloatingMapTextQueue::step_province(m, marker, eligible, scene.speed, dt)?;
        if expired {
            GameFunction::at(points::REMOVE_INACTIVE).call(m, [marker, map])?;
        }
        if still_active && eligible {
            let camera_addr = addresses[proj.view];
            for entry in span(m, marker + SELECTION, 48)? {
                if m.u32(entry)? != 7 || m.u8(entry + 0x28)? == 0 {
                    continue;
                }
                let text = m.ptr(entry + 0x20)?;
                if m.ptr(text)? == m.at(points::TEXT_CLASS) && m.call(m.vslot(text, 8)?, &[text, camera_addr])? as u8 != 0 {
                    m.call(m.vslot(text, 0x78)?, &[text, proj.view, camera_addr])?;
                }
            }
        }
        if !still_active {
            finished.push(prov_id);
        }
    }
    if !finished.is_empty() {
        let mut queue = TEXTS.lock().unwrap();
        if queue.lifetime == Some(lifetime) {
            for id in finished {
                queue.active_provinces.remove(&id);
            }
        }
    }
    Ok(())
}
pub(super) fn drain(m: &Memory, markers: usize, idler: usize, count: usize, lifetime: Lifetime) -> Result<()> {
    let items = {
        let mut queue = TEXTS.lock().unwrap();
        if queue.lifetime != Some(lifetime) {
            return Ok(());
        }
        let items = std::mem::take(&mut queue.items);
        for item in &items {
            queue.active_provinces.insert(item.province.get());
        }
        items
    };
    for item in items {
        let index = item.province.get() as usize;
        if index == 0 || index >= count {
            continue;
        }
        // `0x6e9860` requires bit 5 of `marker + MARKER_STATE` to accept a queued text.
        // Ensure bit 5 is set on the marker if the camera panned onto this province while paused.
        let marker = markers + index * MARKER_SIZE;
        if m.u8(marker + MARKER_STATE)? & 0x20 == 0 {
            GameFunction::at(points::SET_MARKER_BIT).call(m, [marker + MARKER_STATE, 5, 1])?;
        }
        let mut kind = game_string::empty();
        let mut text = game_string::empty();
        let a = kind.as_mut_ptr() as usize;
        let b = text.as_mut_ptr() as usize;
        // Both by-value strings are consumed by the game's text constructor.
        unsafe {
            game_string::append(a, &item.kind);
            game_string::append(b, &item.text);
            ORIGINAL_MAP_TEXT.get()(idler, item.province.get(), a, b, item.number, item.last as usize);
        }
    }
    Ok(())
}
impl Frame<'_> {
    fn mesh(&self, name: &std::ffi::CStr) -> Result<usize> {
        let m = self.m;
        let kind = meshes::MESH_TYPE.call(m, [m.ptr(self.map + 0x18)?, name.as_ptr() as usize])?;
        if kind == 0 {
            return Err("missing marker mesh type".into());
        }
        method(m, kind, 0x50)
    }
    pub(super) fn direct(&self, marker: usize, i: usize, p: &PublishedProvinceScene, show: bool, detail: bool, view: usize) -> Result<()> {
        let m = self.m;
        GameFunction::at(points::CLEAR_DIRECT).call(m, [marker])?;
        if show && p.port_blockade {
            let mut found = false;
            for entry in span(m, marker + SELECTION, 48)? {
                if m.u32(entry)? == 9 {
                    m.write(entry + 0x28, &[1])?;
                    found = true;
                    break;
                }
            }
            if !found {
                let mesh = self.mesh(c"port_blockade")?;
                let [x, _, z] = position(m, marker + 0x3f0)?;
                let point = [x, z];
                GameFunction::at(points::APPEND_TERRAIN)
                    .call(m, [marker, 9, 0, mesh, point.as_ptr() as usize, m.u32(marker + 0x604)? as usize, 1f32.to_bits() as usize])?;
            }
        }
        if show && p.capital_indicator {
            let [x, _, z] = position(m, marker + 0x2e8)?;
            let x = x - 0.8;
            let z = z + 0.8;
            let pos = [x, height(m, self.data, x, z).max(19.) + float(m, m.at(points::CAPITAL_OFFSET))?, z];
            let capital_height = float(m, m.at(meshes::CAPITAL_HEIGHT))?;
            let scale = self.views[view].as_ref().or_else(|| self.views.iter().flatten().next()).map_or(1., |v| (v.eye[1] / capital_height).max(1.));
            let entry = GameFunction::at(points::FIND_DIRECT).call(m, [marker, 10, i])?;
            if entry == 0 {
                let mesh = self.mesh(c"capital_indicator")?;
                append(m, marker, 10, i, mesh, pos, scale)?;
            } else {
                let update: unsafe extern "C" fn(usize, *const f32, f32, f32) = unsafe { std::mem::transmute(m.at(crate::drawing::arrows::POSITION_MESH)) };
                unsafe { update(m.ptr(entry + 0x20)?, pos.as_ptr(), 0., scale) };
                m.write(entry + 0x28, &[1])?;
            }
        }
        if show {
            for index in 0..p.coin_count as usize {
                let entry = GameFunction::at(points::FIND_DIRECT).call(m, [marker, 8, index])?;
                if entry != 0 {
                    m.write(entry + 0x28, &[1])?;
                    continue;
                }
                let mesh = self.mesh(c"coin")?;
                let mut bounds = [0f32; 6];
                m.call(m.vslot(mesh, 0x80)?, &[mesh, bounds.as_mut_ptr() as usize, 0])?;
                let width = bounds[3] - bounds[0];
                let stack = index / 25 * 4;
                let [x, _, z] = position(m, marker + 0x42c)?;
                let x = x + width * float(m, m.at(points::COIN_X) + stack)?;
                let z = z + width * float(m, m.at(points::COIN_Z) + stack)?;
                let y = height(m, self.data, x, z).max(19.) + (index % 25) as f32 * (bounds[4] - bounds[1]);
                append(m, marker, 8, index, mesh, [x, y, z], 1.)?;
            }
        }
        let terrain = m.ptr(marker + 0x2c8)?;
        let eligible = show && detail && p.discovered && !p.under_fog && terrain != 0 && m.u8(terrain + 0x228)? & 4 == 0;
        if !eligible {
            FloatingMapTextQueue::discard_queued(m, marker)?;
        }
        let mut has_texts = m.ptr(marker + 0x2d0)? != 0;
        for entry in span(m, marker + SELECTION, 48)? {
            if m.u32(entry)? == 7 {
                // `CLEAR_DIRECT` zeroed `+0x28`; preserve eligible live texts across
                // scene reconciliation without double-stepping their progress, and
                // let `step_floating_texts_on_draw` advance and submit them on draw.
                m.write(entry + 0x28, &[u8::from(eligible)])?;
                has_texts |= eligible;
            }
        }
        if has_texts {
            FloatingMapTextQueue::note_active_province(i as u32);
        }
        GameFunction::at(points::REMOVE_INACTIVE).call(m, [marker, self.map])?;
        Ok(())
    }
}
fn append(m: &Memory, marker: usize, class: usize, index: usize, mesh: usize, pos: [f32; 3], scale: f32) -> Result<()> {
    GameFunction::at(points::APPEND_POSITIONED).call(m, [marker, class, index, mesh, pos.as_ptr() as usize, 0, scale.to_bits() as usize])?;
    Ok(())
}

#[test]
fn floating_text_bounds_reset_and_progress_use_the_published_speed_and_wall_clock_dt() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    let _lock = panels::test_publication_lock();
    let image = Image::new();
    image.u64(0x233fe78, 0).u64(0x233d8d0, 0);
    let text = Object::new(0x100).u32(0xf4, 6f32.to_bits()).points_to(8, Object::new(0x48).u32(0x40, 0.5f32.to_bits()));
    let m = image.memory();
    // At 60Hz (`dt = 1/60`), one step matches vanilla `(speed + 1) * rate` exactly.
    let step_60 = |n| FloatingMapTextQueue::advance(m, text.at(), GameSpeedStep::new(n), 1.0 / 60.0).unwrap();
    assert!(step_60(0));
    assert!((float(m, text.at() + 0xf0).unwrap() - 0.5).abs() < 1e-5);
    assert!(step_60(4));
    assert!((float(m, text.at() + 0xf0).unwrap() - 3.0).abs() < 1e-5);
    assert!(step_60(4));
    assert!(!step_60(4));
    assert_eq!(float(m, text.at() + 0xf0).unwrap(), 6.);

    // While paused (`speed = 0`) at 144Hz (`dt = 1/144`), floating text still advances
    // at the exact same world-space rate (`60 * 0.5 = 30` units/s -> expires in 0.2s = 29 frames).
    text.set(0xf0, &0f32.to_bits().to_le_bytes());
    let mut frames_144 = 0;
    while FloatingMapTextQueue::advance(m, text.at(), GameSpeedStep::new(0), 1.0 / 144.0).unwrap() {
        frames_144 += 1;
        assert!(frames_144 < 100);
    }
    // `6.0 / ((1/144) * 60 * 0.5) = 28.8` -> 28 alive steps, expires on frame 29.
    assert_eq!(frames_144, 28);
    assert_eq!(float(m, text.at() + 0xf0).unwrap(), 6.);

    let push = || {
        FloatingMapTextQueue::push(
            super::super::test_root(),
            FloatingMapTextItem { province: ProvinceId::new(1).unwrap(), kind: vec![], text: vec![], number: 0, last: 0 },
        )
    };
    clear();
    for _ in 0..LIMIT {
        assert!(push());
    }
    assert!(!push());
    super::super::reset();
    assert!(TEXTS.lock().unwrap().items.is_empty());
    assert!(TEXTS.lock().unwrap().active_provinces.is_empty());
}
