//! The page owns the smooth list and its single row. Only replace grid
//! entries. A base grid entry has no mission scope or native click handler.
use super::*;
use eu4_harmony_core_native::objects::{gui::grid, GuiElement};
use eu4_harmony_core_native::{game_heap, game_string, points::GameFunction};
use eu4_harmony_core_world::domain::internal::{Cell, Tree};
pub(super) const GRID: usize = 0x190;
const LIST: usize = 0x198;
const ROW: usize = 0x1a0;
const DIMENSIONS: usize = 0x160;
const LOCATION: usize = 0x168;
const FRONT: usize = 0x60;
const RELEASE: usize = 0x78;
const HEIGHT: GameFunction<2> = GameFunction::at(0x158fb80);
const PITCH: GameFunction<3> = GameFunction::at(0x158fd70);

pub(super) fn points() -> Vec<Point> {
    vec![
    Point::keep(0x1060247,"48 8b 87 60 01 00 00 48 8b d8 48 c1 eb 20 0f af d8","Live teaching grid dimensions").uses(&[DIMENSIONS]),
    Point::keep(0x105e4c1,"ff 90 68 01 00 00 49 8b 8e d0 02 00 00 48 8b 01 48 8b 55 40 ff 50 30","Anchor the teaching picker to the add button").uses(&[LOCATION,GuiWindow::SET_POSITION]),
    Point::keep(0x105e634,"ff 50 60","Raise the teaching picker").uses(&[FRONT]),
    Point::keep(0x105e36f,"ff 50 78","Release the teaching picker").uses(&[RELEASE]),
    Point::keep(HEIGHT,"f6 41 04 02 4c 8b c1 0f bf 41 02","Grid height"),
    Point::keep(PITCH,"48 89 5c 24 08 0f bf 41 02 45 0f b7 d8","Grid slot height"),
    Point::keep(0xfc3d32,"49 8b 8f 98 01 00 00 48 8b 01 ff 50 48 49 8b 8f 90 01 00 00","Detach the smooth list row before rebuilding the grid").uses(&[GRID,LIST]),
    Point::keep(0xfc4432,"4c 8b 77 60 49 8b 06 48 8b b0 60 01 00 00 49 8b 8f 90 01 00 00 4c 8d 91 f8 00 00 00 48 8b 81 30 01 00 00 48 8b 90 7c 01 00 00 48 89 95 b8 00 00 00 48 81 c1 c8 00 00 00 48 c1 ea 20 e8 0d b7 5c 00 44 0f b7 c0 0f b7 95 bc 00 00 00 49 8b ca e8 ea b8 5c 00","Resolve the mission grid layout from its live definition"),
    Point::keep(0xfc4489,"41 0f af dd 48 8d 4f 38 48 8b 01 48 8d 95 c0 00 00 00 ff 50 28 8b 10 89 95 b0 00 00 00 89 9d b4 00 00 00 45 33 c0 48 8d 95 b0 00 00 00 49 8b ce ff d6","Resize the mission grid row"),
    Point::keep(0xfc44bb,"49 8b 8f 98 01 00 00 48 8b 01 41 b0 01 49 8b 97 a0 01 00 00 ff 50 20","Attach the mission grid row").uses(&[ROW,LIST]),
]
}

#[derive(Default)]
pub(super) struct Grid {
    grid: usize,
    target: Tag,
    signature: MissionSignature,
    keys: BTreeMap<Cell, GameText>,
    roots: BTreeMap<Cell, usize>,
}
type Paths = BTreeMap<Cell, Vec<&'static CStr>>;
struct Arrow {
    slot: Cell,
    name: &'static CStr,
}
fn incoming(from: Cell, to: Cell) -> Option<Arrow> {
    (to.row > from.row).then(|| Arrow {
        slot: Cell { column: to.column, row: to.row - 1 },
        name: match to.column.cmp(&from.column) {
            std::cmp::Ordering::Equal => c"arrow_half_bottom_center",
            std::cmp::Ordering::Greater => c"arrow_half_bottom_left",
            std::cmp::Ordering::Less => c"arrow_half_bottom_right",
        },
    })
}
fn connect(paths: &mut Paths, from: Cell, to: Cell) {
    let Some(arrow) = incoming(from, to) else { return };
    let delta = to.column - from.column;
    let line = paths.entry(from).or_default();
    if delta != 0 {
        line.push(if delta > 0 { c"right_branch_out" } else { c"left_branch_out" });
        for column in from.column.min(to.column) + 1..from.column.max(to.column) {
            paths.entry(Cell { column, row: from.row }).or_default().push(c"skip_slot");
        }
        paths.entry(Cell { column: to.column, row: from.row }).or_default().push(if delta > 0 { c"left_branch_in" } else { c"right_branch_in" });
    } else {
        line.push(c"arrow_half_top");
    }
    for row in from.row + 1..to.row {
        paths.entry(Cell { column: to.column, row }).or_default().push(c"skip_tier");
    }
    paths.entry(arrow.slot).or_default().push(arrow.name);
}

#[repr(C)]
#[derive(Default)]
struct Size {
    width: i32,
    height: i32,
}
fn resize(w: &WidgetPass, grid: usize, row: usize, count: i32) -> Result<()> {
    let m = w.m;
    let parent = m.ptr(grid + 0x130)?;
    let height = m.u16(parent + 0x17c + 4)? as usize;
    let available = HEIGHT.call(m, [grid + 0xc8, height])? as u16;
    let pitch = PITCH.call(m, [grid + 0xf8, height, available as usize])? as i16;
    let mut size = Size::default();
    let addr = std::ptr::from_mut(&mut size) as usize;
    w.call(row + 0x38, 0x28, &[row + 0x38, addr])?;
    size.height = i32::from(pitch) * count;
    let root = m.ptr(row + 0x60)?;
    w.set(root, 0x160, &[root, std::ptr::from_ref(&size) as usize, 0])
}

fn create(w: &WidgetPass, manager: GuiManager, grid: usize, slot: Cell, last: bool, template: &[u8]) -> Result<usize> {
    let m = w.m;
    game_string::with_string(m, template, |name| {
        w.check()?;
        let entry = game_heap::new(m, grid::SIZE)?;
        if entry == 0 {
            return Err("cannot allocate mission entry".into());
        }
        if let Err(e) = grid::CREATE.call(m, [entry, manager.addr(), name]) {
            game_heap::delete(m, entry, grid::SIZE)?;
            return Err(e);
        }
        let root = m.ptr(entry + grid::ROOT)?;
        if root == 0
            || !matches!(w.check().and_then(|_|grid::ADD_AT.call(m,[grid,entry,std::ptr::from_ref(&slot) as usize,last as usize])),Ok(value) if value as u8!=0)
        {
            m.call(m.vslot(entry, 0)?, &[entry, 1])?;
            return Err("cannot insert mission entry".into());
        }
        w.check()?;
        Ok(root)
    })
}

pub(super) fn release_picker(m: &Memory, popup: usize) {
    if popup != 0 && m.ptr(popup) == Ok(m.at(classes::WINDOW)) && m.u8(popup + GuiWindow::DEAD) == Ok(0) {
        let gui = popup + GuiWindow::GUI;
        let _ = WidgetPass::new(m, &panels::on_gui_thread).set(gui, RELEASE, &[gui]);
    }
}

impl Pass<'_> {
    pub(super) fn gurus(&mut self, root: usize, gurus: &[Entry], teachings: &[Entry]) -> Result<()> {
        let window = self.window(root, b"sikh_guru_window", !gurus.is_empty())?;
        let popup = self.state.teaching_picker;
        let selected = self.state.selection.popup == Some(Local::Rite(Rite::Teaching));
        if popup != 0 && (!selected || window == 0) {
            self.widgets.window(popup, false)?
        }
        if window == 0 {
            return Ok(());
        }
        for (key, guru) in [b"current_guru".as_slice(), b"next_guru"].into_iter().zip(gurus) {
            let host = self.widgets.subwindow(window, key)?;
            self.label(host, c"name", &guru.choice.title)?;
            self.label(host, c"effect", &guru.choice.detail)?;
        }
        let w = &self.widgets;
        let m = w.m;
        let parent = w.subwindow(window, b"teachings")?;
        let grid = w.grid(parent, b"gridbox")?;
        if grid == 0 {
            return Ok(());
        }
        let columns = m.i32(grid + DIMENSIONS)?;
        let rows = m.i32(grid + DIMENSIONS + 4)?;
        let Some(count) = columns.checked_mul(rows).filter(|n| columns > 0 && (1..=256).contains(n)) else { return Err("invalid teaching grid size".into()) };
        let manager = GuiManager::current(m)?.ok_or("missing GUI manager")?;
        let group = self.state.groups.entry(grid).or_default();
        if group.roots.len() != count as usize || group.ids != [columns as u64] {
            w.check()?;
            grid::CLEAR.call(m, [grid])?;
            group.roots.clear();
            for i in 0..count {
                let cell = Cell { column: i % columns, row: i / columns };
                group.roots.push(create(w, manager, grid, cell, i + 1 == count, b"guru_teaching_entry")?);
            }
            group.ids = vec![columns as u64];
        }
        let cells = group.roots.clone();
        let taken = teachings.partition_point(|e| e.frame == 2);
        let mut anchor = None;
        for (i, cell) in cells.into_iter().enumerate() {
            let add = i == taken && taken < teachings.len();
            for (key, visible) in [(c"frame_button", !add), (c"add_button", add), (c"button", i < taken)] {
                if let Some(b) = self.widgets.button(cell, key)? {
                    self.widgets.scripted(b.0, visible)?;
                    if i < taken {
                        self.tips.tip(b.0, &teachings[i].choice)
                    }
                }
            }
            if add {
                self.local(cell, c"add_button", Local::Rite(Rite::Teaching))?;
                anchor = Some(cell);
            }
        }
        if !selected {
            return Ok(());
        }
        let Some(anchor) = anchor else { return self.widgets.window(popup, false) };
        let w = &self.widgets;
        let popup = if popup == 0 {
            let at = manager.addr();
            let picker = game_string::with_string(m, b"guru_new_teachings_list", |name| w.call(at, GuiManager::CREATE_WINDOW, &[at, name]))?;
            if picker == 0 {
                return Ok(());
            }
            self.state.teaching_picker = picker;
            picker
        } else {
            popup
        };
        if m.u8(popup + GuiWindow::OPEN)? == 0 {
            let mut pos = 0u64;
            w.call(anchor, LOCATION, &[anchor, std::ptr::from_mut(&mut pos) as usize])?;
            w.set(popup, GuiWindow::SET_POSITION, &[popup, pos as usize])?;
            w.window(popup, true)?;
            w.set(popup, FRONT, &[popup])?;
        }
        self.local(popup, c"close_button", Local::Back)?;
        self.list(popup, b"list", b"potential_guru_teaching_entry", &teachings[taken..], |pass, row, item| {
            pass.label(row, c"name", &item.choice.title)?;
            pass.label(row, c"effect", &item.choice.detail)?;
            pass.command(row, c"button", &item.choice)
        })
    }
    pub(super) fn clear_missions(&mut self, page: usize) -> Result<()> {
        let w = &self.widgets;
        let grid = w.m.ptr(page + GRID)?;
        if grid != 0 && self.state.grid.grid == grid {
            grid::CLEAR.call(w.m, [grid])?;
            self.state.grid = Grid::default();
        }
        Ok(())
    }

    pub(super) fn missions(&mut self, root: usize, page: usize, tree: &Tree) -> Result<()> {
        let countries = tree.countries.iter().map(|entry| entry.tag.0).collect();
        let roots = self.group(root, c"countrymissionsview_country_list", countries, |_| b"countrymissionsview_nation_entry")?;
        for (entry, window) in tree.countries.iter().zip(roots) {
            let tag = entry.tag;
            if let Some(b) = self.widgets.button(window, c"country_mission_button")? {
                if !self.widgets.country_shield(self.idler, b, tag, true)? {
                    return Err("country shield flags unavailable".into());
                }
                self.widgets.set(b.0, GuiElement::INDEX, &[b.0, 0])?;
                self.bind(b, Action::Local(Local::Country(tag)));
                self.tips.tip(b.0, &entry.tip);
            }
            if let Some(icon) = self.widgets.icon(window, c"country_higlight")? {
                self.widgets.scripted(icon.0, tag == tree.target)?;
                self.tips.tip(icon.0, &entry.tip);
            }
        }
        let w = &self.widgets;
        let grid = w.m.ptr(page + GRID)?;
        let list = w.m.ptr(page + LIST)?;
        let row = w.m.ptr(page + ROW)?;
        if grid == 0 || list == 0 || row == 0 {
            return Ok(());
        }
        let mut paths = Paths::new();
        let mut keys = BTreeMap::new();
        let mut segments = 0;
        for node in &tree.nodes {
            keys.insert(node.cell, node.key.clone());
            for &from in &node.requirements {
                segments += from.column.abs_diff(node.cell.column) + from.row.abs_diff(node.cell.row) + 1;
                if segments > 16384 {
                    return Err("mission tree is too large".into());
                }
                connect(&mut paths, from, node.cell);
            }
        }
        for &slot in paths.keys().chain(&tree.empty_cells) {
            keys.entry(slot).or_default();
        }
        let cache = &mut self.state.grid;
        if cache.grid != grid || cache.target != tree.target || cache.signature != tree.signature || cache.keys != keys {
            let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
            w.set(list, 0x48, &[list])?;
            grid::CLEAR.call(w.m, [grid])?;
            *cache = Grid::default();
            for (i, &slot) in keys.keys().enumerate() {
                let window = create(w, manager, grid, slot, i + 1 == keys.len(), b"countrymissionsview_missions_entry")?;
                cache.roots.insert(slot, window);
            }
            resize(w, grid, row, keys.keys().map(|s| s.row + 1).max().unwrap_or(0))?;
            w.set(list, 0x20, &[list, row, 1])?;
            cache.grid = grid;
            cache.target = tree.target;
            cache.signature = tree.signature;
            cache.keys = keys;
        }
        for (&slot, &window) in &cache.roots {
            let connectors = paths.get(&slot);
            for name in [
                c"arrow_half_top",
                c"arrow_half_bottom_center",
                c"arrow_half_bottom_left",
                c"arrow_half_bottom_right",
                c"skip_tier",
                c"skip_slot",
                c"left_branch_out",
                c"right_branch_out",
                c"left_branch_in",
                c"right_branch_in",
            ] {
                if let Some(icon) = w.icon(window, name)? {
                    w.scripted(icon.0, connectors.is_some_and(|c| c.contains(&name)))?
                }
            }
            if cache.keys[&slot].is_empty() {
                for name in [
                    c"mission_icon",
                    c"mission_entry_icon",
                    c"mission_entry_rewards_glow",
                    c"mission_entry_rewards",
                    c"mission_entry_conditions",
                    c"country_icon",
                ] {
                    if let Some(icon) = w.icon(window, name)? {
                        w.scripted(icon.0, false)?
                    }
                }
                for name in [c"mission_entry_button", c"mission_entry_conditions_button"] {
                    if let Some(b) = w.button(window, name)? {
                        w.enabled(b, true)?;
                        w.scripted(b.0, false)?
                    }
                }
                if let Some(label) = w.label(window, c"mission_title")? {
                    w.scripted(label.0, false)?
                }
            }
        }
        for node in &tree.nodes {
            let window = self.state.grid.roots[&node.cell];
            // The bottom half is drawn one row above its destination, even
            // when that slot also holds a different mission.
            for arrow in node.requirements.iter().filter_map(|&from| incoming(from, node.cell)) {
                let slot = self.state.grid.roots[&arrow.slot];
                if let Some(icon) = self.widgets.icon(slot, arrow.name)? {
                    self.tips.tip(icon.0, &node.overview);
                }
            }
            if let Some(label) = self.widgets.label(window, c"mission_title")? {
                self.widgets.scripted(label.0, true)?;
                self.widgets.text(label, node.title.as_bytes())?;
            }
            if let Some(b) = self.widgets.button(window, c"mission_entry_button")? {
                self.widgets.enabled(b, true)?;
                self.widgets.scripted(b.0, node.eligible)?;
                self.tips.tip(b.0, &node.overview);
                if let Some(command) = &node.overview.command {
                    self.bind(b, Action::Post(command.clone()));
                }
            }
            if let Some(b) = self.widgets.button(window, c"mission_entry_conditions_button")? {
                self.tips.tip(b.0, &node.conditions);
                self.widgets.enabled(b, true)?;
                self.widgets.scripted(b.0, node.highlight)?
            }
            if let Some(icon) = self.widgets.icon(window, c"country_icon")? {
                if let Some(tip) = &node.country {
                    if !self.widgets.country_shield(self.idler, Button(icon.0), tree.target, true)? {
                        return Err("mission country shield flags unavailable".into());
                    }
                    self.widgets.set(icon.0, GuiElement::INDEX, &[icon.0, 0])?;
                    self.tips.tip(icon.0, tip);
                } else {
                    self.widgets.scripted(icon.0, false)?;
                }
            }
            if let Some(icon) = self.widgets.icon(window, c"mission_entry_rewards_glow")? {
                self.widgets.scripted(icon.0, node.eligible)?;
                self.tips.tip(icon.0, &node.overview);
            }
            if let Some(icon) = self.widgets.icon(window, c"mission_entry_conditions")? {
                self.widgets.scripted(icon.0, !node.highlight)?;
                self.tips.tip(icon.0, &node.conditions);
            }
            if let Some(icon) = self.widgets.icon(window, c"mission_entry_icon")? {
                let sprite: &[u8] = if node.completed {
                    b"GFX_mission_icons_frame_complete"
                } else if !node.unlocked {
                    b"GFX_mission_icons_frame_locked"
                } else {
                    b"GFX_mission_icons_frame"
                };
                self.sprite(icon.0, sprite)?;
                self.widgets.scripted(icon.0, !node.eligible)?;
                self.tips.tip(icon.0, &node.overview);
            }
            if let Some(icon) = self.widgets.icon(window, c"mission_entry_rewards")? {
                self.widgets.scripted(icon.0, true)?;
                self.tips.tip(icon.0, &node.rewards);
                self.widgets.frame(
                    FrameTarget::Icon(icon),
                    if node.completed {
                        3
                    } else if !node.unlocked {
                        2
                    } else {
                        1
                    },
                )?;
            }
            if let Some(icon) = self.widgets.icon(window, c"mission_icon")? {
                self.sprite(icon.0, node.icon.as_bytes())?;
                self.tips.tip(icon.0, &node.overview)
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connectors_preserve_forks_and_cross_empty_slots() {
        let mut paths = Paths::new();
        let from = Cell { column: 1, row: 0 };
        connect(&mut paths, from, Cell { column: 1, row: 1 });
        connect(&mut paths, from, Cell { column: 3, row: 3 });
        assert!(paths[&from].contains(&c"arrow_half_top"));
        assert!(paths[&from].contains(&c"right_branch_out"));
        assert!(paths[&from].contains(&c"arrow_half_bottom_center"));
        let diagonal = Cell { column: 4, row: 0 };
        connect(&mut paths, diagonal, Cell { column: 2, row: 2 });
        assert!(paths[&diagonal].contains(&c"left_branch_out"));
        assert!(!paths[&diagonal].contains(&c"arrow_half_top"));
        assert!(paths[&Cell { column: 2, row: 0 }].contains(&c"skip_slot"));
        assert!(paths[&Cell { column: 3, row: 1 }].contains(&c"skip_tier"));
        assert!(paths[&Cell { column: 3, row: 2 }].contains(&c"arrow_half_bottom_left"));
        let arrow = incoming(Cell { column: 3, row: 1 }, Cell { column: 2, row: 5 }).unwrap();
        assert_eq!(arrow.slot, Cell { column: 2, row: 4 });
        assert_eq!(arrow.name, c"arrow_half_bottom_right");
        let before = paths.clone();
        connect(&mut paths, from, from);
        assert_eq!(paths, before);
    }
}
