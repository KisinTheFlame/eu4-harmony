//! Overlapping lists take the base entry, unlike list boxes which store
//! its secondary interface. Check the actual connections before reusing.
use super::*;
use eu4_harmony_core_native::objects::gui::overlapping;
use eu4_harmony_core_native::{containers, objects::GuiManager};

#[derive(Default)]
pub(in crate::drawing::panels) struct Overlap {
    keys: Vec<u64>,
    template: Vec<u8>,
    entries: Vec<panels::lists::NewRow>,
}
impl Overlap {
    pub(in crate::drawing::panels) fn clear(&mut self, w: &WidgetPass, at: usize) -> Result<()> {
        self.entries.clear();
        self.keys.clear();
        w.set(at, overlapping::CLEAR, &[at])
    }
    pub(in crate::drawing::panels) fn update(&mut self, w: &WidgetPass, at: usize, template: &[u8], keys: Vec<u64>) -> Result<Vec<usize>> {
        w.check()?;
        let m = w.m;
        let Some(manager) = GuiManager::current(m)? else { return Ok(Vec::new()) };
        let signal = at + overlapping::ENTRIES;
        let first = w.call(signal, overlapping::CONTENTS, &[signal])?;
        let nodes = containers::chain(m, m.ptr(first)?, overlapping::NEXT, 4096)?;
        let attached = nodes.len() == self.entries.len() && nodes.iter().zip(&self.entries).all(|(&n, r)| m.ptr(n) == Ok(r.entry.addr()));
        if !attached || self.keys != keys || self.template != template {
            self.clear(w, at)?;
            for _ in &keys {
                let row = panels::lists::create(w, manager.addr(), template)?;
                w.set(at, overlapping::ADD, &[at, row.entry.addr(), 1])?;
                self.entries.push(row);
            }
            self.template = template.to_vec();
            self.keys = keys;
        }
        Ok(self.entries.iter().map(|row| row.root.addr()).collect())
    }
}
