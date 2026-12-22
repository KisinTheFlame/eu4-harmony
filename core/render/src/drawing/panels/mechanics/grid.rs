//! A grid owns each accepted entry. Reuse only matching generic entries.
//! A rejected row remains ours, including its window.
use super::*;
use eu4_harmony_core_native::{containers, game_heap, game_string, objects::GuiManager, points::GameFunction};

const CREATE: GameFunction<3> = GameFunction::at(0x158ef10);
const ADD: GameFunction<3> = GameFunction::at(0xf2bed0);
const CLEAR: GameFunction<1> = GameFunction::at(0xf4cfb0);
const DELETE: GameFunction<2> = GameFunction::at(0x116a4b0);
const FIND_GRID: usize = 0x1b8;
const SIZE: usize = 0x18;
const ROOT: usize = 0x10;
const CLASS: usize = 0x1d62628;
const ENTRIES: usize = 0x190;
const SMOOTH: usize = 0x1a0;
const ROWS: usize = 0x58;
const ROW_WINDOW: usize = 0x60;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x115e580, "48 8b 98 a0 01 00 00", "Smooth list by name").uses(&[SMOOTH]),
        Point::keep(0x115e5c9, "ff 52 58 48 8b 08 48 8b 19", "Smooth list entries").uses(&[ROWS]),
        Point::keep(0x115e632, "48 8b 7b 60", "Smooth list row window").uses(&[ROW_WINDOW]),
        Point::keep(CREATE, "48 89 5c 24 10 48 89 74 24 18 57 48 83 ec 20 48", "Create a grid entry"),
        Point::keep(ADD, "48 83 ec 38 33 c0 45 0f b6 d0 4c 8b da 48 89 44", "Attach and lay out a grid entry"),
        Point::keep(CLEAR, "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 33 ff 48", "Destroy grid entries"),
        Point::keep(DELETE, "48 89 5c 24 08 57 48 83 ec 20 8b fa 48 8b d9 48", "Delete an unattached generic grid entry"),
        Point::keep(0x115dd5a, "48 8b 98 b8 01 00 00", "Find a grid by name").uses(&[FIND_GRID]),
        Point::keep(0x115de71, "b9 18 00 00 00", "Generic grid entry size").uses(&[SIZE]),
        Point::keep(0x158ef7b, "48 89 43 10", "Grid entry window").uses(&[ROOT]),
        Point::keep(0x158ef1f, "48 8d 05 02 37 7d 00", "Generic grid entry class").uses(&[CLASS]),
        Point::keep(0xf4cfbf, "48 8b 89 90 01 00 00 48 8b 83 98 01 00 00", "Grid entries").uses(&[ENTRIES]),
    ]
}

#[derive(Default)]
pub(super) struct Grid {
    template: Vec<u8>,
    keys: Vec<u64>,
    entries: Vec<usize>,
}
pub(super) fn find(w: &WidgetPass, root: usize, name: &[u8]) -> Result<usize> {
    game_string::with_string(w.m, name, |s| w.call(root, FIND_GRID, &[root, s]))
}
impl Grid {
    pub(super) fn update(&mut self, w: &WidgetPass, grid: usize, template: &[u8], keys: Vec<u64>) -> Result<Vec<usize>> {
        let m = w.m;
        w.check()?;
        let Some(manager) = GuiManager::current(m)? else { return Ok(vec![]) };
        let actual = containers::pointers(m, grid + ENTRIES, 4096)?;
        if self.template != template || self.keys != keys || actual != self.entries || actual.iter().any(|&at| m.ptr(at) != Ok(m.at(CLASS))) {
            *self = Self::default();
            CLEAR.call(m, [grid])?;
            w.check()?;
            game_string::with_string(m, template, |name| {
                for _ in &keys {
                    w.check()?;
                    let at = game_heap::new(m, SIZE)?;
                    if at == 0 {
                        return Err("cannot allocate grid entry".into());
                    }
                    if let Err(e) = CREATE.call(m, [at, manager.addr(), name]) {
                        game_heap::delete(m, at, SIZE)?;
                        return Err(e);
                    }
                    let add = w.check().and_then(|()| ADD.call(m, [grid, at, 1]));
                    if !matches!(add,Ok(n) if n as u8!=0) {
                        DELETE.call(m, [at, 1])?;
                        add?;
                        break;
                    }
                    self.entries.push(at);
                }
                Ok(())
            })?;
            w.check()?;
            self.template = template.to_vec();
            self.keys = keys;
        }
        self.entries.iter().map(|at| m.ptr(at + ROOT)).collect()
    }
}
// The empire constructor already added a single scrolling grid wrapper.
pub(super) fn wrapper(w: &WidgetPass, root: usize, name: &[u8]) -> Result<Option<usize>> {
    let list = game_string::with_string(w.m, name, |s| w.call(root, SMOOTH, &[root, s]))?;
    if list == 0 {
        return Ok(None);
    }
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
