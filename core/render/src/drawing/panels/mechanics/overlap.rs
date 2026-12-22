//! Overlapping lists take the base entry, unlike list boxes which store
//! its secondary interface. Check the actual connections before reusing.
use super::*;
use eu4_harmony_core_native::{
    containers,
    objects::{gui::classes, GuiManager},
};
use std::ffi::CStr;
const FIND: usize = 0xe8;
const CLEAR: usize = 0x278;
const ADD: usize = 0x260;
const SIGNAL: usize = 0xf0;
const NEXT: usize = 0x10;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x163cd07, "48 8d 05 02 7c 76 00", "Overlapping box class").uses(&[classes::OVERLAPPING_BOX]),
        Point::keep(0x115c46e, "ff 90 e8 00 00 00", "Overlapping elements by name").uses(&[FIND]),
        Point::keep(0x115c49e, "ff 92 78 02 00 00", "Clear overlapping elements").uses(&[CLEAR]),
        Point::keep(0x115c58c, "48 8b b8 60 02 00 00", "Attach overlapping element").uses(&[ADD]),
        Point::keep(0x163d7b4, "48 8b 81 f0 00 00 00 48 81 c1 f0 00 00 00 ff 50 58 48 8b 18", "Overlapping entry signal").uses(&[SIGNAL]),
        Point::keep(0x163d801, "48 8b 43 10", "Next overlapping entry").uses(&[NEXT]),
        Point::method(classes::OVERLAPPING_BOX, ADD, 0x163d9e0, "Add a window holder"),
        Point::method(classes::OVERLAPPING_BOX, CLEAR, 0x163d790, "Delete overlapping window holders"),
    ]
}

#[derive(Default)]
pub(super) struct Overlap {
    keys: Vec<u64>,
    entries: Vec<panels::lists::NewRow>,
}
pub(super) fn find(w: &WidgetPass, parent: usize, name: &CStr) -> Result<usize> {
    let at = w.call(parent, FIND, &[parent, name.as_ptr() as usize])?;
    Ok(if at != 0 && w.m.ptr(at)? == w.m.at(classes::OVERLAPPING_BOX) { at } else { 0 })
}
impl Overlap {
    pub(super) fn clear(&mut self, w: &WidgetPass, at: usize) -> Result<()> {
        self.entries.clear();
        self.keys.clear();
        w.set(at, CLEAR, &[at])
    }
    pub(super) fn update(&mut self, w: &WidgetPass, at: usize, template: &[u8], keys: Vec<u64>) -> Result<Vec<usize>> {
        w.check()?;
        let m = w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(Vec::new()) };
        let signal = at + SIGNAL;
        let first = w.call(signal, 0x58, &[signal])?;
        let nodes = containers::chain(m, m.ptr(first)?, NEXT, 4096)?;
        let attached = nodes.len() == self.entries.len() && nodes.iter().zip(&self.entries).all(|(&n, r)| m.ptr(n) == Ok(r.entry.addr()));
        if !attached || self.keys != keys {
            self.clear(w, at)?;
            for _ in &keys {
                let row = panels::lists::create(w, manager.addr(), template)?;
                w.set(at, ADD, &[at, row.entry.addr(), 1])?;
                self.entries.push(row);
            }
            self.keys = keys;
        }
        Ok(self.entries.iter().map(|row| row.root.addr()).collect())
    }
}
