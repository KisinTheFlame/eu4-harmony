use super::*;
use eu4_harmony_core_domain::provinces::{RecruitmentRow, RecruitmentValue};

impl Pass<'_, '_> {
    pub(super) fn clients(&mut self, host: &mut Display, root: usize) -> Result<()> {
        let choices: Vec<_> =
            self.page.choices.iter().filter_map(|c| matches!(c.action, Action::AddClientState(_) | Action::CreateClientState).then_some(c.action)).collect();
        let direct = choices.as_slice() == [Action::CreateClientState];
        if self.page.overview.client_allowed {
            if direct {
                self.choice(root, c"client_state_button", Action::CreateClientState)?;
            } else {
                self.local(root, c"client_state_button", Local::ClientStates)?;
            }
        }
        if direct || choices.is_empty() {
            host.local.client_states = false;
        }
        let window = self.show(root, b"client_state_selection", host.local.client_states && self.page.overview.client_allowed)?;
        if window == 0 {
            return Ok(());
        }
        self.local(window, c"close_button", Local::ClientStates)?;
        self.label(window, c"Title", self.page.client_setup.title.as_bytes())?;
        self.label(window, c"Description", self.page.client_setup.description.as_bytes())?;
        let templates = vec![b"provinceview_client_state".as_slice(); choices.len()];
        self.overlap(window, c"client_states_box", &templates, |pass, row, i| {
            let choice = choices[i];
            let existing = c"client_selection_shield";
            let create = c"client_creation_shield";
            let new = choice == Action::CreateClientState;
            pass.button_visible(row, existing, !new)?;
            pass.button_visible(row, create, new)?;
            if let Action::AddClientState(tag) = choice {
                pass.selection_shield(row, existing, tag)?;
            }
            pass.choice(row, if new { create } else { existing }, choice)?;

            Ok(())
        })?;
        Ok(())
    }

    fn unit_row(&mut self, window: usize, row: &RecruitmentRow) -> Result<()> {
        let province = self.page.province;
        let mut scope = self.at(window);
        for (name, value, tip) in &row.values {
            match value {
                RecruitmentValue::Label(text) => scope.label_tip(name, text, tip)?,
                RecruitmentValue::Frame(frame) => {
                    scope.image(IconNode::new(name, tip).frame(Some(*frame)))?;
                }
            }
        }
        let banner = c"build_unit_banner";
        if let Some(kind) = row.recruit {
            return self.choice(window, banner, kind);
        }
        let click =
            if row.enabled { Click::Action { enabled: true, intent: Intent::Local(Local::Flagship(province)) } } else { Click::Decorative { enabled: false } };
        scope.button(ButtonNode::new(banner, click, &row.banner))?;
        Ok(())
    }
    pub(super) fn recruit_panel(&mut self, window: usize, navy: bool) -> Result<()> {
        let recruiting = &self.page.recruiting;
        let panel = if navy { &recruiting.navy } else { &recruiting.army };
        self.label(window, c"label_buildq", recruiting.label.as_bytes())?;
        self.label(window, c"force_limit", panel.limit.as_bytes())?;
        for (name, tip) in &panel.headers {
            self.at(window).image(IconNode::new(name, tip))?;
        }
        for index in 0..4 {
            let prefix = if navy { "naval_unit" } else { "unit" };
            let row = panel.units.get(index);
            let at = self.show(window, format!("{prefix}{index}").as_bytes(), row.is_some())?;
            if let Some(row) = row.filter(|_| at != 0) {
                self.unit_row(at, row)?;
            }
        }
        if navy {
            let at = self.show(window, b"naval_unit_flagship", panel.flagship.is_some())?;
            if let Some(row) = panel.flagship.as_ref().filter(|_| at != 0) {
                self.unit_row(at, row)?;
            }
        }
        let queue = &recruiting.queue;
        let rows = queue.iter().enumerate().map(|(i, q)| RowSpec::new(i, if q.mercenary { b"queue_entry_merc" } else { b"queue_entry" }));
        self.rows(window, ListSpec::list(b"buildqueue"), rows, |pass, root, i| {
            let entry = &queue[i];
            pass.scope.label(c"unit_name", &entry.name)?;
            pass.scope.label(c"subunit_date", &entry.date)?;
            pass.icon(root, c"icon_type", true, Some(entry.frame))?;
            pass.choice(root, c"qband_regiment", entry.cancel)
        })
    }
}
