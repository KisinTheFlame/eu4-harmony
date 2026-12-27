use super::*;

const SHOW_LIST: usize = 0xa0;

pub(super) fn points() -> Vec<Point> {
    // The standard list method itself is checked by the diplomacy picker.
    vec![Point::keep(0x133a5ed, "ff 90 a0 00 00 00", "Show the province history list after populating it").uses(&[SHOW_LIST])]
}

impl Pass<'_> {
    pub(super) fn history(&mut self, host: &mut Host, root: usize) -> Result<()> {
        let window = self.child(root, b"history_window")?;
        if window == 0 {
            return Ok(());
        }
        let open = self.page.query.history;
        self.w.window(window, open)?;
        if open {
            self.windows.push(HostWindowId::from_addr(window));
            self.local(window, c"back_button", Local::History(false))?;
        }
        let at = self.w.listbox(window, b"history_list")?;
        let Some(list) = GuiListBox::from_addr(at) else { return Ok(()) };
        if self.w.m.ptr(at)? != self.w.m.at(classes::LIST_BOX) {
            return Ok(());
        }
        if !open {
            if let Some(mut rows) = host.lists.remove(&at) {
                rows.retire(self.w.m)?;
            }
            return Ok(());
        }
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(()) };
        let initial = !host.lists.contains_key(&at);
        let rows = host.lists.entry(at).or_insert_with(|| ManagedList::new(list));
        let keys = (0..self.page.history.len() as u64).collect::<Vec<_>>();
        let entries = rows.update(self.w, manager, b"province_history_entry", &keys)?;
        for (entry, row) in entries.iter().zip(&self.page.history) {
            let root = entry.root.addr();
            self.label(root, c"year", row.year.as_bytes())?;
            self.label(root, c"date", row.date.as_bytes())?;
            self.label(root, c"description", row.description.as_bytes())?;
        }
        show_history(self.w, list, entries.len(), initial)
    }
}

fn show_history(pass: &WidgetPass, list: GuiListBox, rows: usize, initial: bool) -> Result<()> {
    // ManagedList has established the range. The slider clamps to its
    // maximum, then SHOW_LIST lays out the rows at the new position.
    // A fresh selection gets its own host. Later frames keep user scroll.
    if initial {
        panels::lists::restore_scroll(pass, list.addr(), Some(rows as f32))?;
        pass.set(list.addr(), SHOW_LIST, &[list.addr()])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_reveals_the_last_row_on_open_and_preserves_user_scroll() {
        use eu4_harmony_core_native::test_image::Object;
        use panels::lists::{SCROLLBAR, SLIDER, VALUE};

        extern "C" fn set(slider: usize, position: f32, _: usize, notify: u8) {
            if notify == 0 {
                unsafe { ((slider + VALUE) as *mut f32).write(position.min(9.0)) };
            }
        }
        extern "C" fn show(list: usize) -> usize {
            let m = Memory { base: 0 };
            let bar = m.ptr(list + SCROLLBAR).unwrap();
            let value = m.u32(bar + SLIDER + VALUE).unwrap();
            m.write(list + 8, &value.to_ne_bytes()).unwrap();
            0
        }
        let m = Memory { base: 0 };
        let pass = WidgetPass::new(&m, &|| true);
        let bar = Object::new(SLIDER + VALUE + 8).points_to(SLIDER, Object::new(64).u64(0x38, set as *const () as u64));
        let methods = Object::new(SHOW_LIST + 8).u64(SHOW_LIST, show as *const () as u64);
        let object = Object::new(SCROLLBAR + 8).points_to(0, methods).u64(SCROLLBAR, bar.at() as u64);
        let list = GuiListBox::from_addr(object.at()).unwrap();
        show_history(&pass, list, 17, true).unwrap();
        assert_eq!(m.u32(object.at() + 8), Ok(9.0f32.to_bits()));
        bar.set(SLIDER + VALUE, &2.0f32.to_ne_bytes());
        show_history(&pass, list, 17, false).unwrap();
        assert_eq!(m.u32(bar.at() + SLIDER + VALUE), Ok(2.0f32.to_bits()));
    }

    #[test]
    fn history_follows_province_selection_without_replacing_another_tab() {
        let mut ui = Settings::default();
        assert!(!ui.history);
        ui.apply(Local::Institutions);
        ui.apply(Local::History(true));
        ui = ui.preserved_across_selection();
        assert!(ui.history);
        assert_eq!(ui.detail(), Detail::BuildingsAndInstitutions);
        ui.apply(Local::History(false));
        assert!(!ui.history);
        assert_eq!(ui.detail(), Detail::BuildingsAndInstitutions);
        ui.apply(Local::History(true));
        ui.apply(Local::Close);
        assert!(!ui.history);
    }
}
