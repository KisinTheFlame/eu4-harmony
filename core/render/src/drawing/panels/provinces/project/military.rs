use super::*;

impl Pass<'_> {
    pub(super) fn military_tips(&mut self, root: usize) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        // The captions in provinceview.gui are text boxes, separate from
        // the numeric labels. Some layouts replace them with icons.
        for (name, field) in
            [(c"manpower", AvailableManpower), (c"sailor", Sailors), (c"supply", Supply), (c"attrition", Attrition), (c"garrison_label", Garrison)]
        {
            if let Some(label) = self.w.label(root, name)? {
                self.button_tip(label.0, field);
            } else {
                self.icon_tip(root, name, field)?;
            }
        }
        self.icon_tip(root, c"defensiveness_icon", Defense)?;
        self.icon_tip(root, c"warscore_icon", WarScore)?;
        let fort = if self.page.overview.fort { c"building_fort" } else { c"no_building_fort" };
        self.icon_tip(root, fort, Fort)
    }
}
