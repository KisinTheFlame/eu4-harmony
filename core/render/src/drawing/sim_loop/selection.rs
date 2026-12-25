//! Simulation selection keeps identities between captures. Parallel simulation
//! work updates them in the same order as the GUI writebacks.
use super::*;
use crate::drawing::{
    interaction::{PROVINCE_SELECTABLE, SELECTION_COUNT, SELECTION_LIST},
    map_dirty::IDLER_IS_IN_GAME_SLOT,
    prepare,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::objects::{army_rva::FIND_ID, campaign::functions::MAKE_NAMES, list, Unit};

const PROVINCE_MODES: GameFunction<1> = GameFunction::at(0x9f2e80);
const MODE: GameFunction<2> = GameFunction::at(0x6ea0b0);
const OPTION: usize = 0xb8;
const SCHEDULE_OPTION: usize = 0x6ebbc0;

pub(in crate::drawing) fn schedule_current_map_colors(m: &Memory, idler: usize) -> Result<()> {
    MODE.call(m, [idler, m.u32(idler + InGameIdler::MODE)? as usize])?;
    GameFunction::at(SCHEDULE_OPTION).call(m, [idler, m.u32(idler + prepare::IDLER_MAP_MODE_ARG)? as usize])?;
    Ok(())
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(PROVINCE_MODES, "40 53 48 83 ec 20 ba 05 00 00 00 48 8b d9 e8 1d 72 cf ff", "Schedule province selection colors"),
        Point::keep(MODE, "40 53 48 83 ec 20 48 8b d9 39 51 2c 75 6d 80 79 34 00 75 67", "Schedule current mode colors").uses(&[InGameIdler::MODE]),
        Point::keep(0x9f2eab, "ff 90 b8 00 00 00", "Schedule the selected secondary option").uses(&[OPTION]),
        Point::method(MAP_MANAGER, OPTION, SCHEDULE_OPTION, "Schedule secondary colors on the map manager"),
        Point::method(MAP_MANAGER, IDLER_IS_IN_GAME_SLOT, eu4_harmony_core_native::objects::campaign::functions::YES, "The map manager supports mode names"),
        Point::keep(SCHEDULE_OPTION, "40 53 48 83 ec 20 48 8b d9 39 51 40 75 6d 80 79 44 00 75 67", "Schedule secondary colors").uses(&[prepare::IDLER_MAP_MODE_ARG]),
        Point::keep(0x818633, "49 8b 4f 38 48 39 08", "Check the mode color deadline before drawing").uses(&[prepare::IDLER_COLORS_AT]),
        Point::keep(0xad0946, "48 8b 71 08 48 8b fa b9 20 00 00 00 e8 7d 29 f6 00 48 89 38 48 89 70 08 48 c7 40 10 00 00 00 00 c6 40 18 00 8b 53 10 48 89 43 08 8d 4a 01 89 4b 10 85 d2 74 06 48 89 46 10 eb 03 48 89 03", "Link a native selection node").uses(&[list::TAIL, list::NEXT, list::REMOVED, list::COUNT]),
    ]
}

#[derive(Default)]
struct SimMapSelection {
    root: Option<PublicationRoot>,
    units: Box<[MapUnitId]>,
    province: Option<ProvinceId>,
    force_mode_names: bool,
    province_dirty: bool,
    units_dirty: bool,
}

static SELECTION: LazyLock<Mutex<SimMapSelection>> = LazyLock::new(Default::default);

pub(super) fn reset() {
    *SELECTION.lock().unwrap() = SimMapSelection::default();
}

impl SimMapSelection {
    fn context(&mut self, root: PublicationRoot) {
        if self.root.is_some_and(|old| !old.same_context(&root)) {
            self.replace(Box::default(), None);
        }
        self.root = Some(root);
    }

    fn replace(&mut self, units: Box<[MapUnitId]>, province: Option<ProvinceId>) -> bool {
        let province_changed = self.province != province;
        let units_changed = self.units != units;
        self.units_dirty |= units_changed;
        self.province_dirty |= province_changed;
        self.force_mode_names |= province_changed;
        self.units = units;
        self.province = province;
        province_changed || units_changed
    }
}

pub(super) fn writeback(root: PublicationRoot, target: SelectionTarget) {
    let mut state = SELECTION.lock().unwrap();
    state.context(root);
    match target {
        SelectionTarget::Cleared => state.replace(Box::default(), None),
        SelectionTarget::Province(id) => state.replace(Box::default(), Some(id)),
        SelectionTarget::Unit(id) if !state.units.contains(&id) => {
            let mut units = std::mem::take(&mut state.units).into_vec();
            units.push(id);
            state.replace(units.into_boxed_slice(), None)
        }
        _ => false,
    };
}

// Changing mode may already have generated colors and labels before
// capture. Repeat selection-sensitive work once with the list in place.
pub(super) fn mode_changed(root: PublicationRoot) {
    let mut state = SELECTION.lock().unwrap();
    state.context(root);
    state.province_dirty |= state.province.is_some();
    state.units_dirty |= !state.units.is_empty();
    state.force_mode_names |= state.province.is_some();
}

pub(super) fn sync(m: &Memory, idler: usize, root: PublicationRoot, units: Box<[MapUnitId]>, province: Option<ProvinceId>) -> Result<bool> {
    let changed = {
        let mut state = SELECTION.lock().unwrap();
        state.context(root);
        state.replace(units, province)
    };
    if changed {
        schedule(m, idler)?;
    }
    Ok(changed)
}

fn schedule(m: &Memory, idler: usize) -> Result<()> {
    let (province, units) = {
        let mut state = SELECTION.lock().unwrap();
        (std::mem::take(&mut state.province_dirty), std::mem::take(&mut state.units_dirty))
    };
    if province {
        PROVINCE_MODES.call(m, [idler])?;
    }
    if units {
        for mode in [0x10, 0x39, 0x3a, 0x42, 0x4b] {
            MODE.call(m, [idler, mode])?;
        }
        if m.u32(idler + prepare::IDLER_MAP_MODE_ARG) == Ok(0x1a) {
            MODE.call(m, [idler, 0xc])?;
            m.call(m.vslot(idler, OPTION)?, &[idler, 0x1a])?;
        }
    }
    if province || units {
        // A paused session may have no later capture at the native deadline.
        m.write(idler + prepare::IDLER_COLORS_AT, &0u64.to_ne_bytes())?;
    }
    Ok(())
}

fn selectable(m: &Memory, actor: Tag, id: MapUnitId) -> Option<usize> {
    let holder = FIND_ID.call(m, [std::ptr::from_ref(&id.id) as usize]).ok()?;
    let unit = Unit::from_addr(holder.checked_sub(Unit::ID_HOLDER)?)?;
    (native_commands::movement::identity(m, unit).ok()?? == id && unit.owner(m).ok()? == actor).then_some(unit.addr())
}

fn resolve(m: &Memory, root: PublicationRoot, province: Option<ProvinceId>, units: &[MapUnitId]) -> Result<Vec<usize>> {
    if province.is_none() && units.is_empty() {
        return Ok(Vec::new());
    }
    let ctx = game::world_context_any(m).map_err(|e| e.message)?;
    if Viewer::from_player(ctx.player) != root.viewer {
        return Err("map viewer changed".into());
    }
    if let Some(id) = province {
        let array = game::province_array(m, ctx.world).map_err(|e| e.message)?;
        return Ok(array.get(id.get() as usize).filter(|p| p.id(m) == Ok(id.get() as i32)).map(|p| p.addr() + PROVINCE_SELECTABLE).into_iter().collect());
    }
    let Some(actor) = ctx.player.acting() else { return Ok(Vec::new()) };
    Ok(units.iter().filter_map(|&id| selectable(m, actor, id)).collect())
}

#[repr(C)]
#[derive(Default)]
struct Node {
    item: usize,
    previous: usize,
    next: usize,
    removed: usize,
}
const _: () = assert!(size_of::<Node>() == 0x20);

struct NativeSelection {
    m: Memory,
    list: usize,
    nodes: Vec<Node>,
    saved: Vec<(usize, u8)>,
}
impl Drop for NativeSelection {
    fn drop(&mut self) {
        self.nodes.clear();
        let _ = self.relink();
        for &(item, byte) in self.saved.iter().rev() {
            let _ = self.m.write(item + Unit::SELECTED, &[byte]);
        }
    }
}

impl NativeSelection {
    fn bind(m: &Memory, list: usize, items: Vec<usize>) -> Result<Self> {
        let mut scope = Self { m: *m, list, nodes: Vec::with_capacity(items.len()), saved: Vec::with_capacity(items.len()) };
        for item in items {
            scope.append(item)?;
        }
        scope.relink()?;
        Ok(scope)
    }
    fn append(&mut self, item: usize) -> Result<()> {
        if !self.saved.iter().any(|&(at, _)| at == item) {
            self.saved.push((item, self.m.u8(item + Unit::SELECTED)?));
        }
        self.m.write(item + Unit::SELECTED, &[1])?;
        self.nodes.push(Node { item, ..Default::default() });
        Ok(())
    }
    fn relink(&mut self) -> Result<()> {
        let count = i32::try_from(self.nodes.len()).map_err(|_| "selection too large")?;
        let base = self.nodes.as_mut_ptr();
        let address = |i| if i < count as usize { base.wrapping_add(i) as usize } else { 0 };
        for (i, node) in self.nodes.iter_mut().enumerate() {
            node.previous = address(i.wrapping_sub(1));
            node.next = address(i + 1);
        }
        self.m.write(self.list, &address(0).to_ne_bytes())?;
        self.m.write(self.list + list::TAIL, &address(self.nodes.len().wrapping_sub(1)).to_ne_bytes())?;
        self.m.write(self.list + list::COUNT, &count.to_ne_bytes())
    }
}
thread_local! {
    static ACTIVE:RefCell<Option<NativeSelection>>=const{RefCell::new(None)};
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        drop(ACTIVE.take());
    }
}
fn active<T>(f: impl FnOnce(&mut NativeSelection) -> Result<T>) -> Result<T> {
    ACTIVE.with_borrow_mut(|v| f(v.as_mut().ok_or("missing native selection")?))
}
pub(in crate::drawing) fn clear_active(m: &Memory) -> Result<()> {
    active(|s| {
        for node in &s.nodes {
            m.write(node.item + Unit::SELECTED, &[0])?;
        }
        s.nodes.clear();
        s.relink()
    })
}
pub(in crate::drawing) fn remove_active(m: &Memory, item: usize) -> Result<bool> {
    active(|s| {
        let Some(index) = s.nodes.iter().position(|n| n.item == item) else { return Ok(false) };
        m.write(item + Unit::SELECTED, &[0])?;
        s.nodes.remove(index);
        s.relink()?;
        Ok(true)
    })
}
pub(in crate::drawing) fn remaining() -> Result<Vec<usize>> {
    active(|s| Ok(s.nodes.iter().map(|n| n.item).collect()))
}
pub(in crate::drawing) fn add_active(m: &Memory, item: usize) -> Result<bool> {
    if item == 0 || m.u8(item + Unit::SELECTED)? != 0 || m.call(m.vslot(item, 0x10)?, &[item])? as u8 == 0 {
        return Ok(false);
    }
    if let Some(first) = active(|s| Ok(s.nodes.first().map(|n| n.item)))? {
        if m.call(m.vslot(first, 8)?, &[first])? as u32 != m.call(m.vslot(item, 8)?, &[item])? as u32 {
            return Ok(false);
        }
    }
    active(|s| {
        s.append(item)?;
        s.relink()?;
        Ok(true)
    })
}

pub(in crate::drawing) fn with_scoped_native_selection<T>(m: &Memory, idler: usize, capture: impl FnOnce() -> Result<T>) -> Result<T> {
    if ACTIVE.with_borrow(Option::is_some) {
        return capture();
    }
    let Some(active) = WORLD_EXECUTOR.active_context() else { return capture() };
    let root = active.root();
    let (province, units) = {
        let mut state = SELECTION.lock().unwrap();
        state.context(root);
        (state.province, state.units.clone())
    };
    let selection = m.ptr(idler + InGameIdler::SELECTION)?;
    if selection == 0 || m.i32(selection + SELECTION_COUNT)? != 0 {
        return capture();
    }
    let items = resolve(m, root, province, &units)?;
    ACTIVE.set(Some(NativeSelection::bind(m, selection + SELECTION_LIST, items)?));
    let _scope = Guard;
    schedule(m, idler)?;
    let force = std::mem::take(&mut SELECTION.lock().unwrap().force_mode_names);
    if force && m.vslot(idler, IDLER_IS_IN_GAME_SLOT).and_then(|f| m.call(f, &[idler])).is_ok_and(|v| v as u8 != 0) {
        let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
        // A message action can bind the selection before the regular map capture.
        let rebuild = || MAKE_NAMES.call(m, [map, m.u32(map + prepare::MAP_NAMES_LEVEL)? as usize, 1]);
        if on_sim() && !crate::drawing::producing_layers() {
            crate::drawing::snapshot::produce(rebuild)?;
        } else {
            rebuild()?;
        }
    }
    capture()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_selection_relinks_after_growth_and_restores_removed_items() {
        unsafe extern "C" fn yes(_: usize) -> usize {
            1
        }
        unsafe extern "C" fn kind(at: usize) -> usize {
            unsafe { *((at + 16) as *const usize) }
        }
        let m = Memory { base: 0 };
        let table = [0, kind as *const () as usize, yes as *const () as usize];
        let mut list = [0usize; 4];
        let at = list.as_mut_ptr() as usize;
        let mut items = [[table.as_ptr() as usize, 0, 1]; 12];
        items[0][1] = 7;
        items[11][2] = 2;
        let ids = items.each_mut().map(|item| item.as_mut_ptr() as usize);
        {
            ACTIVE.set(Some(NativeSelection::bind(&m, at, vec![ids[0]]).unwrap()));
            let _guard = Guard;
            for &id in &ids[1..11] {
                assert!(add_active(&m, id).unwrap());
            }
            assert!(!add_active(&m, ids[11]).unwrap());
            assert!(remove_active(&m, ids[3]).unwrap());
            assert!(!remove_active(&m, ids[3]).unwrap());
            assert_eq!(items[3][1], 0);
            assert_eq!(m.i32(at + list::COUNT), Ok(10));
            let mut node = list[0];
            let mut previous = 0;
            for item in remaining().unwrap() {
                assert_eq!(m.ptr(node), Ok(item));
                assert_eq!(m.ptr(node + 8), Ok(previous));
                previous = node;
                node = m.ptr(node + list::NEXT).unwrap();
            }
            assert_eq!(previous, list[1]);
            assert_eq!(node, 0);
            clear_active(&m).unwrap();
            assert!(items.iter().all(|item| item[1] == 0));
            assert!(add_active(&m, ids[0]).unwrap());
        }
        assert_eq!(items[0][1], 7);
        assert!(items[1..].iter().all(|item| item[1] == 0));
        assert_eq!(list, [0; 4]);
    }
}
