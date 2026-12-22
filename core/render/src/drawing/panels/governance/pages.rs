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

fn indices(n: usize) -> Vec<usize> {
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
fn field(name: &str) -> Result<CString> {
    CString::new(name).map_err(|_| "invalid control name".into())
}
impl View<'_> {
    fn effects(&mut self, root: usize, prefix: &str, values: &[GameText]) -> Result<()> {
        for i in 1..=99 {
            let desc = field(&format!("{prefix}modifier_desc_{i}"))?;
            let icon = field(&format!("{prefix}modifier_icon_{i}"))?;
            let Some(l) = self.widgets.label(root, &desc)? else { break };
            let value = values.get(i - 1);
            self.widgets.visible(l.0, value.is_some())?;
            if let Some(t) = value {
                self.widgets.text(l, t.as_bytes())?;
                self.tip(l.0, t);
            }
            if let Some(icon) = self.widgets.icon(root, &icon)? {
                self.widgets.visible(icon.0, value.is_some())?;
                if let Some(t) = value {
                    self.tip(icon.0, t)
                }
            }
        }
        Ok(())
    }
    fn interaction(&mut self, row: usize, key: &CStr, item: &data::Interaction) -> Result<()> {
        self.button(row, key, Some(&item.action))?;
        self.button_sprite(row, key, item.sprite.as_bytes())
    }
    fn button_sprite(&self, row: usize, key: &CStr, name: &[u8]) -> Result<()> {
        if let Some(b) = self.widgets.button(row, key)? {
            self.sprite(b.0, name)?;
        }
        Ok(())
    }
    fn sprite(&self, object: usize, name: &[u8]) -> Result<()> {
        if !name.is_empty() {
            game_string::with_string(self.widgets.m, name, |at| self.widgets.set(object, SET_GOVERNANCE_SPRITE, &[object, at]))?;
        }
        Ok(())
    }
    pub(super) fn court(&mut self, root: usize, c: &data::Court) -> Result<()> {
        let empty = GameText::empty();
        // These two heir buttons occupy the same position. Keep the
        // confirmation bound to the displayed ruler and heir.
        for (i, key) in [c"abdicate_ruler_button", c"disinherit_button", c"assign_heir_button"].into_iter().enumerate() {
            let action = &c.succession[i];
            let data::Command::Succession(subject) = action.command else { return Err("missing court subject".into()) };
            let visible = i == 0 || (i == 1) == c.family[1].is_some();
            if !visible || !action.enabled {
                self.button(root, key, visible.then_some(action))?;
            } else if self.state.pending == Some(subject) {
                self.button(root, key, Some(action))?;
                if let Some(b) = self.widgets.button(root, key)? {
                    self.tip(b.0, &c.confirm)
                }
            } else if let Some(b) = self.widgets.button(root, key)? {
                self.widgets.visible(b.0, true)?;
                self.local(root, key, Local::Confirm(subject), &action.tooltip)?;
            }
        }
        for key in [c"extend_regency_button", c"support_heir_button"] {
            self.button(root, key, None)?;
        }
        for (i, member) in c.family.iter().enumerate() {
            let p = member.as_ref();
            let prefix = ["monarch", "monarch_heir", "monarch_queen"][i];
            self.label(root, [c"monarch_title", c"monarch_heir_name", c"monarch_queen_name"][i], p.map_or(&empty, |p| &p.name))?;
            self.label(root, [c"monarch_ruler_age", c"monarch_heir_age", c"monarch_queen_age"][i], p.map_or(&empty, |p| &p.age))?;
            if i == 1 {
                self.label(root, c"monarch_heir_claim", p.map_or(&empty, |p| &p.claim))?
            }
            for (skill, key) in ["adm", "dip", "mil"].iter().enumerate() {
                let value = p.map_or(&empty, |p| &p.skills[skill]);
                self.label(root, &field(&format!("{prefix}_{key}_value"))?, value)?;
                self.icon(root, &field(&format!("{prefix}_{key}_icon"))?, p.map(|_| 1), value)?;
            }
            let traits = p.map_or(&[][..], |p| &*p.traits);
            let list = format!("monarch_{}_personality_list", ["ruler", "heir", "queen"][i]);
            let rows = self.list(root, list.as_bytes(), b"countrycourtview_personalityitem", &indices(traits.len()))?;
            for (row, t) in rows.into_iter().zip(traits) {
                self.icon(row, c"personality_icon", Some(1), t)?;
                self.icon(row, c"no_personality_icon", None, &empty)?;
                self.icon(row, c"no_personality_overlay", None, &empty)?;
            }
        }
        for (i, name) in [c"national_focus_ADM", c"national_focus_DIP", c"national_focus_MIL"].into_iter().enumerate() {
            self.button(root, name, Some(&c.focus[i]))?;
            if let Some(b) = self.widgets.button(root, name)? {
                self.widgets.button_frame(b, if i as i32 == c.current_focus { 2 } else { 1 })?
            }
        }
        let slots = self.list(root, b"abilities_listbox", b"countrycourtview_abilitylistitem", &[0, 1, 2])?;
        for (seat, row) in slots.into_iter().enumerate() {
            let a = c.advisors.iter().find(|a| a.seat == seat && a.hire.is_none());
            self.label(row, c"advisor_name", a.map_or(&empty, |v| &v.name))?;
            self.label(row, c"advisor_ability_skill", a.map_or(&empty, |v| &v.skill))?;
            self.label(row, c"advisor_cost", a.map_or(&empty, |v| &v.salary))?;
            self.label(row, c"power", &c.power[seat])?;
            self.label(row, c"ability_skill", c.family[0].as_ref().map_or(&empty, |p| &p.skills[seat]))?;
            self.button(row, c"advisor_sack", a.and_then(|v| v.fire.as_ref()))?;
            self.button(row, c"advisor_promote", a.and_then(|v| v.promote.as_ref()))?;
            self.button_sprite(row, c"advisor_button", a.map_or(&b"GFX_advisor_noAdvisorType"[..], |a| a.sprite.as_bytes()))?;
            self.local(row, c"advisor_button", Local::Toggle(Menu::Pool(seat)), a.map_or(&empty, |v| &v.title))?;
        }
        let pool = self.widgets.subwindow(root, b"court_select")?;
        self.widgets.window(pool, matches!(self.state.menu, Menu::Pool(_)))?;
        if let Menu::Pool(seat) = self.state.menu {
            if pool == 0 {
                return Ok(());
            }
            self.local(pool, c"back_button", Local::Toggle(Menu::Closed), &empty)?;
            let offers: Vec<_> = c.advisors.iter().filter(|a| a.seat == seat && a.hire.is_some()).collect();
            if let Some(label) = self.widgets.label(pool, c"no_advisors_label")? {
                self.widgets.visible(label.0, offers.is_empty())?
            }
            let keys: Vec<_> = offers.iter().map(|a| a.id as usize).collect();
            let rows = self.list(pool, b"court_select_slider", b"advisor_selection_entry", &keys)?;
            for (row, a) in rows.into_iter().zip(offers) {
                for (field, value) in
                    [(c"name", &a.name), (c"title", &a.title), (c"skill_value", &a.skill), (c"value", &a.salary), (c"purchase_cost", &a.price)]
                {
                    self.label(row, field, value)?
                }
                for (i, icon) in [c"skill_icon_ADM", c"skill_icon_DIP", c"skill_icon_MIL"].into_iter().enumerate() {
                    self.icon(row, icon, (i == seat).then_some(1), &a.title)?
                }
                self.button_sprite(row, c"advisor_button", a.sprite.as_bytes())?;
                self.button(row, c"advisor_button", a.hire.as_ref())?;
                self.button(row, c"dismiss_button", a.fire.as_ref())?;
            }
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
                self.local(window, &field(&button)?, Local::Sort(index, col), &GameText::empty())?;
            }
            let sorted = self.state.sort[index].sorted(values);
            let keys: Vec<_> = sorted.iter().map(|v| v.id as usize).collect();
            let rows = self.list(window, name.as_bytes(), template.as_bytes(), &keys)?;
            for (row, v) in rows.into_iter().zip(sorted) {
                self.label(row, c"name", &v.name)?;
                self.label(row, c"dev", &v.dev)?;
                self.icon(row, c"acceptance_level_icon", culture_frame(v.status), &v.name)?;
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
        self.local(root, c"government_change", Local::Toggle(Menu::Reforms), &c.progress)?;
        self.local(root, c"modifier_view_button", Local::Toggle(Menu::Modifiers), &c.modifier_summary)?;
        self.cultures(root, c)?;
        let modifiers = self.widgets.subwindow(root, b"modifier_view")?;
        self.widgets.window(modifiers, self.state.menu == Menu::Modifiers)?;
        if modifiers != 0 && self.state.menu == Menu::Modifiers {
            self.local(modifiers, c"back_button", Local::Toggle(Menu::Closed), &GameText::empty())?;
            let rows = self.list(modifiers, b"modifier_listbox", b"gov_view_modifierviewitem", &indices(c.modifiers.len()))?;
            for (row, v) in rows.into_iter().zip(&c.modifiers) {
                self.label(row, c"modifier_text", &v.text)?;
                self.icon(row, c"modifier_icon", Some(1), &v.text)?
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
                            self.tip(icon.0, &item.action.tooltip)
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

    pub(super) fn estates(&mut self, idler: usize, page: usize, root: usize, c: &data::Estates) -> Result<()> {
        self.label(root, c"crownland_title", &c.crown)?;
        self.effects(root, "crown_land_", &c.effects)?;
        let expanded = self.state.menu == Menu::Agenda && c.agenda_icon.is_some();
        self.label(root, c"agenda_effects", if expanded { &c.requirements } else { &c.agenda })?;
        self.icon(root, c"agenda_icon", c.agenda_icon, &c.agenda)?;
        if let Some(b) = self.widgets.button(root, c"agenda_state")? {
            self.widgets.visible(b.0, c.agenda_icon.is_some())?;
            if c.agenda_icon.is_some() {
                self.local(root, c"agenda_state", Local::Toggle(Menu::Agenda), if expanded { &c.agenda } else { &c.requirements })?;
            }
        }
        let grid = self.special(root, b"crown_land_interactions", false)?;
        let buttons = self.windows(grid, false, b"crown_land_interaction_item", c.interactions.len())?;
        for (row, item) in buttons.into_iter().zip(&c.interactions) {
            self.interaction(row, c"interaction_button", item)?
        }
        let shares = self.windows(self.widgets.m.ptr(page + rows::SHARE_GRID)?, false, b"estate_dev_share_item", c.estates.len() + 1)?;
        for (i, row) in shares.into_iter().enumerate() {
            let item = c.estates.get(i);
            self.label(row, c"dev_share_text", item.map_or(&c.crown, |v| &v.land))?;
            self.icon(row, c"estate_icon", Some(item.map_or(1, |v| v.icon)), item.map_or(&c.crown, |v| &v.name))?;
        }
        let estates = self.windows(self.widgets.m.ptr(page + rows::ESTATE_GRID)?, false, b"estate_item", c.estates.len())?;
        for (row, item) in estates.into_iter().zip(&c.estates) {
            self.label(row, c"name", &item.name)?;
            self.icon(row, c"icon", Some(item.icon), &item.land)?;
            self.label(row, c"loyalty", &item.loyalty)?;
            self.label(row, c"influence", &item.influence)?;
            self.effects(row, "", &item.effects)?;
            let granted: Vec<_> = item.privileges.iter().filter(|p| p.granted).collect();
            self.label(row, c"privileges_count", &item.count)?;
            let keys: Vec<_> = granted.iter().map(|p| p.id).chain([usize::MAX]).collect();
            let slots = self.nested(row, b"privileges_list", b"estate_privilege_item", &keys)?;
            for (i, slot) in slots.into_iter().enumerate() {
                if let Some(p) = granted.get(i) {
                    self.button_sprite(slot, c"privilege_button", p.sprite.as_bytes())?;
                }
                for button in [c"privilege_button", c"privilege_frame_button"] {
                    if let Some(p) = granted.get(i) {
                        self.button(slot, button, Some(&p.action))?
                    } else {
                        self.local(slot, button, Local::Toggle(Menu::Privileges(item.id)), &item.name)?
                    }
                }
            }
        }
        let picker = self.widgets.m.ptr(idler + PICKER)?;
        if picker == 0 {
            return Ok(());
        }
        let window = self.widgets.m.ptr(picker + PICKER_ROOT)?;
        let selected = c.estates.iter().find(|e| self.state.menu == Menu::Privileges(e.id));
        self.external(window, selected.is_some())?;
        if let Some(estate) = selected.filter(|_| window != 0) {
            self.label(window, c"header_label", &estate.name)?;
            self.local(window, c"close_button", Local::Toggle(Menu::Closed), &estate.name)?;
            let available: Vec<_> = estate.privileges.iter().filter(|p| !p.granted).collect();
            let keys: Vec<_> = available.iter().map(|p| p.id).collect();
            let rows = self.list(window, b"privileges_listbox", b"estate_privilege_entry", &keys)?;
            for (row, p) in rows.into_iter().zip(available) {
                self.label(row, c"title", &p.name)?;
                self.label(row, c"effects", &p.effects)?;
                self.button_sprite(row, c"privilege_button", p.sprite.as_bytes())?;
                self.button(row, c"privilege_button", Some(&p.action))?;
                self.button(row, c"privilege_frame_button", Some(&p.action))?;
            }
        }
        Ok(())
    }
}
