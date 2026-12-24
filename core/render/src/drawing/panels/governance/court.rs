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
        self.label_pair(row, c"advisor_name", a.map_or(&empty, |a| &a.name), a.map_or(&tips.name, |a| &a.name_tip))?;
        self.label_pair(row, c"advisor_ability_skill", a.map_or(&empty, |a| &a.skill), a.map_or(&none, |a| &a.skill_tip))?;
        self.label_pair(row, c"advisor_cost", a.map_or(&empty, |a| &a.salary), a.map_or(&none, |a| &a.salary_tip))?;
        self.label_pair(row, c"advisor_activefor", a.map_or(&empty, |a| &a.age), a.map_or(&none, |a| &a.age_tip))?;
        self.label(row, c"power", &c.power[seat])?;
        self.label_pair(row, c"ability_skill", c.family[0].as_ref().map_or(&empty, |p| &p.skills[seat]), &tips.gain)?;
        if let Some(progress) = self.widgets.icon(row, c"power_progress")? {
            self.tip_pair(progress.0, &tips.progress);
        }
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
                    self.tip(icon.0, &a.title);
                }
            }
        }
        self.button(row, c"advisor_sack", a.and_then(|v| v.fire.as_ref()))?;
        self.button(row, c"advisor_promote", a.and_then(|v| v.promote.as_ref()))?;
        self.button_sprite(row, c"advisor_button", a.map_or(&b"GFX_advisor_noAdvisorType"[..], |a| a.sprite.as_bytes()))?;
        self.local_pair(row, c"advisor_button", Local::Toggle(Menu::Pool(seat)), a.map_or(&tips.button, |a| &a.button_tip))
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
            let tip = &c.family_tips[i];
            let none = data::Tip::default();
            if let Some(icon) = self.widgets.icon(root, [c"monarch_gender", c"heir_gender", c"queen_gender"][i])? {
                self.tip_pair(icon.0, tip);
            }
            self.label_pair(root, [c"monarch_title", c"monarch_heir_name", c"monarch_queen_name"][i], p.map_or(&empty, |p| &p.name), tip)?;
            self.label_pair(root, [c"monarch_ruler_age", c"monarch_heir_age", c"monarch_queen_age"][i], p.map_or(&empty, |p| &p.age), tip)?;
            if i == 1 {
                self.label_pair(root, c"monarch_heir_claim", p.map_or(&empty, |p| &p.claim), tip)?
            }
            for (skill, key) in ["adm", "dip", "mil"].iter().enumerate() {
                let value = p.map_or(&empty, |p| &p.skills[skill]);
                let details = p.map_or(&none, |p| &p.skill_tips[skill]);
                self.label_pair(root, &field(&format!("{prefix}_{key}_value"))?, value, details)?;
                self.icon_pair(root, &field(&format!("{prefix}_{key}_icon"))?, p.map(|_| 1), details)?;
            }
            let traits = p.map_or(&[][..], |p| &*p.traits);
            let list = format!("monarch_{}_personality_list", ["ruler", "heir", "queen"][i]);
            let rows = self.list(root, list.as_bytes(), b"countrycourtview_personalityitem", &indices(traits.len()))?;
            for (row, t) in rows.into_iter().zip(traits) {
                self.icon_pair(row, c"personality_icon", Some(1), t)?;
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
                self.tip_pair(row, &tip);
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
                    self.tip_pair(icon.0, &a.effect_tip);
                }
                if let Some(icon) = self.widgets.icon(row, c"banner")? {
                    self.tip_pair(icon.0, &tip);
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
