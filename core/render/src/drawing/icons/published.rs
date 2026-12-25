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
    publication::Publication,
};
use eu4_harmony_core_native::{
    game_string,
    objects::gui::{classes, globals},
    points::GameFunction,
};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

const POOLS: usize = 0x2358400;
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
        Point::keep(0x132c2c5, "83 fb 3f 77 10 48 ba 03 00 32 06 00 00 00 80 48 0f a3 da 72 09 83 fb 46 74 04 32 d2 eb 02 b2 01 48 8b c1 49 b8 ff ff ff ff ff bf ff ff 49 23 c0 49 b8 00 00 00 00 00 40 00 00 49 0b c8 84 d2 48 0f 44 c8 48 89 0e", "Map modes setting fort marker bit 46"),
        Point::keep(0x133460c, "41 c6 85 9c 01 00 00 01", "Suppress the inactive siege label"),
        Point::keep(0x1334313, "41 c6 85 9c 01 00 00 00", "Allow the active siege label"),
        Point::keep(0x1333b97, "ff 90 60 03 00 00 48 8b f8 48 8b 08 48 8b 99 a0 00 00 00", "Unit morale sprite and frame setter"),
        Point::keep(0x1334346, "ff 90 60 03 00 00 48 8b 08 4c 8b 81 a0 00 00 00", "Siege progress sprite and frame setter"),
        Point::keep(0x1229ae0, "48 8b 90 30 01 00 00 48 85 d2", "Current GUI hit for unit map priority"),
        Point::keep(0x1229af5, "48 8b 41 30 48 83 c1 30 ff 90 58 01 00 00", "Test whether a unit map window contains the hit"),
        Point::keep(0x132e1a4,"48 8d 1d 55 a2 02 01 48 8d 2d 66 a5 02 01","map icon window pool range").uses(&[POOLS]),
        Point::keep(0x132e4c8,"48 8b 0d 21 b0 01 01 48 8b d3 48 8b 01 ff 50 48 48 8b f8 48 8b 4f 30 48 8b 94 24 d0 00 00 00 4c 8b 81 18 01 00 00 48 8d 4f 30 41 ff d0 48 8b 57 30 48 8d 4f 30 4c 8b 82 c8 01 00 00 41 8b d6 41 ff d0 48 8b 47 30 48 8d 4f 30 ff 90 88 00 00 00 48 8b 47 30 48 8d 4f 30 33 d2 ff 90 68 01 00 00 48 8b cf e8 c0 fd 21 00","initialize a pooled map window"),
        Point::keep(0x132e13e,"ff 90 c0 02 00 00 48 8b 03 48 8b cb ff 50 48 48 8b 54 2e 08 48 3b 54 2e 10 74 0a 48 89 1a 48 83 47 08 08 eb 15 4c 8d 44 24 40 48 8b cf e8 b0 e0 d9 fe eb 06 ff 90 30 01 00 00","return a window or destroy it"),
        Point::keep(0x154e2f0,"48 89 5c 24 08 57 48 83 ec 20 48 8b 81 50 06 00 00","prepare map controls"),
        Point::keep(0x154d950,"48 89 5c 24 10 57 48 83 ec 20 48 8b 81 20 05 00 00","enable map controls"),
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
    Ok(Window(w))
}

fn retire(m: &Memory, key: IconKey, active: ActiveIconWindow) -> Result<()> {
    let Window(w) = active.window;
    drop(active);
    super::retire_map_icon(w);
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

struct Binding {
    action: Action,
    _receiver: PublishedReceiver,
}
struct ActiveIconWindow {
    window: Window,
    hovered: bool,
    selected: usize,
    size: Size,
    bindings: HashMap<DisplayedObjectId, Binding>,
    fields: Vec<Field>,
}
#[derive(Default)]
struct Table {
    generation: u64,
    windows: HashMap<IconKey, ActiveIconWindow>,
}
// Only the GUI thread touches native windows. A reset on another thread
// can drop the values and revoke all action lifetimes without calling the game.
static ACTIVE: LazyLock<Mutex<Table>> = LazyLock::new(Mutex::default);
static GENERATION: AtomicU64 = AtomicU64::new(0);
pub(super) fn forget(window: Window) {
    if drawing::on_main() {
        ACTIVE.lock().unwrap().windows.retain(|_, a| a.window != window);
    }
}
pub(super) fn clear() {
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel);
    let old = std::mem::take(&mut *ACTIVE.lock().unwrap());
    if !drawing::on_main() || old.generation != generation || old.windows.is_empty() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if m.ptr(m.at(globals::MANAGER)).unwrap_or(0) == 0 {
        return;
    }
    let _pass = MarkerPass::enter();
    let mut windows = old.windows.into_iter().collect::<Vec<_>>();
    windows.sort_unstable_by_key(|(key, _)| holder_order(*key));
    for (key, a) in windows {
        if let Err(e) = retire(&m, key, a) {
            log_once!("drawing: could not return icon window: {e}");
        }
    }
}

impl ActiveIconWindow {
    fn obtain(m: &Memory, key: IconKey) -> Result<Self> {
        let window = acquire(m, key)?;
        let mut size = 0u64;
        let output = m.call(m.vslot(window.0, 0x158)?, &[window.0, &raw mut size as usize])?;
        let size = Size { width: m.i32(output)?, height: m.i32(output + 4)? };
        Ok(Self { window, hovered: false, selected: 0, size, bindings: HashMap::new(), fields: Vec::new() })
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
            Action::Province(id) => PublishedReceiver::local(host, button, LocalAction::Province(*id)),
            Action::Node(id) => PublishedReceiver::local(host, button, LocalAction::TradeNode(*id)),
        }
        .ok_or("icon action capacity")?;
        self.bindings.insert(button, Binding { action: action.clone(), _receiver: receiver });
        Ok(())
    }
    fn fill(&mut self, m: &Memory, idler: usize, icon: &MapIcon, generation: u64, selected: usize) -> Result<()> {
        if self.selected == selected && self.fields == icon.fields && self.bindings.keys().all(|button| drawing::actions::published(*button).is_some()) {
            return Ok(());
        }
        let root = self.window.0;
        let valid = || GENERATION.load(Ordering::Acquire) == generation && live(m, root);
        let pass = WidgetPass::new(m, &valid);
        let mut keep = Vec::new();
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
                        pass.text(label, text)?;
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
                    let Sprite { name, frame } = field.sprite_frame(selected).unwrap();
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
                    if let Some(i) = pass.icon(w, name)? {
                        visible(i.0)?;
                        if let Some(f) = frame.filter(|f| *f > 0) {
                            pass.frame(FrameTarget::Icon(i), f)?;
                        }
                    } else if let Some(b) = pass.button(w, name)? {
                        visible(b.0)?;
                        if let Some(f) = frame.filter(|f| *f > 0) {
                            pass.button_frame(b, f)?;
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
                Field::Image(name, key) => {
                    if let Some(i) = pass.icon(w, name)? {
                        if *name != c"seige_icon" || !self.fields.contains(field) {
                            panels::development::icons::sprite(&pass, i.0, key)?;
                        }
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
    if !(fort.allied || previous || enabled && (fort.visible || selected.is_some() && fort.with_army)) {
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

// The province pass visits fort holders before unit slots. Releasing a
// holder during this walk makes it available to the next province through
// the native LIFO pool. Depth sorting happens only after all placements.
fn holder_order(key: IconKey) -> (u32, u8, usize, u8) {
    let pool = key.pool.0;
    let phase = match pool {
        11 => return (0, 0, key.index, pool),
        0..=3 => 2,
        19 => 0,
        _ => 1,
    };
    (key.province.get(), phase, key.index, pool)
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
    let builder = panels::builders::map_rows(m, idler, current)?;
    let open = matches!(builder, MapBuilder::Open(_));
    let builder = match builder {
        MapBuilder::Open(page) => page,
        MapBuilder::Closed => None,
    };
    let mut extra = builder.as_ref().map(|page| super::builder::icons(page, p, icons)).unwrap_or_default();
    let selected = interaction::gui_selected_units(p);
    if !icons.forts.is_empty() {
        let app = m.ptr(idler + InGameIdler::APPLICATION)?;
        let map = if app == 0 { 0 } else { m.ptr(app + 0x360)? };
        let hovered = if map == 0 { 0 } else { m.u32(map + 0x2c)? };
        let army = selected.first().and_then(|id| icons.armies.get(id));
        let enabled = forts_enabled(scene.map_mode, builder.as_ref().map(|b| b.tab));
        extra.extend(icons.forts.iter().filter_map(|fort| fort_icon(fort, army, hovered == fort.province.get(), enabled)));
    }
    let generation = GENERATION.load(Ordering::Acquire);
    let mut old = std::mem::take(&mut *ACTIVE.lock().unwrap());
    if old.generation != generation {
        old.windows.clear();
    }
    let mut next = Table { generation, ..Default::default() };
    let selected_province = interaction::selected_province();
    state().frames.begin(camera);
    let mut sizes = [None; 33];
    let mut pending = icons.items.iter().chain(&extra).collect::<Vec<_>>();
    pending.sort_by_key(|icon| holder_order(icon.key));
    let mut previous = old.windows.keys().copied().collect::<Vec<_>>();
    previous.sort_unstable_by_key(|&key| holder_order(key));
    let mut previous = previous.into_iter().peekable();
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
            if let Some(active) = old.windows.remove(&expired) {
                retire(m, expired, active)?;
            }
        }
        let (near, far) = depth(key.pool);
        let Some(&province) = icons.geometry.get(key.province.get() as usize) else { continue };
        let anchor = Anchor { point: icon.anchor.0, near, far, province: Some(province), route: icon.route };
        let size = sizes[pool].unwrap_or(Size { width: 0, height: 0 });
        let Some(projected) = camera.project(anchor, size) else { continue };
        let keep_offscreen = matches!(pool, 0 | 1 | 19);
        if !keep_offscreen && sizes[pool].is_some() && !projected.position.intersects(size, camera.viewport) {
            continue;
        }
        let mut active = match old.windows.remove(&key).filter(|a| live(m, a.window.0)) {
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
        let selected_count = icon.units.iter().filter(|id| selected.contains(id)).count();
        let priority = if active.hovered || matches!(pool, 2 | 3) && selected_count != 0 { 1000 } else { 0 };
        let scale = match pool {
            12 => scaling::Scale::Trade { selected: selected_province == Some(key.province) },
            13 => scaling::Scale::Conversion,
            _ => scaling::Scale::Fixed,
        };
        let placement = Placement {
            anchor,
            size: active.size,
            #[cfg(feature = "dev")]
            pool,
            depth_override: adjusted_depth(priority, near, far),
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
                next.windows.insert(key, active);
            } else {
                retire(m, key, active)?;
            }
            continue;
        }
        if let Err(e) = active.fill(m, idler, icon, generation, selected_count) {
            log_once!("drawing: could not fill map window {pool}: {e}");
            if generation == GENERATION.load(Ordering::Acquire) {
                retire(m, key, active)?;
            }
            continue;
        }
        active.hovered = matches!(pool, 0 | 1) && contains_hit(m, active.window)?;
        state().frames.building.insert(active.window, placement);
        next.windows.insert(key, active);
    }
    for key in previous {
        if generation != GENERATION.load(Ordering::Acquire) {
            return Err("scene retired".into());
        }
        if let Some(active) = old.windows.remove(&key) {
            retire(m, key, active)?;
        }
    }
    if generation != GENERATION.load(Ordering::Acquire) {
        return Err("scene retired".into());
    }
    {
        let mut table = ACTIVE.lock().unwrap();
        if generation != GENERATION.load(Ordering::Acquire) {
            return Err("scene retired".into());
        }
        *table = next;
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
        let mut keys = [key(2, 19, 0), key(1, 0, 19), key(1, 1, 1), key(1, 19, 0)];
        keys.sort_by_key(|&k| holder_order(k));
        assert_eq!(keys, [key(1, 19, 0), key(1, 1, 1), key(1, 0, 19), key(2, 19, 0)]);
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
        let previous = fort_icon(&fort, Some(&army), false, false).unwrap();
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
            selected: 0,
            size: Size { width: 30, height: 15 },
            bindings: HashMap::new(),
            fields: vec![],
        };
        let mut icon = MapIcon::new(0, ProvinceId::new(1).unwrap(), MapPoint([0.; 3]));
        for (chance, writes) in [(None, 0), (Some(-28), 1), (None, 1), (Some(100), 2)] {
            icon.fields = vec![Field::SiegeProgress(chance)];
            active.fill(m, 0, &icon, GENERATION.load(Ordering::Acquire), 0).unwrap();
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
        let active = ActiveIconWindow { window, hovered: false, selected: 0, size: Size { width: 30, height: 15 }, bindings: HashMap::new(), fields: vec![] };
        retire(m, key, active).unwrap();
        assert_eq!(m.ptr(pool(m, key.pool).unwrap() + 8).unwrap(), list.at() + 8);
        assert_eq!(acquire(m, key).unwrap(), window);
    }
}
