//! The page owns the smooth list and its single row. Only replace grid
//! entries. A base grid entry has no mission scope or native click handler.
use super::*;
use eu4_harmony_core_domain::internal::{Cell, Tree};
use eu4_harmony_core_native::objects::{gui::grid, GuiElement};
use eu4_harmony_core_native::points::GameFunction;
const GRID: usize = 0x190;
const LIST: usize = 0x198;
const ROW: usize = 0x1a0;
const HEIGHT: GameFunction<2> = GameFunction::at(0x158fb80);
const PITCH: GameFunction<3> = GameFunction::at(0x158fd70);

pub(super) fn points() -> Vec<Point> {
    vec![
    Point::keep(HEIGHT,"f6 41 04 02 4c 8b c1 0f bf 41 02","Grid height"),
    Point::keep(PITCH,"48 89 5c 24 08 0f bf 41 02 45 0f b7 d8","Grid slot height"),
    Point::keep(0xfc1723, "ff 90 80 00 00 00", "Enable a mission connector for a completed prerequisite").uses(&[GuiElement::ENABLE]),
    Point::keep(0xfc1a5c, "ff 90 68 02 00 00", "Enable a mission icon before checking prerequisites").uses(&[GuiElement::ENABLE_INPUT]),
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
    roots: BTreeMap<Cell, GuiWindow>,
}
type Paths = BTreeMap<Cell, BTreeMap<&'static CStr, bool>>;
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
fn connect(paths: &mut Paths, missions: &BTreeMap<Cell, bool>, from: Cell, to: Cell) {
    let Some(arrow) = incoming(from, to) else { return };
    let Some(&completed) = missions.get(&from) else { return };
    let mut segment = |slot, name| {
        paths.entry(slot).or_default().insert(name, completed);
    };
    let delta = to.column - from.column;
    if delta != 0 {
        segment(from, if delta > 0 { c"right_branch_out" } else { c"left_branch_out" });
        for column in from.column.min(to.column) + 1..from.column.max(to.column) {
            segment(Cell { column, row: arrow.slot.row }, c"skip_slot");
        }
        segment(arrow.slot, if delta > 0 { c"left_branch_in" } else { c"right_branch_in" });
    } else {
        segment(from, c"arrow_half_top");
    }
    // The connector spans the gap below its own cell. A branch turns
    // across the row immediately above the destination.
    for row in from.row..arrow.slot.row {
        if !missions.contains_key(&Cell { column: from.column, row: row + 1 }) {
            segment(Cell { column: from.column, row }, c"skip_tier");
        }
    }
    segment(arrow.slot, arrow.name);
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

pub(super) fn reset_missions_target(m: &Memory, page: usize, host: HostWindowId, viewer: Option<Tag>) {
    if page == 0 || m.ptr(page) != Ok(m.at(PAGES[1].class)) {
        return;
    }
    let tag = viewer.unwrap_or(Tag(0));
    let _ = m.write(page + scripted::MISSIONS_FROM_COUNTRY, &tag.0.to_le_bytes());
    let _ = m.write(page + scripted::MISSIONS_TARGET_COUNTRY, &tag.0.to_le_bytes());
    let root = host.addr();
    if root != 0 && m.u8(root + GuiWindow::DEAD) == Ok(0) && tag.valid() {
        if panels::displayed_open(root, m.u8(root + GuiWindow::OPEN) == Ok(1)) {
            let _ = WidgetPass::new(m, &panels::on_gui_thread).refresh_scripted_host(root, tag, tag);
        } else {
            scripted::prepare_host_scope(m, host, crate::publication::ScriptedHostScope::target_country(tag, tag));
        }
    }
}

pub(crate) fn leave_missions(m: &Memory, idler: usize) {
    if !panels::on_gui_thread() {
        return;
    }
    let _ = crate::host().clear_province_highlights(m, idler, false);
    clear_selection();
    let first = panels::pages(m, idler).unwrap_or(0);
    let page = if first == 0 { 0 } else { m.ptr(first + 8 * 7).unwrap_or(0) };
    if page == 0 || m.ptr(page) != Ok(m.at(PAGES[1].class)) {
        return;
    }
    restore_viewer(m, page);
}

pub(crate) fn reset_missions_page(page: usize) {
    if !panels::on_gui_thread() || page == 0 {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if m.ptr(page) != Ok(m.at(PAGES[1].class)) {
        return;
    }
    clear_selection();
    restore_viewer(&m, page);
    panels::pass::invalidate_projection();
}

fn clear_selection() {
    VISITED.with_borrow_mut(|pages| {
        if let Some(state) = pages.get_mut(&7) {
            state.selection.target = None;
            state.missions = None;
            state.canvas.clear_bindings();
        }
    });
}
fn restore_viewer(m: &Memory, page: usize) {
    let root = m.ptr(page + panels::ROOT).unwrap_or(0);
    let viewer = panels::ordered_root()
        .and_then(|r| r.viewer.acting_country())
        .or_else(|| m.u64(page + scripted::MISSIONS_FROM_COUNTRY).ok().map(Tag).filter(|t| t.valid()));
    reset_missions_target(m, page, HostWindowId::from_addr(root), viewer);
}

impl Grid {
    pub(super) fn clear(&mut self, w: &WidgetPass, page: usize) -> Result<()> {
        let grid = w.m.ptr(page + GRID)?;
        if grid != 0 && self.grid == grid {
            grid::CLEAR.call(w.m, [grid])?;
            *self = Grid::default();
        }
        Ok(())
    }
}
fn mission_shield(w: &WidgetPass, idler: IdlerId, b: Button, tag: Tag) -> Result<()> {
    if !w.country_shield(idler.addr(), b, tag, true)? {
        return Err("mission country shield flags unavailable".into());
    }
    w.set(b.0, GuiElement::INDEX, &[b.0, 0])
}
impl View<'_, '_> {
    pub(super) fn missions(&mut self, page: usize, tree: &Tree, cache: &mut Grid) -> Result<()> {
        self.label(c"window_title", &tree.title)?;
        let countries = tree.countries.iter().map(|e| RowSpec::new(e.tag.0 as usize, b"countrymissionsview_nation_entry"));
        let idler = self.idler();
        self.group(c"countrymissionsview_country_list", countries, |row, i| {
            let entry = &tree.countries[i];
            let button = ButtonNode::new(c"country_mission_button", Click::Bound(Local::Country(entry.tag).into()), &entry.tip);
            row.paint_button(button, |w, b| mission_shield(w, idler, b, entry.tag))?;
            row.image(IconNode::new(c"country_higlight", &entry.tip).show(Scripted(entry.tag == tree.target)))?;
            Ok(())
        })?;
        let w = self.widgets();
        let grid = w.m.ptr(page + GRID)?;
        let list = w.m.ptr(page + LIST)?;
        let row = w.m.ptr(page + ROW)?;
        if grid == 0 || list == 0 || row == 0 {
            return Ok(());
        }
        let mut paths = Paths::new();
        let missions = tree.nodes.iter().map(|node| (node.cell, node.completed)).collect();
        let mut keys = BTreeMap::new();
        let mut segments = 0;
        for node in &tree.nodes {
            keys.insert(node.cell, node.key.clone());
            for &from in &node.requirements {
                segments += from.column.abs_diff(node.cell.column) + from.row.abs_diff(node.cell.row) + 1;
                if segments > 16384 {
                    return Err("mission tree is too large".into());
                }
                connect(&mut paths, &missions, from, node.cell);
            }
        }
        for &slot in paths.keys().chain(&tree.empty_cells) {
            keys.entry(slot).or_default();
        }
        if cache.grid != grid || cache.target != tree.target || cache.signature != tree.signature || cache.keys != keys {
            w.set(list, 0x48, &[list])?;
            grid::CLEAR.call(w.m, [grid])?;
            *cache = Grid::default();
            for (i, &slot) in keys.keys().enumerate() {
                let last = usize::from(i + 1 == keys.len());
                let window = self.grid_entry(b"countrymissionsview_missions_entry", |entry| {
                    grid::ADD_AT.call(w.m, [grid, entry, std::ptr::from_ref(&slot) as usize, last])
                })?;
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
            let mut cell = self.at_window(window);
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
                let enabled = connectors.and_then(|c| c.get(name)).copied();
                cell.paint(IconNode::new(name, TipSpec::Empty).show(Scripted(enabled.is_some())), |w, icon| {
                    if let Some(enabled) = enabled {
                        w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(enabled)])?;
                    }
                    Ok(())
                })?;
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
                    cell.image(IconNode::new(name, TipSpec::Empty).show(Scripted(false)))?;
                }
                for name in [c"mission_entry_button", c"mission_entry_conditions_button"] {
                    cell.button(ButtonNode::new(name, Click::Inactive, TipSpec::Empty).show(Scripted(false)).hidden(HiddenEnablement::Sync(true)))?;
                }
                cell.field(LabelNode::new(c"mission_title", None, TipSpec::Empty).show(Scripted(false)))?;
            }
        }
        for node in &tree.nodes {
            // The bottom half is drawn one row above its destination, even
            // when that slot also holds a different mission.
            for arrow in node.requirements.iter().filter_map(|&from| incoming(from, node.cell)) {
                self.at_window(cache.roots[&arrow.slot]).icon_tip(arrow.name, &node.overview)?;
            }
            let mut cell = self.at_window(cache.roots[&node.cell]);
            cell.field(LabelNode::new(c"mission_title", Some(node.title.as_bytes()), TipSpec::Empty).show(Scripted(true)))?;
            let action = match &node.overview.command {
                Some(command) => Click::Action { enabled: true, intent: Action::Post(command.clone()) },
                None if node.eligible => Click::Action { enabled: true, intent: Action::Highlight([].as_slice().into()) },
                None => Click::Decorative { enabled: true },
            };
            let mut mission = ButtonNode::new(c"mission_entry_button", action, &node.overview).show(Scripted(node.eligible));
            mission.keep_receiver = true;
            cell.button(mission)?;
            let mut conditions = ButtonNode::local(c"mission_entry_conditions_button", Action::Highlight(node.targets.as_ref().into()), &node.conditions)
                .provinces(&node.targets)
                .show(Scripted(node.highlight));
            conditions.keep_receiver = true;
            cell.button(conditions)?;
            if let Some(tip) = &node.country {
                cell.paint(IconNode::new(c"country_icon", tip), |w, icon| mission_shield(w, idler, Button(icon.0), tree.target))?;
            } else {
                cell.image(IconNode::new(c"country_icon", TipSpec::Empty).show(Scripted(false)))?;
            }
            cell.image(IconNode::new(c"mission_entry_rewards_glow", &node.overview).show(Scripted(node.eligible)))?;
            cell.image(IconNode::new(c"mission_entry_conditions", &node.conditions).provinces(&node.targets).show(Scripted(!node.highlight)))?;
            let (frame, sprite): (i32, &[u8]) = if node.completed {
                (3, b"GFX_mission_icons_frame_complete")
            } else if !node.unlocked {
                (2, b"GFX_mission_icons_frame_locked")
            } else {
                (1, b"GFX_mission_icons_frame")
            };
            cell.image(IconNode::new(c"mission_entry_icon", &node.overview).sprite(sprite).show(Scripted(!node.eligible)))?;
            cell.image(IconNode::new(c"mission_entry_rewards", &node.rewards).show(Scripted(true)).frame(Some(frame)))?;
            let mut mission_icon = IconNode::new(c"mission_icon", &node.overview).sprite(node.icon.as_bytes()).show(Scripted(true));
            mission_icon.input = Some(node.completed || node.unlocked);
            cell.image(mission_icon)?;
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
        let diagonal = Cell { column: 4, row: 0 };
        let below = Cell { column: 1, row: 1 };
        let missions = BTreeMap::from([(from, true), (diagonal, false), (below, false)]);
        connect(&mut paths, &missions, from, below);
        connect(&mut paths, &missions, from, Cell { column: 3, row: 3 });
        assert!(paths[&from][c"arrow_half_top"]);
        assert!(paths[&from][c"right_branch_out"]);
        assert!(paths[&from][c"arrow_half_bottom_center"]);
        assert!(!paths[&from].contains_key(c"skip_tier"));
        assert!(paths[&below][c"skip_tier"]);
        assert!(paths[&Cell { column: 2, row: 2 }][c"skip_slot"]);
        let end = &paths[&Cell { column: 3, row: 2 }];
        assert!(end[c"left_branch_in"]);
        assert!(end[c"arrow_half_bottom_left"]);
        connect(&mut paths, &missions, diagonal, Cell { column: 2, row: 2 });
        assert!(!paths[&diagonal][c"left_branch_out"]);
        assert!(!paths[&diagonal][c"skip_tier"]);
        assert!(!paths[&diagonal].contains_key(c"arrow_half_top"));
        assert!(!paths[&Cell { column: 3, row: 1 }][c"skip_slot"]);
        let end = &paths[&Cell { column: 2, row: 1 }];
        assert!(!end[c"right_branch_in"]);
        assert!(!end[c"arrow_half_bottom_right"]);
        let before = paths.clone();
        connect(&mut paths, &missions, from, from);
        assert_eq!(paths, before);
    }

    #[test]
    fn vertical_segments_precede_only_empty_rows_and_update_when_completed() {
        let slot = |row| Cell { column: 2, row };
        let mut paths = Paths::new();
        for completed in [false, true] {
            let missions = BTreeMap::from([(slot(1), completed), (slot(3), true), (slot(5), false)]);
            connect(&mut paths, &missions, slot(1), slot(5));
            assert_eq!(paths[&slot(1)][c"skip_tier"], completed);
            assert!(!paths.contains_key(&slot(2)));
            assert_eq!(paths[&slot(3)][c"skip_tier"], completed);
            assert!(!paths[&slot(4)].contains_key(c"skip_tier"));
            assert_eq!(paths[&slot(4)][c"arrow_half_bottom_center"], completed);
            assert!(!paths.contains_key(&slot(5)));
        }
    }
}
