//! Fixed and smooth list boxes. Native rows retain their original owner.
//! Only entries constructed here can be reused or destroyed by this list.
use super::{on_gui_thread, panel_bus, widgets::WidgetPass, BindingLifetime};
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_heap, game_string,
    memory::Memory,
    objects::{
        gui::{classes, functions},
        list, GuiListBox, GuiListEntry, GuiManager, GuiWindow,
    },
    points::{GameFunction, Point},
};
use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

const MAX_ROWS: usize = 4096;
pub(super) const ENTRY_INTERFACE: usize = 0x38;
pub(super) const HIDE_ENTRY: usize = 0x60;
pub(super) const DETACH: GameFunction<1> = GameFunction::at(0x1532310);
pub(super) const SCROLLBAR: usize = 0x1e8;
pub(super) const SLIDER: usize = 0xc8;
pub(super) const VALUE: usize = 0x424;

use classes::SMOOTH_LIST_BOX as SMOOTH;
pub(super) const SMOOTH_ROW: usize = 0x1d96508;
pub(super) const SMOOTH_NEW: GameFunction<3> = GameFunction::at(0x1582ae0);
pub(super) const SMOOTH_ADD: GameFunction<3> = GameFunction::at(0x1583c30);
pub(super) const SMOOTH_CLEAR: GameFunction<1> = GameFunction::at(0x1584340);
pub(super) const SMOOTH_FIRST: usize = 0xe0;
pub(super) const SMOOTH_SNAP: usize = 0x41;
pub(super) const SMOOTH_WINDOW: usize = 0x60;
pub(super) const SMOOTH_SIZE: usize = 0x68;
pub(super) const FIND_SMOOTH: usize = 0x1a0;

const SMOOTH_SHOW: usize = 0xa0;
const SMOOTH_HIDE: usize = 0xa8;
const SMOOTH_SCROLLBAR: usize = 0x230;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::WINDOW, FIND_SMOOTH, 0x1548490, "smooth list lookup"),
        Point::keep(0x158310c, "48 8d 05 bd 36 81 00 48 89 06", "smooth list class").uses(&[SMOOTH]),
        Point::method(SMOOTH, GuiListBox::ADD, SMOOTH_ADD.rva(), "add smooth row"),
        Point::method(SMOOTH, GuiListBox::CLEAR, SMOOTH_CLEAR.rva(), "clear smooth rows"),
        Point::method(SMOOTH_ROW, 0, 0x1582be0, "destroy smooth row"),
        Point::keep(SMOOTH_NEW, "48 89 5c 24 18 48 89 74 24 20 48 89 4c 24 08", "create smooth entry"),
        Point::keep(0x1582b80, "48 89 43 60", "smooth entry window").uses(&[SMOOTH_WINDOW]),
        Point::keep(0x1058e1d, "41 c6 47 41 01", "snap smooth entry to initial position").uses(&[SMOOTH_SNAP]),
        Point::keep(0xf28072, "b9 68 00 00 00", "smooth entry allocation").uses(&[SMOOTH_SIZE]),
        Point::keep(0x1583cba, "48 89 83 e0 00 00 00", "smooth list head").uses(&[SMOOTH_FIRST]),
        Point::keep(0x1583c72, "48 8d 7e 38", "smooth entry interface").uses(&[ENTRY_INTERFACE]),
        Point::method(SMOOTH, SMOOTH_SHOW, 0x1583a60, "show smooth list"),
        Point::method(SMOOTH, SMOOTH_HIDE, 0x1583b30, "hide smooth list"),
        Point::keep(0x1583ad2, "48 8b 8f 30 02 00 00", "smooth scrollbar").uses(&[SMOOTH_SCROLLBAR]),
        Point::method(classes::LIST_BOX, GuiListBox::ADD, functions::LIST_ADD.rva(), "Add a standard list entry"),
        Point::method(classes::LIST_BOX, GuiListBox::CLEAR, functions::LIST_CLEAR.rva(), "Clear standard list entries"),
    ]
}

pub struct NewRow {
    pub entry: GuiListEntry,
    pub root: GuiWindow,
}

pub fn create(pass: &WidgetPass, manager: usize, template: &[u8]) -> Result<NewRow> {
    let m = pass.m;
    game_string::with_string(m, template, |name| {
        pass.check()?;
        let entry = GuiListEntry::from_addr(game_heap::new(m, GuiListEntry::SIZE)?).ok_or("cannot allocate list entry")?;
        if let Err(error) = functions::LIST_ENTRY.call(m, [entry.addr(), manager, name]) {
            game_heap::delete(m, entry.addr(), GuiListEntry::SIZE)?;
            return Err(error);
        }
        match pass.check().and_then(|()| entry.window(m)?.ok_or_else(|| "missing list row template".into())) {
            Ok(root) => Ok(NewRow { entry, root }),
            Err(error) => {
                destroy(m, entry.addr());
                Err(error)
            }
        }
    })
}

pub(super) fn destroy(m: &Memory, entry: usize) {
    let interface = entry + ENTRY_INTERFACE;
    if let Ok(destroy) = m.vslot(interface, 0) {
        let _ = m.call(destroy, &[interface, 1]);
    }
}

pub(super) fn detach_native(pass: &WidgetPass, list: usize) -> Result<()> {
    let m = pass.m;
    let first = m.ptr(list + GuiListBox::ROWS)?;
    for node in eu4_harmony_core_native::containers::chain(m, first, list::NEXT, MAX_ROWS)? {
        let interface = m.ptr(node)?;
        pass.set(interface, HIDE_ENTRY, &[interface])?;
    }
    DETACH.call(m, [list])?;
    pass.check()
}

pub(super) fn scroll_position(m: &Memory, list: usize) -> Result<Option<f32>> {
    scroll_value(m, list + SCROLLBAR)
}
fn scroll_value(m: &Memory, field: usize) -> Result<Option<f32>> {
    let bar = m.ptr(field)?;
    (bar != 0).then(|| m.u32(bar + SLIDER + VALUE).map(f32::from_bits)).transpose()
}

pub(super) fn restore_scroll(pass: &WidgetPass, list: usize, position: Option<f32>) -> Result<()> {
    restore_value(pass, list + SCROLLBAR, position)
}
fn restore_value(pass: &WidgetPass, field: usize, position: Option<f32>) -> Result<()> {
    let Some(value) = position else { return Ok(()) };
    pass.check()?;
    let bar = pass.m.ptr(field)?;
    if bar != 0 {
        let slider = bar + SLIDER;
        // The scrollbar value setter checked by interaction::scroll clamps
        // against the new range. Suppress notification until layout finishes.
        let method = pass.m.vslot(slider, 0x38)?;
        if method == 0 {
            return Err("missing scrollbar setter".into());
        }
        // SAFETY: The value interface takes XMM1 and the notification flag in R9B.
        unsafe {
            let set: unsafe extern "C" fn(usize, f32, usize, u8) = std::mem::transmute(method);
            set(slider, value, 0, 0);
        }
        pass.check()?;
    }
    Ok(())
}

pub(super) fn smooth(pass: &WidgetPass, window: usize, name: &[u8]) -> Result<usize> {
    if window == 0 {
        return Ok(0);
    }
    let at = game_string::with_string(pass.m, name, |n| pass.call(window, FIND_SMOOTH, &[window, n]))?;
    Ok(if at != 0 && pass.m.ptr(at)? == pass.m.at(SMOOTH) { at } else { 0 })
}
pub(super) fn smooth_visible(pass: &WidgetPass, at: usize, show: bool) -> Result<()> {
    pass.set(at, if show { SMOOTH_SHOW } else { SMOOTH_HIDE }, &[at])
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SmoothLayout {
    RestoreScroll,
    Native,
}

pub(super) struct ManagedSmoothList<K> {
    at: usize,
    keys: Vec<K>,
    roots: Vec<usize>,
}
impl<K: Copy + Eq + Hash> ManagedSmoothList<K> {
    pub fn new(at: usize) -> Self {
        Self { at, keys: Vec::new(), roots: Vec::new() }
    }
    pub(super) fn matches(&self, m: &Memory) -> Result<bool> {
        let mut node = m.ptr(self.at + SMOOTH_FIRST)?;
        for &root in &self.roots {
            if node == 0 {
                return Ok(false);
            }
            let row = m.ptr(node)?.checked_sub(ENTRY_INTERFACE).ok_or("invalid smooth row")?;
            if m.ptr(row)? != m.at(SMOOTH_ROW) || m.ptr(row + SMOOTH_WINDOW)? != root {
                return Ok(false);
            }
            node = m.ptr(node + list::NEXT)?;
        }
        Ok(node == 0)
    }
    pub fn update(&mut self, pass: &WidgetPass, template: &[u8], keys: &[K]) -> Result<&[usize]> {
        self.update_with_template(pass, keys, |_| template)
    }

    /// A row's key must identify its template as well as its target.
    pub fn update_with_template<'a>(&mut self, pass: &WidgetPass, keys: &[K], template: impl Fn(K) -> &'a [u8]) -> Result<&[usize]> {
        self.update_layout(pass, keys, template, SmoothLayout::RestoreScroll)
    }

    /// Native layout leaves the scroll position and entry animation to CLEAR and ADD.
    pub(super) fn update_layout<'a>(&mut self, pass: &WidgetPass, keys: &[K], template: impl Fn(K) -> &'a [u8], layout: SmoothLayout) -> Result<&[usize]> {
        let m = pass.m;
        pass.check()?;
        if !on_gui_thread() || m.ptr(self.at)? != m.at(SMOOTH) {
            return Err("invalid smooth list owner".into());
        }
        if self.keys == keys && self.roots.len() == keys.len() && self.matches(m)? {
            return Ok(&self.roots);
        }
        if keys.len() > MAX_ROWS || keys.iter().collect::<HashSet<_>>().len() != keys.len() {
            return Err("too many smooth rows or duplicate keys".into());
        }
        let manager = GuiManager::current(m)?.ok_or("no GUI manager")?;
        let field = self.at + SMOOTH_SCROLLBAR;
        let position = match layout {
            SmoothLayout::RestoreScroll => scroll_value(m, field)?,
            SmoothLayout::Native => None,
        };
        self.keys.clear();
        self.roots.clear();
        SMOOTH_CLEAR.call(m, [self.at])?;
        pass.check()?;
        for &key in keys {
            game_string::with_string(m, template(key), |name| {
                let row = game_heap::new(m, SMOOTH_SIZE)?;
                if let Err(e) = SMOOTH_NEW.call(m, [row, manager.addr(), name]) {
                    game_heap::delete(m, row, SMOOTH_SIZE)?;
                    return Err(e);
                }
                let root = (|| {
                    pass.check()?;
                    let root = m.ptr(row + SMOOTH_WINDOW)?;
                    if root == 0 {
                        return Err("missing smooth row window".into());
                    }
                    if layout == SmoothLayout::RestoreScroll {
                        m.write(row + SMOOTH_SNAP, &[1])?;
                    }
                    SMOOTH_ADD.call(m, [self.at, row, 1])?;
                    Ok(root)
                })();
                match root {
                    Ok(root) => self.roots.push(root),
                    Err(e) => {
                        m.call(m.vslot(row, 0)?, &[row, 1])?;
                        return Err(e);
                    }
                }
                pass.check()
            })?;
        }
        restore_value(pass, field, position)?;
        self.keys.extend_from_slice(keys);
        Ok(&self.roots)
    }
    pub fn retire(self, m: &Memory) -> Result<()> {
        if on_gui_thread() && m.ptr(self.at)? == m.at(SMOOTH) && self.matches(m)? {
            SMOOTH_CLEAR.call(m, [self.at])?;
        }
        Ok(())
    }
}

pub struct ManagedRow<K> {
    pub key: K,
    pub root: GuiWindow,
    pub lifetime: BindingLifetime,
    entry: GuiListEntry,
}

/// One live control. Each key keeps its windowType while it lives. Retire it before its
/// owner destroys the native list, including on world reset.
pub struct ManagedList<K> {
    list: GuiListBox,
    owned: bool,
    rows: Vec<ManagedRow<K>>,
}

struct Detached<'a, K> {
    m: &'a Memory,
    rows: HashMap<K, ManagedRow<K>>,
}

impl<K> Drop for Detached<'_, K> {
    fn drop(&mut self) {
        for row in self.rows.values() {
            panel_bus().invalidate_binding(row.lifetime);
            destroy(self.m, row.entry.addr());
        }
    }
}

impl<K: Copy + Eq + Hash> ManagedList<K> {
    pub fn new(list: GuiListBox) -> Self {
        Self { list, owned: false, rows: Vec::new() }
    }

    pub(super) fn check(&self, m: &Memory) -> Result<()> {
        if !on_gui_thread() || m.ptr(self.list.addr())? != m.at(classes::LIST_BOX) {
            return Err("expected a standard list box on the GUI thread".into());
        }
        // A native clear may have destroyed our entries since the last pass.
        if self.owned {
            let mut node = self.list.rows(m)?;
            for row in &self.rows {
                if node == 0 || m.ptr(node)? != row.entry.addr() + ENTRY_INTERFACE {
                    return Err("list entries replaced".into());
                }
                node = m.ptr(node + list::NEXT)?;
            }
            if node != 0 {
                return Err("unexpected native list entries".into());
            }
        }
        Ok(())
    }

    pub fn update(&mut self, pass: &WidgetPass, manager: GuiManager, template: &[u8], keys: &[K]) -> Result<&[ManagedRow<K>]> {
        self.update_with_template(pass, manager, keys, |_| template, |_, _| Ok(()))
    }

    /// Choose a template and initialize artwork only for newly built entries.
    /// Both functions receive the index in the current display order.
    pub fn update_with_template<'a>(
        &mut self,
        pass: &WidgetPass,
        manager: GuiManager,
        keys: &[K],
        template: impl Fn(usize) -> &'a [u8],
        initialize: impl Fn(usize, usize) -> Result<()>,
    ) -> Result<&[ManagedRow<K>]> {
        pass.check()?;
        let m = pass.m;
        let list = self.list.addr();
        self.check(m)?;
        if self.owned && self.rows.iter().map(|row| row.key).eq(keys.iter().copied()) {
            return Ok(&self.rows);
        }
        if keys.len() > MAX_ROWS || keys.iter().collect::<HashSet<_>>().len() != keys.len() {
            return Err("too many list rows or duplicate keys".into());
        }
        let position = scroll_position(m, list)?;
        if self.owned {
            DETACH.call(m, [list])?;
        } else {
            detach_native(pass, list)?;
            self.owned = true;
        }
        let mut detached = Detached { m, rows: self.rows.drain(..).map(|row| (row.key, row)).collect() };
        for (index, &key) in keys.iter().enumerate() {
            pass.check()?;
            if let std::collections::hash_map::Entry::Vacant(slot) = detached.rows.entry(key) {
                let NewRow { entry, root } = create(pass, manager.addr(), template(index))?;
                slot.insert(ManagedRow { key, root, lifetime: panel_bus().next_binding_lifetime(), entry });
                initialize(index, root.addr())?;
            }
            pass.check()?;
            let row = &detached.rows[&key];
            functions::LIST_ADD.call(m, [list, row.entry.addr(), 0])?;
            self.rows.push(detached.rows.remove(&key).unwrap());
        }
        drop(detached);
        // LIST_ADD with layout disabled leaves the old range until LAYOUT.
        pass.set(list, GuiListBox::LAYOUT, &[list])?;
        if position.is_some() {
            restore_scroll(pass, list, position)?;
            pass.set(list, GuiListBox::LAYOUT, &[list])?;
        }
        Ok(&self.rows)
    }

    pub fn retire(&mut self, m: &Memory) -> Result<()> {
        if self.owned {
            self.check(m)?;
            functions::LIST_CLEAR.call(m, [self.list.addr()])?;
            self.owned = false;
            for row in std::mem::take(&mut self.rows) {
                panel_bus().invalidate_binding(row.lifetime);
            }
        }
        Ok(())
    }

    pub fn reset(&mut self, m: &Memory) -> Result<()> {
        self.retire(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_publication_lock;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };
    use std::cell::Cell;

    thread_local! {
        static NEXT: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn smooth_rows_keep_windows_until_the_keys_change_and_recover_scroll() {
        // Keep the test marker in the unused bytes before the window pointer.
        const TEMPLATE_INITIAL: usize = SMOOTH_WINDOW - 1;
        extern "C" fn allocate(size: usize) -> usize {
            NEXT.replace(NEXT.get() + size)
        }
        extern "C" fn build(entry: usize, methods: usize, template: usize) {
            unsafe {
                (entry as *mut usize).write(methods);
                ((entry + SMOOTH_WINDOW) as *mut usize).write(entry);
                // The test's two short template names are inline.
                ((entry + TEMPLATE_INITIAL) as *mut u8).write((template as *const u8).read());
            }
        }
        extern "C" fn add(list: usize, entry: usize, _: usize) {
            // Keep the test node inside the row, after its method table.
            unsafe {
                let mut next = (list + SMOOTH_FIRST) as *mut usize;
                while next.read() != 0 {
                    next = (next.read() + list::NEXT) as *mut usize;
                }
                let node = entry + 8;
                next.write(node);
                (node as *mut usize).write(entry + ENTRY_INTERFACE);
                ((node + list::NEXT) as *mut usize).write(0);
            }
        }
        extern "C" fn clear(list: usize) {
            unsafe {
                *((list + 8) as *mut usize) += 1;
                ((list + SMOOTH_FIRST) as *mut usize).write(0);
                let bar = ((list + SMOOTH_SCROLLBAR) as *const usize).read();
                ((bar + SLIDER + VALUE) as *mut f32).write(0.0);
            }
        }
        extern "C" fn set(slider: usize, value: f32, _: usize, _: u8) {
            unsafe { ((slider + VALUE) as *mut f32).write(value) };
        }
        let _guard = test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .function(game_heap::NEW.rva(), allocate as *const ())
            .function(SMOOTH_NEW.rva(), build as *const ())
            .function(SMOOTH_ADD.rva(), add as *const ())
            .function(SMOOTH_CLEAR.rva(), clear as *const ())
            .u64(eu4_harmony_core_native::objects::gui::globals::MANAGER, m.at(SMOOTH_ROW) as u64);
        let pool = Object::new(7 * SMOOTH_SIZE);
        NEXT.set(pool.at());
        let bar = Object::new(SLIDER + VALUE + 8).points_to(SLIDER, Object::new(64).u64(0x38, set as *const () as u64));
        let list = Object::new(SMOOTH_SCROLLBAR + 8).u64(0, m.at(SMOOTH) as u64).u64(SMOOTH_SCROLLBAR, bar.at() as u64);
        let pass = WidgetPass::new(m, &|| true);
        let mut view = ManagedSmoothList::new(list.at());
        let first = view.update(&pass, b"row", &[1, 2]).unwrap().to_vec();
        assert_eq!(m.u8(first[0] + SMOOTH_SNAP), Ok(1));
        bar.set(SLIDER + VALUE, &1.5f32.to_ne_bytes());
        assert_eq!(view.update(&pass, b"row", &[1, 2]).unwrap(), first);
        assert!(view.update(&pass, b"row", &[1, 1]).is_err());
        assert_eq!(m.ptr(list.at() + 8), Ok(1));
        assert_ne!(view.update(&pass, b"row", &[2, 1]).unwrap(), first);
        let mixed = view.update_with_template(&pass, &[3, 1], |key| if key == 3 { b"company" } else { b"row" }).unwrap();
        assert_eq!(m.u8(mixed[0] + TEMPLATE_INITIAL), Ok(b'c'));
        assert_eq!(m.u8(mixed[1] + TEMPLATE_INITIAL), Ok(b'r'));
        assert_eq!(m.u32(bar.at() + SLIDER + VALUE), Ok(1.5f32.to_bits()));
        let native = view.update_layout(&pass, &[1], |_| b"row", SmoothLayout::Native).unwrap();
        assert_eq!(m.u8(native[0] + SMOOTH_SNAP), Ok(0));
        assert_eq!(m.u32(bar.at() + SLIDER + VALUE), Ok(0));
        view.retire(m).unwrap();
        assert_eq!(m.ptr(list.at() + SMOOTH_FIRST), Ok(0));
        assert_eq!(m.ptr(list.at() + 8), Ok(5));
    }

    #[test]
    fn takeover_reorders_by_key_clamps_scroll_and_destroys_each_row_once() {
        extern "C" fn allocate(size: usize) -> usize {
            NEXT.replace(NEXT.get() + size)
        }
        extern "C" fn build(entry: usize, methods: usize, _: usize) {
            unsafe {
                ((entry + ENTRY_INTERFACE) as *mut usize).write(methods);
                ((entry + GuiListEntry::WINDOW) as *mut usize).write(entry);
            }
        }
        extern "C" fn destroy(interface: usize, deleting: usize) {
            unsafe { *((interface + 16) as *mut usize) += deleting };
        }
        extern "C" fn hide(interface: usize) {
            unsafe { *((interface + 8) as *mut usize) += 1 };
        }
        extern "C" fn detach(list: usize) {
            unsafe {
                let head = (list + GuiListBox::ROWS) as *mut usize;
                if (list as *const usize).add(1).read() == 0 {
                    let interface = (head.read() as *const usize).read();
                    ((list + 8) as *mut usize).write(((interface + 8) as *const usize).read());
                }
                head.write(0);
            }
        }
        // Store a test node in the first bytes of each entry.
        extern "C" fn add(list: usize, entry: usize, _: usize) {
            unsafe {
                let mut next = (list + GuiListBox::ROWS) as *mut usize;
                while next.read() != 0 {
                    next = (next.read() + list::NEXT) as *mut usize;
                }
                next.write(entry);
                (entry as *mut usize).write(entry + ENTRY_INTERFACE);
                ((entry + list::NEXT) as *mut usize).write(0);
            }
        }
        extern "C" fn clear(list: usize) {
            unsafe {
                let head = (list + GuiListBox::ROWS) as *mut usize;
                while head.read() != 0 {
                    destroy(head.read() + ENTRY_INTERFACE, 1);
                    head.write(((head.read() + list::NEXT) as *const usize).read());
                }
                *((list + 16) as *mut usize) += 1;
            }
        }
        extern "C" fn layout(list: usize) {
            unsafe {
                let bar = ((list + SCROLLBAR) as *const usize).read();
                let mut node = ((list + GuiListBox::ROWS) as *const usize).read();
                let mut count = 0;
                while node != 0 {
                    count += 1;
                    node = ((node + list::NEXT) as *const usize).read();
                }
                ((bar + SLIDER + 8) as *mut f32).write((count - 1).max(0) as f32);
            }
        }
        extern "C" fn clamp(slider: usize, value: f32, _: usize, _: u8) {
            unsafe { ((slider + VALUE) as *mut f32).write(value.min(((slider + 8) as *const f32).read())) };
        }
        let _guard = test_publication_lock();
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .function(game_heap::NEW.rva(), allocate as *const ())
            .function(functions::LIST_ENTRY.rva(), build as *const ())
            .function(functions::LIST_ADD.rva(), add as *const ())
            .function(functions::LIST_CLEAR.rva(), clear as *const ())
            .function(DETACH.rva(), detach as *const ())
            .u64(classes::LIST_BOX + GuiListBox::LAYOUT, layout as *const () as u64);
        let pool = Object::new(3 * GuiListEntry::SIZE);
        NEXT.set(pool.at());
        let methods = Object::new(8).u64(0, destroy as *const () as u64);
        let manager = GuiManager::from_addr(methods.at()).unwrap();
        let native = Object::new(16).points_to(0, Object::new(0x68).u64(HIDE_ENTRY, hide as *const () as u64));
        let bar = Object::new(SLIDER + VALUE + 8).points_to(SLIDER, Object::new(64).u64(0x38, clamp as *const () as u64));
        let list =
            Object::new(SCROLLBAR + 8).u64(0, m.at(classes::LIST_BOX) as u64).u64(SCROLLBAR, bar.at() as u64).list(GuiListBox::ROWS, vec![(native, false)]);
        let pass = WidgetPass::new(m, &|| true);
        let mut view = ManagedList::new(GuiListBox::from_addr(list.at()).unwrap());
        let ids = |rows: &[ManagedRow<u8>]| rows.iter().map(|row| (row.key, row.root.addr(), row.lifetime)).collect::<Vec<_>>();
        let first = ids(view.update(&pass, manager, b"row", &[1, 2, 3]).unwrap());
        assert_eq!(m.ptr(list.at() + 8), Ok(1));
        assert!(view.update(&pass, manager, b"row", &[2, 2]).is_err());
        bar.set(SLIDER + VALUE, &2f32.to_ne_bytes());
        let second = ids(view.update(&pass, manager, b"row", &[3, 1]).unwrap());
        assert_eq!(second, [first[2], first[0]]);
        assert_eq!(m.u32(bar.at() + SLIDER + VALUE), Ok(1f32.to_bits()));
        let destroyed = || first.iter().map(|row| m.ptr(row.1 + ENTRY_INTERFACE + 16).unwrap()).collect::<Vec<_>>();
        assert_eq!(destroyed(), [0, 1, 0]);
        view.retire(m).unwrap();
        view.reset(m).unwrap();
        assert_eq!(destroyed(), [1, 1, 1]);
        assert_eq!(m.ptr(list.at() + 16), Ok(1));
    }
}
