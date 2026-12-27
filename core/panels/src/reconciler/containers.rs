//! The native list owns its entries. Each entry owns the state of all
//! containers below its window, including those inside a subwindow.
use super::*;
use crate::lists::{self, ManagedList, ManagedSmoothList};
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::{
    containers, game_heap, game_string, hooked_memory,
    objects::{
        gui::{classes, grid, overlapping, positions},
        list, GuiElement, GuiListBox, GuiListEntry,
    },
    points::GameFunction,
};
use std::{
    cell::RefCell,
    ffi::CString,
    rc::{Rc, Weak},
};

const LIMIT: usize = 4096;
const ROWS_SIZE: GameFunction<2> = GameFunction::at(0x13b3850);
const LIST_SIZE: usize = 0x270;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(ROWS_SIZE, "40 56 57 41 56 48 83 ec 20 83 b9 f0 00 00 00 00", "Measure government mechanic rows"),
        Point::keep(0x13b59b5, "48 8b 87 70 02 00 00", "Government mechanics list size").uses(&[LIST_SIZE]),
        Point::keep(0x13b5a99, "8b 83 e0 00 00 00 89 45 67 8b 83 e4 00 00 00", "Government mechanics list anchor").uses(&[positions::VALUE]),
        Point::method(classes::SMOOTH_LIST_BOX, GuiListBox::SET_POSITION, 0x1584c10, "Place the government mechanics list"),
        Point::replace_hook(0xf2be50, "48 89 74 24 10 57 48 83 ec 20", "release projected grid entries on native detach", &DETACH),
        Point::keep(0xf36a9e, "ff 90 78 02 00 00", "Clear a government modifier box").uses(&[overlapping::CLEAR]),
        Point::keep(0xf37142, "ff 90 60 02 00 00", "Add a government modifier entry").uses(&[overlapping::ADD]),
    ]
}

pub(super) fn centered(anchor: GuiPos, viewport: i32, content: i32) -> GuiPos {
    let [x, y] = anchor.xy();
    // Each height is halved separately in the native layout.
    GuiPos::new(x, y + (viewport / 2 - content / 2).max(0))
}

fn center_mechanics(w: &WidgetPass, list: usize, anchor_name: &[u8]) -> Result<()> {
    let definition = crate::development::rows::template(w, anchor_name)?;
    if definition == 0 {
        return Ok(());
    }
    let origin = w.m.u64(definition + positions::VALUE)?;
    let anchor = GuiPos::new(origin as i32, (origin >> 32) as i32);
    let viewport = (w.m.u64(list + LIST_SIZE)? >> 32) as i32;
    let mut size = [0i32; 2];
    ROWS_SIZE.call(w.m, [list, size.as_mut_ptr() as usize])?;
    w.set(list, GuiListBox::SET_POSITION, &[list, nodes::packed(centered(anchor, viewport, size[1]))])
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Standard,
    Smooth,
    Grid,
    Overlap,
}

pub struct ListSpec<'a> {
    name: &'a [u8],
    kind: Kind,
    visible: Option<bool>,
    center: Option<&'a [u8]>,
}
impl<'a> ListSpec<'a> {
    pub fn list(name: &'a [u8]) -> Self {
        Self { name, kind: Kind::Standard, visible: None, center: None }
    }
    pub fn smooth(name: &'a [u8]) -> Self {
        Self { kind: Kind::Smooth, ..Self::list(name) }
    }
    pub fn grid(name: &'a [u8]) -> Self {
        Self { kind: Kind::Grid, ..Self::list(name) }
    }
    pub fn visible(mut self, show: bool) -> Self {
        self.visible = Some(show);
        self
    }
    pub fn centered(mut self, anchor: &'a [u8]) -> Self {
        self.center = Some(anchor);
        self
    }
}

pub struct RowSpec<'a> {
    key: usize,
    template: &'a [u8],
    slot: u64,
}
impl<'a> RowSpec<'a> {
    pub fn new(key: usize, template: &'a [u8]) -> Self {
        Self { key, template, slot: 0 }
    }
    pub fn slot(mut self, signature: u64) -> Self {
        self.slot = signature;
        self
    }
}

#[derive(Default)]
pub(super) struct Tree {
    containers: BTreeMap<usize, Rc<RefCell<Container>>>,
}
impl Tree {
    pub(super) fn retire(self, m: &Memory) {
        for (at, c) in self.containers {
            let mut c = c.borrow_mut();
            let w = WidgetPass::new(m, &crate::on_gui_thread);
            if c.valid(&w, at) != Ok(true) {
                continue;
            }
            c.retire_rows(m);
            match &mut c.native {
                Native::List(list) => {
                    let _ = list.retire(m);
                }
                Native::Smooth(list) => {
                    let _ = std::mem::replace(list, ManagedSmoothList::new(at)).retire(m);
                }
                Native::Grid => {
                    let _ = grid::CLEAR.call(m, [at]);
                }
                Native::Overlap => {
                    let _ = w.set(at, overlapping::CLEAR, &[at]);
                }
            }
        }
    }
}

struct Row {
    template: Box<[u8]>,
    key: usize,
    slot: u64,
    token: usize,
    root: usize,
    tree: Tree,
}
impl Row {
    fn matches(&self, r: &RowSpec) -> bool {
        self.key == r.key && self.slot == r.slot && *self.template == *r.template
    }
}

#[derive(Clone, Copy, Eq, Hash, PartialEq)]
struct SmoothKey {
    generation: usize,
    index: usize,
}
enum Native {
    List(ManagedList<usize>),
    Smooth(ManagedSmoothList<SmoothKey>),
    Grid,
    Overlap,
}
struct Container {
    native: Native,
    rows: Vec<Row>,
    next: usize,
    initialized: bool,
}
impl Container {
    fn new(at: usize, kind: Kind) -> Self {
        let native = match kind {
            Kind::Standard => Native::List(ManagedList::new(GuiListBox::from_addr(at).unwrap())),
            Kind::Smooth => Native::Smooth(ManagedSmoothList::new(at)),
            Kind::Grid => Native::Grid,
            Kind::Overlap => Native::Overlap,
        };
        Self { native, rows: Vec::new(), next: 0, initialized: false }
    }
    fn retire_rows(&mut self, m: &Memory) {
        for r in self.rows.drain(..) {
            r.tree.retire(m);
        }
    }
    fn valid(&self, w: &WidgetPass, at: usize) -> Result<bool> {
        let m = w.m;
        match &self.native {
            Native::List(list) => Ok(list.check(m).is_ok()),
            Native::Smooth(list) => Ok(m.ptr(at)? == m.at(classes::SMOOTH_LIST_BOX) && list.matches(m)?),
            Native::Grid => Ok(grid_roots(m, at)?.into_iter().eq(self.rows.iter().map(|r| r.root))),
            Native::Overlap => {
                if m.ptr(at)? != m.at(classes::OVERLAPPING_BOX) {
                    return Ok(false);
                }
                let interface = at + overlapping::ENTRIES;
                let head = w.call(interface, overlapping::CONTENTS, &[interface])?;
                if head == 0 {
                    return Ok(self.rows.is_empty());
                }
                let mut node = m.ptr(head)?;
                for row in &self.rows {
                    let entry = if node == 0 { 0 } else { m.ptr(node)? };
                    if entry == 0 || m.ptr(entry + GuiListEntry::WINDOW)? != row.root {
                        return Ok(false);
                    }
                    node = m.ptr(node + overlapping::NEXT)?;
                }
                Ok(node == 0)
            }
        }
    }

    fn update(&mut self, w: &WidgetPass, manager: GuiManager, at: usize, specs: &[RowSpec]) -> Result<()> {
        w.check()?;
        let m = w.m;
        let attached = self.initialized && self.valid(w, at)?;
        if attached && self.rows.len() == specs.len() && self.rows.iter().zip(specs).all(|(r, s)| r.matches(s)) {
            return Ok(());
        }
        if specs.len() > LIMIT || specs.iter().map(|s| s.key).collect::<BTreeSet<_>>().len() != specs.len() {
            return Err("too many panel rows or duplicate keys".into());
        }
        if !attached && matches!(self.native, Native::Smooth(_)) {
            // Never clear derived rows owned by a native page.
            if m.ptr(at)? != m.at(classes::SMOOTH_LIST_BOX) {
                return Err("unexpected smooth list".into());
            }
            for node in containers::chain(m, m.ptr(at + lists::SMOOTH_FIRST)?, list::NEXT, LIMIT)? {
                let entry = m.ptr(node)?.checked_sub(lists::ENTRY_INTERFACE).ok_or("invalid smooth entry")?;
                if m.ptr(entry)? != m.at(lists::SMOOTH_ROW) {
                    return Err("native smooth rows still attached".into());
                }
            }
        }
        if self.initialized && !attached {
            // An outside clear already destroyed the children. Never walk
            // their pointers, or take over a replacement list with live rows.
            if let Native::List(list) = &mut self.native {
                if m.ptr(at + GuiListBox::ROWS)? != 0 {
                    return Err("list entries replaced".into());
                }
                *list = ManagedList::new(GuiListBox::from_addr(at).unwrap());
            }
            self.rows.clear();
        }
        self.initialized = false;
        let mut old: BTreeMap<_, _> = self.rows.drain(..).map(|r| (r.key, r)).collect();
        let mut rows = Vec::with_capacity(specs.len());
        for s in specs {
            if matches!(self.native, Native::List(_)) && old.get(&s.key).is_some_and(|r| r.matches(s)) {
                rows.push(old.remove(&s.key).unwrap());
            } else {
                self.next += 1;
                rows.push(Row { key: s.key, template: s.template.into(), slot: s.slot, token: self.next, root: 0, tree: Tree::default() });
            }
        }
        // Smooth lists and grids clear the entire collection. Fixed lists
        // keep matching entries (and their nested lists) even on reorder.
        for r in old.into_values() {
            r.tree.retire(m);
        }
        w.check()?;
        match &mut self.native {
            Native::List(list) => {
                let keys: Vec<_> = rows.iter().map(|r| r.token).collect();
                let entries = list.update_with_template(w, manager, &keys, |i| specs[i].template, |_, _| Ok(()))?;
                for (row, entry) in rows.iter_mut().zip(entries) {
                    row.root = entry.root.addr();
                }
            }
            Native::Smooth(list) => {
                let keys: Vec<_> = (0..rows.len()).map(|index| SmoothKey { generation: self.next, index }).collect();
                let roots = list.update_with_template(w, &keys, |key| specs[key.index].template)?;
                for (row, &root) in rows.iter_mut().zip(roots) {
                    row.root = root;
                }
            }
            Native::Grid => {
                grid_roots(m, at)?;
                grid::CLEAR.call(m, [at])?;
                w.check()?;
                for (i, row) in rows.iter_mut().enumerate() {
                    let Some(root) = add_grid(w, at, manager, &row.template)? else {
                        rows.truncate(i);
                        break;
                    };
                    row.root = root;
                }
            }
            Native::Overlap => {
                w.set(at, overlapping::CLEAR, &[at])?;
                for row in &mut rows {
                    let entry = lists::create(w, manager.addr(), &row.template)?;
                    w.set(at, overlapping::ADD, &[at, entry.entry.addr(), 1])?;
                    row.root = entry.root.addr();
                }
            }
        }
        self.rows = rows;
        self.initialized = true;
        Ok(())
    }
}

fn grid_roots(m: &Memory, at: usize) -> Result<Vec<usize>> {
    if m.ptr(at)? != m.at(classes::GRID_BOX) {
        return Err("unexpected panel grid".into());
    }
    let start = m.ptr(at + grid::ENTRIES)?;
    let n = containers::span(start, m.ptr(at + grid::END)?, 8, LIMIT)?;
    (0..n)
        .map(|i| {
            let entry = m.ptr(start + 8 * i)?;
            if m.ptr(entry)? != m.at(classes::GRID_ENTRY) {
                return Err("native grid rows still attached".into());
            }
            m.ptr(entry + grid::ROOT)
        })
        .collect()
}

fn add_grid(w: &WidgetPass, at: usize, manager: GuiManager, template: &[u8]) -> Result<Option<usize>> {
    let m = w.m;
    game_string::with_string(m, template, |name| {
        let row = game_heap::new(m, grid::SIZE)?;
        if let Err(e) = grid::CREATE.call(m, [row, manager.addr(), name]) {
            game_heap::delete(m, row, grid::SIZE)?;
            return Err(e);
        }
        let root = m.ptr(row + grid::ROOT)?;
        if root == 0 || w.check().is_err() {
            m.call(m.vslot(row, 0)?, &[row, 1])?;
            return Err("grid row has no live window".into());
        }
        if grid::ADD.call(m, [at, row, 1])? as u8 == 0 {
            m.call(m.vslot(row, 0)?, &[row, 1])?;
            return Ok(None);
        }
        w.check()?;
        Ok(Some(root))
    })
}

// The native detach only hides derived rows and forgets the vector. Our
// base entries have no second owner. Keep weak references for this call.
thread_local! {
    static GRIDS:RefCell<BTreeMap<usize,Weak<RefCell<Container>>>>=const{RefCell::new(BTreeMap::new())};
}
pub(super) fn detach(m: &Memory, at: usize) -> bool {
    let Some(c) = GRIDS.with_borrow(|g| g.get(&at).and_then(Weak::upgrade)) else { return false };
    let Ok(mut c) = c.try_borrow_mut() else { return false };
    if c.rows.is_empty() || c.valid(&WidgetPass::new(m, &crate::on_gui_thread), at) != Ok(true) {
        return false;
    }
    c.retire_rows(m);
    grid::CLEAR.call(m, [at]).is_ok()
}
replace_hook! { DETACH(ctx) => {
    if crate::ordered_mode() && crate::on_gui_thread() && detach(&hooked_memory(),ctx.rcx) {
        return Replace::Return;
    }
    Replace::Original
}}

impl<I> Scope<'_, '_, I> {
    /// Native identity stays in the host. Label nodes only carry a value revision.
    pub(crate) fn text_source(&mut self, owner: usize, definition: usize) {
        self.text_source = Some((owner, definition));
    }
    pub fn list(
        &mut self,
        name: &[u8],
        template: &[u8],
        keys: impl IntoIterator<Item = usize>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        self.rows(ListSpec::list(name), keys.into_iter().map(|k| RowSpec::new(k, template)), render)
    }
    pub fn rows<'t>(
        &mut self,
        spec: ListSpec,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        let at = match spec.kind {
            Kind::Standard => self.w.listbox(self.root, spec.name)?,
            Kind::Smooth => lists::smooth(self.w, self.root, spec.name)?,
            Kind::Grid => self.w.grid(self.root, spec.name)?,
            Kind::Overlap => unreachable!(),
        };
        if spec.center.is_some() && spec.kind != Kind::Smooth || spec.visible.is_some() && spec.kind == Kind::Grid {
            return Err("unsupported list layout".into());
        }
        self.populate(at, spec, &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(), render)
    }
    pub(crate) fn page_grid(&mut self, at: usize, template: &[u8], count: usize, render: impl FnMut(&mut Scope<I>, usize) -> Result<()>) -> Result<()> {
        let rows: Vec<_> = (0..count).map(|i| RowSpec::new(i, template)).collect();
        self.populate(at, ListSpec::grid(b""), &rows, render)
    }
    fn populate(&mut self, at: usize, spec: ListSpec, rows: &[RowSpec], mut render: impl FnMut(&mut Scope<I>, usize) -> Result<()>) -> Result<()> {
        if at == 0 {
            return Ok(());
        }
        let cell = self.tree.containers.entry(at).or_insert_with(|| {
            let cell = Rc::new(RefCell::new(Container::new(at, spec.kind)));
            if spec.kind == Kind::Grid {
                GRIDS.with_borrow_mut(|g| {
                    g.retain(|_, v| v.strong_count() != 0);
                    g.insert(at, Rc::downgrade(&cell));
                });
            }
            cell
        });
        let mut c = cell.borrow_mut();
        c.update(self.w, self.manager, at, rows)?;
        if let Some(anchor) = spec.center.filter(|_| !c.rows.is_empty()) {
            center_mechanics(self.w, at, anchor)?;
        }
        if let Some(visible) = spec.visible {
            self.w.visible(at + GuiListBox::ELEMENT, visible)?;
            if !visible {
                return Ok(());
            }
        }
        for (i, row) in c.rows.iter_mut().enumerate() {
            render(&mut Scope { root: row.root, tree: &mut row.tree, targets: self.targets, ..*self }, i)?;
        }
        Ok(())
    }
    pub fn overlapping<'t, T>(
        &mut self,
        prefix: &str,
        per_box: usize,
        items: &'t [T],
        spec: impl Fn(usize, &'t T) -> RowSpec<'t>,
        mut render: impl FnMut(&mut Scope<I>, &T) -> Result<()>,
    ) -> Result<()> {
        let w = self.w;
        chunked(w, self.root, prefix, per_box, items, |at, group| {
            let rows: Vec<_> = group.iter().enumerate().map(|(i, t)| spec(i, t)).collect();
            self.populate(at, ListSpec { kind: Kind::Overlap, ..ListSpec::list(b"") }, &rows, |row, i| render(row, &group[i]))
        })
    }
}

pub(crate) fn chunked<'t, T>(
    w: &WidgetPass,
    root: usize,
    prefix: &str,
    per_box: usize,
    items: &'t [T],
    mut fill: impl FnMut(usize, &'t [T]) -> Result<()>,
) -> Result<()> {
    if per_box == 0 || per_box > LIMIT {
        return Err("invalid overlapping box capacity".into());
    }
    let mut groups = items.chunks(per_box);
    for index in 1..=LIMIT {
        let name = CString::new(format!("{prefix}{index}")).map_err(|_| "invalid box name")?;
        let at = w.overlapping_box(root, &name)?;
        if at == 0 {
            break;
        }
        let group = groups.next().unwrap_or_default();
        fill(at, group)?;
        if !group.is_empty() {
            w.set(at, overlapping::FORMAT, &[at])?;
            if w.m.u8(at + GuiElement::VISIBLE)? != 0 {
                w.visible(at, true)?;
            }
        }
    }
    Ok(())
}
