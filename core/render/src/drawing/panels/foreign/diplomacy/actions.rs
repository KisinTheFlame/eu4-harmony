use super::super::{panels, subjects::ICON_SCALE_SLOT, Binding, GameText, Local, ManagedList, Paint, Row};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::functions::FIND_SPRITE, GuiListBox, GuiManager},
    points::Point,
};
use eu4_harmony_core_world::domain::{dialogs::formatting::Tip, foreign::Diplomacy};
use panels::widgets::FrameTarget;
use std::ffi::CStr;

const SCALE: usize = 0x2f0;
pub(in crate::drawing::panels::foreign) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xef368a, "ff 92 f0 02 00 00", "Read the diplomacy icon scale").uses(&[SCALE]),
        Point::keep(0xef20b6, "48 8b 91 e8 02 00 00 0f 28 ce 48 8b c8 ff d2", "Restore the diplomacy icon scale").uses(&[ICON_SCALE_SLOT]),
    ]
}

fn template(row: Row) -> &'static [u8] {
    match row {
        Row::Category(_) => b"diploactionentry_category",
        Row::Action(_) => b"diploactionentry",
        _ => unreachable!(),
    }
}

fn visible_rows(groups: impl IntoIterator<Item = (u32, bool)>, entries: impl Iterator<Item = Option<u32>> + Clone) -> Vec<Row> {
    let actions = |category| entries.clone().enumerate().filter_map(move |(index, group)| (group == category).then_some(Row::Action(index)));
    let mut rows: Vec<_> = actions(None).collect();
    for (token, open) in groups {
        rows.push(Row::Category(token));
        if open {
            rows.extend(actions(Some(token)));
        }
    }
    rows
}

impl Paint<'_> {
    pub(super) fn actions(&mut self, root: usize, s: &Diplomacy) -> Result<()> {
        let Some(list) = GuiListBox::from_addr(self.widgets.listbox(root, b"diploaction_list")?) else { return Ok(()) };
        let manager = GuiManager::current(self.widgets.m)?.ok_or("no GUI manager")?;
        let expanded = &self.display.state.expanded;
        let rows =
            visible_rows(s.actions.groups.iter().map(|g| (g.token, g.expanded ^ expanded.contains(&g.token))), s.actions.entries.iter().map(|a| a.category));
        let view = self.display.lists.entry(list.addr()).or_insert_with(|| ManagedList::new(list));
        let windows: Vec<_> =
            view.update_with_template(&self.widgets, manager, &rows, |i| template(rows[i]), |_, _| Ok(()))?.iter().map(|r| r.root.addr()).collect();
        for (w, row) in windows.into_iter().zip(rows) {
            let Some(button) = self.widgets.button(w, c"button_diploaction")? else { continue };
            match row {
                Row::Category(token) => {
                    let g = s.actions.groups.iter().find(|g| g.token == token).ok_or("missing diplomacy category")?;
                    self.caption(button, &g.caption)?;
                    self.widgets.button_frame(button, 0)?;
                    self.bind(button, Binding::Local(Local::Category(token)))?;
                    self.action_sprite(manager, w, c"category_icon", &g.sprite)?;
                    if let Some(icon) = self.widgets.icon(w, c"expand")? {
                        let open = g.expanded ^ self.display.state.expanded.contains(&token);
                        self.widgets.frame(FrameTarget::Icon(icon), 1 + i32::from(open))?;
                    }
                }
                Row::Action(index) => {
                    let a = &s.actions.entries[index];
                    self.caption(button, &a.caption)?;
                    self.widgets.button_frame(button, if a.category.is_some() || a.allowed { 1 } else { 2 })?;
                    self.tip_full(button.0, &a.button.main, &a.button.delayed);
                    if let Some(outgoing) = &a.outgoing {
                        self.bind(button, Binding::Outgoing(outgoing.clone()))?;
                    } else if let Some(command) = &a.command {
                        self.bind(button, Binding::Order(command.clone()))?;
                    }
                    self.widgets.enabled(button, a.category.is_none() || a.enabled)?;
                    self.action_sprite(manager, w, c"action_icon", &a.sprite)?;
                    self.action_indicator(w, c"diplomat", a.diplomat.as_ref(), 1)?;
                    self.action_indicator(w, c"cb_list_icon", a.casus_belli.as_ref(), 1)?;
                    self.action_indicator(
                        w,
                        c"ai_accept",
                        a.acceptance.as_ref().map(|(_, tip)| tip),
                        1 + i32::from(a.acceptance.as_ref().is_some_and(|(accept, _)| *accept)),
                    )?;
                }
                _ => unreachable!(),
            }
        }
        Ok(())
    }

    fn action_indicator(&mut self, w: usize, name: &CStr, tip: Option<&Tip>, frame: i32) -> Result<()> {
        if let Some(icon) = self.widgets.icon(w, name)? {
            self.widgets.row_scripted(w, icon.0, tip.is_some())?;
            self.widgets.frame(FrameTarget::Icon(icon), frame)?;
            if let Some(tip) = tip {
                self.tip_full(icon.0, &tip.main, &tip.delayed);
            }
        }
        Ok(())
    }

    fn action_sprite(&self, manager: GuiManager, w: usize, name: &CStr, key: &GameText) -> Result<()> {
        let Some(icon) = self.widgets.icon(w, name)? else { return Ok(()) };
        self.widgets.row_scripted(w, icon.0, !key.is_empty())?;
        if key.is_empty() {
            return Ok(());
        }
        let m = self.widgets.m;
        let scene = manager.scene(m)?.ok_or("missing diplomacy scene")?;
        if game_string::with_string(m, key.as_bytes(), |s| FIND_SPRITE.call(m, [scene.addr(), s]))? != 0 {
            let getter = m.vslot(icon.0, SCALE)?;
            if getter == 0 {
                return Err("missing diplomacy icon scale".into());
            }
            // SAFETY: Only the GUI thread owns this live icon. Its checked
            // scale method returns a float in XMM0, which Memory::call cannot read.
            let scale = unsafe {
                let get: unsafe extern "C" fn(usize) -> f32 = std::mem::transmute(getter);
                get(icon.0)
            };
            panels::development::icons::sprite(&self.widgets, icon.0, key.as_bytes())?;
            self.widgets.set_f32(icon.0, ICON_SCALE_SLOT, scale)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expanded_actions_follow_their_category_in_panel_order() {
        let entries = [Some(3), Some(1), None, Some(3), Some(2)];
        let collapsed = visible_rows((1..=9).map(|k| (k, false)), entries.into_iter());
        assert_eq!(collapsed.len(), 10);
        assert_eq!(template(collapsed[0]), b"diploactionentry");
        assert_eq!(template(collapsed[1]), b"diploactionentry_category");
        let expanded = visible_rows([(1, true), (2, false), (3, true)], entries.into_iter());
        use Row::{Action, Category};
        assert_eq!(expanded, [Action(2), Category(1), Action(1), Category(2), Category(3), Action(0), Action(3)]);
    }
}
