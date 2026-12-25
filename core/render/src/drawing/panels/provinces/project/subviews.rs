use super::*;
use eu4_harmony_core_world::domain::{
    provinces::{RecruitmentRow, RecruitmentValue},
    Tip,
};
use panels::widgets::FrameTarget;

impl Pass<'_> {
    pub(super) fn clients(&mut self, host: &mut Host, root: usize) -> Result<()> {
        let choices: Vec<_> =
            self.page.choices.iter().filter_map(|c| matches!(c.action, Action::AddClientState(_) | Action::CreateClientState).then_some(c.action)).collect();
        let direct = choices.as_slice() == [Action::CreateClientState];
        if self.page.overview.client_allowed {
            if direct {
                self.choice(root, c"client_state_button", Action::CreateClientState, false)?;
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
        for (row, choice) in self.overlap(host, window, c"client_states_box", &templates)?.into_iter().zip(choices) {
            let existing = c"client_selection_shield";
            let create = c"client_creation_shield";
            let new = choice == Action::CreateClientState;
            self.button_visible(row, existing, !new)?;
            self.button_visible(row, create, new)?;
            if let Action::AddClientState(tag) = choice {
                self.shield(row, existing, tag)?;
                if let Some(b) = self.w.button(row, existing)? {
                    self.w.detach_diplomacy(self.idler, b.0)?;
                }
            }
            self.choice(row, if new { create } else { existing }, choice, false)?;
        }
        Ok(())
    }

    fn recruit_tip(&mut self, at: usize, tip: &Tip) {
        if !tip.main.is_empty() || !tip.delayed.is_empty() {
            self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(tip.main.clone(), tip.delayed.clone()));
        }
    }
    fn unit_row(&mut self, window: usize, row: &RecruitmentRow) -> Result<()> {
        for (name, value, tip) in &row.values {
            match value {
                RecruitmentValue::Label(text) => {
                    if let Some(label) = self.w.label(window, name)? {
                        self.w.text(label, text.as_bytes())?;
                        self.recruit_tip(label.0, tip);
                    }
                }
                RecruitmentValue::Frame(frame) => {
                    if let Some(icon) = self.w.icon(window, name)? {
                        self.w.frame(FrameTarget::Icon(icon), *frame)?;
                        self.recruit_tip(icon.0, tip);
                    }
                }
            }
        }
        let banner = c"build_unit_banner";
        if let Some(kind) = row.recruit {
            self.choice(window, banner, kind, false)?;
        } else if let Some(button) = self.w.button(window, banner)? {
            self.w.enabled(button, row.enabled)?;
            self.recruit_tip(button.0, &row.banner);
            if row.enabled {
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Flagship));
            }
        }
        Ok(())
    }
    pub(super) fn recruit_panel(&mut self, host: &mut Host, window: usize, navy: bool) -> Result<()> {
        let recruiting = &self.page.recruiting;
        let panel = if navy { &recruiting.navy } else { &recruiting.army };
        self.label(window, c"label_buildq", recruiting.label.as_bytes())?;
        self.label(window, c"force_limit", panel.limit.as_bytes())?;
        for (name, tip) in &panel.headers {
            if let Some(icon) = self.w.icon(window, name)? {
                self.recruit_tip(icon.0, tip);
            }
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
        let at = self.w.listbox(window, b"buildqueue")?;
        if at == 0 || self.w.m.ptr(at)? != self.w.m.at(classes::LIST_BOX) {
            return Ok(());
        }
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(()) };
        let list = host.lists.entry(at).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(at).unwrap()));
        let queue = &recruiting.queue;
        // A change of template must retire the previous window even at the same index.
        let keys = queue.iter().enumerate().map(|(i, q)| 2 * i as u64 + u64::from(q.mercenary)).collect::<Vec<_>>();
        let rows =
            list.update_with_template(self.w, manager, &keys, |i| if queue[i].mercenary { b"queue_entry_merc" } else { b"queue_entry" }, |_, _| Ok(()))?;
        for (row, entry) in rows.iter().zip(queue) {
            let root = row.root.addr();
            self.label(root, c"unit_name", entry.name.as_bytes())?;
            self.label(root, c"subunit_date", entry.date.as_bytes())?;
            self.icon(root, c"icon_type", true, Some(entry.frame))?;
            self.choice(root, c"qband_regiment", entry.cancel, false)?;
        }
        Ok(())
    }
}
