use super::{pages::field, *};

impl View<'_> {
    fn effects(&mut self, root: usize, prefix: &str, values: &[data::EstateEffect], tip: &data::Tip, icons: bool) -> Result<()> {
        // All visible modifiers in a row share the whole set's tooltip.
        for i in 1..=99 {
            let desc = field(&format!("{prefix}modifier_desc_{i}"))?;
            let icon = field(&format!("{prefix}modifier_icon_{i}"))?;
            let label = self.widgets.label(root, &desc)?;
            let icon = self.widgets.icon(root, &icon)?;
            if label.is_none() && icon.is_none() {
                break;
            }
            let value = values.get(i - 1);
            if let Some(label) = label {
                self.widgets.visible(label.0, value.is_some())?;
                if let Some(t) = value {
                    self.widgets.text(label, t.text.as_bytes())?;
                    self.tips.tip(label.0, tip);
                }
            }
            if let Some(icon) = icon {
                if let Some(effect) = value.filter(|_| icons) {
                    panels::development::icons::texture(&self.widgets, icon.0, effect.texture.as_bytes())?;
                    self.widgets.scripted(icon.0, true)?;
                    self.tips.tip(icon.0, tip);
                } else {
                    self.widgets.scripted(icon.0, false)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn estates(&mut self, idler: usize, page: usize, root: usize, c: &data::Estates) -> Result<()> {
        self.pie(page, c)?;
        self.effects(root, "crown_land_", &c.effects, &c.modifier_tip, c.has_crown_range)?;
        if let Some(title) = self.widgets.label(root, c"agenda_title")? {
            self.tips.tip(title.0, &c.agenda_title);
        }
        let expanded = self.state.menu == Menu::Agenda && c.agenda_icon.is_some();
        self.label(root, c"agenda_effects", if expanded { &c.requirements } else { &c.agenda })?;
        self.icon(root, c"agenda_icon", c.agenda_icon, &c.agenda_tip)?;
        if let Some(b) = self.widgets.button(root, c"agenda_state")? {
            self.widgets.visible(b.0, c.agenda_icon.is_some())?;
            if c.agenda_icon.is_some() {
                self.local(root, c"agenda_state", Local::Toggle(Menu::Agenda), &c.agenda_tip)?;
            }
        }
        let grid = self.special(root, b"crown_land_interactions", false)?;
        let buttons = self.windows(grid, false, b"crown_land_interaction_item", c.interactions.len())?;
        for (row, item) in buttons.into_iter().zip(&c.interactions) {
            self.interaction(row, c"interaction_button", item)?;
        }
        let shares = self.windows(self.widgets.m.ptr(page + rows::SHARE_GRID)?, false, b"estate_dev_share_item", c.estates.len() + 1)?;
        for (i, row) in shares.into_iter().enumerate() {
            if let Some(item) = c.estates.get(i) {
                self.label_pair(row, c"dev_share_text", &item.land, &item.share_tip)?;
                self.icon_pair(row, c"estate_icon", Some(item.icon), &item.share_tip)?;
            } else {
                self.label_pair(row, c"dev_share_text", &c.crown, &c.share_tip)?;
                if let Some(icon) = self.widgets.icon(row, c"estate_icon")? {
                    self.sprite(icon.0, b"GFX_crownland")?;
                    self.tips.tip(icon.0, &c.share_tip);
                }
            }
        }
        let estates = self.windows(self.widgets.m.ptr(page + rows::ESTATE_GRID)?, false, b"estate_item", c.estates.len())?;
        for (row, item) in estates.into_iter().zip(&c.estates) {
            self.label_pair(row, c"name", &item.name, &item.name_tip)?;
            self.icon_pair(row, c"icon", Some(item.icon), &item.name_tip)?;
            for (name, icon, value, tip) in [
                (c"loyalty", c"loyalty_icon", &item.loyalty, &item.loyalty_tip),
                (c"influence", c"influence_icon", &item.influence, &item.influence_tip),
                (c"privileges_count", c"privileges_count_icon", &item.count, &item.count_tip),
            ] {
                self.label_pair(row, name, value, tip)?;
                if let Some(icon) = self.widgets.icon(row, icon)? {
                    self.tips.tip(icon.0, tip);
                }
            }
            self.effects(row, "", &item.effects, &item.modifier_tip, true)?;
            self.granted(row, item, &c.manage)?;
        }
        self.picker(idler, c)
    }
}
