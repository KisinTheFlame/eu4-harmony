//! Simulation selection keeps identities between captures. Parallel simulation
//! work updates them in the same order as the GUI writebacks.
use super::*;
use crate::drawing::{
    deferred::IDLER_IS_IN_GAME_SLOT,
    interaction::{PROVINCE_SELECTABLE, SELECTION_COUNT, SELECTION_LIST},
    prepare,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::objects::{army_rva::FIND_ID, campaign::functions::MAKE_NAMES, list, Unit};

const PROVINCE_MODES: GameFunction<1> = GameFunction::at(0x9f2e80);
const MODE: GameFunction<2> = GameFunction::at(0x6ea0b0);
const OPTION: usize = 0xb8;
const SCHEDULE_OPTION: usize = 0x6ebbc0;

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

struct NativeSelection<'a> {
    m: &'a Memory,
    list: usize,
    nodes: Vec<Node>,
    saved: Vec<u8>,
}

impl Drop for NativeSelection<'_> {
    fn drop(&mut self) {
        let _ = self.m.write(self.list + list::COUNT, &0i32.to_ne_bytes());
        let _ = self.m.write(self.list, &0usize.to_ne_bytes());
        let _ = self.m.write(self.list + list::TAIL, &0usize.to_ne_bytes());
        for (node, &byte) in self.nodes.iter().zip(&self.saved).rev() {
            let _ = self.m.write(node.item + Unit::SELECTED, &[byte]);
        }
    }
}

impl<'a> NativeSelection<'a> {
    fn bind(m: &'a Memory, list: usize, items: Vec<usize>) -> Result<Self> {
        let count = i32::try_from(items.len()).map_err(|_| "selection too large")?;
        let mut scope =
            Self { m, list, nodes: items.into_iter().map(|item| Node { item, ..Default::default() }).collect(), saved: Vec::with_capacity(count as usize) };
        // The allocation is final before any addresses escape.
        let base = scope.nodes.as_mut_ptr();
        let address = |i| if i < count as usize { base.wrapping_add(i) as usize } else { 0 };
        for (i, node) in scope.nodes.iter_mut().enumerate() {
            node.previous = address(i.wrapping_sub(1));
            node.next = address(i + 1);
            let byte = node.item + Unit::SELECTED;
            scope.saved.push(m.u8(byte)?);
            m.write(byte, &[1])?;
        }
        m.write(list, &address(0).to_ne_bytes())?;
        m.write(list + list::TAIL, &address(scope.nodes.len().wrapping_sub(1)).to_ne_bytes())?;
        m.write(list + list::COUNT, &count.to_ne_bytes())?;
        Ok(scope)
    }
}

pub(in crate::drawing) fn with_scoped_native_selection<T>(m: &Memory, idler: usize, capture: impl FnOnce() -> Result<T>) -> Result<T> {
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
    let _scope = NativeSelection::bind(m, selection + SELECTION_LIST, items)?;
    schedule(m, idler)?;
    let force = std::mem::take(&mut SELECTION.lock().unwrap().force_mode_names);
    if force && m.vslot(idler, IDLER_IS_IN_GAME_SLOT).and_then(|f| m.call(f, &[idler])).is_ok_and(|v| v as u8 != 0) {
        let map = m.ptr(m.ptr(m.at(APP))? + Application::MAP)?;
        MAKE_NAMES.call(m, [map, m.u32(map + prepare::MAP_NAMES_LEVEL)? as usize, 1])?;
    }
    capture()
}
