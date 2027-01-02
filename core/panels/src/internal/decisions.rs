use super::*;
use eu4_harmony_core_domain::internal::Decisions;
use eu4_harmony_core_native::{
    game_string,
    objects::gui::{functions::FIND_SPRITE, GuiTextBox},
};
const POLICY_COLUMNS: usize = 5;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x1062ba8, "ff 90 c8 00 00 00 48 85 c0 74 2a 48 8d 88 c8 00 00 00 48 8b 41 08", "Find the decision info icon and its click signal")
            .uses(&[GuiWindow::FIND_ICON, eu4_harmony_core_native::objects::GuiButton::SIGNAL, eu4_harmony_core_native::objects::GuiSignal::LISTENERS]),
        Point::keep(0x1062bda, "ff 50 08", "Subscribe to clicks on the decision info icon").uses(&[eu4_harmony_core_native::objects::GuiSignal::SUBSCRIBE]),
        // The compiler divides by the column count using the high half
        // of a signed multiply and one additional right shift.
        Point::keep(0xfcd607, "b8 67 66 66 66 f7 e9 d1 fa 44 8b ea 41 c1 ed 1f 41 ff c5", "Five policy modifiers per row")
            .uses(const { &[(1usize << 33).div_ceil(POLICY_COLUMNS)] }),
    ]
}

// Reserve descending identities for vacant slots so new policies get new receivers.
fn policy_slots(active: impl Iterator<Item = u64>, maximum: usize) -> Vec<u64> {
    let mut ids = active.collect::<Vec<_>>();
    ids.extend((ids.len()..maximum).map(|slot| u64::MAX - slot as u64));
    ids
}

fn texture(w: &WidgetPass, root: GuiWindow, name: &CStr, path: &GameText) -> Result<()> {
    if let Some(icon) = w.icon(root.addr(), name)? {
        panels::development::icons::texture(w, icon.0, path.as_bytes())?;
    }
    Ok(())
}

impl View<'_, '_> {
    fn decision_list(&mut self, d: &Decisions) -> Result<()> {
        let rows = d.decisions.iter().map(|item| {
            let template: &[u8] = if item.major { b"countrydecisionsview_major_decision_entry" } else { b"countrydecisionsview_decision_entry" };
            RowSpec::new(item.id as usize, template)
        });
        self.initialized_list(
            ListSpec::list(b"decisions_listbox"),
            rows,
            |w, i, window| {
                let root = window.addr();
                let item = &d.decisions[i];
                if let Some(banner) = w.icon(root, c"decisions_banner")? {
                    view::tint(w, banner.0, item.banner.kind, item.banner.rgba, item.banner.flag)?;
                }
                if let Some(icon) = w.icon(root, c"decision_icon")? {
                    let scene = GuiManager::current(w.m)?.ok_or("missing GUI manager")?.scene(w.m)?.ok_or("missing GUI scene")?.addr();
                    let exists = game_string::with_string(w.m, item.sprite.as_bytes(), |key| FIND_SPRITE.call(w.m, [scene, key]))? != 0;
                    if exists {
                        panels::development::icons::sprite(w, icon.0, item.sprite.as_bytes())?;
                    } else {
                        w.scripted(icon.0, false)?;
                    }
                }

                Ok(())
            },
            |row, i| {
                let item = &d.decisions[i];
                row.label_tip(c"title", &item.title, &item.description)?;
                let highlight = (!item.targets.is_empty()).then(|| Action::Highlight(item.targets.as_ref().into()));
                row.clickable_icon(IconNode::new(c"info_icon", &item.info).provinces(&item.targets), &rites::CLICKS, highlight, IconRole::Link, |_, _| Ok(()))?;
                row.button(choice(c"decision_checkbox", &item.notice).frame(1 + i32::from(!item.muted)))?;
                row.command(c"select_button", &item.select)
            },
        )
    }

    fn policy_list(&mut self, name: &[u8], entries: &[Entry]) -> Result<()> {
        let rows = entries.iter().map(|item| RowSpec::new(item.id as usize, b"countrydecisionsview_pickpolicy"));
        self.initialized_list(
            ListSpec::list(name),
            rows,
            |w, i, root| texture(w, root, c"policy_icon", &entries[i].values[2]),
            |row, i| {
                let item = &entries[i];
                row.label_tip(c"title", &item.values[0], &item.choice)?;
                row.icon_tip(c"policy_icon", &item.choice)?;
                row.label(c"effect", &item.values[1])?;
                let w = row.widgets();
                if let Some(label) = w.label(row.window().addr(), c"effect")? {
                    let renderer = GuiTextBox::from_addr(label.0).ok_or("missing policy effect label")?.renderer(w.m)?;
                    if renderer.map(|r| r.truncated(w.m)).transpose()?.unwrap_or(false) {
                        row.text_tip(c"effect", &item.values[1])?;
                    } else {
                        row.text_tip(c"effect", &item.choice)?;
                    }
                }
                row.button(choice_closing(c"select", &item.choice, AfterConfirm::ClosePopup)).map(drop)
            },
        )
    }

    fn policy_modifiers(&mut self, modifiers: &[Entry]) -> Result<()> {
        // The game keeps a trailing empty row for a full multiple of five.
        let count = if modifiers.is_empty() { 0 } else { modifiers.len() / POLICY_COLUMNS + 1 };
        self.list(b"modifiers_description_list", b"countrydecisionsview_policymodifier_row", 0..count, |row, i| {
            let first = i * POLICY_COLUMNS;
            let items = &modifiers[first..modifiers.len().min(first + POLICY_COLUMNS)];
            let rows = items.iter().map(|item| RowSpec::new(item.id as usize, b"countrydecisionsview_policymodifier"));
            row.initialized_list(
                ListSpec::list(b"list"),
                rows,
                |w, i, root| texture(w, root, c"modifier_icon", &items[i].values[1]),
                |cell, i| {
                    let item = &items[i];
                    cell.label_tip(c"modifier_value", &item.values[0], &item.choice)?;
                    cell.icon_tip(c"modifier_icon", &item.choice)
                },
            )
        })
    }
    pub(super) fn decisions(&mut self, d: &Decisions, open: bool) -> Result<()> {
        self.image(IconNode::new(c"domesticpanel_bg", TipSpec::Empty).show(Scripted(!open)))?;
        if let Some(mut window) = self.subwindow(b"decisions_window", Some(!open))? {
            window.decision_list(d)?;
        }
        let costs = [c"adm_cost", c"dip_cost", c"mil_cost"];
        if let Some(mut policies) = self.subwindow(b"policies_window", Some(true))? {
            policies.policy_modifiers(&d.modifiers)?;
            let groups = [c"adminstrative_policies", c"diplomacy_policies", c"military_policies"];
            for (i, c) in d.policies.iter().enumerate() {
                let capacity = [c"adm_capacity", c"dip_capacity", c"mil_capacity"][i];
                policies.label_tip(capacity, &c.capacity, &c.capacity_tip)?;
                policies.icon_tip([c"adm_capacity_icon", c"dip_capacity_icon", c"mil_capacity_icon"][i], &c.capacity_tip)?;
                policies.label_tip(costs[i], &c.cost, &c.cost_tip)?;
                policies.icon_tip([c"adm_cost_icon", c"dip_cost_icon", c"mil_cost_icon"][i], &c.cost_tip)?;
                let keys = policy_slots(c.active.iter().map(|r| r.id), c.maximum);
                let rows = keys.into_iter().map(|id| {
                    RowSpec::new(id as usize, if id > u64::MAX / 2 { b"countrydecisionsview_possiblepolicy" } else { b"countrydecisionsview_activepolicy" })
                });
                policies.group(groups[i], rows, |row, j| {
                    if let Some(active) = c.active.get(j) {
                        for (name, sprite) in [c"button1", c"button2"].into_iter().zip(&active.values) {
                            row.button(choice(name, &active.choice).sprite(sprite.as_bytes()))?;
                        }
                    } else {
                        let free = j < c.free;
                        let tip = if free { &d.vacant_free } else { &d.vacant };
                        row.button(ButtonNode::local(c"button", Local::Policies, tip).sprite(if free {
                            b"GFX_policy_icon_frame_free"
                        } else {
                            b"GFX_policy_icon_frame_empty"
                        }))?;
                    }
                    Ok(())
                })?;
            }
        }
        if let Some(mut popup) = self.subwindow(b"new_policy_window", Some(open))? {
            let none = d.policies.iter().all(|c| c.available.is_empty());
            popup.field(LabelNode::new(c"no_policy_explanation", none.then(|| d.no_policy.as_bytes()), TipSpec::Empty).show(Scripted(none)))?;
            popup.local(c"back", Local::Back, TipSpec::Empty)?;
            let lists: [&[u8]; 3] = [b"adm_list", b"dip_list", b"mil_list"];
            for (i, c) in d.policies.iter().enumerate() {
                popup.label_tip([c"adm_count", c"dip_count", c"mil_count"][i], &c.count, &c.count_tip)?;
                popup.icon_tip(costs[i], &c.cost_tip)?;
                popup.policy_list(lists[i], &c.available)?;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn policy_slots_preserve_active_policies_above_a_reduced_limit() {
        assert_eq!(policy_slots([3, 4].into_iter(), 1), [3, 4]);
        assert!(policy_slots(std::iter::empty(), 0).is_empty());
        let initial = policy_slots([3].into_iter(), 3);
        let added = policy_slots([3, 4].into_iter(), 3);
        assert_eq!(initial.len(), 3);
        assert_ne!(initial[1], added[1]);
        assert_ne!(initial[1], initial[2]);
        assert_eq!(initial[2], added[2]);
    }
}
