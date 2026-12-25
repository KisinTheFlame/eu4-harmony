use super::*;

impl Pass<'_> {
    pub(super) fn province_values(&mut self, buildings: usize) -> Result<()> {
        let root = self.show(buildings, b"province_values_window", true)?;
        if root == 0 {
            return Ok(());
        }
        for (label, icon, field) in [
            (c"build_allowed_value", c"build_allowed_icon", BuildAllowed),
            (c"build_cost_modifier", c"build_cost_modifier_icon", BuildCost),
            (c"build_time_modifier", c"build_time_modifier_icon", BuildTime),
            (c"capacity_value", c"governing_capacity_icon", GoverningCost),
            (c"land_forcelimit_value", c"land_forcelimit_icon", LandLimit),
            (c"naval_forcelimit_value", c"naval_forcelimit_icon", NavalLimit),
        ] {
            self.values(root, &[(label, field)])?;
            self.icon_tip(root, icon, field)?;
        }
        for (name, which) in [(c"expand_infrastructure_button", Action::Expand), (c"reduce_infrastructure_button", Action::Reduce)] {
            if let Some(button) = self.w.button(root, name)? {
                let show = self.page.choices.iter().any(|c| c.action == which);
                self.w.visible(button.0, show)?;
                if show {
                    self.choice(root, name, which, false)?;
                }
            }
        }
        self.revolution(root)
    }

    fn revolution(&mut self, root: usize) -> Result<()> {
        let state = self.page.revolution;
        let ongoing = state.progress.is_some();
        let spread = !state.center && (state.present || ongoing);
        for (name, show, field) in [
            (c"center_of_revolution", state.center, Some(RevolutionCenter)),
            (c"revolution_spread", spread, Some(RevolutionSpread)),
            (c"revolution_progress", ongoing, Some(RevolutionProgress)),
            (c"revolution_progress_frame", ongoing, None),
        ] {
            if let Some(icon) = self.w.icon(root, name)? {
                self.w.visible(icon.0, show)?;
                if show {
                    if field == Some(RevolutionProgress) {
                        self.w.set(icon.0, SET_PROGRESS, &[icon.0, state.progress.unwrap_or_default() as usize])?;
                    }
                    if let Some(field) = field {
                        self.button_tip(icon.0, field);
                    }
                }
            }
        }
        for (name, show, field) in [
            (c"center_of_revolution_label", state.center, None),
            (c"spreading_to_provinces_label", state.center, Some(RevolutionCenter)),
            (c"spreading_revolution_label", spread && !state.present, None),
            (c"spreaded_revolution_label", spread && state.present, None),
            (c"revolution_progress_label", ongoing, Some(RevolutionProgress)),
        ] {
            if let Some(label) = self.w.label(root, name)? {
                self.w.visible(label.0, show)?;
                if show {
                    if let Some(field) = field {
                        self.label(root, name, value(self.page, field))?;
                    }
                }
            }
        }
        Ok(())
    }
}
