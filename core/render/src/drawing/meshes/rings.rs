//! The main thread owns one animated mesh per selection type. A draw
//! supplies a transform for each visible stack without moving the mesh.
use super::*;
use crate::drawing::{
    panels,
    publication::{MapUnitId, MapUnitKind, ProvinceId, PublishedMapUnit},
};
use eu4_harmony_core_native::{objects::Unit, points::GameFunction};
use std::collections::HashSet;

pub(in crate::drawing) const LOOKUP: GameFunction<2> = GameFunction::at(0x14db7d0);
const PLAY: GameFunction<2> = GameFunction::at(0x1540330);
const GRAPHICS: usize = 0x18;
const CREATE: usize = 0x50;
const ANIMATION: u32 = 0x6fb760ff;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(LOOKUP, "40 53 48 83 ec 40 66 0f 6f 05 b2 64 8e 00", "look up a selection mesh type"),
        Point::keep(PLAY, "48 83 ec 48 f3 0f 10 05 c8 12 88 00", "start a selection animation"),
        Point::mid_hook(0x1327dbd, "80 7e 08 00 0f 84 3d 01 00 00", "leave selection rings to the GUI", &SELECTION).uses(&[Unit::SELECTED]),
        Point::keep(0x1327f04, "45 33 ff 8b 44 24 40", "advance to the next marker slot"),
        Point::keep(0x1327e6f, "48 8b 49 18 84 c0 48 8d 15 14 eb a4 00 75 07 48 8d 15 7b eb a4 00 e8 46 39 1b 00 48 8b 10 48 8b c8 ff 52 50",
            "resolve the map graphics and create the army or navy mesh").uses(&[GRAPHICS, CREATE]),
        Point::keep(0x1327e96, "ba ff 60 b7 6f 48 8b c8 e8 8d 84 21 00", "selection animation key").uses(&[ANIMATION as usize]),
        Point::keep(0x1327dc7, "41 8d 45 ff 83 f8 13 77 3a 48 98 4c 8d 2d 27 82 cd fe 41 8b 8c 85 bc 7f 32 01 49 03 cd ff e1 45 33 ff 41 8b df eb 24 bb 01 00 00 00 eb 1a bb 02 00 00 00 eb 13 bb 03 00 00 00 eb 0c bb 04 00 00 00 eb 05 bb 05 00 00 00", "map stack slots to six selection classes"),
        Point::keep(0x1327fbc, "e6 7d 32 01 e6 7d 32 01 e6 7d 32 01 e6 7d 32 01 e6 7d 32 01 e6 7d 32 01 e6 7d 32 01 e6 7d 32 01 ee 7d 32 01 f5 7d 32 01 03 7e 32 01 03 7e 32 01 03 7e 32 01 03 7e 32 01 03 7e 32 01 03 7e 32 01 03 7e 32 01 03 7e 32 01 0a 7e 32 01 fc 7d 32 01", "selection classes for stack slots one through twenty"),
    ]
}

mid_hook! {
    SELECTION(ctx) -> Skip = 0x1327f04, Native = 0x1327dc7 => {
        // Only the native path still keeps selection on each unit.
        if panels::uses_ordered_inputs() || unsafe { *((ctx.rsi + Unit::SELECTED) as *const u8) } == 0 {
            Exit::Skip
        } else {
            Exit::Native
        }
    }
}

struct RingStore {
    active: [usize; 2],
    retired: Vec<usize>,
}

static RINGS: Mutex<RingStore> = Mutex::new(RingStore { active: [0; 2], retired: Vec::new() });

fn ring_store() -> MutexGuard<'static, RingStore> {
    RINGS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn retire(resource: usize) {
    if resource == 0 {
        return;
    }
    let mut store = ring_store();
    store.active = store.active.map(|mesh| if mesh == resource { 0 } else { mesh });
    store.retired.retain(|&mesh| mesh != resource);
}

fn release(m: &Memory, mesh: usize) {
    if let Err(e) = m.vslot(mesh, 0).and_then(|destroy| m.call(destroy, &[mesh, 1])) {
        log!("drawing: could not release a selection mesh: {e}");
    }
}

fn queue_active_for_retire() {
    let mut store = ring_store();
    for mesh in std::mem::take(&mut store.active) {
        if mesh != 0 && !store.retired.contains(&mesh) {
            store.retired.push(mesh);
        }
    }
}

fn drain_retired_with(mut destroy: impl FnMut(usize)) {
    let retired = std::mem::take(&mut ring_store().retired);
    for mesh in retired {
        if mesh != 0 {
            destroy(mesh);
        }
    }
}

pub(super) fn drain_retired(m: &Memory) {
    if !crate::drawing::on_main_or_test_gui() {
        return;
    }
    drain_retired_with(|mesh| release(m, mesh));
}

pub(super) fn reset() {
    queue_active_for_retire();
    if crate::drawing::on_main_or_test_gui() {
        if let Some(m) = eu4_harmony_core_native::memory() {
            drain_retired(m);
        }
    }
}

pub(super) fn meshes(m: &Memory, map: usize) -> Result<[usize; 2]> {
    debug_assert!(crate::drawing::on_main_or_test_gui());
    drain_retired(m);
    for (index, name) in [c"selection", c"selection_navy"].into_iter().enumerate() {
        if ring_store().active[index] != 0 {
            continue;
        }
        // 0x13234a7 passes the graphical map as the second argument of
        // 0x1326fd0. Its graphics object supplies the mesh type table.
        let graphics = m.ptr(map + GRAPHICS)?;
        let kind = LOOKUP.call(m, [graphics, name.as_ptr() as usize])?;
        if kind == 0 {
            return Err("missing selection mesh type".into());
        }
        let mesh = m.call(m.vslot(kind, CREATE)?, &[kind])?;
        if mesh == 0 {
            return Err("could not create a selection mesh".into());
        }
        let initialize = || -> Result<()> {
            if m.ptr(mesh)? != m.at(scene::MESH_CLASS) {
                return Err("unexpected selection mesh class".into());
            }
            PLAY.call(m, [mesh, ANIMATION as usize])?;
            Ok(())
        };
        if let Err(e) = initialize() {
            release(m, mesh);
            return Err(e);
        }
        let mut store = ring_store();
        let replaced = std::mem::replace(&mut store.active[index], mesh);
        if replaced != 0 && replaced != mesh && !store.retired.contains(&replaced) {
            store.retired.push(replaced);
        }
    }
    drain_retired(m);
    Ok(ring_store().active)
}

pub(super) fn transform(pos: [u32; 3]) -> [u32; 16] {
    let mut matrix = [0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 1f32.to_bits();
    }
    matrix[12..15].copy_from_slice(&pos);
    matrix
}

fn class(slot: u8) -> u8 {
    match slot {
        1..=8 => 0,
        9 => 1,
        10 => 2,
        11..=18 => 4,
        20 => 3,
        _ => 5,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Ring {
    pub province: ProvinceId,
    pub kind: MapUnitKind,
    pub pos: [u32; 3],
}

pub(super) fn selected(ids: &[MapUnitId], units: &[PublishedMapUnit]) -> Vec<Ring> {
    if ids.is_empty() {
        return Vec::new();
    }
    collect(ids, units.iter().map(|unit| (unit.id, unit.province, unit.stack_slot, unit.world_pos)))
}

fn collect(ids: &[MapUnitId], units: impl Iterator<Item = (MapUnitId, ProvinceId, u8, [u32; 3])>) -> Vec<Ring> {
    let mut selected: HashSet<_> = ids.iter().copied().collect();
    let mut stacks = HashSet::new();
    let mut out = Vec::new();
    for (id, province, slot, pos) in units {
        if selected.remove(&id) && stacks.insert((province, class(slot))) {
            out.push(Ring { province, kind: id.kind, pos });
        }
        if selected.is_empty() {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_selected_units_share_a_ring_by_province_and_stack_class() {
        let province = |i| ProvinceId::new(i).unwrap();
        let army = |id| MapUnitId { kind: MapUnitKind::Army, id };
        let fleet = MapUnitId { kind: MapUnitKind::Navy, id: 1 };
        let units = [
            (army(1), province(1), 1, [1; 3]),
            (army(2), province(1), 8, [2; 3]),
            (army(3), province(2), 8, [3; 3]),
            (fleet, province(1), 9, [4; 3]),
            (army(4), province(1), 10, [5; 3]),
        ];
        let rings = collect(&[army(1), army(2), army(3), fleet, army(5)], units.into_iter());
        assert_eq!(rings.iter().map(|ring| ring.pos[0]).collect::<Vec<_>>(), [1, 3, 4]);
        assert_eq!(rings[2].kind, MapUnitKind::Navy);
        assert_eq!([0, 1, 8, 9, 10, 11, 18, 19, 20].map(class), [5, 0, 0, 1, 2, 4, 4, 5, 3]);
    }

    #[test]
    fn off_main_reset_and_retire_queue_and_scrub_selection_meshes_for_main_drain() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        use std::sync::atomic::{AtomicUsize, Ordering};

        static DESTROYED_COUNT: AtomicUsize = AtomicUsize::new(0);
        static LAST_DESTROYED: AtomicUsize = AtomicUsize::new(0);
        extern "C" fn destroy_mesh(mesh: usize, _flags: u32) -> usize {
            DESTROYED_COUNT.fetch_add(1, Ordering::AcqRel);
            LAST_DESTROYED.store(mesh, Ordering::Release);
            retire(mesh);
            mesh
        }

        let _lock = panels::test_publication_lock();
        DESTROYED_COUNT.store(0, Ordering::Release);
        LAST_DESTROYED.store(0, Ordering::Release);
        let image = Image::new();
        let m = image.memory();
        let vtable = Object::new(8).u64(0, destroy_mesh as *const () as usize as u64);
        let army_ring = Object::new(16).u64(0, vtable.at() as u64);
        let navy_ring = Object::new(16).u64(0, vtable.at() as u64);

        {
            let mut store = ring_store();
            store.active = [army_ring.at(), navy_ring.at()];
            store.retired.clear();
        }

        std::thread::spawn({
            let army_addr = army_ring.at();
            let navy_addr = navy_ring.at();
            move || {
                assert!(!crate::drawing::on_main_or_test_gui());
                // Off-main reset queues both selection meshes without releasing them off-main.
                reset();
                assert_eq!(DESTROYED_COUNT.load(Ordering::Acquire), 0);
                {
                    let store = ring_store();
                    assert_eq!(store.active, [0, 0]);
                    assert_eq!(store.retired, vec![army_addr, navy_addr]);
                }
                // Off-main native destructor scrubs `army_ring` so main-thread drain will not double-free it.
                retire(army_addr);
                assert_eq!(ring_store().retired, vec![navy_addr]);
            }
        })
        .join()
        .unwrap();

        drain_retired(m);
        assert_eq!(DESTROYED_COUNT.load(Ordering::Acquire), 1);
        assert_eq!(LAST_DESTROYED.load(Ordering::Acquire), navy_ring.at());
        assert!(ring_store().retired.is_empty());
    }
}
