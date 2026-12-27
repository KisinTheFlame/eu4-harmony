use super::*;

impl Pass<'_> {
    pub(super) fn society(&mut self, province: usize, show_figures: bool) -> Result<()> {
        for (name, field) in [
            (c"religion_title", ReligionTitle),
            (c"culture_title", CultureTitle),
            (c"claims_title", ClaimsTitle),
            (c"unrest_title", UnrestTitle),
            (c"local_autonomy_title", AutonomyTitle),
        ] {
            if let Some(label) = self.w.label(province, name)? {
                self.button_tip(label.0, field);
            }
        }
        if self.page.overview.conversion {
            if let Some(bar) = self.w.icon(province, c"province_religious_conversion_progress")? {
                self.w.set(bar.0, SET_PROGRESS, &[bar.0, usize::from(self.page.overview.conversion_percent)])?;
                self.button_tip(bar.0, ReligiousConversion);
            }
        }
        if show_figures {
            self.icon_tip(province, c"devastation_icon", Devastation)?;
            for name in [c"loot_icon", c"loot_progress", c"loot_progress_frame"] {
                self.icon_tip(province, name, Loot)?;
            }
        } else if let Some(label) = self.w.label(province, c"devastation_value")? {
            self.tips.remove(&DisplayedObjectId::from_addr(label.0));
        }
        Ok(())
    }
}
