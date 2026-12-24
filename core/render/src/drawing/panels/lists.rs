//! Standard fixed-size list boxes. Native rows retain their original owner.
//! Only entries constructed here can be reused or destroyed by this list.
use super::{on_gui_thread, widgets::WidgetPass, world_executor, BindingLifetime};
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

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::method(classes::LIST_BOX, GuiListBox::ADD, functions::LIST_ADD.rva(), "Add a standard list entry"),
        Point::method(classes::LIST_BOX, GuiListBox::CLEAR, functions::LIST_CLEAR.rva(), "Clear standard list entries"),
    ]
}

pub(in crate::drawing) struct NewRow {
    pub entry: GuiListEntry,
    pub root: GuiWindow,
}

pub(in crate::drawing) fn create(pass: &WidgetPass, manager: usize, template: &[u8]) -> Result<NewRow> {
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
    let bar = m.ptr(list + SCROLLBAR)?;
    (bar != 0).then(|| m.u32(bar + SLIDER + VALUE).map(f32::from_bits)).transpose()
}

pub(super) fn restore_scroll(pass: &WidgetPass, list: usize, position: Option<f32>) -> Result<()> {
    let Some(value) = position else { return Ok(()) };
    pass.check()?;
    let bar = pass.m.ptr(list + SCROLLBAR)?;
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
            world_executor().invalidate_binding(row.lifetime);
            destroy(self.m, row.entry.addr());
        }
    }
}

impl<K: Copy + Eq + Hash> ManagedList<K> {
    pub fn new(list: GuiListBox) -> Self {
        Self { list, owned: false, rows: Vec::new() }
    }

    fn check(&self, m: &Memory) -> Result<()> {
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
                slot.insert(ManagedRow { key, root, lifetime: world_executor().next_binding_lifetime(), entry });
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
                world_executor().invalidate_binding(row.lifetime);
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
    use crate::drawing::panels::test_publication_lock;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };
    use std::cell::Cell;

    thread_local! {
        static NEXT: Cell<usize> = const { Cell::new(0) };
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
        register_checked(&crate::drawing::tests::declared());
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
