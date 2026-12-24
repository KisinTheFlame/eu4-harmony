//! Mixed templates share one native list. The list owns added entries.
//! Revalidate the complete linked list before reusing any child window.
use super::super::lists::{self, ManagedList};
use super::{game_string, Point, Result, WidgetPass};
use eu4_harmony_core_native::objects::{
    gui::{classes, overlapping},
    list, GuiListBox, GuiListEntry, GuiManager,
};
use std::{collections::BTreeMap, ffi::CStr};

const TEMPLATES: usize = 0xc8;
const FIND_TEMPLATE: usize = 8;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1014c23usize, "48 81 c1 c8 00 00 00 48 8b 01 48 8d 55 07 ff 50 08", "Find a category row template").uses(&[TEMPLATES, FIND_TEMPLATE]),
        Point::keep(0x1015d06usize, "48 8b 08 48 8b b9 a8 00 00 00", "Set institution progress").uses(&[eu4_harmony_core_native::objects::GuiElement::FRAME]),
    ]
}

#[derive(Default)]
pub(super) struct Rows {
    standard: BTreeMap<usize, ManagedList<u64>>,
    mixed: BTreeMap<usize, Vec<Row>>,
    used: std::collections::BTreeSet<usize>,
}
struct Row {
    key: u64,
    entry: usize,
    root: usize,
}
pub(super) struct Template<'a> {
    pub key: u64,
    pub name: &'a [u8],
}
impl Rows {
    pub fn begin(&mut self) {
        self.used.clear();
    }
    pub fn finish(&mut self) {
        self.mixed.retain(|list, _| self.used.contains(list));
    }
    pub fn entry(&self, root: usize) -> Result<usize> {
        self.mixed.values().flatten().find(|r| r.root == root).map(|r| r.entry).ok_or_else(|| "missing expense entry".into())
    }
    pub fn standard(&mut self, w: &WidgetPass, root: usize, name: &[u8], template: &[u8], keys: &[u64]) -> Result<Vec<usize>> {
        let Some(list) = GuiListBox::from_addr(w.listbox(root, name)?) else { return Ok(Vec::new()) };
        let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
        let owned = self.standard.entry(list.addr()).or_insert_with(|| ManagedList::new(list));
        let rows = owned.update(w, manager, template, keys)?;
        Ok(rows.iter().map(|r| r.root.addr()).collect())
    }
    pub fn box_items(&mut self, w: &WidgetPass, root: usize, name: &CStr, template: &[u8], keys: &[u64]) -> Result<Vec<usize>> {
        let list = w.overlapping_box(root, name)?;
        if list == 0 {
            return Ok(Vec::new());
        }
        let templates = keys.iter().map(|&key| Template { key, name: template }).collect::<Vec<_>>();
        self.update(w, list, true, &templates)
    }
    pub fn unlocks(&mut self, w: &WidgetPass, root: usize, templates: &[Template<'_>]) -> Result<Vec<usize>> {
        let list = w.overlapping_box(root, c"tech_researchitems")?;
        if list == 0 {
            return Ok(Vec::new());
        }
        self.update(w, list, true, templates)
    }
    pub fn mixed(&mut self, w: &WidgetPass, root: usize, name: &[u8], templates: &[Template<'_>]) -> Result<Vec<usize>> {
        let list = w.listbox(root, name)?;
        if list == 0 || w.m.ptr(list)? != w.m.at(classes::LIST_BOX) {
            return Ok(Vec::new());
        }
        self.update(w, list, false, templates)
    }
    fn update(&mut self, w: &WidgetPass, list: usize, overlap: bool, templates: &[Template<'_>]) -> Result<Vec<usize>> {
        self.used.insert(list);
        if templates.len() > 4096 {
            return Err("too many country rows".into());
        }
        let m = w.m;
        let manager = GuiManager::current(m)?.ok_or("missing GUI manager")?.addr();
        if let Some(rows) = self.mixed.get(&list) {
            let mut node = if overlap {
                let interface = list + overlapping::ENTRIES;
                m.ptr(w.call(interface, overlapping::CONTENTS, &[interface])?)?
            } else {
                m.ptr(list + GuiListBox::ROWS)?
            };
            let mut same = rows.len() == templates.len();
            for (row, t) in rows.iter().zip(templates) {
                let offset = if overlap { 0 } else { lists::ENTRY_INTERFACE };
                if node == 0 || m.ptr(node)? != row.entry + offset || row.key != t.key || m.ptr(row.entry + GuiListEntry::WINDOW)? != row.root {
                    same = false;
                    break;
                }
                node = m.ptr(node + list::NEXT)?;
            }
            if same && node == 0 {
                return Ok(rows.iter().map(|r| r.root).collect());
            }
        }
        let position = if overlap { None } else { lists::scroll_position(m, list)? };
        self.mixed.remove(&list);
        if overlap {
            w.set(list, overlapping::CLEAR, &[list])?
        } else {
            w.set(list, GuiListBox::CLEAR, &[list])?
        }
        let mut rows = Vec::new();
        for t in templates {
            let row = lists::create(w, manager, t.name)?;
            let add = if overlap { overlapping::ADD } else { GuiListBox::ADD };
            w.set(list, add, &[list, row.entry.addr(), usize::from(overlap)])?;
            rows.push(Row { key: t.key, entry: row.entry.addr(), root: row.root.addr() });
        }
        if !overlap {
            w.set(list, GuiListBox::LAYOUT, &[list])?;
            lists::restore_scroll(w, list, position)?;
            if position.is_some() {
                w.set(list, GuiListBox::LAYOUT, &[list])?
            }
        }
        let roots = rows.iter().map(|r| r.root).collect();
        self.mixed.insert(list, rows);
        Ok(roots)
    }
}

// A new holder does not yet have its final sprite size when ADD runs.
pub(super) fn format_box(w: &WidgetPass, root: usize, name: &CStr) -> Result<()> {
    let list = w.overlapping_box(root, name)?;
    w.set(list, overlapping::FORMAT, &[list])
}

pub(super) fn available(w: &WidgetPass, name: &[u8]) -> Result<bool> {
    let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?.addr();
    let templates = manager + TEMPLATES;
    game_string::with_string(w.m, name, |key| Ok(w.call(templates, FIND_TEMPLATE, &[templates, key])? != 0))
}
