use super::*;
use eu4_harmony_core_native::{game_string, objects::GuiElement};
use std::ffi::CString;
const SET_GOVERNANCE_SPRITE: usize = 0x2b0;
pub(super) const PROGRESS: usize = 0xa8;
const KEEP_TOP_BACKGROUND: usize = 0x6a0;
const REFORMS_PER_ROW: usize = 0xe0;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xf26f47, "48 8b b8 b0 02 00 00", "crown land interaction sprite setter").uses(&[SET_GOVERNANCE_SPRITE]),
        Point::keep(0xf26f69, "c7 44 24 20 47 46 58 5f", "crown land sprite prefix"),
        Point::keep(0x13b4a17, "ff 90 a8 00 00 00", "government power percentage").uses(&[PROGRESS]),
        Point::keep(0xf360d0, "ff 90 70 02 00 00", "Disable absolutism icon").uses(&[GuiElement::DISABLE_INPUT]),
        Point::keep(0xf36133, "ff 90 68 02 00 00", "Enable absolutism icon").uses(&[GuiElement::ENABLE_INPUT]),
        Point::keep(0xf397a8, "80 bb a0 06 00 00 00", "Keep the top government background").uses(&[KEEP_TOP_BACKGROUND]),
        Point::keep(0x1058ccc, "f7 b9 e0 00 00 00", "horizontal reform count from the position definition").uses(&[REFORMS_PER_ROW]),
        Point::keep(0xed2193, "49 8b 45 00 49 8b cd ff 90 00 03 00 00", "Extend regency clears script hide without immediate show")
            .uses(&[panels::scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT]),
        Point::keep(0xed228f, "ff 90 00 03 00 00 33 d2", "Abdicate clears script hide without immediate show")
            .uses(&[panels::scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT]),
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

pub(super) fn reform_template(count: usize, capacity: usize) -> Result<GameText> {
    let rows = count.div_ceil(capacity).clamp(1, 3);
    GameText::from_bytes(format!("gov_view_reform_level_entry_{rows}")).map_err(|_| "invalid reform template".into())
}

impl View<'_> {
    fn reform_levels(&mut self, window: usize, levels: &[data::Tier]) -> Result<()> {
        let list = self.special(window, b"reform_level_list", true)?;
        if list == 0 {
            return Ok(());
        }
        let anchor = panels::development::rows::template(&self.widgets, b"number_of_reforms_per_row")?;
        let width = if anchor == 0 { 0 } else { self.widgets.m.i32(anchor + REFORMS_PER_ROW)? };
        let capacity = if width > 0 { width as usize } else { 4 };
        let templates = levels.iter().map(|v| reform_template(v.reforms.len(), capacity)).collect::<Result<Vec<_>>>()?;
        // A vacant tier retains the template's transparent placeholders.
        // Rebuild after a selection changes their number so a retired
        // modifier image can never replace an empty placeholder.
        let slots: Vec<_> = levels.iter().map(|tier| tier.modifiers.as_ref().map(|values| values.len())).collect();
        if self.display.reform_slots != slots {
            self.display.templates.remove(&list);
        }
        let tiers = self.named_rows(list, b"gov_view_reform_level_entry_1", templates)?;
        self.display.reform_slots = slots;
        for (tier, values) in tiers.into_iter().zip(levels) {
            self.label(tier, c"reform_level_title", &values.name)?;
            self.label(tier, c"selected_reform_title", &values.title)?;
            self.label(tier, c"selected_reform_description", &values.description)?;
            if let Some(modifiers) = &values.modifiers {
                for i in 1..=6 {
                    let item = modifiers.get(i - 1);
                    if let Some(icon) = self.widgets.icon(tier, &field(&format!("modifier_icon_{i}"))?)? {
                        if let Some(value) = item {
                            panels::development::icons::texture(&self.widgets, icon.0, value.texture.as_bytes())?;
                        }
                        self.widgets.scripted(icon.0, item.is_some())?;
                    }
                    if let Some(value) = item {
                        self.label(tier, &field(&format!("modifier_desc_{i}"))?, &value.value)?;
                    }
                }
            }
            for (line, chunk) in values.reforms.chunks(capacity).enumerate() {
                let name = format!("reform_level_{}", line + 1);
                // The selected image replaces a template sprite. Retire that
                // row on deselection to restore the original hidden sprite.
                let keys: Vec<_> = chunk.iter().enumerate().map(|(i, item)| 2 * i + usize::from(item.selected)).collect();
                let items = self.nested(tier, name.as_bytes(), b"gov_view_reform_entry", &keys)?;
                for (row, item) in items.into_iter().zip(chunk) {
                    self.reform_entry(row, item)?;
                }
            }
        }
        Ok(())
    }

    fn reform_entry(&mut self, row: usize, item: &data::Reform) -> Result<()> {
        if let Some(icon) = self.widgets.icon(row, c"reform_icon")? {
            self.widgets.scripted(icon.0, item.selected)?;
            if item.selected {
                self.sprite(icon.0, item.sprite.as_bytes())?;
                self.tips.pair(icon.0, &item.action.tooltip, &item.action.delayed);
            }
        }
        if let Some(frame) = self.widgets.icon(row, c"reform_selected_frame")? {
            self.widgets.scripted(frame.0, item.selected)?;
        }
        self.button_sprite(row, c"reform_button", item.sprite.as_bytes())?;
        self.button(row, c"reform_button", Some(&item.action))
    }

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
    fn cultures(&mut self, page: usize, root: usize, c: &data::Government) -> Result<()> {
        let ordinary = self.widgets.subwindow(root, b"cultures_window")?;
        let assimilated = self.widgets.subwindow(root, b"assimilated_cultures_window")?;
        let visible = self.state.menu == Menu::Closed;
        // The selected culture window stays open under both secondary views.
        // Only its lists and the slot count disappear.
        self.widgets.window(ordinary, !c.assimilation)?;
        self.widgets.window(assimilated, c.assimilation)?;
        if let Some(icon) = self.widgets.icon(root, c"background")? {
            self.widgets.visible(icon.0, visible)?;
        }
        if let Some(icon) = self.widgets.icon(root, c"bg_top")? {
            self.widgets.scripted(icon.0, !visible || self.widgets.m.u8(page + KEEP_TOP_BACKGROUND)? != 0)?;
        }
        let window = if c.assimilation { assimilated } else { ordinary };
        if window == 0 {
            return Ok(());
        }
        if let Some(label) = self.widgets.label(window, c"accepted_culture_slots")? {
            self.widgets.text(label, c.slots.as_bytes())?;
            self.widgets.visible(label.0, visible)?;
            self.tips.tip(label.0, &c.tips.capacity_tip);
        }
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
            let list = self.widgets.listbox(window, name.as_bytes())?;
            if list != 0 {
                self.widgets.visible(list + GuiListBox::ELEMENT, visible)?;
            }
            if !visible {
                continue;
            }
            for (row, v) in rows.into_iter().zip(sorted) {
                self.label_pair(row, c"name", &v.name, &v.name_tip)?;
                self.label_pair(row, c"dev", &v.dev, &v.dev_tip)?;
                if let Some(icon) = self.widgets.icon(row, c"acceptance_level_icon")? {
                    let frame = culture_frame(v.status);
                    self.widgets.row_scripted(row, icon.0, frame.is_some())?;
                    if let Some(frame) = frame {
                        self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                        self.tips.tip(icon.0, &v.status_tip);
                    }
                }
                if !c.assimilation {
                    for (name, order) in [(c"select_button", &v.primary), (c"promote_button", &v.promote), (c"demote_button", &v.demote)] {
                        if let Some(button) = self.widgets.button(row, name)? {
                            self.widgets.row_scripted(row, button.0, order.is_some())?;
                            if let Some(action) = order {
                                self.bind_button(button, action)?;
                            } else {
                                self.widgets.enabled(button, name == c"demote_button" && v.demote_enabled)?;
                            }
                            if name == c"demote_button" {
                                self.widgets.button_frame(button, v.demote_frame)?;
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn rank_modifiers(&mut self, root: usize, modifiers: &[data::RankModifier], tips: &[data::Tip; 3]) -> Result<()> {
        for (i, tip) in tips.iter().enumerate() {
            let index = i + 1;
            let item = modifiers.get(index - 1);
            if let Some(icon) = self.widgets.icon(root, &field(&format!("icon_government_desc_{index}"))?)? {
                if let Some(item) = item {
                    panels::development::icons::texture(&self.widgets, icon.0, item.texture.as_bytes())?;
                    self.tips.tip(icon.0, tip);
                }
                self.widgets.scripted(icon.0, item.is_some())?;
            }
            if let Some(label) = self.widgets.label(root, &field(&format!("government_desc_{index}"))?)? {
                self.widgets.text(label, item.map_or(&[][..], |item| item.description.as_bytes()))?;
                self.tips.tip(label.0, tip);
            }
        }
        Ok(())
    }

    pub(super) fn government(&mut self, idler: usize, page: usize, root: usize, c: &data::Government) -> Result<()> {
        if let Some(field) = self.widgets.label(root, c"government_name")? {
            let title_key = GovTitleKey { incarnation: self.incarnation, page, root, gov_kind: c.gov_kind, rank: c.rank };
            if GOV_TITLE_CACHE.get() != Some(title_key) {
                self.widgets.text(field, c.name.as_bytes())?;
                GOV_TITLE_CACHE.set(Some(title_key));
            }
            self.tips.tip(field.0, &c.tips.name);
        }
        self.icon(root, c"government_type_icon", Some(c.type_frame), &c.type_tip)?;
        self.rank_modifiers(root, &c.rank_modifiers, &c.tips.rank)?;
        self.revolution(idler, root, &c.revolution)?;
        self.label_pair(root, c"monarch_cultures", &c.primary, &c.tips.cultures)?;
        for key in [c"primary_culture", c"monarch_cultures_icon"] {
            if let Some(icon) = self.widgets.icon(root, key)? {
                self.tips.tip(icon.0, &c.tips.cultures_icon);
            }
        }
        self.button(root, c"government_upgrade", Some(&c.upgrade))?;
        if let Some(button) = self.widgets.button(root, c"government_upgrade")? {
            self.widgets.button_frame(button, c.rank)?
        }
        self.button(root, c"strengthen_government", Some(&c.strengthen))?;
        for (mode, key, alias, value, tip) in [
            (false, "absolutism", c"government_absolutism", &c.authority, &c.tips.absolutism),
            (false, "max_absolutism", c"government_max_absolutism", &c.maximum, &c.tips.max_absolutism),
            (true, "revolutionary_zeal", c"revolutionary_zeal", &c.authority, &c.tips.zeal),
            (true, "max_revolutionary_zeal", c"max_revolutionary_zeal", &c.maximum, &c.tips.max_zeal),
        ] {
            for name in [field(&format!("{key}_value"))?.as_c_str(), alias] {
                if let Some(l) = self.widgets.label(root, name)? {
                    self.widgets.scripted(l.0, mode == c.zeal)?;
                    if mode == c.zeal {
                        self.widgets.text(l, value.as_bytes())?;
                        self.tips.tip(l.0, tip);
                    }
                }
            }
            if let Some(icon) = self.widgets.icon(root, &field(&format!("{key}_icon"))?)? {
                self.widgets.scripted(icon.0, mode == c.zeal)?;
                self.tips.tip(icon.0, tip);
                if !mode && !c.zeal {
                    self.widgets.set(icon.0, if c.authority_enabled { GuiElement::ENABLE_INPUT } else { GuiElement::DISABLE_INPUT }, &[icon.0])?;
                }
            }
            if key.starts_with("max_") {
                if let Some(l) = self.widgets.label(root, &field(&format!("{key}_label"))?)? {
                    self.widgets.scripted(l.0, mode == c.zeal)?;
                    self.tips.tip(l.0, tip);
                }
            }
        }
        self.modifier_boxes(root, &c.boxes)?;
        self.local_pair(root, c"government_change", Local::Toggle(Menu::Reforms), &c.change)?;
        self.local(root, c"modifier_view_button", Local::Toggle(Menu::Modifiers), &GameText::empty())?;
        self.cultures(page, root, c)?;
        let modifiers = self.widgets.subwindow(root, b"modifier_view")?;
        self.widgets.window(modifiers, self.state.menu == Menu::Modifiers)?;
        if modifiers != 0 && self.state.menu == Menu::Modifiers {
            self.label(modifiers, c"description", &c.modifier_description)?;
            self.local(modifiers, c"back_button", Local::Toggle(Menu::Closed), &GameText::empty())?;
            let rows = self.list(modifiers, b"modifier_listbox", b"gov_view_modifierviewitem", &indices(c.modifiers.len()))?;
            for (row, v) in rows.into_iter().zip(&c.modifiers) {
                self.tips.tip(row, &v.tip);
                self.label_pair(row, c"modifier_text", &v.text, &v.tip)?;
                if let Some(icon) = self.widgets.icon(row, c"modifier_icon")? {
                    let path = [b"gfx/interface/ideas_EU4/".as_slice(), v.key.as_bytes(), b".dds"].concat();
                    panels::development::icons::texture(&self.widgets, icon.0, &path)?;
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
                self.icon(window, c"government_type_icon", Some(c.type_frame), &c.type_tip)?;
                self.label(window, c"reform_progress_label", &c.progress)?;
                self.label(window, c"reform_upgrades_available", &c.available)?;
                self.label(window, c"reform_upgrades_next", &c.next_upgrade)?;
                if let Some(bar) = self.widgets.icon(window, c"reform_progress")? {
                    self.widgets.set(bar.0, PROGRESS, &[bar.0, c.progress_percent as usize])?;
                    self.tips.tip(bar.0, &c.progress);
                }
                self.button(window, c"expand_administration_button", Some(&c.expand))?;
                self.reform_levels(window, &c.tiers)?;
            }
        }
        if let Some(bg) = self.widgets.icon(root, c"government_mechanics_bg")? {
            self.widgets.scripted(bg.0, !c.mechanics.is_empty())?;
        }
        let list = self.special(root, b"specific_governments_list", true)?;
        let templates = c
            .mechanics
            .iter()
            .map(|row| match row {
                data::MechanicRow::Power { template, .. } => template.clone(),
                data::MechanicRow::Interactions(_) => GameText::from_bytes(b"government_mechanic_interactions").expect("static template"),
                data::MechanicRow::StatesGeneral(_) => GameText::from_bytes(b"government_view_states_general_mechanic").expect("static template"),
            })
            .collect();
        let mechanics = self.named_rows(list, b"government_shared_power", templates)?;
        if list != 0 {
            if !mechanics.is_empty() {
                self.center_mechanics(list)?;
            }
            self.widgets.visible(list + GuiListBox::ELEMENT, !mechanics.is_empty())?;
        }
        for (row, m) in mechanics.into_iter().zip(&c.mechanics) {
            match m {
                data::MechanicRow::Power { bar, .. } => self.power_bar(row, Some(bar))?,
                data::MechanicRow::StatesGeneral(values) => self.states_general(row, values)?,
                data::MechanicRow::Interactions(items) => {
                    let list = self.special(row, b"government_interaction_list", true)?;
                    let templates = items.iter().map(|item| item.template.clone()).collect();
                    let buttons = self.named_rows(list, b"government_interaction_type", templates)?;
                    for (button, item) in buttons.into_iter().zip(items) {
                        self.interaction(button, c"government_interaction_button", item)?;
                        self.power_bar(button, item.bar.as_ref())?;
                    }
                }
            }
        }
        Ok(())
    }
    fn power_bar(&mut self, row: usize, bar: Option<&data::PowerBar>) -> Result<()> {
        for key in [c"government_power_bar", c"government_power_bar_frame"] {
            if let Some(icon) = self.widgets.icon(row, key)? {
                self.widgets.visible(icon.0, bar.is_some())?;
                if let Some(bar) = bar {
                    if key == c"government_power_bar" {
                        self.widgets.set(icon.0, PROGRESS, &[icon.0, bar.percent as usize])?;
                    }
                    self.tips.tip(icon.0, &bar.tip);
                }
            }
        }
        Ok(())
    }
}
