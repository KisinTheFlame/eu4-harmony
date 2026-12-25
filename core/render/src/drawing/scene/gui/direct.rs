use super::*;
use crate::drawing;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::points::{Function, Point};
use std::collections::VecDeque;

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
}
static TEXTS: LazyLock<Mutex<FloatingMapTextQueue>> = LazyLock::new(Default::default);
pub(in crate::drawing) fn has_pending_floating_text() -> bool {
    !TEXTS.lock().unwrap().items.is_empty()
}
pub(super) fn clear() {
    *TEXTS.lock().unwrap() = Default::default();
}
impl FloatingMapTextQueue {
    pub(in crate::drawing) fn push(root: PublicationRoot, mut item: FloatingMapTextItem) -> bool {
        let mut queue = TEXTS.lock().unwrap();
        if queue.lifetime != Some(root.into()) {
            queue.items.clear();
            queue.lifetime = Some(root.into());
        }
        if queue.items.len() >= LIMIT || item.kind.len() > 256 || item.text.len() > 4096 {
            return false;
        }
        item.kind.shrink_to_fit();
        item.text.shrink_to_fit();
        queue.items.push_back(item);
        true
    }
    fn advance(m: &Memory, text: usize, speed: GameSpeedStep) -> Result<bool> {
        let rate = float(m, m.ptr(text + 8)? + 0x40)?;
        let end = float(m, text + 0xf4)?;
        let progress = (float(m, text + 0xf0)? + (speed.get() + 1) as f32 * rate).max(0.).min(end);
        m.write(text + 0xf0, &progress.to_le_bytes())?;
        Ok(progress < end)
    }
    fn step_province(m: &Memory, marker: usize, eligible: bool, speed: GameSpeedStep) -> Result<()> {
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
            if eligible {
                Self::advance(m, text, speed)?;
                let anchor = marker + 12 * (0x3e + m.u32(text + 0xf8)? as usize);
                let point = [float(m, anchor)? + m.i32(text + 0xd8)? as f32, float(m, anchor + 8)? + m.i32(text + 0xdc)? as f32];
                GameFunction::at(points::APPEND_TERRAIN)
                    .call(m, [marker, 7, m.ptr(m.ptr(marker + 0x2c8)? + 0x38)?, text, point.as_ptr() as usize, 0, 1f32.to_bits() as usize])?;
                break;
            }
            m.call(m.vslot(text, 0)?, &[text, 1])?;
            node = next;
        }
        if eligible {
            for entry in span(m, marker + SELECTION, 48)? {
                if m.u32(entry)? == 7 {
                    let alive = Self::advance(m, m.ptr(entry + 0x20)?, speed)?;
                    m.write(entry + 0x28, &[alive as u8])?;
                }
            }
        }
        Ok(())
    }
}
pub(super) fn drain(idler: usize, count: usize, lifetime: Lifetime) -> Result<()> {
    let items = {
        let mut queue = TEXTS.lock().unwrap();
        if queue.lifetime != Some(lifetime) {
            return Ok(());
        }
        std::mem::take(&mut queue.items)
    };
    for item in items {
        if item.province.get() as usize >= count {
            continue;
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
            let scale = (self.views[view].unwrap().eye[1] / float(m, m.at(meshes::CAPITAL_HEIGHT))?).max(1.);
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
        FloatingMapTextQueue::step_province(
            m,
            marker,
            show && detail && p.discovered && !p.under_fog && m.u8(m.ptr(marker + 0x2c8)? + 0x228)? & 4 == 0,
            self.scene.speed,
        )?;
        GameFunction::at(points::REMOVE_INACTIVE).call(m, [marker, self.map])?;
        for entry in span(m, marker + SELECTION, 48)? {
            if m.u32(entry)? != 7 {
                continue;
            }
            let text = m.ptr(entry + 0x20)?;
            let camera = self.addresses[view];
            if m.ptr(text)? == m.at(points::TEXT_CLASS) && m.call(m.vslot(text, 8)?, &[text, camera])? as u8 != 0 {
                m.call(m.vslot(text, 0x78)?, &[text, view, camera])?;
            }
        }
        Ok(())
    }
}
fn append(m: &Memory, marker: usize, class: usize, index: usize, mesh: usize, pos: [f32; 3], scale: f32) -> Result<()> {
    GameFunction::at(points::APPEND_POSITIONED).call(m, [marker, class, index, mesh, pos.as_ptr() as usize, 0, scale.to_bits() as usize])?;
    Ok(())
}

#[test]
fn floating_text_bounds_reset_and_progress_use_the_published_speed() {
    use eu4_harmony_core_native::test_image::{Image, Object};
    let _lock = panels::test_publication_lock();
    let image = Image::new();
    image.u64(0x233fe78, 0).u64(0x233d8d0, 0);
    let text = Object::new(0x100).u32(0xf4, 6f32.to_bits()).points_to(8, Object::new(0x48).u32(0x40, 0.5f32.to_bits()));
    let m = image.memory();
    let step = |n| FloatingMapTextQueue::advance(m, text.at(), GameSpeedStep::new(n)).unwrap();
    assert!(step(0));
    assert!(step(4));
    assert_eq!(float(m, text.at() + 0xf0).unwrap(), 3.);
    assert!(step(4));
    assert!(!step(4));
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
}
