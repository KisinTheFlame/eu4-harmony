//! Native row ownership and scroll restoration for the outliner.
use super::*;
fn create(pass: &WidgetPass, list: usize, manager: usize, identity: Identity) -> Result<Entry> {
    let m = pass.m;
    let header = matches!(identity, Identity::Header(_));
    let template: &[u8] = if header { b"outliner_header_entry" } else { b"outliner_standard_entry" };
    let entry = game_string::with_string(m, template, |name| -> Result<usize> {
        let entry = game_heap::new(m, GuiListEntry::SIZE)?;
        if entry == 0 {
            return Err("cannot allocate outliner entry".into());
        }
        functions::LIST_ENTRY.call(m, [entry, manager, name])?;
        Ok(entry)
    })?;
    let root = m.ptr(entry + GuiListEntry::WINDOW)?;
    if root == 0 {
        game_heap::delete(m, entry, GuiListEntry::SIZE)?;
        return Err("missing outliner row template".into());
    }
    functions::LIST_ADD.call(m, [list, entry, 0])?;
    let button = if header { 0 } else { pass.button(root, c"outliner_standard")?.map_or(0, |b| b.0) };
    Ok(Entry { native: entry, root, position: 0, identity, button, text: None, value: None, lifetime: world_executor().next_binding_lifetime(), action: None })
}

impl Entry {
    pub(super) fn update(&mut self, pass: &WidgetPass, want: &Desired<'_>) -> Result<()> {
        let m = pass.m;
        self.position = want.position;
        let action = want.row.map(|r| r.left);
        if self.identity != want.identity || self.action != action {
            self.lifetime = world_executor().next_binding_lifetime();
            self.action = action;
            self.identity = want.identity;
        }
        pass.update_text(
            self.text.as_ref() == Some(want.title),
            want.title.as_bytes(),
            || pass.row_label(self.root, c"entry_text"),
            || self.text = Some(want.title.clone()),
        )?;
        if let Some(row) = want.row {
            pass.update_text(
                self.value.as_ref() == Some(&row.info),
                row.info.as_bytes(),
                || pass.row_label(self.root, c"info_text"),
                || self.value = Some(row.info.clone()),
            )?;
            if self.button != 0 {
                let enabled = u8::from(row.right.is_some());
                if m.u8(self.button + RIGHT_CLICK)? != enabled {
                    m.write(self.button + RIGHT_CLICK, &[enabled])?;
                }
            }
        }
        Ok(())
    }
}

// While detached, the list owns no entries. Re-add by identity and run
// the deleting destructor on the same secondary interface as 0x152df00
// for every row that disappeared, even if creating a later row fails.
struct Detached<'a> {
    m: &'a Memory,
    rows: HashMap<Identity, Entry>,
}
impl Drop for Detached<'_> {
    fn drop(&mut self) {
        for row in self.rows.values() {
            let interface = row.native + 0x38;
            if let Ok(destroy) = self.m.vslot(interface, 0) {
                let _ = self.m.call(destroy, &[interface, 1]);
            }
        }
    }
}

pub(super) fn apply(m: &Memory, list: usize, manager: usize, root: PublicationRoot, wanted: Vec<Desired<'_>>) -> Result<()> {
    reconcile(m, list, root, wanted, |pass, id| create(pass, list, manager, id))
}

fn reconcile(
    m: &Memory,
    list: usize,
    root: PublicationRoot,
    wanted: Vec<Desired<'_>>,
    mut insert: impl FnMut(&WidgetPass, Identity) -> Result<Entry>,
) -> Result<()> {
    let mut display = DISPLAY.take();
    let same = list == display.list && OWNED.load(Ordering::Acquire) == list && display.root.is_some_and(|old| old.same_context(&root));
    let rebuild = !same
        || display.entries.len() != wanted.len()
        || display.entries.iter().zip(&wanted).any(|(entry, w)| matches!(entry.identity, Identity::Header(_)) != matches!(w.identity, Identity::Header(_)));
    let generation = super::super::actions::generation();
    let valid = || OWNED.load(Ordering::Acquire) == list && super::super::actions::generation() == generation;
    let pass = WidgetPass::new(m, &valid);
    if rebuild {
        let scroll = m.ptr(list + SCROLLBAR)?;
        let position = if scroll != 0 { Some(f32::from_bits(m.u32(scroll + SLIDER + VALUE)?)) } else { None };
        let mut detached = Detached { m, rows: HashMap::new() };
        if same {
            // Our detach must bypass EMPTY's normal teardown behavior.
            OWNED.store(0, Ordering::Release);
            let result = DETACH.call(m, [list]);
            OWNED.store(list, Ordering::Release);
            result?;
            HELD.take();
            detached.rows = display.entries.drain(..).map(|row| (row.identity, row)).collect();
        } else if !retire(m, list)? {
            DETACH.call(m, [list])?;
        }
        OWNED.store(list, Ordering::Release);
        display = Display { list, root: Some(root), entries: Vec::with_capacity(wanted.len()) };
        for want in &wanted {
            pass.check()?;
            if let Some(old) = detached.rows.get(&want.identity) {
                functions::LIST_ADD.call(m, [list, old.native, 0])?;
                display.entries.push(detached.rows.remove(&want.identity).unwrap());
            } else {
                display.entries.push(insert(&pass, want.identity)?);
            }
        }
        m.call(m.vslot(list, GuiListBox::LAYOUT)?, &[list])?;
        pass.check()?;
        if let Some(value) = position {
            // Layout computes a new range. Restore only the value, allowing
            // the native setter to clamp it and reposition the thumb.
            let slider = scroll + SLIDER;
            // SAFETY: CScrollbar's value interface takes the requested value
            // in XMM1 and the notification flag in R9B. Layout follows here.
            unsafe {
                let set: unsafe extern "C" fn(usize, f32, usize, u8) = std::mem::transmute(m.vslot(slider, 0x38)?);
                set(slider, value, 0, 0);
            }
            pass.check()?;
            m.call(m.vslot(list, GuiListBox::LAYOUT)?, &[list])?;
        }
    }
    for (entry, want) in display.entries.iter_mut().zip(wanted) {
        entry.update(&pass, &want)?;
    }
    pass.check()?;
    if rebuild || pass.changed.get() {
        crate::drawing::staged::bump_gui_reuse_epoch();
    }
    DISPLAY.set(display);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{self, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::campaign::Tag,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn insertion_reuses_rows_and_removal_destroys_once_and_restores_clamped_scroll() {
        extern "C" fn noop() {}
        extern "C" fn destroy(interface: usize, _: usize) {
            unsafe {
                *((interface + 8) as *mut u32) += 1;
            }
        }
        extern "C" fn clamp(slider: usize, value: f32, _: usize, _: u8) {
            unsafe {
                *((slider + VALUE) as *mut f32) = value.min(2.0);
            }
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(DETACH.rva(), noop as *const ()).function(functions::LIST_ADD.rva(), noop as *const ());
        let m = image.memory();
        let root = world_executor().install_world(true, SessionId::FIRST, Viewer::Player(Tag(1))).unwrap().root();
        let scroll = Object::new(SLIDER + VALUE + 8).points_to(SLIDER, Object::new(64).u64(0x38, clamp as *const () as u64));
        let list =
            Object::new(SCROLLBAR + 8).u64(SCROLLBAR, scroll.at() as u64).points_to(0, Object::new(0x300).u64(GuiListBox::LAYOUT, noop as *const () as u64));
        let rows = [(); 2].map(|_| Object::new(80).points_to(0x38, Object::new(8).u64(0, destroy as *const () as u64)));
        let title = GameText::empty();
        let mut new = rows.iter();
        let mut show = |ids: &[usize]| {
            let wanted = ids.iter().map(|&i| Desired { identity: Identity::Header(CATEGORIES[i]), position: 0, title: &title, row: None }).collect();
            reconcile(m, list.at(), root, wanted, |_, identity| {
                Ok(Entry {
                    native: new.next().unwrap().at(),
                    root: 0,
                    identity,
                    position: 0,
                    button: 0,
                    text: None,
                    value: None,
                    lifetime: world_executor().next_binding_lifetime(),
                    action: None,
                })
            })
            .unwrap();
            DISPLAY.with_borrow(|d| d.entries.iter().map(|e| e.native).collect::<Vec<_>>())
        };
        assert_eq!(show(&[0]), [rows[0].at()]);
        assert_eq!(show(&[1, 0]), [rows[1].at(), rows[0].at()]);
        assert_eq!(show(&[0, 1]), [rows[1].at(), rows[0].at()]);
        scroll.set(SLIDER + VALUE, &5f32.to_ne_bytes());
        assert_eq!(show(&[1]), [rows[0].at()]);
        assert_eq!(m.u32(scroll.at() + SLIDER + VALUE), Ok(2f32.to_bits()));
        show(&[]);
        for row in rows {
            assert_eq!(m.u32(row.at() + 0x40), Ok(1));
        }
        OWNED.store(0, Ordering::Release);
        reset();
    }
}
