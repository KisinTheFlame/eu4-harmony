//! The table owns GUI registrations only. A window keeps its identity while
//! its key stays visible. Never keep a table lock across native setters.
use super::{values::*, *};
use crate::drawing::{
    self, interaction,
    panels::{
        self, local_actions,
        widgets::{FrameTarget, WidgetPass},
        DisplayedObjectId, HostWindowId, PublishedReceiver,
    },
    publication::{Publication, PublicationSeq},
};
use eu4_harmony_core_native::{
    game_string,
    objects::gui::{classes, globals, GuiElement},
    points::GameFunction,
};
use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicU64, Ordering},
};

const POOLS: usize = 0x2358400;
const CLEAR_POOLS: GameFunction<0> = GameFunction::at(0x132e190);
const FIND_WINDOW_POSITION: GameFunction<2> = GameFunction::at(0x155e220);
const WINDOW_DEFINITION: usize = 0x178;
const POS_X: usize = 0xe0;
const POS_Y: usize = 0xe4;
const TEMPLATES: [&[u8]; 33] = [
    b"unit_mapicon",
    b"navy_mapicon",
    b"combat_mapicon",
    b"navy_combat_mapicon",
    b"construction_progress_mapicon",
    b"building_improvements_mapicon",
    b"build_unit_mapicon",
    b"build_template_mapicon",
    b"mutually_exclusive_mapicon",
    b"cancel_construction",
    b"trade_mapicon",
    b"trade_route_branch",
    b"tradegoods_mapicon",
    b"reformation_conversion_mapicon",
    b"trade_wind_window",
    b"trade_modifier",
    b"local_autonomy_mapicon",
    b"development_mapicon",
    b"",
    b"fort_mapicon",
    b"flip_progress_mapicon",
    b"battle_mapicon",
    b"loot_mapicon",
    b"institution_origin_mapicon",
    b"objective_mapicon",
    b"supply_depot_mapicon",
    b"religious_school_mapicon",
    b"exploit_mapicon",
    b"minority_expulsion_mapicon",
    b"cardinal_mapicon",
    b"revolution_mapicon",
    b"imperial_modifier_mapicon",
    b"",
];
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(CLEAR_POOLS, "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 20", "Destroy pooled map windows before resetting a province"),
        Point::keep(0x1329bbf, "e8 cc 45 00 00", "Province resets clear all icon pools first"),
        Point::keep(0x1329cef, "49 8d 9e 48 08 00 00 be 3b 00 00 00 48 8b fb 66 90 4c 39 2b 74 08 48 8b cf e8 63 4a 00 00 48 83 c7 08 48 83 c3 08 48 83 ee 01 75 e5", "Release a reset province's icon holders in slot order"),
        Point::keep(0x132e1d0, "48 8b 03 48 8b 0c f8 48 8b 01 ff 90 30 01 00 00 48 ff c7 48 3b fe 7c e8 48 8b 0b 48 89 4b 08", "Destroy pooled windows and rewind each pool"),
        Point::keep(0x132c2c5, "83 fb 3f 77 10 48 ba 03 00 32 06 00 00 00 80 48 0f a3 da 72 09 83 fb 46 74 04 32 d2 eb 02 b2 01 48 8b c1 49 b8 ff ff ff ff ff bf ff ff 49 23 c0 49 b8 00 00 00 00 00 40 00 00 49 0b c8 84 d2 48 0f 44 c8 48 89 0e", "Map modes setting fort marker bit 46"),
        Point::keep(0x133460c, "41 c6 85 9c 01 00 00 01", "Suppress the inactive siege label"),
        Point::keep(0x1334313, "41 c6 85 9c 01 00 00 00", "Allow the active siege label"),
        Point::keep(0x1333b97, "ff 90 60 03 00 00 48 8b f8 48 8b 08 48 8b 99 a0 00 00 00", "Unit morale sprite and frame setter"),
        Point::keep(0x1334346, "ff 90 60 03 00 00 48 8b 08 4c 8b 81 a0 00 00 00", "Siege progress sprite and frame setter"),
        Point::keep(0x1334471, "80 bf c5 00 00 00 00 75 4d", "Replace the blockade sprite only when revealing the icon").uses(&[GuiElement::VISIBLE]),
        Point::keep(0x13342a8, "80 bf c5 00 00 00 00 75 43", "Keep the visible siege sprite").uses(&[GuiElement::VISIBLE]),
        Point::method(0x1d6a470, 0x20, 0xb70140, "Read the unit holder's previous hover priority"),
        Point::method(0x1d6a030, 0x20, 0xe66b0, "Combat markers use projected depth even when selected"),
        Point::method(0x1d6a5f0, 0x20, 0xf4d170, "Fort marker depth priority"),
        Point::keep(0xf4d170, "c7 02 18 fc ff ff 48 8b c2 c3", "Fort holders return minus one thousand"),
        Point::keep(0x1229b07, "c7 43 38 e8 03 00 00 48 83 c4 20 5b c3 c7 43 38 00 00 00 00", "Unit hover priority for the next placement"),
        Point::keep(0x1229ae0, "48 8b 90 30 01 00 00 48 85 d2", "Current GUI hit for unit map priority"),
        Point::keep(0x1229af5, "48 8b 41 30 48 83 c1 30 ff 90 58 01 00 00", "Test whether a unit map window contains the hit"),
        Point::keep(0x132e1a4,"48 8d 1d 55 a2 02 01 48 8d 2d 66 a5 02 01","map icon window pool range").uses(&[POOLS]),
        Point::keep(0x132e4c8,"48 8b 0d 21 b0 01 01 48 8b d3 48 8b 01 ff 50 48 48 8b f8 48 8b 4f 30 48 8b 94 24 d0 00 00 00 4c 8b 81 18 01 00 00 48 8d 4f 30 41 ff d0 48 8b 57 30 48 8d 4f 30 4c 8b 82 c8 01 00 00 41 8b d6 41 ff d0 48 8b 47 30 48 8d 4f 30 ff 90 88 00 00 00 48 8b 47 30 48 8d 4f 30 33 d2 ff 90 68 01 00 00 48 8b cf e8 c0 fd 21 00","initialize a pooled map window"),
        Point::keep(0x132e13e,"ff 90 c0 02 00 00 48 8b 03 48 8b cb ff 50 48 48 8b 54 2e 08 48 3b 54 2e 10 74 0a 48 89 1a 48 83 47 08 08 eb 15 4c 8d 44 24 40 48 8b cf e8 b0 e0 d9 fe eb 06 ff 90 30 01 00 00","return a window or destroy it"),
        Point::keep(0x154e2f0,"48 89 5c 24 08 57 48 83 ec 20 48 8b 81 50 06 00 00","prepare map controls"),
        Point::keep(0x154d950,"48 89 5c 24 10 57 48 83 ec 20 48 8b 81 20 05 00 00","enable map controls"),
        Point::keep(FIND_WINDOW_POSITION, "48 89 5c 24 08 48 89 74 24 10 48 89 7c 24 18 41", "find a named position in a window definition"),
        Point::keep(0x122e995, "49 8b 8c 24 78 01 00 00 e8 7e f8 32 00", "cancel_construction looks up cancel_offset in big's window definition")
            .uses(&[WINDOW_DEFINITION]),
        Point::keep(0x122e9e5, "8b 83 e4 00 00 00 44 8b ab e0 00 00 00", "cancel_offset x and y coordinates").uses(&[POS_Y, POS_X]),
    ]
}

pub(super) struct MarkerPass;
impl MarkerPass {
    pub fn enter() -> Self {
        if let Some(h) = drawing::HOOKS.get() {
            (h.map_markers_before)();
        }
        Self
    }
}
impl Drop for MarkerPass {
    fn drop(&mut self) {
        if let Some(h) = drawing::HOOKS.get() {
            (h.map_markers_after)();
        }
    }
}

fn live(m: &Memory, w: usize) -> bool {
    w != 0 && m.u8(w + GuiWindow::DEAD) == Ok(0) && m.ptr(w) == Ok(m.at(classes::WINDOW)) && m.ptr(w + GuiWindow::GUI) == Ok(m.at(classes::WINDOW_GUI))
}
fn pool(m: &Memory, id: PoolId) -> Result<usize> {
    if TEMPLATES.get(id.0 as usize).is_none_or(|t| t.is_empty()) {
        return Err("invalid icon pool".into());
    }
    Ok(m.at(POOLS) + id.0 as usize * 24)
}

fn acquire(m: &Memory, key: IconKey) -> Result<Window> {
    let vector = pool(m, key.pool)?;
    let start = m.ptr(vector)?;
    let mut end = m.ptr(vector + 8)?;
    let count = eu4_harmony_core_native::containers::span(start, end, 8, 200)?;
    let mut w = 0;
    for _ in 0..count {
        end -= 8;
        let next = m.ptr(end)?;
        m.write(vector + 8, &end.to_le_bytes())?;
        if live(m, next) {
            w = next;
            break;
        }
    }
    if w == 0 {
        let manager = m.ptr(m.at(globals::MANAGER))?;
        if manager == 0 {
            return Err("missing GUI manager".into());
        }
        w = game_string::with_string(m, TEMPLATES[key.pool.0 as usize], |name| m.call(m.vslot(manager, 0x48)?, &[manager, name]))?;
    }
    if !live(m, w) {
        return Err("missing map window".into());
    }
    let gui = w + GuiWindow::GUI;
    let tag: &[u8] = if key.pool.0 == 11 { b"mapicon_traderoute" } else { b"mapicon" };
    let valid = || live(m, w);
    let pass = WidgetPass::new(m, &valid);
    game_string::with_string(m, tag, |name| pass.set(gui, 0x118, &[gui, name]))?;
    pass.set(gui, 0x1c8, &[gui, key.province.get() as usize])?;
    pass.set(gui, 0x88, &[gui])?;
    pass.set(gui, 0x168, &[gui, 0])?;
    for rva in [0x154e2f0, 0x154d950] {
        GameFunction::at(rva).call(m, [w])?;
        pass.check()?;
    }
    if matches!(key.pool.0, 5..=9 | 16 | 17 | 27) {
        let big = pass.subwindow(w, b"big")?;
        if big != 0 {
            let big_gui = big + GuiWindow::GUI;
            game_string::with_string(m, b"mapicon_macrointerface", |name| pass.set(big_gui, 0x118, &[big_gui, name]))?;
        }
    }
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).scrubbed.remove(&Window(w));
    Ok(Window(w))
}

fn queue_retire(pending: &mut Vec<(IconKey, Window)>, key: IconKey, active: ActiveIconWindow) {
    let window = active.window;
    drop(active);
    if window.0 != 0 && !pending.iter().any(|&(_, w)| w == window) {
        pending.push((key, window));
    }
}

fn retire_window(m: &Memory, key: IconKey, window: Window) -> Result<()> {
    let Window(w) = window;
    super::retire_frame_window(window);
    if !live(m, w) {
        return Ok(());
    }
    let vector = pool(m, key.pool)?;
    m.call(m.vslot(w, 0x2c0)?, &[w])?;
    if !live(m, w) {
        return Ok(());
    }
    m.call(m.vslot(w, 0x48)?, &[w])?;
    if !live(m, w) {
        return Ok(());
    }
    let start = m.ptr(vector)?;
    let end = m.ptr(vector + 8)?;
    let cap = m.ptr(vector + 16)?;
    if end < start || end > cap || (end - start) / 8 >= 200 {
        m.call(m.vslot(w, 0x130)?, &[w, 1])?;
    } else if end == cap {
        eu4_harmony_core_native::game_heap::INSERT.call(m, [vector, end, &raw const w as usize])?;
    } else {
        m.write(end, &w.to_le_bytes())?;
        m.write(vector + 8, &(end + 8).to_le_bytes())?;
    }
    Ok(())
}

fn retire(m: &Memory, key: IconKey, active: ActiveIconWindow) -> Result<()> {
    let window = active.window;
    drop(active);
    retire_window(m, key, window)
}

struct Binding {
    action: Action,
    _receiver: PublishedReceiver,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct StrengthText {
    len: u8,
    bytes: [u8; 15],
}
impl StrengthText {
    fn from_str(text: &str) -> Option<Self> {
        let src = text.as_bytes();
        if src.len() > 15 {
            return None;
        }
        let mut bytes = [0; 15];
        bytes[..src.len()].copy_from_slice(src);
        Some(Self { len: src.len() as u8, bytes })
    }
    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.len as usize]
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Selection {
    count: usize,
    leader: Option<SelectedLeader>,
    strength: Option<StrengthText>,
}

struct ActiveIconWindow {
    window: Window,
    hovered: bool,
    selected: Selection,
    size: Size,
    cancel_offset: [i32; 2],
    anchor: Option<MapPoint>,
    bindings: HashMap<DisplayedObjectId, Binding>,
    tooltips: HashMap<DisplayedObjectId, (Vec<u8>, Vec<u8>)>,
    fields: Vec<Field>,
}
#[derive(Default)]
struct Table {
    generation: u64,
    incarnation: Option<crate::drawing::publication::WorldIncarnation>,
    sequence: Option<PublicationSeq>,
    reset_serial: u64,
    windows: HashMap<IconKey, ActiveIconWindow>,
}

impl Table {
    fn reset_markers(&mut self, m: &Memory, resets: &MarkerResets) -> Result<()> {
        if resets.serial <= self.reset_serial {
            return Ok(());
        }
        // 0x1329ba0 clears the pools even when the province has no icons.
        // Skip redundant clears between empty provinces. Only the final
        // province's released holders can be reused in the placement pass.
        let mut expired = self
            .windows
            .keys()
            .filter_map(|&key| {
                if key.pool.0 == 11 {
                    return None; // Route branches live outside the province holder array.
                }
                resets.since(key.province, self.reset_serial).map(|serial| (serial, key))
            })
            .collect::<Vec<_>>();
        expired.sort_unstable_by_key(|&(serial, key)| (serial, holder_order(key)));
        let mut cleared = 0;
        let purge = || -> Result<()> {
            if self.generation != GENERATION.load(Ordering::Acquire) {
                return Err("map was reset".into());
            }
            CLEAR_POOLS.call(m, [])?;
            Ok(())
        };
        for (serial, key) in expired {
            if serial != cleared {
                purge()?;
                cleared = serial;
            }
            if self.generation != GENERATION.load(Ordering::Acquire) {
                return Err("map was reset".into());
            }
            if let Some(active) = self.windows.remove(&key) {
                retire(m, key, active)?;
            }
        }
        if cleared != resets.serial {
            purge()?;
        }
        self.reset_serial = resets.serial;
        Ok(())
    }
}
#[derive(Default)]
struct Store {
    table: Table,
    pending_retire: Vec<(IconKey, Window)>,
    reconciling: bool,
    scrubbed: HashSet<Window>,
}

// Only the GUI thread touches native windows. A reset or destruction on
// another thread revokes action lifetimes immediately and queues surviving
// native windows for main-thread pool return.
static ACTIVE: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);
static GENERATION: AtomicU64 = AtomicU64::new(0);
pub(super) fn forget(window: Window) {
    let mut store = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    store.table.windows.retain(|_, a| a.window != window);
    store.pending_retire.retain(|&(_, w)| w != window);
    if store.reconciling {
        store.scrubbed.insert(window);
    }
}

pub(in crate::drawing) fn drain_retired(m: &Memory) {
    if !drawing::on_main_or_test_gui() {
        return;
    }
    let has_pending = !ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).pending_retire.is_empty();
    if !has_pending || m.base == 0 || m.ptr(m.at(globals::MANAGER)).unwrap_or(0) == 0 {
        return;
    }
    let mut retired = std::mem::take(&mut ACTIVE.lock().unwrap_or_else(|e| e.into_inner()).pending_retire);
    if retired.is_empty() {
        return;
    }
    let _pass = MarkerPass::enter();
    retired.sort_unstable_by_key(|(key, _)| holder_order(*key));
    for (key, window) in retired {
        if let Err(e) = retire_window(m, key, window) {
            log_once!("drawing: could not return icon window: {e}");
        }
    }
}

pub(super) fn clear() {
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
    {
        let mut store = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        let old = std::mem::take(&mut store.table);
        for (key, active) in old.windows {
            queue_retire(&mut store.pending_retire, key, active);
        }
        store.table.generation = generation;
    }
    if drawing::on_main_or_test_gui() {
        if let Some(m) = eu4_harmony_core_native::memory() {
            drain_retired(m);
        }
    }
}

pub(in crate::drawing) fn icon_tooltip(hit: DisplayedObjectId) -> Option<panels::TooltipContent> {
    if hit.is_null() {
        return None;
    }
    let store = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
    let (main, delayed) = store.table.windows.values().find_map(|w| w.tooltips.get(&hit))?;
    Some(panels::TooltipContent { main: main.clone(), delayed: delayed.clone(), flags: [1, 0, 0, 1], position: crate::input::GuiPos::new(0, 0) })
}

fn cancel_screen_offset(m: &Memory, root: usize, fallback_size: Size) -> Result<[i32; 2]> {
    let valid = || live(m, root);
    let pass = WidgetPass::new(m, &valid);
    let big = pass.subwindow(root, b"big")?;
    if big == 0 {
        return Ok([0, fallback_size.height]);
    }
    let def = m.ptr(big + WINDOW_DEFINITION)?;
    if def != 0 {
        let pos = game_string::with_string(m, b"cancel_offset", |name| FIND_WINDOW_POSITION.call(m, [def, name]))?;
        if pos != 0 {
            return Ok([m.i32(pos + POS_X)?, m.i32(pos + POS_Y)?]);
        }
    }
    let mut size = 0u64;
    let output = m.call(m.vslot(big, 0x158)?, &[big, &raw mut size as usize])?;
    Ok([0, m.i32(output + 4)?])
}

impl ActiveIconWindow {
    fn obtain(m: &Memory, key: IconKey) -> Result<Self> {
        let window = acquire(m, key)?;
        let mut size = 0u64;
        let output = m.call(m.vslot(window.0, 0x158)?, &[window.0, &raw mut size as usize])?;
        let size = Size { width: m.i32(output)?, height: m.i32(output + 4)? };
        let cancel_offset = if key.pool.0 == 9 { cancel_screen_offset(m, window.0, size)? } else { [0, 0] };
        Ok(Self {
            window,
            hovered: false,
            selected: Selection::default(),
            size,
            cancel_offset,
            anchor: None,
            bindings: HashMap::new(),
            tooltips: HashMap::new(),
            fields: Vec::new(),
        })
    }
    fn bind(&mut self, button: DisplayedObjectId, action: &Action) -> Result<()> {
        if self.bindings.get(&button).is_some_and(|b| b.action == *action) && drawing::actions::published(button).is_some() {
            return Ok(());
        }
        let host = HostWindowId::from_addr(self.window.0);
        use local_actions::LocalAction;
        let receiver = match action {
            Action::Order(actor, order) => PublishedReceiver::publish(host, button, Some(*actor), *order.clone()),
            Action::Unit(id) => PublishedReceiver::local(host, button, LocalAction::Unit(*id)),
            Action::Flagship(id) => PublishedReceiver::local(host, button, LocalAction::Flagship(*id)),
            Action::Province(id) => PublishedReceiver::local(host, button, LocalAction::Province(*id)),
            Action::Node(id) => PublishedReceiver::local(host, button, LocalAction::TradeNode(*id)),
        }
        .ok_or("icon action capacity")?;
        self.bindings.insert(button, Binding { action: action.clone(), _receiver: receiver });
        Ok(())
    }
    fn fill(&mut self, m: &Memory, idler: usize, icon: &MapIcon, generation: u64, selected: Selection) -> Result<()> {
        if self.selected == selected && self.fields == icon.fields && self.bindings.keys().all(|button| drawing::actions::published(*button).is_some()) {
            return Ok(());
        }
        let root = self.window.0;
        let valid = || GENERATION.load(Ordering::Acquire) == generation && live(m, root);
        let pass = WidgetPass::new(m, &valid);
        let mut keep = Vec::new();
        let mut keep_tips = Vec::new();
        let w = if matches!(icon.key.pool.0, 5..=9 | 16 | 17 | 27) {
            let big = pass.subwindow(root, b"big")?;
            if big == 0 {
                root
            } else {
                pass.window(big, true)?;
                big
            }
        } else if icon.key.pool.0 == 10 {
            let small = pass.subwindow(root, b"trade_small_mapicon")?;
            let big = pass.subwindow(root, b"trade_big_mapicon")?;
            if small != 0 {
                pass.window(small, big == 0)?;
                if big != 0 {
                    for field in &icon.fields {
                        match field {
                            Field::Text(name, text) if *name == c"total_value" => {
                                if let Some(label) = pass.label(small, name)? {
                                    pass.text(label, text)?;
                                }
                            }
                            Field::Button(name, Some(action)) => {
                                if let Some(button) = pass.button(small, name)? {
                                    let id = DisplayedObjectId::from_addr(button.0);
                                    self.bind(id, action)?;
                                    keep.push(id);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            if big != 0 {
                pass.window(big, true)?;
                big
            } else if small != 0 {
                small
            } else {
                root
            }
        } else {
            root
        };
        for field in &icon.fields {
            match field {
                Field::Text(name, text) => {
                    if let Some(label) = pass.label(w, name)? {
                        let text = match (*name == c"unit_strength", &selected.strength) {
                            (true, Some(override_text)) => override_text.as_bytes(),
                            _ => text,
                        };
                        pass.text(label, text)?;
                    }
                }
                Field::LabelVisibility(name, show) => {
                    if let Some(label) = pass.label(w, name)? {
                        pass.visible(label.0, *show)?;
                    }
                }
                Field::SiegeProgress(chance) => {
                    if let Some(label) = pass.label(w, c"siege_progress")? {
                        // Hiding must preserve the template text or the last
                        // value written by a previous occupant of the pool.
                        pass.scripted(label.0, chance.is_some())?;
                        if let Some(n) = chance {
                            pass.text(label, format!("{n}%").as_bytes())?;
                        }
                    }
                }
                Field::Sprite(..) | Field::OwnGroup(..) => {
                    let Sprite { name, frame } = field.sprite_frame(selected.count).unwrap();
                    let frame = if name == c"leader_stars" { selected.leader.map_or(frame, |l| l.stars) } else { frame };
                    let visible = |at| {
                        if matches!(icon.key.pool.0, 0 | 1)
                            && !matches!(
                                name.to_bytes(),
                                b"unit_panel_relation" | b"unit_progressframe" | b"relocation_icon" | b"unit_low_morale_icon" | b"leader_stars"
                            )
                        {
                            pass.scripted(at, frame.is_some())
                        } else {
                            pass.visible(at, frame.is_some())
                        }
                    };
                    // Probe the silent optional button lookup before FIND_ICON so
                    // button controls such as `unit_panel_relation` do not log a
                    // missing icon in `error.log`.
                    if let Some(b) = pass.button(w, name)? {
                        visible(b.0)?;
                        if let Some(f) = frame.filter(|f| *f > 0) {
                            pass.button_frame(b, f)?;
                        }
                    } else if let Some(i) = pass.icon(w, name)? {
                        visible(i.0)?;
                        if let Some(f) = frame.filter(|f| *f > 0) {
                            pass.frame(FrameTarget::Icon(i), f)?;
                        }
                    }
                }
                Field::Progress(name, value) | Field::BarFrame(name, value) => {
                    if let Some(i) = pass.icon(w, name)? {
                        if *name == c"siege_progress_bar" {
                            pass.scripted(i.0, value.is_some())?;
                        } else {
                            pass.visible(i.0, value.is_some())?;
                        }
                        if let Some(n) = *value {
                            // Morale and land sieges set the sprite directly.
                            // Blockades use the control's frame setter.
                            if matches!(field, Field::BarFrame(..)) {
                                let sprite = pass.call(i.0, 0x360, &[i.0])?;
                                if sprite != 0 {
                                    pass.set(sprite, 0xa0, &[sprite, n as usize])?;
                                }
                            } else {
                                pass.set(i.0, 0xa8, &[i.0, n.clamp(0, 100) as usize])?;
                            }
                        }
                    }
                }
                Field::Shield(name, tag) => {
                    if let Some(b) = pass.button(w, name)? {
                        pass.visible(b.0, tag.is_some())?;
                        if let Some(tag) = tag {
                            pass.country_shield(idler, b, *tag, true)?;
                            if matches!(icon.key.pool.0, 0 | 1) {
                                // The unit holder supplies the click target separately from the flag.
                                pass.set(b.0, GuiElement::INDEX, &[b.0, 0])?;
                            }
                        }
                    } else if let Some(i) = pass.icon(w, name)? {
                        pass.visible(i.0, tag.is_some())?;
                        if let Some(tag) = tag {
                            pass.set(i.0, panels::scripted::SHIELD_SET_INDEX_SLOT, &[i.0, tag.index() as usize])?;
                        }
                    }
                }
                Field::Button(name, action) => {
                    let at = if name.to_bytes().is_empty() {
                        root
                    } else if let Some(b) = pass.button(w, name)? {
                        pass.enabled(b, action.is_some())?;
                        b.0
                    } else if let Some(i) = pass.icon(w, name)? {
                        i.0
                    } else {
                        continue;
                    };
                    if let Some(action) = action {
                        let button = DisplayedObjectId::from_addr(at);
                        self.bind(button, action)?;
                        keep.push(button);
                    }
                }
                Field::Tooltip(name, main, delayed) => {
                    let at = if name.to_bytes().is_empty() {
                        root
                    } else if let Some(b) = pass.button(w, name)? {
                        b.0
                    } else if let Some(i) = pass.icon(w, name)? {
                        i.0
                    } else {
                        continue;
                    };
                    let target = DisplayedObjectId::from_addr(at);
                    self.tooltips.insert(target, (main.clone(), delayed.clone()));
                    keep_tips.push(target);
                }
                Field::Image(name, key) => {
                    if let Some(i) = pass.icon(w, name)? {
                        if *name == c"seige_icon" {
                            // Both branches of 0x13320a0 keep a visible template sprite.
                            if m.u8(i.0 + GuiElement::VISIBLE)? != 0 {
                                continue;
                            }
                            pass.scripted(i.0, true)?;
                        }
                        panels::development::icons::sprite(&pass, i.0, key)?;
                    }
                }
                Field::TradeModifiers { center, images } => {
                    use eu4_harmony_core_native::objects::{gui::overlapping, GuiManager};
                    let group = pass.overlapping_box(w, c"modifiers")?;
                    if group == 0 {
                        continue;
                    }
                    let Some(manager) = GuiManager::current(m)? else { continue };
                    pass.set(group, overlapping::CLEAR, &[group])?;
                    for (image, is_center) in center.iter().map(|key| (key, true)).chain(images.iter().map(|path| (path, false))) {
                        let row = panels::lists::create(&pass, manager.addr(), b"trade_modifier_item")?;
                        pass.set(group, overlapping::ADD, &[group, row.entry.addr(), 1])?;
                        if let Some(icon) = pass.icon(row.root.addr(), c"icon")? {
                            if is_center {
                                panels::development::icons::sprite(&pass, icon.0, image)?;
                            } else {
                                panels::development::icons::texture(&pass, icon.0, image)?;
                            }
                        }
                    }
                    pass.visible(group, true)?;
                }
                Field::Wind(angle) => {
                    if let Some(i) = pass.icon(w, c"trade_wind_icon")? {
                        m.write(i.0 + 0x1d8, &(*angle as f32 / 1000.).to_le_bytes())?;
                        let sprite = m.ptr(i.0 + 0x168)?;
                        pass.set(sprite, 0xf0, &[sprite])?;
                    }
                }
            }
        }
        self.bindings.retain(|k, _| keep.contains(k));
        self.tooltips.retain(|k, _| keep_tips.contains(k));
        self.selected = selected;
        self.fields.clone_from(&icon.fields);
        pass.check()
    }
}

fn accepts(icon: &MapIcon, open: bool, tab: Option<eu4_harmony_core_world::domain::builders::Tab>) -> bool {
    match icon.key.pool.0 {
        4 | 20 | 24 | 25 => !open,
        9 => open && tab.is_some() && icon.tab == tab,
        5..=8 | 16 | 17 | 27 => open,
        18 | 32.. => false,
        _ => true,
    }
}

fn forts_enabled(mode: i32, tab: Option<eu4_harmony_core_world::domain::builders::Tab>) -> bool {
    use eu4_harmony_core_world::domain::builders::Tab;
    matches!(mode, 0 | 1 | 17 | 20 | 21 | 25 | 26 | 63 | 70) || matches!(tab, Some(Tab::Land | Tab::Navy | Tab::Buildings))
}

fn fort_icon(fort: &Fort, selected: Option<&ArmyPosition>, hovered: bool, enabled: bool) -> Option<MapIcon> {
    let previous = selected.and_then(|army| army.return_province) == Some(fort.province);
    let show = if enabled { fort.allied || previous || fort.visible || selected.is_some() && fort.with_army } else { fort.allied || previous };
    if !show {
        return None;
    }
    let frame = if !fort.in_range {
        fort.base
    } else if hovered && selected.is_some() && fort.origin {
        8
    } else if fort.own_control {
        6
    } else if hovered {
        7
    } else if selected.is_some() && fort.shared {
        5
    } else {
        fort.base
    };
    let mut icon = MapIcon::new(19, fort.province, fort.anchor);
    icon.sprite(c"fort_icon", Some(frame));
    icon.show(c"prev_no_zoc_icon", previous);
    icon.button(c"fort_icon", Some(Action::Province(fort.province)));
    Some(icon)
}

fn depth(pool: PoolId) -> (f32, f32) {
    match pool.0 {
        4 | 20 | 28 => (0., 0.976),
        5..=9 | 16 | 17 | 27 => (0., 0.99),
        10 | 15 => (0., 1.),
        14 => (0., 2.),
        19 => (0.85, 0.995),
        24 => (0.92, 0.995),
        _ => (0., 0.995),
    }
}

fn priority(pool: PoolId, hovered: bool) -> i32 {
    match pool.0 {
        0 | 1 if hovered => 1000,
        5..=9 | 16 | 17 | 27 => 1000,
        19 => -1000,
        _ => 0,
    }
}

// The province pass visits macrobuilder and fort holders before other
// province markers and unit slots (0x1321880). Releasing a holder during this
// walk makes it available to the next province through the native LIFO pool,
// and equal-depth placements enter 0x10b06e0 in this exact native order.
fn holder_order(key: IconKey) -> (u32, u8, usize, u8) {
    let pool = key.pool.0;
    let phase = match pool {
        11 => return (0, 0, key.index, pool),
        4 => 0,
        20 => 1,
        5 => 2,
        6 => 3,
        7 => 4,
        8 => 5,
        16 => 6,
        17 => 7,
        27 => 8,
        9 => 9,
        24 => 10,
        25 => 11,
        19 => 12,
        21 => 13,
        12 => 14,
        13 => 15,
        26 => 16,
        29 => 17,
        23 => 18,
        14 => 19,
        15 => 20,
        10 => 21,
        22 => 22,
        28 => 23,
        30 => 24,
        31 => 25,
        0..=3 => 26,
        _ => 27,
    };
    (key.province.get(), phase, key.index, pool)
}

fn format_unit_strength(n: i32, army: bool, full: bool) -> String {
    if !army {
        return (n / 1000).to_string();
    }
    match n {
        1_000_000.. => format!("{}.{}m", n / 1_000_000, n / 100_000 % 10),
        ..=99_999 if !full => format!("{}.{}k", n / 1000, n / 100 % 10),
        _ => format!("{}k", n / 1000),
    }
}

fn unit_counts_in_slot(u: &crate::drawing::publication::PublishedMapUnit, slot: u8, army_pool: bool) -> bool {
    if u.in_combat || u.stack_slot != slot || u.sort_key.regiment_count == 0 {
        return false;
    }
    if u.embarked {
        return if army_pool { (11..19).contains(&slot) } else { slot == 0 && u.next_path_province.is_none() };
    }
    true
}

fn selected_unit_strength(
    icon: &MapIcon,
    selected: &[crate::drawing::publication::MapUnitId],
    map_units: &[crate::drawing::publication::PublishedMapUnit],
) -> Option<StrengthText> {
    use crate::drawing::publication::MapUnitKind;
    if !matches!(icon.key.pool.0, 0 | 1) || icon.units.is_empty() {
        return None;
    }
    let army = icon.key.pool.0 == 0;
    let slot = icon.key.index as u8;
    let mut total = 0i32;
    let mut matched = 0usize;
    let mut last_full = true;
    for &id in &icon.units {
        if !selected.contains(&id) {
            continue;
        }
        let Some(u) = map_units.iter().find(|u| u.id == id && u.province == icon.key.province && unit_counts_in_slot(u, slot, army)) else {
            continue;
        };
        let add = if u.id.kind == MapUnitKind::Navy { u.sort_key.regiment_count as i32 * 1000 } else { u.sort_key.strength_milli };
        total = total.wrapping_add(add);
        last_full = u.sort_key.strength_milli / (u.sort_key.regiment_count as i32) == 1000;
        matched += 1;
    }
    if matched == 0 {
        return None;
    }
    let full = !army || total >= 100_000 || last_full;
    StrengthText::from_str(&format_unit_strength(total, army, full))
}

fn contains_hit(m: &Memory, window: Window) -> Result<bool> {
    let manager = m.ptr(m.at(globals::MANAGER))?;
    if manager == 0 {
        return Ok(false);
    }
    let hit = m.ptr(manager + 0x130)?;
    let gui = window.0 + GuiWindow::GUI;
    Ok(hit != 0 && m.call(m.vslot(gui, 0x158)?, &[gui, hit])? as u8 != 0)
}

pub(in crate::drawing) fn reconcile_published(m: &Memory, idler: usize, p: &Publication) -> Result<Snapshot> {
    drain_retired(m);
    let _scope = MarkerPass::enter();
    let scene = p.scene.as_ref().ok_or("missing map icons")?;
    let icons = &scene.icons;
    let camera = Camera::read(m, idler)?;
    let lease = drawing::WORLD_EXECUTOR.acquire();
    use panels::builders::MapBuilder;
    let current = lease.as_ref().filter(|lease| std::ptr::eq(lease.publication(), p));
    if lease.as_ref().is_some_and(|l| l.publication().scene.is_some() && l.publication().flags.is_some()) && current.is_none() {
        return Err("map publication changed".into());
    }
    let builder = panels::builders::map_rows(m, idler, current.map(|lease| lease as &panels::PublicationLease<'_>))?;
    let open = matches!(builder, MapBuilder::Open(_));
    let builder = match builder {
        MapBuilder::Open(page) => page,
        MapBuilder::Closed => None,
    };
    let mut extra = builder.as_ref().map(|page| super::builder::icons(page, p, icons)).unwrap_or_default();
    let selected = interaction::gui_selected_units(p);
    let mode = drawing::minimap::effective_mode(m, idler, p.root(), scene.map_mode, &|| current.is_none_or(|l| !l.is_revoked()))?;
    let forts_enabled_now = forts_enabled(mode, builder.as_ref().map(|b| b.tab));
    if !icons.forts.is_empty() {
        let app = m.ptr(idler + InGameIdler::APPLICATION)?;
        let map = if app == 0 { 0 } else { m.ptr(app + 0x360)? };
        let hovered = if map == 0 { 0 } else { m.u32(map + 0x2c)? };
        let army = (!open).then(|| selected.first().and_then(|id| icons.armies.get(id))).flatten();
        extra.extend(icons.forts.iter().filter_map(|fort| fort_icon(fort, army, hovered == fort.province.get(), forts_enabled_now)));
    }
    struct ReconcileScope<'a> {
        m: &'a Memory,
        old: Table,
        next: Table,
        committed: bool,
    }
    impl Drop for ReconcileScope<'_> {
        fn drop(&mut self) {
            if self.committed {
                return;
            }
            {
                let mut store = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
                let scrubbed = std::mem::take(&mut store.scrubbed);
                store.reconciling = false;
                for (key, active) in self.old.windows.drain().chain(self.next.windows.drain()) {
                    if !scrubbed.contains(&active.window) {
                        queue_retire(&mut store.pending_retire, key, active);
                    }
                }
            }
            drain_retired(self.m);
        }
    }
    let generation = GENERATION.load(Ordering::Acquire);
    let incarnation = Some(p.root().incarnation);
    let old = {
        let mut store = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        store.reconciling = true;
        store.scrubbed.clear();
        std::mem::take(&mut store.table)
    };
    let mut scope = ReconcileScope { m, old, next: Table { generation, incarnation, sequence: Some(p.sequence()), ..Default::default() }, committed: false };
    if scope.old.generation != generation || scope.old.incarnation != incarnation {
        let mut expired = scope.old.windows.drain().collect::<Vec<_>>();
        expired.sort_unstable_by_key(|(key, _)| holder_order(*key));
        for (key, active) in expired {
            retire(m, key, active)?;
        }
        scope.old = Table { generation, incarnation, ..Default::default() };
    }
    scope.old.reset_markers(m, &icons.resets)?;
    scope.next.reset_serial = scope.old.reset_serial;
    let selected_province = interaction::selected_province();
    state().frames.begin(camera);
    let mut sizes = [None; 33];
    let mut pending = icons.items.iter().chain(&extra).collect::<Vec<_>>();
    pending.sort_by_key(|icon| holder_order(icon.key));
    let mut previous = scope.old.windows.keys().copied().collect::<Vec<_>>();
    previous.sort_unstable_by_key(|&key| holder_order(key));
    let mut previous = previous.into_iter().peekable();
    let old_sequence = scope.old.sequence;
    let next_sequence = scope.next.sequence;
    let preserve_unreleased_fort = |key: IconKey, mut active: ActiveIconWindow, next: &mut Table| -> Result<Option<ActiveIconWindow>> {
        if key.pool.0 != 19 || !live(m, active.window.0) {
            return Ok(Some(active));
        }
        let undiscovered =
            p.provinces().get(key.province).is_some_and(|prov| prov.visibility == crate::drawing::publication::ProvinceVisibility::TerraIncognita);
        let Some(point) = active.anchor else {
            return Ok(Some(active));
        };
        let Some(mut province) = icons.geometry.get(key.province.get() as usize).copied() else {
            return Ok(Some(active));
        };
        province.forced &= old_sequence != next_sequence;
        let (near, far) = depth(key.pool);
        let anchor = Anchor { point: point.0, near, far, province: Some(province), route: None };
        let in_frustum = camera.project(anchor, active.size).is_some();
        if !undiscovered && in_frustum {
            return Ok(Some(active));
        }
        let placement = Placement {
            anchor,
            size: active.size,
            screen_offset: [0, 0],
            #[cfg(feature = "dev")]
            pool: 19,
            depth_override: adjusted_depth(priority(key.pool, false), near, far),
            scale: scaling::Scale::Fixed,
        };
        if in_frustum && placement.project(&camera).is_some() {
            state().frames.building.insert(active.window, placement);
        } else {
            active.hovered = false;
            if m.u8(active.window.0 + GuiWindow::OPEN)? != 0 {
                m.call(m.vslot(active.window.0, GuiWindow::HIDE_ROOT)?, &[active.window.0])?;
            }
        }
        next.windows.insert(key, active);
        Ok(None)
    };
    for icon in pending {
        let key = icon.key;
        let pool = key.pool.0 as usize;
        if !accepts(icon, open, builder.as_ref().map(|b| b.tab)) {
            continue;
        }
        if generation != GENERATION.load(Ordering::Acquire) {
            return Err("map was reset".into());
        }
        while let Some(expired) = previous.next_if(|&old| holder_order(old) < holder_order(key)) {
            if let Some(active) = scope.old.windows.remove(&expired) {
                if let Some(active) = preserve_unreleased_fort(expired, active, &mut scope.next)? {
                    retire(m, expired, active)?;
                }
            }
        }
        let (near, far) = depth(key.pool);
        let Some(mut province) = icons.geometry.get(key.province.get() as usize).copied() else { continue };
        // Bit six allows one placement outside the usual province frustum.
        province.forced &= old_sequence != next_sequence;
        let anchor = Anchor { point: icon.anchor.0, near, far, province: Some(province), route: icon.route };
        let size = sizes[pool].unwrap_or(Size { width: 0, height: 0 });
        let Some(projected) = camera.project(anchor, size) else { continue };
        let keep_offscreen = matches!(pool, 0 | 1 | 19);
        if !keep_offscreen && sizes[pool].is_some() && !projected.position.intersects(size, camera.viewport) {
            continue;
        }
        let mut active = match scope.old.windows.remove(&key).filter(|a| live(m, a.window.0)) {
            Some(a) => a,
            None => match ActiveIconWindow::obtain(m, key) {
                Ok(a) => a,
                Err(e) => {
                    log_once!("drawing: could not obtain icon {pool}: {e}");
                    continue;
                }
            },
        };
        sizes[pool] = Some(active.size);
        let count = icon.units.iter().filter(|id| selected.contains(id)).count();
        let selection = Selection {
            count,
            leader: icon.selected_leader.filter(|l| selected.contains(&l.unit)),
            strength: if count > 0 { selected_unit_strength(icon, &selected, p.map_units()) } else { None },
        };
        let scale = match pool {
            12 => scaling::Scale::Trade { selected: selected_province == Some(key.province) },
            13 => scaling::Scale::Conversion,
            _ => scaling::Scale::Fixed,
        };
        let screen_offset = {
            use eu4_harmony_core_world::domain::builders::{Query, Tab};
            if pool == 9
                && matches!(icon.tab, Some(Tab::Land | Tab::Navy))
                && builder.as_ref().is_some_and(|b| {
                    matches!(b.query, Query::Recruit(_) | Query::SpecialLand { .. } | Query::SpecialNavy { .. } | Query::Flagship | Query::Train(_))
                })
            {
                active.cancel_offset
            } else {
                [0, 0]
            }
        };
        let placement = Placement {
            anchor,
            size: active.size,
            screen_offset,
            #[cfg(feature = "dev")]
            pool,
            depth_override: adjusted_depth(priority(key.pool, active.hovered), near, far),
            scale,
        };
        if placement.project(&camera).is_none() {
            if keep_offscreen {
                // A rectangle miss hides the holder but keeps its registration.
                // No controls are rebound until the next successful placement.
                active.hovered = false;
                active.bindings.clear();
                active.fields.clear();
                if m.u8(active.window.0 + GuiWindow::OPEN)? != 0 {
                    m.call(m.vslot(active.window.0, GuiWindow::HIDE_ROOT)?, &[active.window.0])?;
                }
                scope.next.windows.insert(key, active);
            } else {
                retire(m, key, active)?;
            }
            continue;
        }
        if let Err(e) = active.fill(m, idler, icon, generation, selection) {
            log_once!("drawing: could not fill map window {pool}: {e}");
            if generation == GENERATION.load(Ordering::Acquire) {
                retire(m, key, active)?;
            }
            continue;
        }
        active.anchor = Some(icon.anchor);
        active.hovered = matches!(pool, 0 | 1) && contains_hit(m, active.window)?;
        state().frames.building.insert(active.window, placement);
        scope.next.windows.insert(key, active);
    }
    for key in previous {
        if generation != GENERATION.load(Ordering::Acquire) {
            return Err("scene retired".into());
        }
        if let Some(active) = scope.old.windows.remove(&key) {
            if let Some(active) = preserve_unreleased_fort(key, active, &mut scope.next)? {
                retire(m, key, active)?;
            }
        }
    }
    if generation != GENERATION.load(Ordering::Acquire) {
        return Err("scene retired".into());
    }
    {
        let mut store = ACTIVE.lock().unwrap_or_else(|e| e.into_inner());
        if generation != GENERATION.load(Ordering::Acquire) {
            return Err("scene retired".into());
        }
        let scrubbed = std::mem::take(&mut store.scrubbed);
        scope.next.windows.retain(|_, a| !scrubbed.contains(&a.window));
        store.table = std::mem::take(&mut scope.next);
        store.reconciling = false;
        scope.committed = true;
    }
    let batch = state().frames.before_sort().ok_or("retired map icons")?;
    presentation::repeat(m, &batch, &camera)?;
    if !batch.active() {
        return Err("map icons retired during placement".into());
    }
    Ok(Snapshot(Some(state().frames.finish())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::ProvinceId;
    use eu4_harmony_core_native::test_image::{Image, Object};
    use eu4_harmony_core_world::domain::builders::Tab;

    #[test]
    fn only_unit_hover_and_fixed_fort_priority_override_camera_depth() {
        let sort_depth = |pool, hovered| {
            let pool = PoolId(pool);
            let (near, far) = depth(pool);
            adjusted_depth(priority(pool, hovered), near, far)
        };
        for pool in 0..=1 {
            assert_eq!(sort_depth(pool, false), None);
            assert_eq!(sort_depth(pool, true), Some(0.));
        }
        for pool in 2..=3 {
            assert_eq!(sort_depth(pool, true), None);
        }
        assert_eq!(sort_depth(5, false), Some(0.));
        assert_eq!(sort_depth(19, false), Some(0.995));
    }

    #[test]
    fn marker_resets_survive_skipped_publications_and_duplicate_provinces() {
        let a = ProvinceId::new(1).unwrap();
        let b = ProvinceId::new(2).unwrap();
        let mut resets = MarkerResets::default();
        resets.push(Some(a));
        resets.push(Some(b));
        assert_eq!(resets.since(a, 0), Some(1));
        assert_eq!(resets.since(b, 1), Some(2));
        resets.push(Some(a));
        assert_eq!(resets.since(a, 0), Some(1));
        assert_eq!(resets.since(a, 1), Some(3));
        assert_eq!(resets.since(b, 2), None);
        assert_eq!(resets.since(a, 3), None);
    }

    #[test]
    fn builder_visibility_precedes_demand_resolution() {
        let mut icon = MapIcon::new(9, ProvinceId::new(1).unwrap(), MapPoint([0.; 3]));
        icon.tab = Some(Tab::Land);
        assert!(!accepts(&icon, false, Some(Tab::Land)));
        assert!(!accepts(&icon, true, None));
        assert!(!accepts(&icon, true, Some(Tab::Navy)));
        assert!(accepts(&icon, true, Some(Tab::Land)));
        for i in 0..33 {
            icon.key.pool = PoolId(i);
            assert_eq!(accepts(&icon, false, None), matches!(i,0..=4|10..=15|19..=26|28..=31));
            assert_eq!(accepts(&icon, true, Some(Tab::Land)), !matches!(i, 4 | 18 | 20 | 24 | 25 | 32));
            assert_eq!(TEMPLATES[i as usize].is_empty(), matches!(i, 18 | 32));
        }
    }

    #[test]
    fn fort_mode_mask_and_builder_override_match_the_marker_update() {
        let enabled = (0..=84).filter(|&mode| forts_enabled(mode, None)).collect::<Vec<_>>();
        assert_eq!(enabled, [0, 1, 17, 20, 21, 25, 26, 63, 70]);
        for tab in Tab::ALL {
            assert_eq!(forts_enabled(48, Some(tab)), matches!(tab, Tab::Land | Tab::Navy | Tab::Buildings));
        }
    }

    #[test]
    fn holder_walk_precedes_depth_sort_and_orders_slots_across_pools() {
        let key = |province, pool, index| IconKey { province: ProvinceId::new(province).unwrap(), pool: PoolId(pool), index };
        let mut keys = [key(2, 19, 0), key(1, 0, 19), key(1, 10, 0), key(1, 1, 1), key(1, 19, 0), key(1, 5, 0)];
        keys.sort_by_key(|&k| holder_order(k));
        assert_eq!(keys, [key(1, 5, 0), key(1, 19, 0), key(1, 10, 0), key(1, 1, 1), key(1, 0, 19), key(2, 19, 0)]);
    }

    #[test]
    fn army_selection_and_hover_change_forts_in_the_same_publication() {
        let id = ProvinceId::new(1).unwrap();
        let fort = Fort {
            province: id,
            anchor: MapPoint([0.; 3]),
            visible: false,
            allied: false,
            with_army: true,
            base: 1,
            in_range: true,
            own_control: false,
            shared: true,
            origin: true,
        };
        let army = ArmyPosition { return_province: Some(id) };
        assert!(fort_icon(&fort, None, true, true).is_none());
        assert!(fort_icon(&Fort { visible: true, ..fort }, None, false, false).is_none());
        assert!(fort_icon(&Fort { allied: true, ..fort }, None, false, false).is_some());
        assert!(fort_icon(&fort, Some(&army), false, false).is_some());
        let previous = fort_icon(&Fort { with_army: false, ..fort }, Some(&army), false, true).unwrap();
        assert_eq!(previous.fields[0], Field::Sprite(c"fort_icon", Some(5)));
        assert_eq!(previous.fields[1], Field::Sprite(c"prev_no_zoc_icon", Some(0)));
        let hovered = fort_icon(&fort, Some(&army), true, true).unwrap();
        assert_eq!(hovered.fields[0], Field::Sprite(c"fort_icon", Some(8)));
        let other = ArmyPosition { return_province: None };
        assert!(fort_icon(&fort, Some(&other), false, false).is_none());
        let adjacent = fort_icon(&Fort { origin: false, ..fort }, Some(&other), true, true).unwrap();
        assert_eq!(adjacent.fields[0], Field::Sprite(c"fort_icon", Some(7)));
        assert_eq!(adjacent.fields[1], Field::Sprite(c"prev_no_zoc_icon", None));
    }

    extern "C" fn noop(_: usize) -> usize {
        0
    }
    #[test]
    fn hidden_siege_labels_preserve_both_template_and_reused_text() {
        use eu4_harmony_core_native::objects::gui::{functions, GuiElement};
        extern "C" fn find(window: usize, _: usize) -> usize {
            unsafe { *((window + 8) as *const usize) }
        }
        extern "C" fn show(label: usize) {
            unsafe { *((label + 8) as *mut u8) = 1 }
        }
        extern "C" fn hide(label: usize) {
            unsafe { *((label + 8) as *mut u8) = 0 }
        }
        extern "C" fn write(label: usize, _: usize, _: usize) {
            unsafe { *((label + 9) as *mut u8) += 1 }
        }
        let _lock = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::WINDOW + GuiWindow::FIND_TEXT, find as *const () as u64)
            .u64(classes::TEXT_BOX + GuiElement::SHOW, show as *const () as u64)
            .u64(classes::TEXT_BOX + GuiElement::HIDE, hide as *const () as u64)
            .function(functions::TEXT_SET.rva(), write as *const ());
        let label = Object::new(0x200).u64(0, m.at(classes::TEXT_BOX) as u64).u8(8, 1);
        let root = Object::new(0x200).u64(0, m.at(classes::WINDOW) as u64).u64(8, label.at() as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        let mut active = ActiveIconWindow {
            window: Window(root.at()),
            hovered: false,
            selected: Selection::default(),
            size: Size { width: 30, height: 15 },
            cancel_offset: [0, 0],
            anchor: None,
            bindings: HashMap::new(),
            tooltips: HashMap::new(),
            fields: vec![],
        };
        let mut icon = MapIcon::new(0, ProvinceId::new(1).unwrap(), MapPoint([0.; 3]));
        for (chance, writes) in [(None, 0), (Some(-28), 1), (None, 1), (Some(100), 2)] {
            icon.fields = vec![Field::SiegeProgress(chance)];
            active.fill(m, 0, &icon, GENERATION.load(Ordering::Acquire), Selection::default()).unwrap();
            assert_eq!(m.u8(label.at() + 8).unwrap(), u8::from(chance.is_some()));
            assert_eq!(m.u8(label.at() + 9).unwrap(), writes);
        }
    }
    extern "C" fn record(gui: usize, id: usize) -> usize {
        unsafe {
            *((gui + 8) as *mut usize) = id;
        }
        0
    }
    #[test]
    fn dead_entries_are_skipped_and_the_live_window_returns_to_its_own_pool() {
        static CLEARS: AtomicU64 = AtomicU64::new(0);
        extern "C" fn purge() {
            CLEARS.fetch_add(1, Ordering::Relaxed);
        }
        let _lock = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let key = IconKey { pool: PoolId(19), province: ProvinceId::new(183).unwrap(), index: 0 };
        let header = POOLS + 19 * 24;
        let live = Object::new(0x200).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        let dead = Object::new(0x200).u8(GuiWindow::DEAD, 1);
        let list = Object::new(16).u64(0, live.at() as u64).u64(8, dead.at() as u64);
        image
            .function(CLEAR_POOLS.rva(), purge as *const ())
            .u64(header, list.at() as u64)
            .u64(header + 8, (list.at() + 16) as u64)
            .u64(header + 16, (list.at() + 16) as u64)
            .u64(classes::WINDOW_GUI + 0x1c8, record as *const () as u64);
        for slot in [0x118, 0x88, 0x168] {
            image.u64(classes::WINDOW_GUI + slot, noop as *const () as u64);
        }
        for slot in [0x2c0, 0x48] {
            image.u64(classes::WINDOW + slot, noop as *const () as u64);
        }
        for rva in [0x154e2f0, 0x154d950] {
            image.function(rva, noop as *const ());
        }
        let window = acquire(m, key).unwrap();
        assert_eq!(window.0, live.at());
        assert_eq!(m.ptr(live.at() + GuiWindow::GUI + 8).unwrap(), 183);
        assert_eq!(m.ptr(pool(m, key.pool).unwrap() + 8).unwrap(), list.at());
        let active = ActiveIconWindow {
            window,
            hovered: false,
            selected: Selection::default(),
            size: Size { width: 30, height: 15 },
            cancel_offset: [0, 0],
            anchor: None,
            bindings: HashMap::new(),
            tooltips: HashMap::new(),
            fields: vec![],
        };
        let mut table = Table { generation: GENERATION.load(Ordering::Acquire), ..Default::default() };
        table.windows.insert(key, active);
        let mut resets = MarkerResets::default();
        resets.push(Some(ProvinceId::new(1).unwrap()));
        table.reset_markers(m, &resets).unwrap();
        assert!(table.windows.contains_key(&key));
        assert_eq!(CLEARS.load(Ordering::Relaxed), 1);
        resets.push(Some(key.province));
        table.reset_markers(m, &resets).unwrap();
        table.reset_markers(m, &resets).unwrap();
        assert!(table.windows.is_empty());
        assert_eq!(CLEARS.load(Ordering::Relaxed), 2);
        assert_eq!(m.ptr(pool(m, key.pool).unwrap() + 8).unwrap(), list.at() + 8);
        assert_eq!(acquire(m, key).unwrap(), window);
    }

    #[test]
    fn selected_units_override_stack_strength_from_their_own_priority_bucket() {
        use crate::drawing::publication::{MapUnitId, MapUnitKind, PublishedMapUnit, UnitSortKey};
        use eu4_harmony_core_world::Tag;

        let lisbon = ProvinceId::new(227).unwrap();
        let fleet_a = MapUnitId { kind: MapUnitKind::Navy, id: 1 };
        let fleet_b = MapUnitId { kind: MapUnitKind::Navy, id: 2 };
        let embarked_army = MapUnitId { kind: MapUnitKind::Army, id: 3 };
        let owner = Tag(0x0100_0010_0052_4f50);
        let mk_unit = |id, stack_slot, regiment_count, strength_milli, embarked: bool| PublishedMapUnit {
            id,
            owner,
            province: lisbon,
            next_path_province: None,
            in_combat: false,
            displayable_battle: None,
            displayable_siege: None,
            stack_slot,
            world_pos: [0; 3],
            sort_key: UnitSortKey { regiment_count, strength_milli },
            selectable: !embarked,
            embarked,
            retreating: false,
            locked: false,
            transport_capacity: 0,
            aboard: Box::default(),
            aboard_complete: true,
        };
        let mut navy_icon = MapIcon::new(1, lisbon, MapPoint([0.; 3]));
        navy_icon.key.index = 19;
        navy_icon.units = vec![fleet_a, fleet_b];
        navy_icon.text(c"unit_strength", "24");
        let port_units = [mk_unit(fleet_a, 19, 16, 16_000, false), mk_unit(fleet_b, 19, 8, 8_000, false), mk_unit(embarked_army, 19, 5, 5_000, true)];
        assert_eq!(selected_unit_strength(&navy_icon, &[], &port_units), None);
        assert_eq!(selected_unit_strength(&navy_icon, &[fleet_a, fleet_b], &port_units).unwrap().as_bytes(), b"24");
        assert_eq!(selected_unit_strength(&navy_icon, &[fleet_b], &port_units).unwrap().as_bytes(), b"8");
        assert_eq!(selected_unit_strength(&navy_icon, &[fleet_a], &port_units).unwrap().as_bytes(), b"16");

        let army_a = MapUnitId { kind: MapUnitKind::Army, id: 10 };
        let army_b = MapUnitId { kind: MapUnitKind::Army, id: 11 };
        let mut army_icon = MapIcon::new(0, lisbon, MapPoint([0.; 3]));
        army_icon.key.index = 0;
        army_icon.units = vec![army_a, army_b, embarked_army];
        let land_units = [mk_unit(army_a, 0, 10, 10_000, false), mk_unit(army_b, 0, 4, 3_500, false), mk_unit(embarked_army, 0, 5, 5_000, true)];
        assert_eq!(selected_unit_strength(&army_icon, &[army_a], &land_units).unwrap().as_bytes(), b"10k");
        assert_eq!(selected_unit_strength(&army_icon, &[army_b], &land_units).unwrap().as_bytes(), b"3.5k");
        assert_eq!(selected_unit_strength(&army_icon, &[army_a, army_b], &land_units).unwrap().as_bytes(), b"13.5k");
    }

    #[test]
    fn off_main_clear_and_forget_queue_and_scrub_windows_until_main_drain() {
        let _lock = panels::test_publication_lock();
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let key_a = IconKey { pool: PoolId(19), province: ProvinceId::new(101).unwrap(), index: 0 };
        let key_b = IconKey { pool: PoolId(19), province: ProvinceId::new(102).unwrap(), index: 0 };
        let key_c = IconKey { pool: PoolId(19), province: ProvinceId::new(103).unwrap(), index: 0 };
        let header = POOLS + 19 * 24;
        let win_a = Object::new(0x200).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        let win_b = Object::new(0x200).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        let win_c = Object::new(0x200).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        let list = Object::new(24);
        image.u64(globals::MANAGER, 1).u64(header, list.at() as u64).u64(header + 8, list.at() as u64).u64(header + 16, (list.at() + 24) as u64);
        for slot in [0x2c0, 0x48] {
            image.u64(classes::WINDOW + slot, noop as *const () as u64);
        }

        let mk_active = |w: usize| ActiveIconWindow {
            window: Window(w),
            hovered: false,
            selected: Selection::default(),
            size: Size { width: 30, height: 15 },
            cancel_offset: [0, 0],
            anchor: None,
            bindings: HashMap::new(),
            tooltips: HashMap::new(),
            fields: vec![],
        };
        {
            let mut store = ACTIVE.lock().unwrap();
            *store = Store::default();
            store.table.generation = GENERATION.load(Ordering::Acquire);
            store.table.windows.insert(key_a, mk_active(win_a.at()));
            store.table.windows.insert(key_b, mk_active(win_b.at()));
            store.table.windows.insert(key_c, mk_active(win_c.at()));
        }

        // Off-main native destruction scrubs active windows immediately, off-main
        // clear() queues surviving windows without touching native pools off-main,
        // and subsequent off-main forget() scrubs pending-retire entries too.
        std::thread::spawn({
            let a = Window(win_a.at());
            let b = Window(win_b.at());
            let c = Window(win_c.at());
            move || {
                assert!(!drawing::on_main_or_test_gui());
                forget(c);
                assert!(!ACTIVE.lock().unwrap().table.windows.contains_key(&key_c));
                clear();
                {
                    let store = ACTIVE.lock().unwrap();
                    assert!(store.table.windows.is_empty());
                    assert_eq!(store.pending_retire.len(), 2);
                }
                forget(a);
                {
                    let store = ACTIVE.lock().unwrap();
                    assert_eq!(store.pending_retire, vec![(key_b, b)]);
                }
            }
        })
        .join()
        .unwrap();

        // Pool pointer is still untouched until main-thread drain_retired(m) runs.
        assert_eq!(m.ptr(pool(m, PoolId(19)).unwrap() + 8).unwrap(), list.at());
        drain_retired(m);
        assert!(ACTIVE.lock().unwrap().pending_retire.is_empty());
        assert_eq!(m.ptr(pool(m, PoolId(19)).unwrap() + 8).unwrap(), list.at() + 8);
        assert_eq!(m.ptr(list.at()).unwrap(), win_b.at());
    }
}
