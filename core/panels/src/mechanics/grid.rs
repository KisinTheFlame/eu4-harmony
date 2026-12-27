//! A grid owns each accepted entry. Reuse only matching generic entries.
//! A rejected row remains ours, including its window.
use super::*;
use eu4_harmony_core_native::objects::gui::{classes, grid};
use eu4_harmony_core_native::{containers, game_heap, game_string, objects::GuiManager};

const ROWS: usize = 0x58;
const ROW_WINDOW: usize = 0x60;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x115e5c9, "ff 52 58 48 8b 08 48 8b 19", "Smooth list entries").uses(&[ROWS]),
        Point::keep(0x115e632, "48 8b 7b 60", "Smooth list row window").uses(&[ROW_WINDOW]),
    ]
}

#[derive(Default)]
pub(super) struct Grid {
    templates: Vec<Vec<u8>>,
    keys: Vec<u64>,
    entries: Vec<usize>,
}
impl Grid {
    pub(super) fn update(&mut self, w: &WidgetPass, grid: usize, template: &[u8], keys: Vec<u64>) -> Result<Vec<usize>> {
        let items = keys.into_iter().map(|key| (template, key)).collect::<Vec<_>>();
        self.update_mixed(w, grid, &items)
    }
    pub(super) fn update_mixed(&mut self, w: &WidgetPass, grid: usize, items: &[(&[u8], u64)]) -> Result<Vec<usize>> {
        let m = w.m;
        w.check()?;
        let Some(manager) = GuiManager::current(m)? else { return Ok(vec![]) };
        let actual = containers::pointers(m, grid + grid::ENTRIES, 4096)?;
        let same_items = self.keys.len() == items.len()
            && self.templates.len() == items.len()
            && items.iter().enumerate().all(|(i, (template, key))| self.keys[i] == *key && self.templates[i].as_slice() == *template);
        if !same_items || actual != self.entries || actual.iter().any(|&at| m.ptr(at) != Ok(m.at(classes::GRID_ENTRY))) {
            *self = Self::default();
            grid::CLEAR.call(m, [grid])?;
            w.check()?;
            for &(template, key) in items {
                let stopped = game_string::with_string(m, template, |name| {
                    w.check()?;
                    let at = game_heap::new(m, grid::SIZE)?;
                    if at == 0 {
                        return Err("cannot allocate grid entry".into());
                    }
                    if let Err(e) = grid::CREATE.call(m, [at, manager.addr(), name]) {
                        game_heap::delete(m, at, grid::SIZE)?;
                        return Err(e);
                    }
                    let add = w.check().and_then(|()| grid::ADD.call(m, [grid, at, 1]));
                    if !matches!(add, Ok(n) if n as u8 != 0) {
                        grid::DELETE.call(m, [at, 1])?;
                        add?;
                        return Ok(true);
                    }
                    self.entries.push(at);
                    self.templates.push(template.to_vec());
                    self.keys.push(key);
                    Ok(false)
                })?;
                if stopped {
                    break;
                }
            }
            w.check()?;
        }
        self.entries.iter().map(|at| m.ptr(at + grid::ROOT)).collect()
    }
}
// The empire constructor already added a single scrolling grid wrapper.
pub(super) fn wrapper(w: &WidgetPass, root: usize, name: &[u8], visible: bool) -> Result<Option<usize>> {
    let list = panels::lists::smooth(w, root, name)?;
    if list == 0 {
        return Ok(None);
    }
    panels::lists::smooth_visible(w, list, visible)?;
    let rows = w.call(list, ROWS, &[list])?;
    if rows == 0 {
        return Ok(None);
    }
    let head = w.m.ptr(rows)?;
    if head == 0 {
        return Ok(None);
    }
    let row = w.m.ptr(head)?;
    if row == 0 {
        return Ok(None);
    }
    let window = w.m.ptr(row + ROW_WINDOW)?;
    Ok((window != 0).then_some(window))
}
