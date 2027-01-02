//! Keep map changes until simulation can produce the next set of layers.
//! A busy publication ring can delay capture across several batches.
use super::{gui_queue::WORLD_EVENT_WINDOW_OPEN, on_sim_work, Application, World, APP, MAP_MANAGER};
use eu4_harmony_core_native::{
    memory::Memory,
    points::{GameFunction, Point},
};
use std::sync::Mutex;

mod minimap;
mod mode;
pub use mode::displayed_map_mode;
pub(super) use mode::{apply_map_mode, PanelMode};

pub(super) const IDLER_IS_IN_GAME_SLOT: usize = 0x388;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    OwnerTold { map: usize, province: i32 },
    ProvinceNames { map: usize },
    Minimap(minimap::Request),
    MapMode { idler: usize, mode: u32, arg: u8, force: u8 },
}

#[derive(Default)]
struct DirtyMap {
    generation: u64,
    changes: Vec<Change>,
}

impl DirtyMap {
    fn mark(&mut self, change: Change) {
        // Mode transitions have ordered side effects even for repeated modes.
        if matches!(change, Change::MapMode { .. }) || !self.changes.contains(&change) {
            self.changes.push(change);
        }
    }

    fn clear(&mut self) {
        self.generation += 1;
        self.changes = Vec::new();
    }
}

static DIRTY: Mutex<DirtyMap> = Mutex::new(DirtyMap { generation: 0, changes: Vec::new() });

pub(super) fn clear() {
    DIRTY.lock().unwrap().clear();
}

pub(super) fn produce_map(m: &Memory) {
    debug_assert!(super::producing_layers());
    let (generation, changes) = {
        let mut dirty = DIRTY.lock().unwrap();
        if dirty.changes.is_empty() {
            return;
        }
        (dirty.generation, std::mem::take(&mut dirty.changes))
    };
    let app = m.ptr(m.at(APP)).unwrap_or_default();
    let idler = m.ptr(app + Application::CURRENT_IDLER).unwrap_or_default();
    let map = m.ptr(app + Application::MAP).unwrap_or_default();
    let mut redraws = minimap::Redraws::default();
    for change in changes {
        if DIRTY.lock().unwrap().generation != generation {
            break;
        }
        match change {
            Change::OwnerTold { map: target, province } if target == map && map != 0 => {
                if let Err(error) = OWNER_TOLD.call(m, [map, province as usize]) {
                    log_once!("drawing: province ownership refresh failed: {error}");
                }
            }
            Change::ProvinceNames { map: target } if target == map && map != 0 => {
                if let Err(error) = PROVINCE_NAMES.call(m, [map]) {
                    log_once!("drawing: province name refresh failed: {error}");
                }
            }
            Change::Minimap(request) => redraws.apply(m, idler, request),
            Change::MapMode { idler: target, mode, arg, force } if target == idler && idler != 0 => {
                if let Err(error) = apply_map_mode(m, idler, mode, arg, force) {
                    log_once!("drawing: could not refresh the map mode: {error}");
                }
            }
            _ => {}
        }
    }
}

fn queue_map_work() -> bool {
    !super::producing_layers() && (on_sim_work() || (super::on_main() && super::panels::uses_ordered_inputs()))
}

fn wake_map_capture() {
    if super::on_main() {
        if let Some(root) = super::panels::ordered_root() {
            super::WORLD_EXECUTOR.note_world_dirty(root.revision);
        }
    }
}

// Publication supplies these pages and the trade envoy rows.
macro_rules! command_refresh {
    ($name:ident,$from:ident,$to:ident,$native:literal,$done:literal) => {
        mid_hook! {
            $name(ctx) -> Native = $native, Done = $done => {
                let m = eu4_harmony_core_native::hooked_memory();
                if on_sim_work() { return Exit::Done; }
                ctx.$to = m.ptr(ctx.$from + World::MAP_MANAGER).unwrap_or_default();
                Exit::Native
            }
        }
    };
}
command_refresh!(SEND_MERCHANT, rdx, rcx, 0x27437c, 0x2743b9);
command_refresh!(RECALL_MERCHANT, rcx, rcx, 0x274995, 0x2749d2);
command_refresh!(SUBJECT_UPDATE, rax, rbx, 0xaf3b14, 0xaf3b5c);
command_refresh!(REFORM_UPDATE, rax, rbx, 0x2c09f9, 0x2c0a0e);

const REFRESH_OWNER: usize = 0x139bff0;
const REFRESH_TABS: usize = 0x8217d0;

// The published scene and panels supply these values on the GUI thread.
macro_rules! skip_on_sim {
    ($name:ident) => {
        replace_hook! {
            $name(_ctx) => {
                if on_sim_work() { Replace::Return } else { Replace::Original }
            }
        }
    };
}
skip_on_sim!(TABS);
skip_on_sim!(OWNER_CHANGE);
skip_on_sim!(LEDGER_REFRESH_HOOK);
skip_on_sim!(PORT_MODEL_HOOK);
skip_on_sim!(FLAG_MODEL_HOOK);

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::replace_hook(REFRESH_TABS, "48 89 5c 24 08 48 89 74 24 10", "Refresh country tabs", &TABS),
        Point::replace_hook(REFRESH_OWNER, "40 53 48 83 ec 20 48 8b d9 48 8b 49 10", "Refresh a changed province owner", &OWNER_CHANGE),
        Point::mid_hook(0x274375, "48 8b 8a 00 1e 00 00", "Publish the envoy list after sending a merchant", &SEND_MERCHANT).uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x27498e, "48 8b 89 00 1e 00 00", "Publish the envoy list after recalling a merchant", &RECALL_MERCHANT).uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0xaf3b0d, "48 8b 98 00 1e 00 00", "Publish subject interaction results without inspecting the page", &SUBJECT_UPDATE)
            .uses(&[World::MAP_MANAGER]),
        Point::mid_hook(0x2c09f2, "48 8b 98 00 1e 00 00", "Publish reform results without inspecting country tabs", &REFORM_UPDATE).uses(&[World::MAP_MANAGER]),
        Point::keep(0x2743b9, "48 8b 5c 24 38 48 8b 74 24 40", "Return after sending a merchant"),
        Point::keep(0x2749d2, "48 8b 5c 24 30 48 8b 74 24 38", "Return after recalling a merchant"),
        Point::keep(0xaf3b5c, "48 83 c4 20 5b c3", "Return after the subject interaction"),
        Point::keep(0x2c0a0e, "48 8b 5d 37 48 85 db", "Release the government reform scope"),
        Point::mid_hook(0x833a49, "33 ed 33 f6 0f 1f 00", "Daily panel refreshes", &DAILY_PANELS),
        Point::keep(0x833a50, "39 af 08 11 00 00", "Daily panel checks"),
        Point::keep(0x833bd5, "80 bf 88 05 00 00 00 75 07 c6 87 9c 05 00 00 00", "Daily simulation work"),
        Point::mid_hook(0x81e29c, "e8 cf 62 cc 00 0f 2f 05 fc 36 5a 01 76 05 e8 c1 7e cc 00", "Monthly cache check", &MONTHLY_CACHE),
        Point::keep(0x81e2af, "41 8b 57 2c 49 8b cf", "Monthly map colors"),
        Point::keep(DAILY_REFRESH, "4c 8b dc 49 89 5b 18 55 56 57", "the interface's daily refresh"),
        Point::keep(MONTHLY_REFRESH, "40 55 53 56 57 41 54 41 55 41 56 41 57", "the interface's monthly refresh"),
        Point::method(MAP_MANAGER, LEDGER_REFRESH_SLOT, LEDGER_REFRESH, "the in-game idler's ledger refresh"),
        Point::keep(0x48a23c, "48 8b 89 00 1e 00 00 48 8b 01 ff 90 d8 02 00 00", "a decision requests a ledger refresh")
            .uses(&[WORLD_INTERFACE, LEDGER_REFRESH_SLOT]),
        Point::replace_hook(LEDGER_REFRESH, "48 8b 89 78 16 00 00", "refresh the ledger if visible", &LEDGER_REFRESH_HOOK),
        Point::keep(LEDGER_REFRESH + 7, "48 85 c9 74 11 48 8b 41 38 80 b8 f5 00 00 00 00 0f 85 93 29 96 00 c3", "the ledger visibility check and tail call"),
        Point::replace_hook(MAP_MODE_SET, "48 89 5c 24 08 48 89 6c 24 10", "the map mode set", &MAP_MODE_HOOK),
        Point::replace_hook(PORT_MODEL, "48 8b c4 4c 89 40 18", "a port's model", &PORT_MODEL_HOOK),
        Point::replace_hook(FLAG_MODEL, "48 89 5c 24 10 4c 89 4c 24 20 55 56 57 41 56 41 57", "a province's flag model", &FLAG_MODEL_HOOK),
        Point::replace_hook(OWNER_TOLD, "4c 8b c9 83 fa ff", "the map told of a province's new owner", &OWNER_TOLD_HOOK),
        Point::replace_hook(PROVINCE_NAMES, "40 55 53 56 57 41 54 41 55 41 56 41 57", "the map's province and sea names rebuilt", &PROVINCE_NAMES_HOOK),
        // mov rcx, [r13 + 0x1e00]; test rcx, rcx; je; mov rax, [rcx];
        // call [rax + 0x2a8]: the day's call of the interface's daily refresh.
        Point::keep(0x75c5e7, "49 8b 8d 00 1e 00 00 48 85 c9 74 09 48 8b 01 ff 90 a8 02 00 00", "the day's daily refresh of the interface")
            .uses(&[WORLD_INTERFACE, 0x2a8]),
        // mov rcx, [rsi + 0x1e00]; mov rax, [rcx]; call [rax + 0x2b0]: the
        // day's call of the interface's monthly refresh (`0x81e280`).
        Point::keep(0x758c1f, "48 8b 8e 00 1e 00 00 48 8b 01 ff 90 b0 02 00 00", "the day's monthly refresh of the interface").uses(&[WORLD_INTERFACE, 0x2b0]),
    ];
    points.extend(minimap::points());
    points.extend(mode::points());
    points
}

pub(super) fn guarded_rvas() -> &'static [u32] {
    const GUARDED: &[u32] = &[
        REFRESH_TABS as u32,
        REFRESH_OWNER as u32,
        DAILY_REFRESH as u32,
        MONTHLY_REFRESH as u32,
        LEDGER_REFRESH as u32,
        OWNER_TOLD.rva() as u32,
        PROVINCE_NAMES.rva() as u32,
        minimap::REDRAW as u32,
        MAP_MODE_SET as u32,
        PORT_MODEL as u32,
        FLAG_MODEL as u32,
    ];
    GUARDED
}

pub(super) fn guarded_ranges() -> &'static [(u32, u32)] {
    &[
        (0x833a49, 0x833bd5),
        (0x81e29c, 0x81e2af),
        (0x274375, 0x2743b9),
        (0x27498e, 0x2749d2),
        (0xaf3b0d, 0xaf3b5c),
        (0x2c09f2, 0x2c0a0e),
        super::canals::GUARDED,
        minimap::GUARDED,
        mode::GUARDED,
    ]
}

const DAILY_REFRESH: usize = 0x8339f0;
const MONTHLY_REFRESH: usize = 0x81e280;
/// Decisions (0x48a246), building orders (0x268fdb) and great project
/// construction (0x25f419) request this refresh without using a result.
/// Intercept it before even the first ledger read (idler + 0x1678). The
/// original checks visibility and tail-calls 0x118c190 for the current page.
const LEDGER_REFRESH: usize = 0x8297e0;
const LEDGER_REFRESH_SLOT: usize = 0x2d8;
const WORLD_INTERFACE: usize = World::MAP_MANAGER;
/// The graphical map told that a province changed owner (`0xa00598`,
/// `0xa0e734`): its map entry's flag `+0x13f8` gets bit 3 (`|= 8`), or every
/// entry's for -1, which the map's drawing reads. It answers nothing. Its
/// callers keep `r10` and `r11` across the call (`0xa0e748`, `0xa0e755`),
/// which the function does not touch, so it is entered through a stub that
/// keeps every register, and goes on at its third instruction.
const OWNER_TOLD: GameFunction<2> = GameFunction::at(0x10af990);
/// The graphical map's province and sea name mesh rebuild (`0x10af270(map)`):
/// walks every province in `world+0x1cd8`, lazily initializes `map+0x4e8`'s
/// shared index buffer and render states via `0xfd7f00`, and rebuilds every
/// discovered province and sea name mesh via `0xfd58b0` (through `0xfd5b70`)
/// and `0xfd7200` (each hitting renderer slot `[0x1fd1280]` = `0x16d4da0`
/// alongside vertex-buffer updates). Returns `void` and writes only `map+0x4e8`
/// (read solely by map rendering). During exploration, unit movement
/// (`0xd54572` in `0xd51520` after sending `"DISCOVER"`), tribal migration
/// (`0x2eb380`, `country.cpp:8076`), `change_province_name` effects
/// (`0x66a620`), and rename commands (`0x2a6440`) invoke it directly from the
/// simulation thread. Frame preparation combines these discoveries into one rebuild.
const PROVINCE_NAMES: GameFunction<1> = GameFunction::at(0x10af270);
const MAP_MODE_SET: usize = eu4_harmony_core_native::objects::map_rva::REFRESH.rva();
const PORT_MODEL: usize = 0x13238b0;
const FLAG_MODEL: usize = 0x1323560;

// Run the daily simulation tail and monthly map updates in place. Only
// the panels and cache trim need to leave the simulation thread.
mid_hook! {
    DAILY_PANELS(ctx) -> Panels = 0x833a50, Tail = 0x833bd5 => {
        ctx.rbp = 0;
        ctx.rsi = 0;
        if on_sim_work() {
            let m = eu4_harmony_core_native::hooked_memory();
            if let Ok(Some(world)) = World::current(&m) {
                DIRTY.lock().unwrap().mark(Change::Minimap(minimap::Request::Diplomacy(world)));
            }
            Exit::Tail
        } else {
            Exit::Panels
        }
    }
}
mid_hook! {
    MONTHLY_CACHE(_ctx) -> Continue = 0x81e2af => {
        if on_sim_work() {
            super::gui_queue::request_cache_trim();
        } else {
            super::gui_queue::trim(&eu4_harmony_core_native::hooked_memory());
        }
        Exit::Continue
    }
}

replace_hook! {
    OWNER_TOLD_HOOK(ctx) => {
        if !queue_map_work() { return Replace::Original; }
        DIRTY.lock().unwrap().mark(Change::OwnerTold { map: ctx.rcx, province: ctx.edx() as i32 });
        wake_map_capture();
        Replace::Return
    }
}

replace_hook! {
    PROVINCE_NAMES_HOOK(ctx) => {
        if !queue_map_work() { return Replace::Original; }
        if ctx.rcx != 0 {
            DIRTY.lock().unwrap().mark(Change::ProvinceNames { map: ctx.rcx });
        }
        wake_map_capture();
        Replace::Return
    }
}

replace_hook! {
    MAP_MODE_HOOK(ctx) => {
        if super::producing_layers() || mode::adopting() {
            return Replace::Original;
        }
        if super::panels::on_gui_thread() && super::panels::uses_ordered_inputs() {
            if let Some(root) = super::panels::ordered_root() {
                let payload = super::publication::InputPayload::SetMapMode { mode: ctx.edx(), arg: ctx.r8 as u8, force: ctx.r9 as u8 };
                if let Err(error) = super::panels::submit_input(root, payload) {
                    log_once!("drawing: map mode request declined: {error}");
                }
            }
            return Replace::Return;
        }
        if !on_sim_work() { return Replace::Original; }
        super::gui_queue::effects::map_mode();
        DIRTY.lock().unwrap().mark(Change::MapMode { idler: ctx.rcx, mode: ctx.edx(), arg: ctx.r8 as u8, force: ctx.r9 as u8 });
        Replace::Return
    }
}

#[test]
fn coalesce_by_map_and_province_but_keep_ordered_mode_changes() {
    let mut dirty = DirtyMap::default();
    let names = Change::ProvinceNames { map: 1 };
    let other = Change::ProvinceNames { map: 2 };
    let owner = Change::OwnerTold { map: 1, province: 3 };
    let mode = Change::MapMode { idler: 4, mode: 1, arg: 2, force: 3 };
    for change in [names, mode, owner, names, other, owner, mode] {
        dirty.mark(change);
    }
    assert_eq!(dirty.changes, [names, mode, owner, other, mode]);
    dirty.clear();
    assert!(dirty.changes.is_empty());
}
