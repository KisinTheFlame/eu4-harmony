use super::{pages::field, *};
const BUTTONS: [&CStr; 2] = [c"privilege_button", c"privilege_frame_button"];

impl View<'_, '_> {
    pub(super) fn granted(&mut self, estate: &data::Estate, manage: &GameText) -> Result<()> {
        let granted: Vec<_> = estate.privileges.iter().filter(|p| p.granted).collect();
        let keys = granted.iter().map(|p| p.id).chain([usize::MAX]);
        self.list(b"privileges_list", b"estate_privilege_item", keys, |row, i| {
            for name in BUTTONS {
                let image = name == BUTTONS[0];
                if let Some(p) = granted.get(i) {
                    let mut button = ButtonNode::action(name, Some(&p.action));
                    if image {
                        button = button.sprite(p.sprite.as_bytes());
                    }
                    if !p.granted_tip.is_empty() {
                        button = button.tip(&p.granted_tip);
                    }
                    row.button(button)?;
                } else {
                    // The frame supplies the plus sign. Keep both receivers.
                    let mut button = ButtonNode::local(name, Local::Toggle(Menu::Privileges(estate.id)), manage);
                    button.covered = image;
                    row.button(button)?;
                }
            }
            Ok(())
        })
    }
    fn impact(&mut self, key: &str, impact: &data::Impact) -> Result<()> {
        let Some(mut entry) = self.subwindow(format!("{key}_entry").as_bytes(), None)? else { return Ok(()) };
        let tip = &impact.tooltip;
        entry.window_tip(tip);
        entry.label_tip(&field(key)?, &impact.value, tip)?;
        entry.image(IconNode::new(&field(&format!("{key}_entry_background"))?, tip))?;
        let texture = (!impact.texture.is_empty()).then_some(impact.texture.as_bytes());
        entry.image(IconNode::new(&field(&format!("{key}_icon"))?, tip).texture(texture))?;
        Ok(())
    }
    pub(super) fn picker(&mut self, idler: usize, c: &data::Estates, menu: Subpanel<Menu>) -> Result<()> {
        let picker = self.memory().ptr(idler + PICKER)?;
        if picker == 0 {
            return Ok(());
        }
        let window = GuiWindow::from_addr(self.memory().ptr(picker + PICKER_ROOT)?);
        let selected = c.estates.iter().find(|e| menu.is_open(Menu::Privileges(e.id)));
        let Some((mut window, estate)) = self.external_popup(window, selected.is_some())?.zip(selected) else { return Ok(()) };
        window.label(c"header_label", &c.picker_title)?;
        window.label(c"label", &estate.picker_subtitle)?;
        window.local(c"close_button", Local::Close, TipSpec::Empty)?;
        let available: Vec<_> = estate.privileges.iter().filter_map(|p| Some((p, p.picker.as_ref()?))).collect();
        window.list(b"privileges_listbox", b"estate_privilege_entry", available.iter().map(|(p, _)| p.id), |row, i| {
            let (p, item) = available[i];
            row.window_tip(&item.description);
            row.image(IconNode::new(c"title_banner", &item.description))?;
            for (key, value, delayed) in [
                (c"title", &item.title, &GameText::empty()),
                (c"cooldown", &item.cooldown, &GameText::empty()),
                (c"modifiers", &item.modifiers, &item.modifiers),
                (c"effects", &item.effects, &item.effects),
            ] {
                row.label_tip(key, value, (&item.description, delayed))?;
            }
            for name in BUTTONS {
                let mut button = ButtonNode::action(name, Some(&p.action)).show(Visibility::Keep);
                if name == BUTTONS[0] {
                    button = button.sprite(p.sprite.as_bytes());
                }
                row.button(button)?;
            }
            for (key, impact) in ["loyalty", "influence", "landshare", "max_absolutism"].into_iter().zip(&item.impacts) {
                row.impact(key, impact)?;
            }
            Ok(())
        })
    }
}
