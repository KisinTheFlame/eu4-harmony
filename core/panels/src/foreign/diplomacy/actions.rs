use super::*;
use crate::foreign::subjects::ICON_SCALE_SLOT;
use eu4_harmony_core_domain::Tip;
use eu4_harmony_core_native::objects::{gui::functions::FIND_SPRITE, GuiManager};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Category(u32),
    Action(usize),
}

const SCALE: usize = 0x2f0;
pub(in crate::foreign) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xef368a, "ff 92 f0 02 00 00", "Read the diplomacy icon scale").uses(&[SCALE]),
        Point::keep(0xef20b6, "48 8b 91 e8 02 00 00 0f 28 ce 48 8b c8 ff d2", "Restore the diplomacy icon scale").uses(&[ICON_SCALE_SLOT]),
    ]
}

fn template(row: Row) -> &'static [u8] {
    match row {
        Row::Category(_) => b"diploactionentry_category",
        Row::Action(_) => b"diploactionentry",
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

fn action_button_style(a: &eu4_harmony_core_domain::foreign::countries::actions::Entry) -> (bool, i32) {
    (a.enabled, if a.category.is_some() { 1 } else { 2 })
}

impl View<'_, '_> {
    pub(super) fn actions(&mut self, s: &Diplomacy, state: &State) -> Result<()> {
        let expanded = &state.expanded;
        let rows =
            visible_rows(s.actions.groups.iter().map(|g| (g.token, g.expanded ^ expanded.contains(&g.token))), s.actions.entries.iter().map(|a| a.category));
        let specs = rows.iter().map(|&row| {
            let key = match row {
                Row::Category(token) => token as usize,
                Row::Action(i) => (1usize << 32) + i,
            };
            RowSpec::new(key, template(row))
        });
        self.rows(ListSpec::list(b"diploaction_list"), specs, |view, i| {
            let name = c"button_diploaction";
            let Some(button) = view.widgets().button(view.window().addr(), name)? else { return Ok(()) };
            match rows[i] {
                Row::Category(token) => {
                    let g = s.actions.groups.iter().find(|g| g.token == token).ok_or("missing diplomacy category")?;
                    let node = ButtonNode::local(name, Local::Category(token), TipSpec::Empty).frame(0);
                    view.button_at(button, node, |w, b| super::super::view::caption(w, b, &g.caption))?;
                    view.action_sprite(c"category_icon", &g.sprite)?;
                    let open = g.expanded ^ expanded.contains(&token);
                    view.image(IconNode::new(c"expand", TipSpec::Empty).frame(Some(1 + i32::from(open))))?;
                }
                Row::Action(index) => {
                    let a = &s.actions.entries[index];
                    let (enabled, frame) = action_button_style(a);
                    let click = Click::Action { enabled, intent: Binding::Outgoing(a.outgoing.clone()) };
                    let node = ButtonNode::new(name, click, &a.button).frame(frame);
                    view.button_at(button, node, |w, b| super::super::view::caption(w, b, &a.caption))?;
                    view.action_sprite(c"action_icon", &a.sprite)?;
                    view.action_indicator(c"diplomat", a.diplomat.as_ref(), 1)?;
                    view.action_indicator(c"cb_list_icon", a.casus_belli.as_ref(), 1)?;
                    view.action_indicator(
                        c"ai_accept",
                        a.acceptance.as_ref().map(|(_, tip)| tip),
                        1 + i32::from(a.acceptance.as_ref().is_some_and(|(accept, _)| *accept)),
                    )?;
                }
            }
            Ok(())
        })
    }

    fn action_indicator(&mut self, name: &CStr, tip: Option<&Tip>, frame: i32) -> Result<()> {
        self.image(IconNode::new(name, tip).show(RowScripted(tip.is_some())).frame(Some(frame))).map(drop)
    }

    fn action_sprite(&mut self, name: &CStr, key: &GameText) -> Result<()> {
        let w = self.widgets();
        let Some(icon) = w.icon(self.window().addr(), name)? else { return Ok(()) };
        self.image_at(icon, IconNode::new(name, TipSpec::Empty).show(RowScripted(!key.is_empty())), |_, _| Ok(()))?;
        if key.is_empty() {
            return Ok(());
        }
        let m = w.m;
        let manager = GuiManager::current(m)?.ok_or("no GUI manager")?;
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
            panels::development::icons::sprite(w, icon.0, key.as_bytes())?;
            w.set_f32(icon.0, ICON_SCALE_SLOT, scale)?;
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

    #[test]
    fn top_level_actions_use_red_frame_and_honor_enablement() {
        use eu4_harmony_core_domain::foreign::{countries::actions::Entry, Outgoing};
        let make = |category, enabled, allowed| Entry {
            category,
            caption: GameText::empty(),
            sprite: GameText::empty(),
            enabled,
            allowed,
            button: Tip::default(),
            diplomat: None,
            casus_belli: None,
            acceptance: None,
            outgoing: Outgoing::Peace { sender: Tag(1), target: Tag(2) },
        };
        for allowed in [false, true] {
            assert_eq!(action_button_style(&make(None, true, allowed)), (true, 2));
            assert_eq!(action_button_style(&make(None, false, allowed)), (false, 2));
            assert_eq!(action_button_style(&make(Some(0x28dd), true, allowed)), (true, 1));
            assert_eq!(action_button_style(&make(Some(0x28dd), false, allowed)), (false, 1));
        }
    }
}
