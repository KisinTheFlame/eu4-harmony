//! Project the two pairs of mutually exclusive colony subwindows.
use super::*;
use panels::widgets::Button;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xe3316c, "ff 50 68", "Find the abandon colony button").uses(&[GuiWindow::FIND_BUTTON]),
        Point::keep(0xe33175, "ff 92 68 02 00 00", "Enable abandoning the actor's colony").uses(&[GuiElement::ENABLE_INPUT]),
        Point::keep(0xe33193, "ff 92 70 02 00 00", "Disable abandoning a foreign colony").uses(&[GuiElement::DISABLE_INPUT]),
        Point::keep(0xe3311a, "4c 8b 81 a8 00 00 00", "Colonist progress indicator").uses(&[SET_PROGRESS]),
        Point::keep(0xe3369a, "ff 90 88 00 00 00", "Show the minority home link").uses(&[GuiElement::SHOW]),
        Point::keep(0xe336db, "ff 90 90 00 00 00", "Hide the minority home link").uses(&[GuiElement::HIDE]),
        Point::keep(0xe32b51, "48 8b 98 80 00 00 00", "Tribal action availability").uses(&[GuiElement::ENABLE]),
        Point::keep(0xe334f9, "ff 92 f8 02 00 00", "Hide foreign colonist recall").uses(&[scripted::CTRL_SCRIPT_HIDE_SLOT]),
        Point::keep(0xe33525, "48 8b 91 00 03 00 00", "Allow the acting country's recall").uses(&[scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT]),
    ]
}

fn home_link(w: &WidgetPass, button: Button, home: Option<ProvinceId>) -> Result<Intent> {
    w.visible(button.0, home.is_some())?;
    w.enabled(button, true)?;
    Ok(home.map_or(Intent::Disabled, |id| Intent::Local(Local::SelectProvince(id))))
}

impl Pass<'_> {
    pub(super) fn tribal(&mut self, root: usize) -> Result<()> {
        let settled = self.page.colony.settled;
        let empty = self.show(root, b"no_colonist_window", !settled)?;
        let controller = self.show(root, b"controller_window", settled)?;
        let active = if settled { controller } else { empty };
        if active == 0 {
            return Ok(());
        }
        if settled {
            self.diplomatic_shield(controller, c"controller_shield", self.page.owner)?;
            self.values(controller, &[(c"unrest_value", Unrest)])?;
        }
        self.values(active, &[(c"region_text", ColonialRegion)])?;
        if !value(self.page, Devastation).is_empty() {
            self.values(active, &[(c"devastation_value", Devastation)])?;
        } else if let Some(label) = self.w.label(active, c"devastation_value")? {
            self.button_tip(label.0, Devastation);
        }
        self.icon_tip(active, c"devastation_icon", Devastation)?;
        let has_tribal_owner = !value(self.page, TribalOwner).is_empty();
        if has_tribal_owner {
            self.values(active, &[(c"tribal_owner", TribalOwner)])?;
        }
        if let Some(label) = self.w.label(active, c"tribal_owner")? {
            self.w.scripted(label.0, has_tribal_owner)?;
        }
        // All three use the same position in the unmodified window.
        for (name, action) in
            [(c"migrate_tribe_button", Action::Migrate), (c"settle_tribe_button", Action::Settle), (c"add_tribal_land_button", Action::AddTribalLand)]
        {
            if let Some(button) = self.w.button(active, name)? {
                let show = self.page.choices.iter().any(|c| c.action == action);
                self.w.visible(button.0, show)?;
                if show {
                    self.bind_choice(button, action, false)?;
                }
                self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Disabled);
            }
        }
        Ok(())
    }

    pub(super) fn envoy_controls(&mut self, send: usize, present: usize) -> Result<()> {
        if send != 0 {
            if let Some(button) = self.w.button(send, c"abandon_colony")? {
                self.bind_choice(button, Action::AbandonColony, false)?;
                self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Disabled);
            }
        }
        if present == 0 {
            return Ok(());
        }
        self.values(present, &[(c"colonist_name", ColonistName), (c"num_of_colonist", ColonistStatus)])?;
        self.icon_tip(present, c"colonist_icon", ColonistName)?;
        if let Some(progress) = self.page.colony.progress {
            if let Some(strip) = self.w.icon(present, c"colonist_progress")? {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, usize::from(progress)])?;
                self.button_tip(strip.0, ColonistProgress);
            }
        }
        let own = self.page.choices.iter().any(|c| c.action == Action::RecallColonist && c.command.is_some());
        self.button_visible(present, c"cancel_colonist", own)?;
        if let Some(button) = self.w.button(present, c"goto_home_province")? {
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), home_link(self.w, button, self.page.colony.home)?);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    #[test]
    fn a_reused_home_button_retargets_then_drops_its_local_selection() {
        extern "C" fn hide(at: usize) {
            (Memory { base: 0 }).write(at + 8, &[0]).unwrap();
        }
        extern "C" fn show(at: usize) {
            (Memory { base: 0 }).write(at + 8, &[1]).unwrap();
        }
        extern "C" fn enable(at: usize, enabled: u8) {
            (Memory { base: 0 }).write(at + 9, &[enabled]).unwrap();
        }
        let image = Image::new();
        let control = Object::new(16).points_to(
            0,
            Object::new(GuiElement::HIDE + 8)
                .u64(GuiElement::SHOW, show as *const () as u64)
                .u64(GuiElement::HIDE, hide as *const () as u64)
                .u64(GuiElement::ENABLE, enable as *const () as u64),
        );
        let m = image.memory();
        let w = WidgetPass::new(m, &|| true);
        for home in [None, ProvinceId::new(7), ProvinceId::new(9), None] {
            let intent = home_link(&w, Button(control.at()), home).unwrap();
            assert_eq!(m.u8(control.at() + 8), Ok(u8::from(home.is_some())));
            assert_eq!(m.u8(control.at() + 9), Ok(1));
            assert_eq!(intent, home.map_or(Intent::Disabled, |id| Intent::Local(Local::SelectProvince(id))));
        }
    }
}
