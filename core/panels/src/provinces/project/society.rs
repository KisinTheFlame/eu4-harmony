use super::*;

impl Pass<'_, '_> {
    pub(super) fn society(&mut self, province: usize, show_figures: bool) -> Result<()> {
        for (name, field) in [
            (c"religion_title", ReligionTitle),
            (c"culture_title", CultureTitle),
            (c"claims_title", ClaimsTitle),
            (c"unrest_title", UnrestTitle),
            (c"local_autonomy_title", AutonomyTitle),
        ] {
            self.label_explanation(province, name, field)?;
        }
        if self.page.overview.conversion {
            let node = IconNode::new(c"province_religious_conversion_progress", explanation(self.page, ReligiousConversion))
                .progress(Some(i32::from(self.page.overview.conversion_percent)));
            self.at(province).image(node)?;
        }
        if show_figures {
            self.icon_tip(province, c"devastation_icon", Devastation)?;
            for name in [c"loot_icon", c"loot_progress", c"loot_progress_frame"] {
                self.icon_tip(province, name, Loot)?;
            }
        } else if let Some(label) = self.w.label(province, c"devastation_value")? {
            self.scope.clear_tip(DisplayedObjectId::from_addr(label.0));
        }
        Ok(())
    }
}
