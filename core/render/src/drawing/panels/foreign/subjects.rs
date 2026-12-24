use super::{panels::widgets::FrameTarget, Local, Paint, Row, Sort};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_world::domain::foreign::Subjects;
use std::ffi::CString;

pub(super) const SUBJECT_SPRITE_SLOT: usize = 0x2b0;
impl Paint<'_> {
    pub(super) fn subject_info(&self, root: usize) -> Result<usize> {
        let info = self.widgets.subwindow(root, b"country_subjects_info")?;
        Ok(if info == 0 { root } else { info })
    }
    fn subject_icons(&mut self, window: usize, name: &std::ffi::CStr, s: &eu4_harmony_core_world::domain::foreign::Subject) -> Result<()> {
        if let Some(flag) = self.widgets.icon(window, c"flag")? {
            self.widgets.country_shield(self.idler, super::Button(flag.0), s.tag, true)?;
        }
        if let Some(icon) = self.widgets.icon(window, name)? {
            self.tip(icon.0, &s.kind);
            if !s.sprite.as_bytes().is_empty() {
                eu4_harmony_core_native::game_string::with_string(self.widgets.m, s.sprite.as_bytes(), |key| {
                    self.widgets.set(icon.0, SUBJECT_SPRITE_SLOT, &[icon.0, key])
                })?;
            }
        }
        Ok(())
    }
    pub(super) fn subjects(&mut self, root: usize, s: &Subjects) -> Result<()> {
        self.button_tips(root, &s.buttons)?;
        for (name, sort) in [
            (c"sort_subjects_button", Sort::Kind),
            (c"sort_name_button", Sort::Name),
            (c"sort_income_button", Sort::Income),
            (c"sort_tariff_button", Sort::Tariff),
            (c"sort_relation_button", Sort::Relation),
            (c"sort_armysize_button", Sort::Army),
            (c"sort_liberty_desire_button", Sort::Liberty),
        ] {
            self.button(root, name, Local::Sort(sort))?;
        }
        let mut rows = s.entries.iter().collect::<Vec<_>>();
        let state = &self.display.state;
        rows.sort_by(|a, b| {
            let order = match state.sort {
                Sort::Kind => a.kind.as_bytes().cmp(b.kind.as_bytes()),
                Sort::Income => b.income.cmp(&a.income),
                Sort::Tariff => b.tariff.cmp(&a.tariff),
                Sort::Relation => b.relation.cmp(&a.relation),
                Sort::Liberty => b.liberty.cmp(&a.liberty),
                Sort::Army => b.troops.cmp(&a.troops),
                _ => a.name.as_bytes().cmp(b.name.as_bytes()),
            };
            if state.reverse {
                order.reverse()
            } else {
                order
            }
        });
        self.list_visible(root, b"subjects_listbox", true)?;
        let windows = self.rows(root, b"subjects_listbox", b"subject_item", rows.iter().map(|s| Row::Country(s.tag)))?;
        for (w, subject) in windows.into_iter().zip(rows) {
            self.label(w, c"name", subject.name.as_bytes())?;
            self.label(w, c"relation", subject.relation_label.as_bytes())?;
            self.label(w, c"armysize", subject.troop_label.as_bytes())?;
            self.label(w, c"income", subject.income_label.as_bytes())?;
            self.label(w, c"tariff_efficiency", subject.tariff_label.as_bytes())?;
            let at = self.label(w, c"liberty_value", subject.liberty_label.as_bytes())?;
            self.tip(at, &subject.breakdown);
            self.subject_icons(w, c"subject_type_icon", subject)?;
            if let Some(icon) = self.widgets.icon(w, c"icon_mil_focus")? {
                self.widgets.frame(FrameTarget::Icon(icon), subject.focus.clamp(0, 5) + 1)?;
            }
            self.button(w, c"interactions_dropdown_button", Local::Subject(Some(subject.tag)))?;
        }
        let info = self.subject_info(root)?;
        if let Some(b) = self.widgets.button(info, c"release_colony")? {
            self.bind(b, super::Binding::Local(Local::Colonies(true)))?;
            self.widgets.enabled(b, s.entries.iter().any(|e| e.release.is_some()))?;
        }
        let colonies = self.widgets.subwindow(root, b"colony_select_window")?;
        self.widgets.window(colonies, self.display.state.colonies)?;
        if colonies != 0 && self.display.state.colonies {
            self.button(colonies, c"back_button", Local::Colonies(false))?;
            let entries: Vec<_> = s.entries.iter().filter(|s| s.release.is_some()).collect();
            let windows = self.rows(colonies, b"colony_select_list", b"colony_selection_entry", entries.iter().map(|e| Row::Country(e.tag)))?;
            for (w, e) in windows.into_iter().zip(entries) {
                self.label(w, c"name", e.name.as_bytes())?;
                if let Some(choice) = &e.release {
                    let confirmed = self.display.state.release == Some(e.tag) && choice.command.is_some();
                    self.shield(w, c"colony_selection_button", e.tag, false)?;
                    self.label(w, c"provinces", if confirmed { choice.tooltip.as_bytes() } else { e.provinces.as_bytes() })?;
                    if confirmed || choice.command.is_none() {
                        self.choice(w, c"colony_selection_button", choice)?;
                    } else if let Some(b) = self.widgets.button(w, c"colony_selection_button")? {
                        self.tip(b.0, &choice.tooltip);
                        self.bind(b, super::Binding::Local(Local::Release(e.tag)))?;
                    }
                }
            }
        }
        let panel = self.widgets.subwindow(root, b"selected_subject_window")?;
        let subject = s.entries.iter().find(|e| Some(e.tag) == s.selected);
        let picker = self.widgets.subwindow(root, b"subject_interaction_window")?;
        let selected = s.interactions.iter().find(|i| Some(i.token) == self.display.state.interaction && i.provinces.is_some());
        self.widgets.window(picker, selected.is_some())?;
        self.widgets.window(panel, subject.is_some() && (selected.is_none() || picker == 0))?;
        if picker != 0 {
            if let Some(i) = selected {
                self.label(picker, c"description", i.name.as_bytes())?;
                self.button(picker, c"back_button", Local::Interaction(None))?;
                let candidates = i.provinces.as_deref().unwrap_or_default();
                let rows = self.rows(picker, b"subject_interaction_list", b"subject_interaction_item", candidates.iter().map(|p| Row::Province(p.id)))?;
                for (w, province) in rows.into_iter().zip(candidates) {
                    self.label(w, c"name", province.name.as_bytes())?;
                    self.choice(w, c"interact_button", &province.choice)?;
                }
                return Ok(());
            }
        }
        if panel == 0 {
            return Ok(());
        }
        let Some(subject) = subject else { return Ok(()) };
        self.button(panel, c"close_button", Local::Subject(None))?;
        self.label(panel, c"subject_name", subject.name.as_bytes())?;
        self.subject_icons(panel, c"subject_type", subject)?;
        for focus in &s.focus {
            let name = CString::new(focus.button.as_bytes()).map_err(|e| e.to_string())?;
            if let Some(button) = self.widgets.button(panel, &name)? {
                self.widgets.button_frame(button, if focus.active { 2 } else { 1 })?;
                self.order(button, &focus.choice)?;
            }
        }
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
            if let Some(b) = self.widgets.button(panel, name)? {
                self.widgets.visible(b.0, !s.tribute.is_empty())?;
                if let Some(choice) = s.tribute.get(index) {
                    self.order(b, choice)?;
                }
            }
        }
        let windows = self.rows(panel, b"list", b"subject_interaction_item", s.interactions.iter().map(|i| Row::Interaction(i.token)))?;
        for (w, action) in windows.into_iter().zip(&s.interactions) {
            self.label(w, c"name", action.name.as_bytes())?;
            if picker != 0 && action.provinces.is_some() {
                if let Some(b) = self.widgets.button(w, c"interact_button")? {
                    self.tip(b.0, &action.choice.tooltip);
                    self.bind(b, super::Binding::Local(Local::Interaction(Some(action.token))))?;
                }
            } else {
                self.choice(w, c"interact_button", &action.choice)?;
            }
        }
        Ok(())
    }
}
