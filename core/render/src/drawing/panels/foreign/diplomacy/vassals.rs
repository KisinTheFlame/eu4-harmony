use super::super::{Binding, Local, Paint, Row};
use crate::drawing::panels::tooltips::TipSet;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_world::domain::foreign::Diplomacy;

impl Paint<'_> {
    pub(super) fn vassals(&mut self, root: usize, s: &Diplomacy) -> Result<()> {
        let window = self.widgets.subwindow(root, b"vassal_select_window")?;
        let Some(vassals) = s.vassals.as_ref().filter(|v| v.enabled && self.display.state.create_vassals && window != 0) else {
            return self.widgets.window(window, false);
        };
        self.widgets.window(window, true)?;
        self.button(window, c"back_button", Local::Vassals(false))?;
        let rows = self.rows(window, b"vassal_select_list", b"vassal_selection_entry", vassals.entries.iter().map(|v| Row::Country(v.tag)))?;
        for (row, vassal) in rows.into_iter().zip(&vassals.entries) {
            let name = self.label(row, c"name", vassal.name.as_bytes())?;
            self.tips.tip(name, &vassal.tooltip);
            self.label(row, c"provinces", vassal.provinces.as_bytes())?;
            for (key, visible) in [(c"icon_protectorate", false), (c"icon_vassal", true), (c"entry_banner", true)] {
                if let Some(icon) = self.widgets.icon(row, key)? {
                    self.widgets.row_scripted(row, icon.0, visible)?;
                    if visible {
                        self.tips.tip(icon.0, &vassal.tooltip);
                    }
                }
            }
            if let Some(button) = self.widgets.button(row, c"vassal_selection_button")? {
                self.widgets.row_country_shield(self.idler, row, button, vassal.tag, true)?;
                self.tips.tip(button.0, &vassal.tooltip);
                if let Some(text) = &vassal.confirm {
                    self.bind(button, Binding::Colony { tag: vassal.tag, colony: false, can_play: true, text: text.clone() })?;
                } else {
                    self.widgets.enabled(button, false)?;
                }
            }
        }
        Ok(())
    }
}
