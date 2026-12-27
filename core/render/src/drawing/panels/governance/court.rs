use super::{
    pages::{field, indices},
    *,
};
use crate::drawing::panels::development::icons;

impl View<'_> {
    fn indicators(&mut self, row: usize, advisor: Option<&data::Advisor>, seat: &data::Seat) -> Result<()> {
        let religion = advisor.map_or(&seat.religion, |a| &a.religion);
        let culture = advisor.map_or(&seat.culture, |a| &a.culture);
        self.icon_pair(row, c"advisor_indicator_religion", Some(1), religion)?;
        self.icon_pair(row, c"advisor_indicator_religion_icon", advisor.map(|a| a.religion_frame), religion)?;
        self.icon_pair(row, c"advisor_indicator_culture", Some(advisor.map_or(1, |a| a.culture_frame)), culture)
    }

    fn seated(&mut self, row: usize, c: &data::Court, seat: usize) -> Result<()> {
        let a = c.advisors.iter().find(|a| a.seat == seat && a.hire.is_none());
        let tips = &c.seats[seat];
        let empty = GameText::empty();
        let none = data::Tip::default();
        self.indicators(row, a, tips)?;
        self.label_pair(row, c"advisor_name", a.map_or(&c.no_advisor, |a| &a.name), a.map_or(&tips.name, |a| &a.name_tip))?;
        self.label_pair(row, c"advisor_ability_skill", a.map_or(&empty, |a| &a.skill), a.map_or(&none, |a| &a.skill_tip))?;
        self.label_pair(row, c"advisor_cost", a.map_or(&empty, |a| &a.salary), a.map_or(&none, |a| &a.salary_tip))?;
        self.label_pair(row, c"advisor_activefor", a.map_or(&empty, |a| &a.age), a.map_or(&none, |a| &a.age_tip))?;
        self.label(row, c"power", &tips.power)?;
        self.label_pair(row, c"ability_skill", &tips.monthly, &tips.gain)?;
        self.icon_pair(row, c"power_progress", Some(tips.progress_frame), &tips.progress)?;
        if let Some(icon) = self.widgets.icon(row, c"advisor_skill_icon")? {
            let sprite = [&b"GFX_icon_powers_administrative"[..], b"GFX_icon_powers_diplomatic", b"GFX_icon_powers_military"][seat];
            self.sprite(icon.0, sprite)?;
        }
        let modifiers = a.map_or(&[][..], |a| &*a.modifiers);
        let rows = self.nested(row, b"advisor_modifier_listbox", b"advisor_modifier_item", &indices(modifiers.len()))?;
        if let Some(a) = a {
            for (entry, item) in rows.into_iter().zip(modifiers) {
                self.label_pair(entry, c"advisor_desc", &item.text, &a.title.clone().into())?;
                if let Some(icon) = self.widgets.icon(entry, c"advisor_modifier_icon")? {
                    icons::texture(&self.widgets, icon.0, item.texture.as_bytes())?;
                    self.tips.tip(icon.0, &a.title);
                }
            }
        }
        self.button(row, c"advisor_sack", a.and_then(|v| v.fire.as_ref()))?;
        self.button(row, c"advisor_promote", a.and_then(|v| v.promote.as_ref()))?;
        self.button_sprite(row, c"advisor_button", a.map_or(&b"GFX_advisor_noAdvisorType"[..], |a| a.sprite.as_bytes()))?;
        self.local_pair(row, c"advisor_button", Local::Toggle(Menu::Pool(seat)), a.map_or(&tips.button, |a| &a.button_tip))
    }

    fn court_label(&mut self, root: usize, key: &CStr, value: Option<&GameText>, tip: &data::Tip) -> Result<()> {
        if let Some(label) = self.widgets.label(root, key)? {
            self.widgets.visible(label.0, value.is_some())?;
            if let Some(text) = value {
                self.widgets.text(label, text.as_bytes())?;
                self.tips.tip(label.0, tip);
            }
        }
        Ok(())
    }
    pub(super) fn court(&mut self, root: usize, c: &data::Court) -> Result<()> {
        let empty = GameText::empty();
        let open_key = (self.session, root);
        let opening = super::COURT_OPEN_ROOT.get() != Some(open_key);
        // The heir buttons share a position. Update the script flag too so
        // showing the parent cannot reveal a button from the previous court.
        // In 0xed17a0 + 0xed1ad0, slide_show reveals child controls only when
        // BUTTON_PROHIBIT_SHOW (+0x100) is already 0, and 0xed1ad0 clears +0x100
        // on abdicate_ruler_button and extend_regency_button without calling +0x88.
        for (key, action) in [
            (c"abdicate_ruler_button", &c.succession[0]),
            (c"disinherit_button", &c.succession[1]),
            (c"assign_heir_button", &c.succession[2]),
            (c"extend_regency_button", &c.extend),
            (c"support_heir_button", &c.support),
        ] {
            if let Some(button) = self.widgets.button(root, key)? {
                let deferred = key == c"abdicate_ruler_button" || key == c"extend_regency_button";
                if key == c"support_heir_button" && c.support_dlc && action.is_none() {
                    self.widgets.visible(button.0, false)?;
                } else if deferred {
                    if opening {
                        self.widgets.visible(button.0, true)?;
                    }
                    if action.is_some() {
                        self.widgets.call(button.0, panels::scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, &[button.0])?;
                    } else {
                        self.widgets.scripted(button.0, false)?;
                    }
                } else {
                    self.widgets.scripted(button.0, action.is_some())?;
                }
                if let Some(action) = action {
                    if self.widgets.m.u8(button.0 + eu4_harmony_core_native::objects::GuiElement::VISIBLE)? != 0 {
                        self.bind_button(button, action)?;
                    } else {
                        self.widgets.enabled(button, action.enabled)?;
                    }
                }
            }
        }
        super::COURT_OPEN_ROOT.set(Some(open_key));
        for (key, show) in [(c"heir_banner_green", c.heir_banner), (c"queen_banner_green", c.consort_banner)] {
            if let Some(icon) = self.widgets.icon(root, key)? {
                self.widgets.visible(icon.0, show)?;
            }
        }
        self.court_label(root, c"election_info", (!c.election.is_empty()).then_some(&c.election), &data::Tip::default())?;
        for (i, member) in c.family.iter().enumerate() {
            let allowed = match i {
                0 => true,
                1 => c.heir_banner,
                _ => c.consort_banner,
            };
            let p = member.as_ref().filter(|_| allowed);
            let prefix = ["monarch", "monarch_heir", "monarch_queen"][i];
            let tip = &c.family_tips[i];
            let none = data::Tip::default();
            self.icon_pair(root, [c"monarch_gender", c"heir_gender", c"queen_gender"][i], p.map(|p| 2 - i32::from(p.female)), tip)?;
            if i != 0 {
                let crown = if i == 1 { c.heir_crown } else { c.consort_crown };
                self.icon_pair(root, &field(&format!("{prefix}_crown_icon"))?, (allowed && crown).then_some(1), tip)?;
            }
            let name_key = [c"monarch_title", c"monarch_heir_name", c"monarch_queen_name"][i];
            if allowed {
                if let Some(label) = self.widgets.label(root, name_key)? {
                    self.widgets.visible(label.0, true)?;
                }
                self.label_pair(root, name_key, p.map_or(&c.absent[i], |p| &p.name), tip)?;
            } else if let Some(label) = self.widgets.label(root, name_key)? {
                self.widgets.visible(label.0, false)?;
            }
            self.court_label(root, [c"monarch_ruler_age", c"monarch_heir_age", c"monarch_queen_age"][i], p.map(|p| &p.age), tip)?;
            if i == 1 {
                self.court_label(root, c"monarch_heir_claim", p.filter(|_| c.show_claim).map(|p| &p.claim), tip)?
            }
            for (skill, key) in ["adm", "dip", "mil"].iter().enumerate() {
                let value = p.map(|p| &p.skills[skill]);
                let details = p.map_or(&none, |p| &p.skill_tips[skill]);
                self.court_label(root, &field(&format!("{prefix}_{key}_value"))?, value, details)?;
                self.icon_pair(root, &field(&format!("{prefix}_{key}_icon"))?, p.map(|_| 1), details)?;
            }
            let traits = p.map_or(&[][..], |p| &*p.traits);
            let list = format!("monarch_{}_personality_list", ["ruler", "heir", "queen"][i]);
            let rows = self.list(root, list.as_bytes(), b"countrycourtview_personalityitem", &indices(traits.len()))?;
            let listbox = self.widgets.listbox(root, list.as_bytes())?;
            if listbox != 0 {
                self.widgets.visible(listbox + eu4_harmony_core_native::objects::GuiListBox::ELEMENT, allowed)?;
            }
            for (row, t) in rows.into_iter().zip(traits) {
                if let Some(icon) = self.widgets.icon(row, c"personality_icon")? {
                    if t.progress.is_none() {
                        icons::texture(&self.widgets, icon.0, t.texture.as_bytes())?;
                        self.tips.tip(icon.0, &t.tip);
                    }
                    self.widgets.scripted(icon.0, t.progress.is_none())?;
                }
                for key in [c"no_personality_icon", c"no_personality_overlay"] {
                    if let Some(icon) = self.widgets.icon(row, key)? {
                        if let Some(progress) = t.progress {
                            if key == c"no_personality_icon" {
                                self.personality_chart(icon.0, progress)?;
                            }
                            self.tips.tip(icon.0, &t.tip);
                        }
                        self.widgets.scripted(icon.0, t.progress.is_some())?;
                    }
                }
                self.tips.tip(row, &t.tip);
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
            self.seated(row, c, seat)?;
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
                self.indicators(row, Some(a), &c.seats[seat])?;
                let Some(hire) = a.hire.as_ref() else { continue };
                let tip = data::Tip::new(hire.tooltip.clone(), hire.delayed.clone());
                self.tips.tip(row, &tip);
                self.label_pair(row, c"name", &a.name, &a.name_tip)?;
                self.label_pair(row, c"skill_value", &a.skill, &a.skill_tip)?;
                self.label_pair(row, c"effect", &a.effect, &a.effect_tip)?;
                for (key, value) in
                    [(c"title", &empty), (c"value", &a.salary), (c"purchase_cost", &a.price), (c"desc", &a.age), (c"home", &a.home), (c"purchase", &c.purchase)]
                {
                    self.label_pair(row, key, value, &tip)?;
                }
                if let Some(icon) = self.widgets.icon(row, c"effect_icon")? {
                    icons::texture(&self.widgets, icon.0, a.texture.as_bytes())?;
                    self.tips.tip(icon.0, &a.effect_tip);
                }
                if let Some(icon) = self.widgets.icon(row, c"banner")? {
                    self.tips.tip(icon.0, &tip);
                }
                for (i, icon) in [c"skill_icon_ADM", c"skill_icon_DIP", c"skill_icon_MIL"].into_iter().enumerate() {
                    self.icon_pair(row, icon, (i == seat).then_some(1), &a.skill_tip)?;
                }
                self.button_sprite(row, c"advisor_button", a.sprite.as_bytes())?;
                self.button(row, c"advisor_button", a.hire.as_ref())?;
                self.button(row, c"dismiss_button", a.fire.as_ref())?;
            }
        }
        Ok(())
    }
}
