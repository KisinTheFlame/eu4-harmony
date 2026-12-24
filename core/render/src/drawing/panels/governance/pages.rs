use super::*;
use eu4_harmony_core_native::game_string;
use std::ffi::CString;
const SET_GOVERNANCE_SPRITE: usize = 0x2b0;
const PROGRESS: usize = 0xa8;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf26f47, "48 8b b8 b0 02 00 00", "crown land interaction sprite setter").uses(&[SET_GOVERNANCE_SPRITE]),
        Point::keep(0xf26f69, "c7 44 24 20 47 46 58 5f", "crown land sprite prefix"),
        Point::keep(0x13b4a17, "ff 90 a8 00 00 00", "government power percentage").uses(&[PROGRESS]),
    ]
}

pub(super) fn indices(n: usize) -> Vec<usize> {
    (0..n).collect()
}
pub(super) fn culture_frame(status: i32) -> Option<i32> {
    match status {
        3 => Some(1),
        2 => Some(2),
        1 => Some(3),
        _ => None,
    }
}
pub(super) fn field(name: &str) -> Result<CString> {
    CString::new(name).map_err(|_| "invalid control name".into())
}
impl View<'_> {
    pub(super) fn interaction(&mut self, row: usize, key: &CStr, item: &data::Interaction) -> Result<()> {
        self.button(row, key, Some(&item.action))?;
        self.button_sprite(row, key, item.sprite.as_bytes())
    }
    pub(super) fn button_sprite(&self, row: usize, key: &CStr, name: &[u8]) -> Result<()> {
        if let Some(b) = self.widgets.button(row, key)? {
            self.sprite(b.0, name)?;
        }
        Ok(())
    }
    pub(super) fn sprite(&self, object: usize, name: &[u8]) -> Result<()> {
        if !name.is_empty() {
            game_string::with_string(self.widgets.m, name, |at| self.widgets.set(object, SET_GOVERNANCE_SPRITE, &[object, at]))?;
        }
        Ok(())
    }
    fn cultures(&mut self, root: usize, c: &data::Government) -> Result<()> {
        let ordinary = self.widgets.subwindow(root, b"cultures_window")?;
        let assimilated = self.widgets.subwindow(root, b"assimilated_cultures_window")?;
        let visible = self.state.menu == Menu::Closed;
        self.widgets.window(ordinary, visible && !c.assimilation)?;
        self.widgets.window(assimilated, visible && c.assimilation)?;
        let window = if c.assimilation { assimilated } else { ordinary };
        if !visible || window == 0 {
            return Ok(());
        }
        self.label(window, c"accepted_culture_slots", &c.slots)?;
        let lists = [
            ("accepted_cultures_listbox", "gov_view_cultureviewitem", "accepted_sort_union_btn"),
            ("non_accepted_cultures_listbox", "gov_view_cultureviewitem", "non_accepted_sort_brother_btn"),
            ("assimilated_cultures_listbox", "gov_view_presentcultureviewitem", "assimilated_sort_status_btn"),
            ("assimilated_culture_groups_listbox", "gov_view_presentculturegroupviewitem", "non_accepted_sort_bonus_btn"),
        ];
        for (i, values) in [&c.accepted, &c.other].into_iter().enumerate() {
            let index = usize::from(c.assimilation) * 2 + i;
            let (name, template, status) = lists[index];
            let prefix = if i == 0 { "accepted" } else { "non_accepted" };
            for (button, col) in [
                (format!("{prefix}_sort_name_btn"), Column::Name),
                (format!("{prefix}_sort_dev_btn"), Column::Development),
                (status.to_owned(), Column::Status),
            ] {
                let tip = match col {
                    Column::Name => &c.sort_name,
                    Column::Development => &c.sort_development,
                    Column::Status => &c.sort_group,
                };
                self.local(window, &field(&button)?, Local::Sort(index, col), tip)?;
            }
            let sorted = self.state.sort[index].sorted(values);
            let keys: Vec<_> = sorted.iter().map(|v| v.id as usize).collect();
            let rows = self.list(window, name.as_bytes(), template.as_bytes(), &keys)?;
            for (row, v) in rows.into_iter().zip(sorted) {
                self.label_pair(row, c"name", &v.name, &v.name_tip)?;
                self.label_pair(row, c"dev", &v.dev, &v.dev_tip)?;
                self.icon_pair(row, c"acceptance_level_icon", culture_frame(v.status), &v.status_tip)?;
                if !c.assimilation {
                    self.button(row, c"select_button", v.primary.as_ref())?;
                    self.button(row, c"promote_button", v.promote.as_ref())?;
                    self.button(row, c"demote_button", v.demote.as_ref())?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn government(&mut self, page: usize, root: usize, c: &data::Government) -> Result<()> {
        self.label(root, c"government_name", &c.name)?;
        self.label(root, c"monarch_cultures", &c.primary)?;
        self.button(root, c"government_upgrade", Some(&c.upgrade))?;
        if let Some(button) = self.widgets.button(root, c"government_upgrade")? {
            self.widgets.button_frame(button, c.rank)?
        }
        self.button(root, c"strengthen_government", Some(&c.strengthen))?;
        for (mode, key) in [(false, "absolutism"), (true, "revolutionary_zeal")] {
            for (prefix, value) in [("", &c.authority), ("max_", &c.maximum)] {
                let label = field(&format!("{prefix}{key}_value"))?;
                if let Some(l) = self.widgets.label(root, &label)? {
                    self.widgets.visible(l.0, mode == c.zeal)?;
                    if mode == c.zeal {
                        self.widgets.text(l, value.as_bytes())?;
                        self.tip(l.0, value)
                    }
                }
                self.icon(root, &field(&format!("{prefix}{key}_icon"))?, (mode == c.zeal).then_some(1), value)?;
            }
        }
        self.local_pair(root, c"government_change", Local::Toggle(Menu::Reforms), &c.change)?;
        self.local(root, c"modifier_view_button", Local::Toggle(Menu::Modifiers), &GameText::empty())?;
        self.cultures(root, c)?;
        let modifiers = self.widgets.subwindow(root, b"modifier_view")?;
        self.widgets.window(modifiers, self.state.menu == Menu::Modifiers)?;
        if modifiers != 0 && self.state.menu == Menu::Modifiers {
            self.label(modifiers, c"description", &c.modifier_description)?;
            self.local(modifiers, c"back_button", Local::Toggle(Menu::Closed), &GameText::empty())?;
            let rows = self.list(modifiers, b"modifier_listbox", b"gov_view_modifierviewitem", &indices(c.modifiers.len()))?;
            for (row, v) in rows.into_iter().zip(&c.modifiers) {
                self.tip_pair(row, &v.tip);
                self.label_pair(row, c"modifier_text", &v.text, &v.tip)?;
                if let Some(icon) = self.widgets.icon(row, c"modifier_icon")? {
                    let path = [b"gfx/interface/ideas_EU4/".as_slice(), v.key.as_bytes(), b".dds"].concat();
                    panels::development::icons::texture(&self.widgets, icon.0, &path)?;
                    self.tip_pair(icon.0, &v.tip);
                }
            }
        }
        let chooser = self.widgets.m.ptr(page + REFORM)?;
        if chooser != 0 && self.widgets.m.ptr(chooser)? == self.widgets.m.at(eu4_harmony_core_native::objects::gui::classes::REFORM_SELECT) {
            let window = self.widgets.m.ptr(chooser + REFORM_ROOT)?;
            self.external(window, self.state.menu == Menu::Reforms)?;
            if window != 0 && self.state.menu == Menu::Reforms {
                self.local(window, c"back_button", Local::Toggle(Menu::Closed), &GameText::empty())?;
                self.label(window, c"government_type", &c.name)?;
                self.label(window, c"reform_progress_label", &c.progress)?;
                self.label(window, c"reform_upgrades_available", &c.available)?;
                if let Some(bar) = self.widgets.icon(window, c"reform_progress")? {
                    self.widgets.set(bar.0, PROGRESS, &[bar.0, c.progress_percent as usize])?;
                    self.tip(bar.0, &c.progress);
                }
                self.button(window, c"expand_administration_button", None)?;
                let list = self.special(window, b"reform_level_list", true)?;
                let tiers = self.windows(list, true, b"gov_view_reform_level_entry_1", c.tiers.len())?;
                for (tier, values) in tiers.into_iter().zip(&c.tiers) {
                    self.label(tier, c"reform_level_title", &values.name)?;
                    let items = self.nested(tier, b"reform_level_1", b"gov_view_reform_entry", &indices(values.reforms.len()))?;
                    self.label(tier, c"selected_reform_title", &GameText::empty())?;
                    for (row, item) in items.into_iter().zip(&values.reforms) {
                        if item.selected {
                            self.label(tier, c"selected_reform_title", &item.name)?
                        }
                        self.button_sprite(row, c"reform_button", item.sprite.as_bytes())?;
                        if let Some(icon) = self.widgets.icon(row, c"reform_icon")? {
                            self.sprite(icon.0, item.sprite.as_bytes())?;
                            self.tip_full(icon.0, &item.action.tooltip, &item.action.delayed)
                        }
                        self.button(row, c"reform_button", Some(&item.action))?;
                        if let Some(b) = self.widgets.button(row, c"reform_button")? {
                            self.widgets.button_frame(b, if item.selected { 2 } else { 1 })?
                        }
                    }
                }
            }
        }
        let list = self.special(root, b"specific_governments_list", true)?;
        let mechanics = self.windows(list, true, b"government_mechanic_interactions", c.mechanics.len())?;
        for (row, m) in mechanics.into_iter().zip(&c.mechanics) {
            let list = self.special(row, b"government_interaction_list", true)?;
            let templates: Vec<_> = m.interactions.iter().map(|item| item.template.clone()).collect();
            let buttons = self.interaction_rows(list, templates)?;
            for (button, item) in buttons.into_iter().zip(&m.interactions) {
                self.interaction(button, c"government_interaction_button", item)?;
                for key in [c"government_power_bar", c"government_power_bar_frame"] {
                    if let Some(icon) = self.widgets.icon(button, key)? {
                        self.widgets.visible(icon.0, item.bar.is_some())?;
                        if let Some(bar) = &item.bar {
                            if key == c"government_power_bar" {
                                self.widgets.set(icon.0, PROGRESS, &[icon.0, bar.percent as usize])?;
                            }
                            self.tip(icon.0, &bar.label);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
