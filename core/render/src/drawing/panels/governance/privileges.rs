use super::*;

const BUTTONS: [&CStr; 2] = [c"privilege_button", c"privilege_frame_button"];

impl View<'_> {
    pub(super) fn granted(&mut self, row: usize, estate: &data::Estate, manage: &GameText) -> Result<()> {
        let granted: Vec<_> = estate.privileges.iter().filter(|p| p.granted).collect();
        let keys: Vec<_> = granted.iter().map(|p| p.id).chain([usize::MAX]).collect();
        let rows = self.nested(row, b"privileges_list", b"estate_privilege_item", &keys)?;
        for (i, root) in rows.into_iter().enumerate() {
            if let Some(p) = granted.get(i) {
                self.button_sprite(root, c"privilege_button", p.sprite.as_bytes())?;
                for key in BUTTONS {
                    self.button(root, key, Some(&p.action))?;
                    if let Some(button) = self.widgets.button(root, key)? {
                        self.tips.tip(button.0, &p.granted_tip);
                    }
                }
            } else {
                for key in BUTTONS {
                    self.local(root, key, Local::Toggle(Menu::Privileges(estate.id)), manage)?;
                }
                // The frame supplies the plus sign. Hide the default sprite.
                if let Some(button) = self.widgets.button(root, c"privilege_button")? {
                    self.widgets.visible(button.0, false)?;
                }
            }
        }
        Ok(())
    }

    fn impact(&mut self, row: usize, key: &str, impact: &data::Impact) -> Result<()> {
        let root = self.widgets.subwindow(row, format!("{key}_entry").as_bytes())?;
        if root == 0 {
            return Ok(());
        }
        self.tips.tip(root, &impact.tooltip);
        if let Some(field) = self.widgets.label(root, &pages::field(key)?)? {
            self.widgets.text(field, impact.value.as_bytes())?;
            self.tips.tip(field.0, &impact.tooltip);
        }
        if let Some(background) = self.widgets.icon(root, &pages::field(&format!("{key}_entry_background"))?)? {
            self.tips.tip(background.0, &impact.tooltip);
        }
        if let Some(icon) = self.widgets.icon(root, &pages::field(&format!("{key}_icon"))?)? {
            if !impact.texture.is_empty() {
                panels::development::icons::texture(&self.widgets, icon.0, impact.texture.as_bytes())?;
            }
            self.tips.tip(icon.0, &impact.tooltip);
        }
        Ok(())
    }

    pub(super) fn picker(&mut self, idler: usize, c: &data::Estates) -> Result<()> {
        let picker = self.widgets.m.ptr(idler + PICKER)?;
        if picker == 0 {
            return Ok(());
        }
        let window = self.widgets.m.ptr(picker + PICKER_ROOT)?;
        let selected = c.estates.iter().find(|e| self.state.menu == Menu::Privileges(e.id));
        self.external(window, selected.is_some())?;
        let Some(estate) = selected.filter(|_| window != 0) else { return Ok(()) };
        self.label(window, c"header_label", &c.picker_title)?;
        self.label(window, c"label", &estate.picker_subtitle)?;
        self.local(window, c"close_button", Local::Toggle(Menu::Closed), &GameText::empty())?;
        let available = estate.privileges.iter().filter_map(|p| p.picker.as_ref().map(|item| (p, item)));
        let keys: Vec<_> = available.clone().map(|(p, _)| p.id).collect();
        let rows = self.list(window, b"privileges_listbox", b"estate_privilege_entry", &keys)?;
        for (row, (p, item)) in rows.into_iter().zip(available) {
            self.tips.tip(row, &item.description);
            if let Some(banner) = self.widgets.icon(row, c"title_banner")? {
                self.tips.tip(banner.0, &item.description);
            }
            for (key, value, delayed) in [
                (c"title", &item.title, &GameText::empty()),
                (c"cooldown", &item.cooldown, &GameText::empty()),
                (c"modifiers", &item.modifiers, &item.modifiers),
                (c"effects", &item.effects, &item.effects),
            ] {
                if let Some(field) = self.widgets.label(row, key)? {
                    self.widgets.text(field, value.as_bytes())?;
                    self.tips.pair(field.0, &item.description, delayed);
                }
            }
            self.button_sprite(row, c"privilege_button", p.sprite.as_bytes())?;
            // The list already clipped both buttons to its scroll position.
            for key in BUTTONS {
                self.clipped_button(row, key, Some(&p.action))?;
            }
            for (key, impact) in ["loyalty", "influence", "landshare", "max_absolutism"].into_iter().zip(&item.impacts) {
                self.impact(row, key, impact)?;
            }
        }
        Ok(())
    }
}
