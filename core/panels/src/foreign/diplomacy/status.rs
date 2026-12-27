use super::*;
use eu4_harmony_core_native::objects::{gui::functions::FIND_SPRITE, GuiManager};

impl View<'_, '_> {
    pub(super) fn statuses(&mut self, page: &Diplomacy) -> Result<()> {
        let rows = &page.statuses.rows;
        let m = self.memory();
        let scene = GuiManager::current(m)?.ok_or("missing diplomacy GUI manager")?.scene(m)?.ok_or("missing diplomacy GUI scene")?.addr();
        self.list(b"diplomatic_listbox", b"countrydiplomacyview_diplistitem", 0..rows.len(), |view, i| {
            let row = &rows[i];
            view.paint(IconNode::new(c"icon", &row.tip), |w, icon| {
                let key = row.sprite.as_bytes();
                if game_string::with_string(m, key, |at| FIND_SPRITE.call(m, [scene, at]))? != 0 {
                    panels::development::icons::sprite(w, icon.0, key)?;
                }
                Ok(())
            })?;
            view.field(LabelNode::new(c"infotext", None, TipSpec::Empty).show(Scripted(false)))?;
            let at = view.widgets().overlapping_box(view.window().addr(), c"box")?;
            let specs = row.shields.iter().enumerate().map(|(i, s)| RowSpec::new(i, row.template).slot(s.tag.0));
            view.group_at(at, specs, |child, j| {
                let item = &row.shields[j];
                let click = available(item.enabled.then_some(Local::Select(item.tag).into()));
                child.button(shield(c"shield", item.tag, click, &item.tip))?;
                if let Some(text) = &item.value {
                    child.label_tip(c"value", text, &item.tip)?;
                }
                if row.template == b"countrydiplomacyview_shieldprogressitem" {
                    for name in [c"progress", c"progressframe"] {
                        let frame = item.progress.filter(|_| name == c"progress");
                        child.image(IconNode::new(name, &item.tip).frame(frame).show(RowScripted(item.progress.is_some())))?;
                    }
                }
                Ok(())
            })
        })
    }
}
