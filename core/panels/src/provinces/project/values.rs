use super::*;

impl Pass<'_, '_> {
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
            let show = self.page.choices.iter().any(|c| c.action == which);
            let node = choice_node(self.page, name, which)?.show(Visibility::Element(show));
            self.at(root).button(node)?;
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
            let tip = field.filter(|_| show).and_then(|f| explanation(self.page, f));
            let progress = state.progress.filter(|_| field == Some(RevolutionProgress));
            self.at(root).image(IconNode::new(name, tip).show(Visibility::Element(show)).progress(progress))?;
        }
        for (name, show, field) in [
            (c"center_of_revolution_label", state.center, None),
            (c"spreading_to_provinces_label", state.center, Some(RevolutionCenter)),
            (c"spreading_revolution_label", spread && !state.present, None),
            (c"spreaded_revolution_label", spread && state.present, None),
            (c"revolution_progress_label", ongoing, Some(RevolutionProgress)),
        ] {
            let text = field.filter(|_| show).map(|f| value(self.page, f));
            self.at(root).field(LabelNode::new(name, text, TipSpec::Empty).show(Visibility::Element(show)))?;
        }
        Ok(())
    }
}
