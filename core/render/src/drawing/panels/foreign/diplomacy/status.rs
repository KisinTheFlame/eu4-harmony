use super::super::{panels, Binding, Local, Paint, Row};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::functions::FIND_SPRITE, GuiManager},
};
use eu4_harmony_core_world::domain::foreign::Diplomacy;
use panels::{development::icons, widgets::FrameTarget};

impl Paint<'_> {
    pub(super) fn statuses(&mut self, root: usize, page: &Diplomacy) -> Result<()> {
        let rows = &page.statuses.rows;
        let m = self.widgets.m;
        let scene = GuiManager::current(m)?.ok_or("missing diplomacy GUI manager")?.scene(m)?.ok_or("missing diplomacy GUI scene")?.addr();
        let windows = self.rows(root, b"diplomatic_listbox", b"countrydiplomacyview_diplistitem", (0..rows.len()).map(Row::Status))?;
        for (window, row) in windows.into_iter().zip(rows) {
            if let Some(icon) = self.widgets.icon(window, c"icon")? {
                let key = row.sprite.as_bytes();
                if game_string::with_string(m, key, |at| FIND_SPRITE.call(m, [scene, at]))? != 0 {
                    icons::sprite(&self.widgets, icon.0, key)?;
                }
                self.tip_full(icon.0, &row.tip.main, &row.tip.delayed);
            }
            if let Some(label) = self.widgets.label(window, c"infotext")? {
                self.widgets.scripted(label.0, false)?;
            }
            let shields = self.overlap(window, b"box", row.template, row.shields.iter().map(|s| Row::Country(s.tag)))?;
            for (child, shield) in shields.into_iter().zip(&row.shields) {
                if let Some(button) = self.widgets.button(child, c"shield")? {
                    self.widgets.row_country_shield(self.idler, child, button, shield.tag, true)?;
                    if shield.enabled {
                        self.bind(button, Binding::Local(Local::Select(shield.tag)))?;
                    } else {
                        self.widgets.enabled(button, false)?;
                    }
                    self.tip_full(button.0, &shield.tip.main, &shield.tip.delayed);
                }
                if let Some(text) = &shield.value {
                    let at = self.label(child, c"value", text.as_bytes())?;
                    self.tip_full(at, &shield.tip.main, &shield.tip.delayed);
                }
                if row.template != b"countrydiplomacyview_shieldprogressitem" {
                    continue;
                }
                for name in [c"progress", c"progressframe"] {
                    if let Some(icon) = self.widgets.icon(child, name)? {
                        if let Some(value) = shield.progress.filter(|_| name == c"progress") {
                            self.widgets.frame(FrameTarget::Icon(icon), value)?;
                        }
                        self.widgets.row_scripted(child, icon.0, shield.progress.is_some())?;
                        self.tip_full(icon.0, &shield.tip.main, &shield.tip.delayed);
                    }
                }
            }
        }
        Ok(())
    }
}
