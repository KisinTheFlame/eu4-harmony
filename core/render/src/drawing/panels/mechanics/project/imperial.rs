use super::*;
impl Pass<'_> {
    pub(super) fn empire(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let view = &p.empire;
        let empty = GameText::empty();
        self.label(root, c"freecity_label", &view.free_cities, &empty)?;
        self.label(root, c"members_label", &view.princes, &empty)?;
        if let Some(b) = self.w.button(root, c"vote_button")? {
            let elector = p.rows.iter().any(|row| row.group == Group::Electors && row.country == Some(p.actor));
            self.w.scripted(b.0, elector)?;
            self.w.enabled(b, !elector || view.may_vote)?;
        }
        // Join covers Leave at the same anchor for outsiders. The underlying
        // button stays visible and disabled, including when sampled by hover.
        for (name, key, show, enabled) in [
            (c"join_button", Field::Join, !p.is_member, p.can_change_membership),
            (c"leave_button", if p.is_member { Field::Leave } else { Field::Join }, true, p.is_member && p.can_change_membership),
            (c"add_all_button", Field::AddAll, true, p.can_add),
            (c"dismantel_button", Field::Dismantle, true, p.can_dismantle),
        ] {
            if let Some(b) = self.w.button(root, name)? {
                self.w.visible(b.0, show)?;
                if show {
                    self.w.enabled(b, enabled)?;
                    self.tips.tip(b.0, field(&p.tips, key));
                }
            }
        }
        let leagues = view.leagues;
        let peace = view.status == 2 && !leagues;
        for (name, show, frame) in [
            (c"hre_bg", !leagues, 0),
            (c"hre_bg_extended", leagues, 0),
            (c"hre_religion_icon", leagues, view.official),
            (c"hre_heretic_religion_icon", leagues, view.heretic),
            (c"hre_religion_icon_2", !peace, view.official),
            (c"hre_status_icon", !view.status_sprite.is_empty(), 0),
            (c"hre_official_religion_icon", !leagues && !peace, if view.status == 1 { 3 } else { 1 }),
            (c"hre_war_peace_icon", leagues || peace, if peace { 2 } else { 1 }),
        ] {
            if let Some(icon) = self.w.icon(root, name)? {
                self.w.scripted(icon.0, show)?;
                if show && frame != 0 {
                    self.w.frame(FrameTarget::Icon(icon), frame)?;
                }
                if name == c"hre_status_icon" && show {
                    sprite(self.w, icon.0, &view.status_sprite)?;
                }
            }
        }
        for (name, group) in [(c"join_league_button", Group::League), (c"join_heretic_league_button", Group::Heretics)] {
            if let Some(button) = self.w.button(root, name)? {
                self.w.scripted(button.0, leagues)?;
                if leagues {
                    let joined = (group == Group::League && p.ruler == Some(p.actor)) || p.rows.iter().any(|r| r.group == group && r.country == Some(p.actor));
                    self.w.button_frame(button, 1 + i32::from(joined))?;
                }
            }
        }
        self.grid(h, root, b"hre_electors", b"hre_elector", p.rows.iter().filter(|r| r.group == Group::Electors))?;
        for (name, group) in [
            (b"hre_members".as_slice(), Group::Members),
            (b"hre_free_cities", Group::FreeCities),
            (b"hre_league", Group::League),
            (b"hre_heretic_league", Group::Heretics),
        ] {
            let show = leagues || !matches!(group, Group::League | Group::Heretics);
            if let Some(wrapper) = grid::wrapper(self.w, root, name, show)? {
                self.grid(h, wrapper, b"gridbox", b"hre_member", p.rows.iter().filter(|r| r.group == group))?;
            }
        }
        let mut branches = BTreeMap::<&[u8], Vec<&Row>>::new();
        for r in p.rows.iter().filter(|r| r.group == Group::Reforms) {
            let branch = if r.branch.is_empty() { b"nodlc".as_slice() } else { r.branch.as_bytes() };
            branches.entry(branch).or_default().push(r);
        }
        let advanced = branches.keys().any(|&b| b != b"nodlc");
        for (name, show) in [(b"emepror_feature_window".as_slice(), advanced), (b"feature_window", !advanced)] {
            let child = self.w.subwindow(root, name)?;
            if child == 0 {
                continue;
            }
            self.w.window(child, show)?;
            if !show {
                continue;
            }
            if advanced {
                self.label(child, c"incident_label", &p.description, &p.secondary)?;
                if let Some(label) = self.w.label(child, c"no_incidents_label")? {
                    self.w.visible(label.0, p.description.is_empty())?
                }
                self.overlap(h, child, p, Group::Incidents, c"incident_options", b"incident_option_entry")?;
                self.list(h, child, p, Group::PastIncidents, b"previous_incidents_container", b"hre_previous_incident")?;
            }
            let template = if advanced { b"hre_reform_entry_emperor".as_slice() } else { b"hre_reform_entry" };
            for (&branch, rows) in &branches {
                let grid = [b"reform_container_".as_slice(), branch].concat();
                self.grid(h, child, &grid, template, rows.iter().copied())?;
            }
        }
        Ok(())
    }
    pub(super) fn empire_row(&mut self, root: usize, row: &Row) -> Result<()> {
        let help = &row.choice;

        match row.group {
            Group::PastIncidents => {
                self.label(root, c"name", &row.name, help)?;
                if let Some(icon) = self.w.icon(root, c"incident_icon")? {
                    self.w.row_scripted(root, icon.0, true)?;
                    self.tips.tip(icon.0, help);
                }
            }
            Group::Incidents => {
                self.choice(root, c"select_button", &row.choice)?;
                self.choice(root, c"checkbox", &row.choice)?;
                if let Some(b) = self.w.button(root, c"checkbox")? {
                    self.w.button_frame(b, 1 + i32::from(row.selected))?
                }
                self.label(root, c"support", &row.value, help)?;
            }
            Group::Electors => {
                self.shield(root, c"elector_shield", row.country, help)?;
                self.shield(root, c"elector_vote_shield", row.target, &row.detail)?;
                if let Some(shield) = self.w.button(root, c"elector_shield")? {
                    self.w.enabled(shield, row.country != Some(self.actor))?;
                }
                if let Some(vote) = self.w.button(root, c"elector_vote_shield")? {
                    self.w.enabled(vote, !row.imperial.vote_on_cooldown)?;
                }
                self.label(root, c"relation", &row.value, field(&row.tips, Field::Rating))?;
            }
            Group::League | Group::Heretics | Group::Members | Group::FreeCities => {
                self.shield(root, c"member_shield", row.country, &row.name)?;
                self.icon(root, c"elector_outliner", row.imperial.elector, &row.name)?;
                self.icon(root, c"free_city_outliner", row.imperial.free_city, &row.name)?;
            }
            Group::Reforms => {
                if let Some(b) = self.w.button(root, c"reform_button")? {
                    sprite(self.w, b.0, &row.sprite)?
                }
                self.choice(root, c"reform_button", &row.choice)?;
                // The vote is a member control. It must never inherit the
                // emperor's enact/revoke order.
                if let Some(b) = self.w.button(root, c"reform_checkbox")? {
                    let vote = row.imperial.toggle;
                    self.w.scripted(b.0, vote.is_some())?;
                    self.w.enabled(b, !vote.is_some_and(|v| v.locked))?;
                    if let Some(vote) = vote {
                        self.w.button_frame(b, 1 + i32::from(vote.supports))?;
                        self.tips.tip(b.0, field(&row.tips, Field::ReformToggle));
                    }
                }
                self.icon(root, c"reform_selected_frame", row.selected, &row.choice)?;
                if row.branch.is_empty() || row.branch.as_bytes() == b"nodlc" {
                    self.label(root, c"name", &row.name, &row.choice)?
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}
