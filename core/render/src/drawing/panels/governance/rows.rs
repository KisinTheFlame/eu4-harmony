//! The game has separate entry classes for smooth lists, fixed lists and
//! grids. Reuse only matching base entries and leave their windows owned
//! by the container. The estates page supplies its own smooth grid proxy.
use super::*;
use eu4_harmony_core_native::{
    containers, game_heap, game_string, hooked_memory,
    objects::{gui::classes, list},
    points::GameFunction,
};
const SMOOTH: usize = 0x1d967d0;
const SMOOTH_ROW: usize = 0x1d96508;
const GRID: usize = 0x1d97ef0;
const GRID_ROW: usize = 0x1d62628;
const GRID_NEW: GameFunction<3> = GameFunction::at(0x158ef10);
const SMOOTH_NEW: GameFunction<3> = GameFunction::at(0x1582ae0);
const GRID_ADD: GameFunction<3> = GameFunction::at(0xf2bed0);
const GRID_CLEAR: GameFunction<1> = GameFunction::at(0xf4cfb0);
const SMOOTH_ADD: GameFunction<3> = GameFunction::at(0x1583c30);
const SMOOTH_CLEAR: GameFunction<1> = GameFunction::at(0x1584340);
const GRID_FIRST: usize = 0x190;
const GRID_END: usize = 0x198;
const GRID_WINDOW: usize = 0x10;
const SMOOTH_FIRST: usize = 0xe0;
const SMOOTH_WINDOW: usize = 0x60;
const SMOOTH_SIZE: usize = 0x68;
const FIND_GRID: usize = 0x1b8;
const FIND_SMOOTH: usize = 0x1a0;
pub(super) const ESTATE_GRID: usize = 0x168;
pub(super) const SHARE_GRID: usize = 0x188;
const LIMIT: usize = 4096;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(GRID, 0, eu4_harmony_core_native::objects::campaign::functions::YES, "grid class"),
        Point::method(classes::WINDOW, FIND_GRID, 0x1548480, "grid lookup"),
        Point::method(classes::WINDOW, FIND_SMOOTH, 0x1548490, "smooth list lookup"),
        Point::method(SMOOTH, GuiListBox::ADD, SMOOTH_ADD.rva(), "add smooth row"),
        Point::method(SMOOTH, GuiListBox::CLEAR, SMOOTH_CLEAR.rva(), "clear smooth rows"),
        Point::method(SMOOTH_ROW, 0, 0x1582be0, "destroy smooth row"),
        Point::method(GRID_ROW, 0, 0x116a4b0, "destroy grid row"),
        Point::keep(GRID_NEW, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20", "create grid entry"),
        Point::keep(SMOOTH_NEW, "48 89 5c 24 18 48 89 74 24 20 48 89 4c 24 08", "create smooth entry"),
        Point::keep(GRID_ADD, "48 83 ec 38 33 c0 45 0f b6 d0 4c 8b da", "add grid entry"),
        Point::keep(GRID_CLEAR, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 33 ff", "clear grid"),
        Point::keep(0xf4cfbf, "48 8b 89 90 01 00 00", "grid begin").uses(&[GRID_FIRST]),
        Point::keep(0xf4cfc6, "48 8b 83 98 01 00 00", "grid end").uses(&[GRID_END]),
        Point::keep(0x158ef7b, "48 89 43 10", "grid entry window").uses(&[GRID_WINDOW]),
        Point::keep(0x1582b80, "48 89 43 60", "smooth entry window").uses(&[SMOOTH_WINDOW]),
        Point::keep(0xf28072, "b9 68 00 00 00", "smooth entry allocation").uses(&[SMOOTH_SIZE]),
        Point::keep(0x1583cba, "48 89 83 e0 00 00 00", "smooth list head").uses(&[SMOOTH_FIRST]),
        Point::keep(0x1583c72, "48 8d 7e 38", "smooth entry interface").uses(&[lists::ENTRY_INTERFACE]),
        Point::keep(0xf281a0, "49 89 87 68 01 00 00", "estate grid").uses(&[ESTATE_GRID]),
        Point::keep(0xf27a31, "48 89 86 88 01 00 00", "estate shares grid").uses(&[SHARE_GRID]),
        Point::replace_hook(0xf2be50, "48 89 74 24 10 57 48 83 ec 20", "release projected grid entries on native detach", &DETACH),
    ]
}

// The native estate detach hides entries and drops the vector length. Its
// derived entries have a separate owner. Base entries have only the grid.
replace_hook! { DETACH(ctx) => {
    if !panels::uses_ordered_inputs() || !panels::on_gui_thread() {
        return Replace::Original;
    }
    let m = hooked_memory();
    let grid = ctx.rcx;
    if GRIDS.with_borrow(|s| s.contains(&grid))
        && m.ptr(grid) == Ok(m.at(GRID))
        && entries(&m, grid, false).is_ok_and(|rows| {
            !rows.is_empty() && rows.iter().all(|&r| m.ptr(r) == Ok(m.at(GRID_ROW)))
        })
    {
        let _ = GRID_CLEAR.call(&m, [grid]);
        return Replace::Return;
    }
    Replace::Original
}}
thread_local! {
    static GRIDS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}
pub(super) fn reset() {
    GRIDS.take();
}

fn entries(m: &Memory, at: usize, smooth: bool) -> Result<Vec<usize>> {
    if smooth {
        containers::chain(m, m.ptr(at + SMOOTH_FIRST)?, list::NEXT, LIMIT)?
            .into_iter()
            .map(|node| m.ptr(node)?.checked_sub(lists::ENTRY_INTERFACE).ok_or_else(|| "invalid smooth list entry".into()))
            .collect()
    } else {
        let start = m.ptr(at + GRID_FIRST)?;
        let n = containers::span(start, m.ptr(at + GRID_END)?, 8, LIMIT)?;
        (0..n).map(|i| m.ptr(start + 8 * i)).collect()
    }
}

impl View<'_> {
    pub(super) fn special(&self, root: usize, name: &[u8], smooth: bool) -> Result<usize> {
        game_string::with_string(self.widgets.m, name, |n| self.widgets.call(root, if smooth { FIND_SMOOTH } else { FIND_GRID }, &[root, n]))
    }

    pub(super) fn windows(&mut self, at: usize, smooth: bool, template: &[u8], count: usize) -> Result<Vec<usize>> {
        self.populate(at, smooth, template, count, None)
    }
    pub(super) fn interaction_rows(&mut self, at: usize, names: Vec<GameText>) -> Result<Vec<usize>> {
        let rows = self.populate(at, true, b"government_interaction_type", names.len(), Some(&names))?;
        if at != 0 {
            self.display.templates.insert(at, names);
        }
        Ok(rows)
    }
    fn populate(&mut self, at: usize, smooth: bool, template: &[u8], count: usize, names: Option<&[GameText]>) -> Result<Vec<usize>> {
        let w = &self.widgets;
        let m = w.m;
        w.check()?;
        if at == 0 {
            return Ok(Vec::new());
        }
        let (class, entry, size, offset, create, clear, add) = if smooth {
            (SMOOTH, SMOOTH_ROW, SMOOTH_SIZE, SMOOTH_WINDOW, SMOOTH_NEW, SMOOTH_CLEAR, SMOOTH_ADD)
        } else {
            (GRID, GRID_ROW, 0x18, GRID_WINDOW, GRID_NEW, GRID_CLEAR, GRID_ADD)
        };
        if m.ptr(at)? != m.at(class) || count > LIMIT {
            return Err("unexpected governance container".into());
        }
        if !smooth {
            GRIDS.with_borrow_mut(|s| {
                if !s.contains(&at) {
                    if s.len() == 3 {
                        s.remove(0);
                    }
                    s.push(at)
                }
            })
        }
        let old = entries(m, at, smooth)?;
        if old.iter().any(|&r| m.ptr(r) != Ok(m.at(entry))) {
            return Err("native rows still own the container".into());
        }
        if old.len() == count && names.is_none_or(|names| self.display.templates.get(&at).is_some_and(|old| old == names)) {
            return old.into_iter().map(|r| m.ptr(r + offset)).collect();
        }
        // Destroy managed standard lists before their enclosing grid or
        // smooth row deletes the window and its controls.
        let roots = old.iter().map(|&r| m.ptr(r + offset)).collect::<Result<Vec<_>>>()?;
        self.display.retire_children(m, &roots);
        clear.call(m, [at])?;
        w.check()?;
        let mut rows = Vec::with_capacity(count);
        for i in 0..count {
            let template = names.map(|n| n[i].as_bytes()).filter(|t| !t.is_empty()).unwrap_or(template);
            let added = game_string::with_string(m, template, |name| {
                let row = game_heap::new(m, size)?;
                if let Err(e) = create.call(m, [row, self.manager.addr(), name]) {
                    game_heap::delete(m, row, size)?;
                    return Err(e);
                }
                let root = m.ptr(row + offset)?;
                if root == 0 || w.check().is_err() {
                    m.call(m.vslot(row, 0)?, &[row, 1])?;
                    return Err("governance row has no live window".into());
                }
                let added = add.call(m, [at, row, 1])?;
                if !smooth && added as u8 == 0 {
                    m.call(m.vslot(row, 0)?, &[row, 1])?;
                    return Ok(false);
                }
                w.check()?;
                rows.push(root);
                Ok(true)
            })?;
            if !added {
                break;
            }
        }
        Ok(rows)
    }
}
