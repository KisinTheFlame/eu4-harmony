//! Project only owned labels, hover text and orders. Smooth list windows
//! retain their addresses as long as the displayed targets stay in order.
use super::{
    panels::{lists, widgets::FrameTarget},
    Binding, GameText, Local, Paint, Row, Sort, State,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::overlapping, GuiElement},
};
use eu4_harmony_core_world::domain::{
    foreign::{Government, Metric, Ongoing, Subject, Subjects},
    Tip,
};
use std::ffi::{CStr, CString};

pub(super) const SUBJECT_SPRITE_SLOT: usize = 0x2b0;
pub(super) const BONUS_STATE: usize = 0x260;
pub(super) const ICON_SCALE_SLOT: usize = 0x2e8;
pub(super) const BONUS_SCALE: usize = 0x1dc15c8;
const SORTS: [(&CStr, Sort); 10] = [
    (c"sort_subjects_button", Sort::Kind),
    (c"sort_name_button", Sort::Name),
    (c"sort_tariff_button", Sort::Tariff),
    (c"sort_income_button", Sort::Income),
    (c"sort_bonus_button", Sort::Bonus),
    (c"sort_liberty_desire_button", Sort::Liberty),
    (c"sort_armysize_button", Sort::Army),
    (c"sort_tradepower_button", Sort::TradePower),
    (c"sort_relation_button", Sort::Relation),
    (c"sort_action_button", Sort::Action),
];

impl State {
    fn reconcile(&mut self, s: &Subjects) {
        self.overlord_mode = s.has_overlord && (self.overlord_mode || !s.has_subjects_or_companies);
        if self.overlord_mode {
            self.change(&Local::Subject(None));
        } else {
            if self.subject != s.selected {
                self.change(&Local::Subject(s.selected))
            }
            self.all_focus &= s.can_set_mil_focus && !s.entries.is_empty();
            self.colonies &= s.may_release_colony;
            if !s.interactions.iter().any(|i| Some(i.token) == self.interaction && i.can && i.provinces.is_some()) {
                self.interaction = None
            }
        }
    }
    fn compare(&self, a: &Subject, b: &Subject) -> std::cmp::Ordering {
        let order = match self.sort {
            Sort::Kind => a.kind.cmp(&b.kind),
            Sort::Income => a.income.cmp(&b.income),
            Sort::Tariff => a.efficiency_sort.cmp(&b.efficiency_sort),
            Sort::Bonus => a.bonus.as_ref().map(|_| a.bonus_active).cmp(&b.bonus.as_ref().map(|_| b.bonus_active)),
            Sort::TradePower => a.trade_power.cmp(&b.trade_power),
            Sort::Relation => a.relation.cmp(&b.relation),
            Sort::Liberty => a.liberty.cmp(&b.liberty),
            Sort::Army => a.troops.cmp(&b.troops),
            Sort::Action => a.ongoing.len().cmp(&b.ongoing.len()),
            _ => a.name.as_bytes().cmp(b.name.as_bytes()),
        }
        .then_with(|| a.name.cmp(&b.name))
        .then_with(|| a.tag.0.cmp(&b.tag.0));
        if self.reverse {
            order.reverse()
        } else {
            order
        }
    }
}
impl Paint<'_> {
    fn smooth_rows(&mut self, root: usize, name: &[u8], template: &[u8], show: bool, keys: impl Iterator<Item = Row>) -> Result<Vec<usize>> {
        let at = lists::smooth(&self.widgets, root, name)?;
        if at == 0 {
            return Ok(Vec::new());
        }
        let list = self.display.smooth.entry(at).or_insert_with(|| lists::ManagedSmoothList::new(at));
        let keys = if show { keys.collect::<Vec<_>>() } else { Vec::new() };
        let windows = list.update(&self.widgets, template, &keys)?.to_vec();
        lists::smooth_visible(&self.widgets, at, show)?;
        Ok(windows)
    }
    fn subject_tip(&mut self, at: usize, tip: &Tip) {
        self.tip_full(at, &tip.main, &tip.delayed)
    }
    fn metric(&mut self, w: usize, name: &CStr, metric: Option<&Metric>) -> Result<()> {
        if let Some(field) = self.widgets.label(w, name)? {
            self.widgets.scripted(field.0, metric.is_some())?;
            if let Some(metric) = metric {
                if !metric.label.is_empty() {
                    self.widgets.text(field, metric.label.as_bytes())?;
                }
                self.subject_tip(field.0, &metric.tip);
            }
        }
        Ok(())
    }
    fn subject_icon(&mut self, w: usize, name: &CStr, show: bool, frame: Option<i32>, tip: Option<&Tip>) -> Result<()> {
        if let Some(icon) = self.widgets.icon(w, name)? {
            self.widgets.scripted(icon.0, show)?;
            if show {
                if let Some(frame) = frame {
                    self.widgets.frame(FrameTarget::Icon(icon), frame)?;
                }
                if let Some(tip) = tip {
                    self.subject_tip(icon.0, tip);
                }
            }
        }
        Ok(())
    }
    fn subject_sprite(&self, at: usize, sprite: &GameText) -> Result<()> {
        if !sprite.is_empty() {
            game_string::with_string(self.widgets.m, sprite.as_bytes(), |key| self.widgets.set(at, SUBJECT_SPRITE_SLOT, &[at, key]))?;
        }
        self.widgets.scripted(at, true)
    }
    fn subject_icons(&mut self, w: usize, name: &CStr, s: &Subject, tip: &Tip, indexed: bool) -> Result<()> {
        if let Some(flag) = self.widgets.icon(w, c"flag")? {
            self.widgets.icon_shield(self.idler, flag, s.tag)?;
            self.subject_tip(flag.0, tip);
        }
        if let Some(icon) = self.widgets.icon(w, name)? {
            self.subject_sprite(icon.0, &s.sprite)?;
            if indexed {
                self.widgets.set(icon.0, GuiElement::INDEX, &[icon.0, s.tag.index() as i32 as usize])?;
            }
            self.subject_tip(icon.0, tip);
        }
        Ok(())
    }
    fn ongoing_icon(&mut self, w: usize, i: &Ongoing) -> Result<()> {
        for name in [c"interaction_icon", c"interact_icon"] {
            let Some(icon) = self.widgets.icon(w, name)? else { continue };
            self.subject_sprite(icon.0, &i.sprite)?;
            self.subject_tip(icon.0, &i.tip);
            break;
        }
        Ok(())
    }
    fn subject_row(&mut self, w: usize, s: &Subject, at: usize) -> Result<()> {
        self.subject_icons(w, c"subject_type_icon", s, &s.tip, true)?;
        let label = self.label(w, c"name", s.name.as_bytes())?;
        self.subject_tip(label, &s.tip);
        self.metric(w, c"relation", Some(&s.opinion))?;
        self.metric(w, c"liberty_value", Some(&s.desire))?;
        self.metric(w, c"armysize", Some(&s.army))?;
        self.metric(w, c"income", (s.income >= 0).then_some(&s.payment))?;
        self.metric(w, c"tariff_efficiency", s.tariff.as_ref())?;
        self.subject_icon(w, c"icon_mil_focus", s.show_mil_focus, Some(s.focus.clamp(0, 5) + 1), Some(&s.focus_tip))?;
        self.subject_icon(w, c"isolationism_icon", s.isolationism_frame.is_some(), s.isolationism_frame, None)?;
        self.subject_icon(w, c"icon_tribute", s.tribute_frame.is_some(), s.tribute_frame, Some(&s.tribute_tip))?;
        self.subject_icon(w, c"treasure_fleet_progress", s.treasure_fleet.is_some(), s.treasure_fleet, None)?;
        self.subject_icon(w, c"treasure_fleet_progressframe", s.treasure_fleet.is_some(), None, None)?;
        if let Some(icon) = self.widgets.icon(w, c"icon_strong_merchant")? {
            self.subject_sprite(icon.0, &s.sprite)?;
            let scale = self.widgets.m.f32(self.widgets.m.at(BONUS_SCALE))?;
            self.widgets.set_f32(icon.0, ICON_SCALE_SLOT, scale)?;
            self.widgets.scripted(icon.0, s.bonus.is_some())?;
            if let Some(tip) = &s.bonus {
                self.widgets.set(icon.0, BONUS_STATE, &[icon.0, if s.bonus_active { 0 } else { 3 }])?;
                self.subject_tip(icon.0, tip);
            }
        }
        if at != 0 {
            let keys = s.ongoing.iter().map(|i| u64::from(i.token)).collect();
            let entries = self.display.icons.entry(at).or_default().update(&self.widgets, at, b"interaction_icon_item", keys)?;
            for (win, i) in entries.into_iter().zip(&s.ongoing) {
                self.ongoing_icon(win, i)?;
            }
            self.widgets.set(at, overlapping::FORMAT, &[at])?;
        }
        if let Some(b) = self.widgets.button(w, c"interactions_dropdown_button")? {
            self.subject_tip(b.0, &s.tip);
            let selected = (self.display.state.subject != Some(s.tag)).then_some(s.tag);
            self.bind(b, Binding::Local(Local::Subject(selected)))?;
        }
        Ok(())
    }
    fn subject_info(&mut self, root: usize, s: &Subjects) -> Result<()> {
        let info = self.widgets.subwindow(root, b"country_subjects_info")?;
        self.widgets.window(info, true)?;
        let info = if info == 0 { root } else { info };
        let mode = self.display.state.overlord_mode;
        for (name, metric) in [(c"colony_income_value", &s.info.colony), (c"vassal_income_value", &s.info.vassal), (c"total_subjects_income", &s.info.total)] {
            self.metric(info, name, (!mode).then_some(metric))?;
        }
        for (slot, name, raw, metric) in [
            (0, c"colony_income_efficiency_value", s.info.colony_efficiency_raw, &s.info.colony_efficiency),
            (1, c"vassal_income_efficiency_value", s.info.vassal_efficiency_raw, &s.info.vassal_efficiency),
        ] {
            if let Some(field) = self.widgets.label(info, name)? {
                self.widgets.scripted(field.0, !mode)?;
                if !mode {
                    if self.display.efficiencies[slot] != raw {
                        self.display.efficiencies[slot] = raw;
                        self.widgets.text(field, metric.label.as_bytes())?;
                    }
                    self.subject_tip(field.0, &metric.tip);
                }
            }
        }
        for name in [c"colony_income_label", c"vassal_income_label", c"total_subjects_income_label"] {
            if let Some(field) = self.widgets.label(info, name)? {
                self.widgets.scripted(field.0, !mode)?;
            }
        }
        for name in [c"tariff_income", c"vassal_income"] {
            self.subject_icon(info, name, !mode, None, None)?;
        }
        if let Some(b) = self.widgets.button(info, c"release_colony")? {
            self.widgets.scripted(b.0, !mode)?;
            if !mode {
                self.subject_tip(b.0, &s.info.release);
                if s.may_release_colony {
                    self.bind(b, Binding::Local(Local::Colonies(true)))?;
                } else {
                    self.widgets.enabled(b, false)?;
                }
            }
        }
        if let Some(b) = self.widgets.button(info, c"subject_military_focus")? {
            self.widgets.scripted(b.0, !mode && s.can_set_mil_focus)?;
            if !mode && s.can_set_mil_focus {
                self.tip(b.0, &s.info.focus);
                if s.entries.is_empty() {
                    self.widgets.enabled(b, false)?;
                } else {
                    self.bind(b, Binding::Local(Local::AllFocus(!self.display.state.all_focus)))?;
                }
            }
        }
        if let Some(b) = self.widgets.button(info, c"toggle_overlord")? {
            self.widgets.scripted(b.0, s.has_overlord)?;
            if s.has_overlord {
                self.tip(b.0, if mode { &s.info.show_subjects } else { &s.info.show_overlord });
                self.bind(b, Binding::Local(Local::ToggleOverlord))?;
            }
        }
        Ok(())
    }
    fn focus_buttons(&mut self, w: usize, s: &Subjects, all: bool) -> Result<()> {
        for focus in &s.focus {
            let name = CString::new(focus.button.as_bytes()).map_err(|e| e.to_string())?;
            if let Some(b) = self.widgets.button(w, &name)? {
                let show = focus.allowed && (all || s.tribute.is_empty());
                self.widgets.scripted(b.0, show)?;
                if show {
                    if all {
                        self.tip(b.0, &focus.choice.tooltip);
                        self.bind(b, Binding::SubmitAndClose(focus.all.clone(), Local::AllFocus(false)))?;
                    } else {
                        self.order(b, &focus.choice)?;
                    }
                }
            }
        }
        if !all {
            for (index, name) in [
                c"tribute_select_button_none",
                c"tribute_select_button_cash",
                c"tribute_select_button_adm",
                c"tribute_select_button_dip",
                c"tribute_select_button_mil",
                c"tribute_select_button_manpower",
            ]
            .into_iter()
            .enumerate()
            {
                if let Some(b) = self.widgets.button(w, name)? {
                    let choice = s.tribute.get(index);
                    self.widgets.scripted(b.0, choice.is_some())?;
                    if let Some(choice) = choice {
                        self.order(b, choice)?;
                    }
                }
            }
        }
        Ok(())
    }
    fn interaction_icon(&self, w: usize, sprite: &GameText, can: bool) -> Result<()> {
        if let Some(icon) = self.widgets.icon(w, c"interact_icon")? {
            self.subject_sprite(icon.0, sprite)?;
            self.widgets.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(can)])?;
        }
        Ok(())
    }

    fn selected(&mut self, panel: usize, picker: usize, s: &Subjects, subject: &Subject) -> Result<()> {
        let Some(d) = &s.details else { return Ok(()) };
        self.button(panel, c"close_button", Local::Subject(None))?;
        self.metric(panel, c"subject_name", Some(&d.heading))?;
        self.subject_icons(panel, c"subject_type", subject, &d.heading.tip, false)?;
        self.subject_icon(panel, c"subject_actions_bg", true, None, None)?;
        self.subject_icon(panel, c"subject_actions_blank_bg", false, None, None)?;
        self.subject_icon(panel, c"governing_capacity_icon", false, None, None)?;
        self.metric(panel, c"governing_capacity_value", None)?;
        for (name, icon, value) in [
            (c"development", c"development_icon", &d.development),
            (c"manpower", c"manpower_icon", &d.manpower),
            (c"sailors", c"sailors_icon", &d.sailors),
            (c"treasury", c"treasury_icon", &d.treasury),
        ] {
            self.metric(panel, name, Some(value))?;
            self.subject_icon(panel, icon, true, None, Some(&value.tip))?;
        }
        for (name, label, value) in
            [(c"income", c"income_label", &d.income), (c"expenses", c"expenses_label", &d.expenses), (c"balance", c"balance_label", &d.balance)]
        {
            self.metric(panel, name, Some(value))?;
            if let Some(field) = self.widgets.label(panel, label)? {
                self.subject_tip(field.0, &value.tip);
            }
        }
        for (kind, icon, name) in [
            (Government::Unity, c"unity_icon", c"unity_value"),
            (Government::Native, c"native_icon", c"nativetribe_value"),
            (Government::Devotion, c"devotion_icon", c"devotion_value"),
            (Government::Meritocracy, c"meritocracy_icon", c"meritocracy_value"),
            (Government::Legitimacy, c"legitimacy_icon", c"legitimacy_value"),
            (Government::Republic, c"republic_icon", c"republic_value"),
        ] {
            let value = d.government.iter().find(|(k, _)| *k == kind).map(|(_, v)| v);
            self.metric(panel, name, value)?;
            self.subject_icon(panel, icon, value.is_some(), None, value.map(|v| &v.tip))?;
        }
        self.focus_buttons(panel, s, false)?;
        let windows =
            self.smooth_rows(panel, b"list", b"subject_interaction_item", true, s.interactions.iter().map(|i| Row::Interaction(subject.tag, i.token)))?;
        for (w, action) in windows.into_iter().zip(&s.interactions) {
            self.label(w, c"name", action.name.as_bytes())?;
            self.interaction_icon(w, &action.sprite, action.can)?;
            if let Some(b) = self.widgets.button(w, c"interact_button")? {
                self.subject_tip(b.0, &action.tip);
                if !action.can {
                    self.widgets.enabled(b, false)?;
                } else if picker != 0 && action.provinces.is_some() {
                    self.bind(b, Binding::Local(Local::Interaction(Some(action.token))))?;
                } else if let Some(cmd) = &action.command {
                    self.bind(b, Binding::Order(cmd.clone()))?;
                } else {
                    self.widgets.enabled(b, false)?;
                }
            }
        }
        Ok(())
    }
    fn popups(&mut self, root: usize, s: &Subjects) -> Result<()> {
        let focus = self.widgets.subwindow(root, b"subject_military_focus_window")?;
        self.widgets.window(focus, self.display.state.all_focus)?;
        if focus != 0 && self.display.state.all_focus {
            self.button(focus, c"close_button", Local::AllFocus(false))?;
            self.focus_buttons(focus, s, true)?;
        }
        let colonies = self.widgets.subwindow(root, b"colony_select_window")?;
        self.widgets.window(colonies, self.display.state.colonies)?;
        if colonies != 0 && self.display.state.colonies {
            self.button(colonies, c"back_button", Local::Colonies(false))?;
            let entries: Vec<_> = s.entries.iter().filter(|s| s.release.is_some()).collect();
            let windows = self.smooth_rows(colonies, b"colony_select_list", b"colony_selection_entry", true, entries.iter().map(|e| Row::Country(e.tag)))?;
            for (w, e) in windows.into_iter().zip(entries) {
                self.label(w, c"name", e.name.as_bytes())?;
                if let Some(choice) = &e.release {
                    self.shield(w, c"colony_selection_button", e.tag, false)?;
                    self.label(w, c"provinces", e.provinces.as_bytes())?;
                    if let Some(b) = self.widgets.button(w, c"colony_selection_button")? {
                        self.tip(b.0, &choice.tooltip);
                        if let Some(text) = &choice.confirm {
                            self.bind(b, super::Binding::Colony { tag: e.tag, colony: true, can_play: choice.can_play, text: text.clone() })?;
                        } else {
                            self.widgets.enabled(b, false)?;
                        }
                    }
                }
            }
        }

        let panel = self.widgets.subwindow(root, b"selected_subject_window")?;
        let picker = self.widgets.subwindow(root, b"subject_interaction_window")?;
        let subject = s.entries.iter().find(|e| Some(e.tag) == self.display.state.subject);
        let selected = s.interactions.iter().find(|i| Some(i.token) == self.display.state.interaction && i.can && i.provinces.is_some() && picker != 0);
        self.widgets.window(picker, selected.is_some())?;
        self.widgets.window(panel, subject.is_some() && selected.is_none())?;
        if let (Some(action), Some(subject)) = (selected, subject) {
            self.label(picker, c"description", action.name.as_bytes())?;
            self.button(picker, c"back_button", Local::Interaction(None))?;
            let candidates = action.provinces.as_deref().unwrap_or_default();
            let rows = self.smooth_rows(
                picker,
                b"subject_interaction_list",
                b"subject_interaction_item",
                true,
                candidates.iter().map(|p| Row::SubjectProvince(subject.tag, action.token, p.id)),
            )?;
            for (w, p) in rows.into_iter().zip(candidates) {
                self.label(w, c"name", p.name.as_bytes())?;
                self.interaction_icon(w, &action.sprite, p.choice.command.is_some())?;
                if let Some(b) = self.widgets.button(w, c"interact_button")? {
                    self.tip_full(b.0, &action.tip.main, &p.choice.tooltip);
                    if let Some(cmd) = &p.choice.command {
                        self.bind(b, Binding::SubmitAndClose(Box::new([cmd.clone()]), Local::Interaction(None)))?;
                    } else {
                        self.widgets.enabled(b, false)?;
                    }
                }
            }
        } else if let Some(subject) = subject.filter(|_| panel != 0) {
            self.selected(panel, picker, s, subject)?;
        }
        Ok(())
    }
    pub(super) fn subjects(&mut self, root: usize, s: &Subjects) -> Result<()> {
        self.button_tips(root, &s.buttons)?;
        self.display.state.reconcile(s);
        let state = &self.display.state;
        let mode = state.overlord_mode;
        let overlord = s.overlord.as_ref().filter(|_| mode);
        let title = overlord.map_or(&s.title, |o| &o.title);
        self.label(root, c"window_title", title.as_bytes())?;
        self.subject_icon(root, c"subjectspanel_bg_top", mode, None, None)?;
        self.subject_icon(root, c"subjectspanel_bg_bottom", !mode, None, None)?;
        self.subject_icon(root, c"subject_overlay_bg", mode, None, None)?;
        self.subject_icon(root, c"liberty_desire_icon", mode, None, overlord.map(|o| &o.liberty.tip))?;
        self.metric(root, c"liberty_desire_value", overlord.map(|o| &o.liberty))?;
        for (name, value) in [(c"interactions", overlord.map(|o| &o.interactions)), (c"tribute_desc", overlord.and_then(|o| o.tribute.as_ref()))] {
            if let Some(field) = self.widgets.label(root, name)? {
                self.widgets.scripted(field.0, value.is_some())?;
                if let Some(value) = value {
                    self.widgets.text(field, value.as_bytes())?;
                }
            }
        }
        for (name, sort) in SORTS {
            if let Some(b) = self.widgets.button(root, name)? {
                self.widgets.scripted(b.0, !mode)?;
                if !mode {
                    self.bind(b, Binding::Local(Local::Sort(sort)))?;
                }
            }
        }
        let viewer = self.display.viewer;
        let ongoing = overlord.map_or(&[][..], |o| &o.ongoing);
        let windows = self.smooth_rows(
            root,
            b"interactions_listbox",
            b"interaction_item",
            !ongoing.is_empty(),
            ongoing.iter().map(|i| Row::Interaction(viewer, i.token)),
        )?;
        for (w, i) in windows.into_iter().zip(ongoing) {
            let mut at = self.label(w, c"interaction_name", i.name.as_bytes())?;
            if at == 0 {
                at = self.label(w, c"name", i.name.as_bytes())?;
            }
            self.subject_tip(at, &i.tip);
            self.ongoing_icon(w, i)?;
        }
        let mut rows = s.entries.iter().filter(|_| !mode).collect::<Vec<_>>();
        rows.sort_by(|a, b| self.display.state.compare(a, b));
        let windows = self.smooth_rows(root, b"subjects_listbox", b"subject_item", !mode, rows.iter().map(|s| Row::Country(s.tag)))?;
        let mut icons = std::mem::take(&mut self.display.icons);
        for (w, subject) in windows.into_iter().zip(rows) {
            let at = self.widgets.overlapping_box(w, c"interaction_icons")?;
            if let Some(old) = icons.remove(&at) {
                self.display.icons.insert(at, old);
            }
            self.subject_row(w, subject, at)?;
        }
        self.subject_info(root, s)?;
        self.popups(root, s)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Page;
    use super::*;

    #[test]
    fn french_subjects_start_in_descending_name_order() {
        let mut state = State::for_page(Page::Subjects);
        let expected = ["Orleans", "Foix", "Bourbonnais", "Auvergne", "Armagnac"];
        let mut rows = expected.map(|name| {
            let mut subject = Subject::default();
            subject.name = GameText::from_bytes(name).unwrap();
            subject
        });
        rows.reverse();
        rows.sort_by(|a, b| state.compare(a, b));
        assert!(rows.iter().zip(expected).all(|(row, name)| row.name.as_bytes() == name.as_bytes()));
        state.change(&Local::Sort(Sort::Name));
        rows.sort_by(|a, b| state.compare(a, b));
        assert_eq!(rows[0].name.as_bytes(), b"Armagnac");
    }

    #[test]
    fn only_a_viewer_with_both_roles_can_choose_the_mode() {
        let mut state = State::for_page(Page::Subjects);
        let mut data = Subjects { has_overlord: true, ..Subjects::default() };
        state.change(&Local::Colonies(true));
        state.reconcile(&data);
        assert!(state.overlord_mode && !state.colonies);
        data.has_subjects_or_companies = true;
        state.change(&Local::ToggleOverlord);
        state.reconcile(&data);
        assert!(!state.overlord_mode);
        state.change(&Local::ToggleOverlord);
        state.reconcile(&data);
        assert!(state.overlord_mode);
        data.has_overlord = false;
        state.reconcile(&data);
        assert!(!state.overlord_mode);
    }
}
