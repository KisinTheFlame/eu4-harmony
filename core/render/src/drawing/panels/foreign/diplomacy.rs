use super::{panels, Local, Paint, Row, Sort, State, Tab, QUERY};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::functions, GuiEditBox},
};
use eu4_harmony_core_text::unicode::CountrySearchKey;
use eu4_harmony_core_world::domain::{
    foreign::{Diplomacy, Opinion},
    RelationFlags,
};
use panels::widgets::FrameTarget;

fn opinions<'a>(input: &'a [Opinion], state: &State, query: &[u8]) -> Vec<&'a Opinion> {
    let mut rows: Vec<_> = input
        .iter()
        .filter(|c| {
            let included = match state.filter {
                1 => c.neighbor,
                2 => c.hostile,
                3 => c.access,
                4 => c.human,
                _ => true,
            };
            included && (query.is_empty() || CountrySearchKey::new(c.name.as_bytes()).matches(query))
        })
        .collect();
    rows.sort_by(|a, b| {
        let order = if state.sort == Sort::Opinion { b.towards.score.cmp(&a.towards.score) } else { a.name.as_bytes().cmp(b.name.as_bytes()) };
        if state.reverse {
            order.reverse()
        } else {
            order
        }
    });
    rows
}
impl Paint<'_> {
    pub(super) fn diplomacy(&mut self, root: usize, tab: Tab, s: &Diplomacy) -> Result<()> {
        self.button_tips(root, &s.buttons)?;
        self.shield(root, c"countryshield", s.target, false)?;
        self.label(root, c"label_nation", s.name.as_bytes())?;
        for (name, tip) in [(c"countryshield", &s.shield), (c"show_opinions", &s.show_opinions)] {
            if let Some(button) = self.widgets.button(root, name)? {
                self.tip(button.0, tip);
            }
        }
        if let Some(icon) = self.widgets.icon(root, c"government_rank")? {
            self.widgets.frame(FrameTarget::Icon(icon), s.rank)?;
        }
        let own = s.target == self.display.viewer;
        self.label(root, c"score_value", s.score.as_bytes())?;
        for (name, t) in [(c"num_relations_value", &s.slots), (c"improve_relation_value", &s.improve), (c"reputation_value", &s.reputation)] {
            let at = self.label(root, name, t.as_bytes())?;
            if at != 0 {
                self.widgets.visible(at, own)?;
            }
        }
        self.label(root, c"label_ruler", s.ruler.as_bytes())?;
        self.label(root, c"monarch_heir_name", s.heir.as_bytes())?;
        for ((icon, label, level), tip) in
            [(c"adm_icon", c"adm_value", &s.adm), (c"dip_icon", c"dip_value", &s.dip), (c"mil_icon", c"mil_value", &s.mil)].into_iter().zip(&s.tech_tips)
        {
            let at = self.label(root, label, level.as_bytes())?;
            self.tip(at, tip);
            if let Some(icon) = self.widgets.icon(root, icon)? {
                self.tip(icon.0, tip);
            }
        }
        for (name, n) in [
            (c"ideas_value", &s.ideas),
            (c"ruler_adm_value", &s.ruler_adm),
            (c"ruler_dip_value", &s.ruler_dip),
            (c"ruler_mil_value", &s.ruler_mil),
            (c"prestige_value", &s.prestige),
            (c"stability_value", &s.stability),
            (c"manpower_value", &s.manpower),
            (c"corruption_value", &s.corruption),
            (c"legitimacy_value", &s.legitimacy),
            (c"provinces_value", &s.provinces),
        ] {
            self.label(root, name, n.as_bytes())?;
        }
        self.label(root, c"development_value", s.development.as_bytes())?;
        for (name, value) in [(c"relation_value", &s.towards), (c"relation_value_2", &s.from)] {
            let at = self.label(root, name, value.label.as_bytes())?;
            self.tip(at, &value.tooltip);
            if at != 0 {
                self.widgets.visible(at, !own)?;
            }
        }
        for (button, t) in [(c"show_diploactions", Tab::Actions), (c"show_opinions", Tab::Opinions), (c"show_diplofeedback", Tab::Feedback)] {
            self.button(root, button, Local::Tab(t))?;
        }
        self.button(root, c"button_view_player_country", Local::Select(self.display.viewer))?;
        let table = tab == Tab::Opinions;
        for (i, name) in
            [c"manual_manage_checkbox", c"friendly_checkbox", c"hostile_checkbox", c"threat_checkbox", c"neutral_checkbox", c"join_offensive_wars_checkbox"]
                .into_iter()
                .enumerate()
        {
            if let Some(button) = self.widgets.button(root, name)? {
                let option = s.feedback.get(i);
                self.widgets.visible(button.0, option.is_some())?;
                if let Some(f) = option {
                    self.widgets.button_frame(button, if f.checked { 2 } else { 1 })?;
                    self.order(button, &f.choice)?;
                }
            }
        }
        for label in [c"manual_manage_label", c"neutral_label", c"friendly_label", c"hostile_label", c"threat_label", c"trust_label", c"favors_label"] {
            if let Some(field) = self.widgets.label(root, label)? {
                self.widgets.visible(field.0, !s.feedback.is_empty())?;
            }
        }
        for name in [
            c"neutral_icon",
            c"friendly_icon",
            c"hostile_icon",
            c"threatened_icon",
            c"diplomacy_trust_progress_bar",
            c"diplomacy_trust_progress_frame",
            c"diplomacy_trust_progress_indicator",
            c"diplomacy_favors_progress_bar",
            c"diplomacy_favors_progress_frame",
            c"diplomacy_favors_progress_indicator",
        ] {
            if let Some(icon) = self.widgets.icon(root, name)? {
                self.widgets.visible(icon.0, !s.feedback.is_empty())?;
            }
        }
        let interests = own && tab == Tab::Feedback;
        for (name, show) in [(c"provincelist_label", interests), (c"provincelist_desc", interests && s.interests.is_empty())] {
            if let Some(label) = self.widgets.label(root, name)? {
                self.widgets.visible(label.0, show)?;
            }
        }
        if interests {
            let windows = self.rows(root, b"provincelist", b"province_overview_entry", s.interests.iter().map(|p| Row::Province(p.id)))?;
            for (w, p) in windows.into_iter().zip(&s.interests) {
                self.label(w, c"info_text", p.name.as_bytes())?;
                self.disable(w, &[c"prov_button"])?;
            }
        }
        for (name, show) in
            [(b"diploopinion_list".as_slice(), table), (b"diploaction_list", tab == Tab::Actions), (b"provincelist", interests && !s.interests.is_empty())]
        {
            self.list_visible(root, name, show)?;
        }
        for (name, action) in [
            (c"sort_name", Local::Sort(Sort::Name)),
            (c"sort_opinion", Local::Sort(Sort::Opinion)),
            (c"sort_opinion_1", Local::Filter(0)),
            (c"sort_opinion_2", Local::Filter(1)),
            (c"sort_opinion_3", Local::Filter(2)),
            (c"sort_opinion_4", Local::Filter(3)),
            (c"sort_opinion_5", Local::Filter(4)),
        ] {
            if let Some(b) = self.widgets.button(root, name)? {
                self.widgets.visible(b.0, table)?;
                if table {
                    self.bind(b, super::Binding::Local(action))?;
                }
            }
        }
        for (name, value) in [(c"trust_value", &s.trust), (c"favors_value", &s.favors)] {
            let at = self.label(root, name, value.as_bytes())?;
            if at != 0 {
                self.widgets.visible(at, !s.feedback.is_empty())?
            }
        }
        let m = self.widgets.m;
        let edit = GuiEditBox::from_addr(functions::FIND_EDIT_BOX.call(m, [root, c"sort_search_edit".as_ptr() as usize])?);
        if let Some(edit) = edit {
            self.widgets.visible(edit.addr(), table)?;
        }
        if table {
            // The native edit handler has already normalized the query before
            // the direct list refresh. An empty edit always clears the mask.
            let query = if let Some(edit) = edit {
                if edit.editor().text().len(m)? == 0 {
                    Vec::new()
                } else {
                    game_string::read(m, self.display.owner + QUERY)?
                }
            } else {
                Vec::new()
            };
            let rows = opinions(&s.opinions, &self.display.state, &query);
            self.country_rows(root, b"diploopinion_list", &rows, None)?;
        } else if tab == Tab::Actions {
            self.actions(root, s)?;
        }
        self.list_visible(root, b"diplomatic_listbox", true)?;
        let related: Vec<_> = s.opinions.iter().filter(|o| !o.relationships.as_bytes().is_empty()).collect();
        self.country_rows(root, b"diplomatic_listbox", &related, own.then_some(&s.rivals_label))?;
        self.rivals(root, s)
    }
    fn country_rows(&mut self, root: usize, list: &[u8], rows: &[&Opinion], picker: Option<&super::GameText>) -> Result<()> {
        let keys = picker.map(|_| Row::RivalPicker).into_iter().chain(rows.iter().map(|c| Row::Country(c.tag)));
        let mut windows = self.rows(root, list, b"countryactionentry", keys)?.into_iter();
        if let (Some(title), Some(w)) = (picker, picker.and_then(|_| windows.next())) {
            self.label(w, c"country_name", title.as_bytes())?;
            self.label(w, c"country_opinion", [])?;
            self.label(w, c"country_opinion_2", [])?;
            self.shield(w, c"country_flag", self.display.viewer, false)?;
            self.button(w, c"country_flag", Local::Rivals(true))?;
            self.button(w, c"button_diploaction", Local::Rivals(true))?;
        }
        for (w, c) in windows.zip(rows) {
            let name = self.label(w, c"country_name", c.name.as_bytes())?;
            if !c.relationships.as_bytes().is_empty() {
                self.tip(name, &c.relationships);
                for key in [c"country_flag", c"button_diploaction"] {
                    if let Some(b) = self.widgets.button(w, key)? {
                        self.tip(b.0, &c.relationships);
                    }
                }
            }
            for (name, value) in [(c"country_opinion", &c.towards), (c"country_opinion_2", &c.from)] {
                let at = self.label(w, name, value.label.as_bytes())?;
                self.tip(at, &value.tooltip);
            }
            self.shield(w, c"country_flag", c.tag, true)?;
            self.button(w, c"button_diploaction", Local::Select(c.tag))?;
        }
        Ok(())
    }
    fn actions(&mut self, root: usize, s: &Diplomacy) -> Result<()> {
        let mut groups = Vec::new();
        for a in &s.actions {
            if !groups.contains(&a.category) {
                groups.push(a.category);
            }
        }
        let mut rows = Vec::new();
        for group in groups {
            rows.push(Row::Category(group));
            if !self.display.state.collapsed.contains(&group) {
                rows.extend(s.actions.iter().enumerate().filter(|(_, a)| a.category == group).map(|(i, _)| Row::Action(i)));
            }
        }
        let windows = self.rows(root, b"diploaction_list", b"diploactionentry", rows.iter().copied())?;
        for (w, row) in windows.into_iter().zip(rows) {
            let Some(b) = self.widgets.button(w, c"button_diploaction")? else { continue };
            let ai = self.widgets.icon(w, c"ai_accept")?;
            if let Some(icon) = ai {
                self.widgets.visible(icon.0, false)?;
            }
            match row {
                Row::Category(group) => {
                    let a = s.actions.iter().find(|a| a.category == group).ok_or("missing action category")?;
                    self.caption(b, &a.group)?;
                    self.bind(b, super::Binding::Local(Local::Category(group)))?;
                }
                Row::Action(index) => {
                    let a = &s.actions[index];
                    self.caption(b, &a.name)?;
                    self.order(b, &a.choice)?;
                    if let (Some(icon), Some(score)) = (ai, a.score) {
                        self.widgets.visible(icon.0, true)?;
                        self.widgets.frame(FrameTarget::Icon(icon), if score > 0 { 1 } else { 2 })?;
                        self.tip(icon.0, &a.reasons);
                    }
                }
                _ => unreachable!(),
            }
        }
        Ok(())
    }
    fn rivals(&mut self, root: usize, s: &Diplomacy) -> Result<()> {
        let own = s.target == self.display.viewer;
        if own {
            self.button(root, c"add_rival", Local::Rivals(true))?;
        }
        let window = self.widgets.subwindow(root, b"select_rivals_window")?;
        let open = own && self.display.state.rivals;
        self.widgets.window(window, open)?;
        if !open || window == 0 {
            return Ok(());
        }
        self.button(window, c"back", Local::Rivals(false))?;
        let candidates: Vec<_> = s.opinions.iter().filter(|o| o.rival.is_some()).collect();
        let windows = self.rows(window, b"list", b"possible_rival_entry", candidates.iter().map(|o| Row::Country(o.tag)))?;
        for (w, o) in windows.into_iter().zip(candidates) {
            self.shield(w, c"flag", o.tag, true)?;
            self.label(w, c"name", o.name.as_bytes())?;
            self.label(w, c"opinion", o.towards.label.as_bytes())?;
            if let Some(i) = self.widgets.icon(w, c"is_our_rival")? {
                self.widgets.visible(i.0, o.flags.bits() & RelationFlags::RIVAL != 0)?;
            }
            if let Some(choice) = &o.rival {
                self.choice(w, c"button_action", choice)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::panels::{GameText, Tag};
    #[test]
    fn opinions_intersect_search_with_each_filter_and_keep_ties_stable() {
        let value = |score| eu4_harmony_core_world::domain::foreign::OpinionValue { score, label: GameText::empty(), tooltip: GameText::empty() };
        let row = |n, name, score| Opinion {
            tag: Tag(n),
            name: GameText::from_bytes(name).unwrap(),
            towards: value(score),
            from: value(0),
            flags: RelationFlags::default(),
            relationships: GameText::empty(),
            neighbor: n == 1,
            human: n == 2,
            hostile: n == 3,
            access: n < 3,
            rival: None,
        };
        let rows = [row(1, "France", 55), row(2, "England", -2), row(3, "Austria", 55)];
        let ids = |filter, sort, reverse, query: &[u8]| {
            opinions(&rows, &State { filter, sort, reverse, ..Default::default() }, query).into_iter().map(|o| o.tag.0).collect::<Vec<_>>()
        };
        assert_eq!(ids(0, Sort::Name, false, b""), [3, 2, 1]);
        assert_eq!(ids(0, Sort::Opinion, false, b""), [1, 3, 2]);
        assert_eq!(ids(0, Sort::Opinion, true, b""), [2, 1, 3]);
        assert_eq!(ids(1, Sort::Name, false, b"fran"), [1]);
        assert_eq!(ids(2, Sort::Name, false, b""), [3]);
        assert_eq!(ids(3, Sort::Name, false, b""), [2, 1]);
        assert!(ids(4, Sort::Name, false, b"fran").is_empty());
    }
}
