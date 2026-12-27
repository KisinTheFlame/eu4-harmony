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
    Auto,
    Standard,
    Smooth,
    Grid,
    Overlap,
    NamedOverlap,
}

pub struct ListSpec<'a> {
    name: &'a [u8],
    kind: Kind,
    smooth_layout: lists::SmoothLayout,
    visible: Option<bool>,
    offset_y: i32,
    batch: bool,
    center: Option<&'a [u8]>,
}
impl<'a> ListSpec<'a> {
    pub fn list(name: &'a [u8]) -> Self {
        Self { name, smooth_layout: lists::SmoothLayout::RestoreScroll, kind: Kind::Standard, visible: None, center: None, offset_y: 0, batch: false }
    }
    /// Use the effective layout's smooth list in preference to a standard list.
    pub fn auto(name: &'a [u8]) -> Self {
        Self { kind: Kind::Auto, ..Self::list(name) }
    }
    /// Leave formatting and visibility to the enclosing window.
    pub(crate) fn overlap(name: &'a CStr) -> Self {
        Self { kind: Kind::Overlap, ..Self::list(name.to_bytes_with_nul()) }
    }
    fn resolve(&mut self, w: &WidgetPass, root: usize) -> Result<usize> {
        if self.kind == Kind::Auto {
            let at = lists::smooth(w, root, self.name)?;
            if at != 0 {
                self.kind = Kind::Smooth;
                return Ok(at);
            }
            self.kind = Kind::Standard;
        }
        match self.kind {
            Kind::Standard => {
                let at = w.listbox(root, self.name)?;
                Ok(if at != 0 && w.m.ptr(at)? == w.m.at(classes::LIST_BOX) { at } else { 0 })
            }
            Kind::Smooth => lists::smooth(w, root, self.name),
            Kind::Grid => w.grid(root, self.name),
            Kind::Overlap => {
                let name = CStr::from_bytes_with_nul(self.name).map_err(|_| "invalid overlapping box name")?;
                let at = w.overlapping_box(root, name)?;
                if at != 0 {
                    let entries = at + overlapping::ENTRIES;
                    if w.call(entries, overlapping::CONTENTS, &[entries])? == 0 {
                        return Ok(0);
                    }
                }
                Ok(at)
            }
            Kind::Auto | Kind::NamedOverlap => unreachable!(),
        }
    }
    fn show(&self, w: &WidgetPass, at: usize, visible: bool) -> Result<()> {
        match self.kind {
            Kind::Smooth => lists::smooth_visible(w, at, visible),
            Kind::Standard => w.visible(at + GuiListBox::ELEMENT, visible),
            _ => Err("unsupported list visibility".into()),
        }
    }
    pub fn smooth(name: &'a [u8]) -> Self {
        Self { kind: Kind::Smooth, ..Self::list(name) }
    }
    pub(crate) fn native_smooth(name: &'a [u8]) -> Self {
        Self { smooth_layout: lists::SmoothLayout::Native, ..Self::smooth(name) }
    }
    pub fn grid(name: &'a [u8]) -> Self {
        Self { kind: Kind::Grid, ..Self::list(name) }
    }
    /// Apply a displacement once per transition, relative to the live layout.
    pub fn offset_y(mut self, dy: i32) -> Self {
        self.offset_y = dy;
        self
    }
    /// Lay out a fixed grid only after inserting its last entry.
    pub fn batched_grid(name: &'a [u8]) -> Self {
        Self { batch: true, ..Self::grid(name) }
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
            c.borrow_mut().retire(m, at);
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
    offset_y: i32,
}
impl Container {
    fn new(at: usize, kind: Kind) -> Self {
        let native = match kind {
            Kind::Auto => unreachable!(),
            Kind::Standard => Native::List(ManagedList::new(GuiListBox::from_addr(at).unwrap())),
            Kind::Smooth => Native::Smooth(ManagedSmoothList::new(at)),
            Kind::Grid => Native::Grid,
            Kind::Overlap | Kind::NamedOverlap => Native::Overlap,
        };
        Self { native, rows: Vec::new(), next: 0, initialized: false, offset_y: 0 }
    }
    fn retire(&mut self, m: &Memory, at: usize) {
        let w = WidgetPass::new(m, &crate::on_gui_thread);
        if self.valid(&w, at) != Ok(true) {
            return;
        }
        self.retire_rows(m);
        match &mut self.native {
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

    fn update(
        &mut self,
        w: &WidgetPass,
        manager: GuiManager,
        at: usize,
        spec: &ListSpec,
        specs: &[RowSpec],
        initialize: &dyn Fn(usize, usize) -> Result<()>,
    ) -> Result<()> {
        w.check()?;
        let m = w.m;
        if self.offset_y != spec.offset_y {
            if !matches!(self.native, Native::List(_)) {
                return Err("unexpected list displacement".into());
            }
            let element = at + GuiListBox::ELEMENT;
            let mut position = [0i32; 2];
            w.call(element, GuiElement::PLACED, &[element, position.as_mut_ptr() as usize])?;
            let [x, y] = position;
            let pos = GuiPos::new(x, y.saturating_add(spec.offset_y.saturating_sub(self.offset_y)));
            w.set(at, GuiListBox::SET_POSITION, &[at, nodes::packed(pos)])?;
            self.offset_y = spec.offset_y;
        }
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
                let entries = list.update_with_template(w, manager, &keys, |i| specs[i].template, initialize)?;
                for (row, entry) in rows.iter_mut().zip(entries) {
                    row.root = entry.root.addr();
                }
            }
            Native::Smooth(list) => {
                let keys: Vec<_> = (0..rows.len()).map(|index| SmoothKey { generation: self.next, index }).collect();
                let roots = list.update_layout(w, &keys, |key| specs[key.index].template, spec.smooth_layout)?;
                for (row, &root) in rows.iter_mut().zip(roots) {
                    row.root = root;
                }
            }
            Native::Grid => {
                grid_roots(m, at)?;
                grid::CLEAR.call(m, [at])?;
                w.check()?;
                for (i, row) in rows.iter_mut().enumerate() {
                    let layout = !spec.batch || i + 1 == specs.len();
                    let Some(root) = insert_grid_entry(w, manager, &row.template, |entry| grid::ADD.call(m, [at, entry, usize::from(layout)]))? else {
                        if spec.batch {
                            return Err("cannot insert grid entry".into());
                        }
                        rows.truncate(i);
                        break;
                    };
                    row.root = root.addr();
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

/// An entry belongs to the caller until the native grid accepts it.
/// Both sequential and explicitly positioned grids use this lifetime.
fn insert_grid_entry(w: &WidgetPass, manager: GuiManager, template: &[u8], insert: impl FnOnce(usize) -> Result<usize>) -> Result<Option<GuiWindow>> {
    let m = w.m;
    game_string::with_string(m, template, |name| {
        w.check()?;
        let entry = game_heap::new(m, grid::SIZE)?;
        if entry == 0 {
            return Err("cannot allocate grid entry".into());
        }
        if let Err(error) = grid::CREATE.call(m, [entry, manager.addr(), name]) {
            game_heap::delete(m, entry, grid::SIZE)?;
            return Err(error);
        }
        let attach = || {
            let root = GuiWindow::from_addr(m.ptr(entry + grid::ROOT)?).ok_or("grid row has no live window")?;
            w.check()?;
            Ok(((insert(entry)? as u8) != 0).then_some(root))
        };
        let result = attach();
        if !matches!(result, Ok(Some(_))) {
            m.call(m.vslot(entry, 0)?, &[entry, 1])?;
        }
        w.check()?;
        result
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

impl<I> HostReconciler<I> {
    /// A separately created window may die between passes while the host survives.
    pub(crate) fn release_list(&mut self, m: &Memory, list: GuiListBox, live: bool) {
        if let Some(container) = self.tree.containers.remove(&list.addr()) {
            if live {
                container.borrow_mut().retire(m, list.addr());
            }
        }
    }
}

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
    /// The native width function belongs to standard lists only.
    pub(crate) fn list_width(&self, mut spec: ListSpec, standard: impl FnOnce(GuiListBox) -> Result<i32>) -> Result<Option<i32>> {
        let at = spec.resolve(self.w, self.root)?;
        if at == 0 {
            return Ok(None);
        }
        match spec.kind {
            Kind::Standard => standard(GuiListBox::from_addr(at).unwrap()).map(Some),
            Kind::Smooth => self.w.m.i32(at + LIST_SIZE).map(Some),
            _ => Err("expected a list box".into()),
        }
    }
    /// Hide an inactive page without replacing its rows or changing its scroll position.
    pub(crate) fn list_visible(&self, mut spec: ListSpec, show: bool) -> Result<()> {
        let at = spec.resolve(self.w, self.root)?;
        if at != 0 {
            spec.show(self.w, at, show)?;
        }
        Ok(())
    }
    pub fn rows<'t>(
        &mut self,
        spec: ListSpec,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        let mut spec = spec;
        let at = spec.resolve(self.w, self.root)?;
        if spec.center.is_some() && spec.kind != Kind::Smooth || spec.visible.is_some() && spec.kind == Kind::Grid {
            return Err("unsupported list layout".into());
        }
        self.populate(at, spec, &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(), &|_, _| Ok(()), render)
    }
    /// The page owns and sizes the surrounding row. It supplies the
    /// insertion operation for its coordinate system and retains the windows.
    pub(crate) fn grid_entry(&self, template: &[u8], insert: impl FnOnce(usize) -> Result<usize>) -> Result<GuiWindow> {
        insert_grid_entry(self.w, self.manager, template, insert)?.ok_or_else(|| "cannot insert grid entry".into())
    }
    pub(crate) fn page_grid(&mut self, at: usize, template: &[u8], count: usize, render: impl FnMut(&mut Scope<I>, usize) -> Result<()>) -> Result<()> {
        let rows: Vec<_> = (0..count).map(|i| RowSpec::new(i, template)).collect();
        self.populate(at, ListSpec::grid(b""), &rows, &|_, _| Ok(()), render)
    }
    /// Initialize new artwork before LIST_ADD. Reordering a surviving row
    /// only runs render, preserving its native images.
    pub(crate) fn initialized_list<'t>(
        &mut self,
        spec: ListSpec,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        initialize: impl Fn(&WidgetPass, usize, GuiWindow) -> Result<()>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        if spec.kind != Kind::Standard {
            return Err("expected a standard list".into());
        }
        let w = self.w;
        let at = w.listbox(self.root, spec.name)?;
        self.populate(at, spec, &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(), &|i, root| initialize(w, i, GuiWindow::from_addr(root).unwrap()), render)
    }
    pub(crate) fn list_tip(&mut self, name: &[u8], tip: TipSpec, initialize: impl FnOnce(&WidgetPass, GuiListBox) -> Result<()>) -> Result<Option<GuiListBox>> {
        let at = self.w.listbox(self.root, name)?;
        let Some(list) = GuiListBox::from_addr(at) else { return Ok(None) };
        self.tip(at + GuiListBox::ELEMENT, tip);
        if !self.tree.containers.contains_key(&at) {
            initialize(self.w, list)?;
        }
        Ok(Some(list))
    }
    /// A replaced definition invalidates even equal bindings at reused addresses.
    pub(crate) fn retire_list(&mut self, name: &[u8]) -> Result<()>
    where
        I: Clone + Eq,
    {
        let at = self.w.listbox(self.root, name)?;
        self.buttons.clear();
        if let Some(c) = self.tree.containers.get(&at) {
            let mut c = c.borrow_mut();
            let Container { native, rows, .. } = &mut *c;
            let Native::List(list) = native else { return Err("expected a standard list".into()) };
            list.check(self.w.m)?;
            for row in rows.drain(..) {
                row.tree.retire(self.w.m);
            }
            list.retire(self.w.m)?;
        }
        self.tree.containers.remove(&at);
        Ok(())
    }
    pub(crate) fn clear_list(&mut self, mut spec: ListSpec) -> Result<()> {
        let at = spec.resolve(self.w, self.root)?;
        if let Some(container) = self.tree.containers.remove(&at) {
            container.borrow_mut().retire(self.w.m, at);
        }
        Ok(())
    }
    /// Ledger columns allocate their own boxes and set the width before formatting.
    pub(crate) fn group_at<'t>(
        &mut self,
        at: usize,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        self.populate(
            at,
            ListSpec { kind: Kind::Overlap, ..ListSpec::list(b"") },
            &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(),
            &|_, _| Ok(()),
            render,
        )?;
        if at != 0 {
            self.w.set(at, overlapping::FORMAT, &[at])?;
        }
        Ok(())
    }
    pub fn group<'t>(
        &mut self,
        name: &CStr,
        rows: impl IntoIterator<Item = RowSpec<'t>>,
        render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
        let at = self.w.overlapping_box(self.root, name)?;
        self.populate(
            at,
            ListSpec { kind: Kind::NamedOverlap, ..ListSpec::list(name.to_bytes()) },
            &rows.into_iter().take(LIMIT + 1).collect::<Vec<_>>(),
            &|_, _| Ok(()),
            render,
        )
    }
    fn populate(
        &mut self,
        at: usize,
        spec: ListSpec,
        rows: &[RowSpec],
        initialize: &dyn Fn(usize, usize) -> Result<()>,
        mut render: impl FnMut(&mut Scope<I>, usize) -> Result<()>,
    ) -> Result<()> {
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
        c.update(self.w, self.manager, at, &spec, rows, initialize)?;
        if spec.kind == Kind::NamedOverlap {
            if self.w.m.u8(at + GuiElement::VISIBLE)? != 0 {
                self.w.visible(at, true)?;
            } else {
                self.w.set(at, overlapping::FORMAT, &[at])?;
            }
        }
        if let Some(anchor) = spec.center.filter(|_| !c.rows.is_empty()) {
            center_mechanics(self.w, at, anchor)?;
        }
        if let Some(visible) = spec.visible {
            spec.show(self.w, at, visible)?;
            if !visible {
                return Ok(());
            }
        }
        for (i, row) in c.rows.iter_mut().enumerate() {
            render(&mut Scope { root: row.root, buttons: self.buttons, tree: &mut row.tree, targets: self.targets, ..*self }, i)?;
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
            self.populate(at, ListSpec { kind: Kind::Overlap, ..ListSpec::list(b"") }, &rows, &|_, _| Ok(()), |row, i| render(row, &group[i]))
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
