use super::*;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::functions::FIND_SPRITE, GuiButton},
};
use eu4_harmony_core_world::domain::mechanics::empire::Candidate;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(in super::super) enum Sort {
    #[default]
    BestOpinion,
    WorstOpinion,
    Name,
    ReverseName,
}

impl Sort {
    fn compare(self, a: &Candidate, b: &Candidate) -> std::cmp::Ordering {
        let by_name = || a.name.as_bytes().iter().map(u8::to_ascii_lowercase).cmp(b.name.as_bytes().iter().map(u8::to_ascii_lowercase));
        match self {
            Self::BestOpinion => b.opinion.cmp(&a.opinion),
            Self::WorstOpinion => a.opinion.cmp(&b.opinion),
            Self::Name => by_name(),
            Self::ReverseName => by_name().reverse(),
        }
    }
}

impl Pass<'_> {
    pub(super) fn empire(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let view = &p.empire;
        let empty = GameText::empty();
        self.label(root, c"freecity_label", &view.free_cities, &empty)?;
        self.label(root, c"members_label", &view.princes, field(&p.tips, Field::Members))?;
        self.label(root, c"permanent_diet_location", &view.diet_location, field(&p.tips, Field::DietLocation))?;
        let diet = field(&p.tips, Field::ImperialDiet);
        if let Some(label) = self.w.label(root, c"imperialdiet_label")? {
            self.tips.tip(label.0, diet);
        }
        for name in [c"influence_label", c"imperialauthority_label"] {
            if let Some(label) = self.w.label(root, name)? {
                self.tips.tip(label.0, field(&p.tips, Field::Authority));
            }
        }
        for (name, key) in [(c"benefits_icon", Field::Benefits), (c"hre_imperial_authority_icon", Field::Authority)] {
            if let Some(icon) = self.w.icon(root, name)? {
                self.tips.tip(icon.0, field(&p.tips, key));
            }
        }
        let picker = vote_box(self.w.m, self.w.m.ptr(self.idler + HRE.slot)?)?;
        let open = live_window(self.w.m, picker)? && self.w.m.u8(picker + GuiWindow::OPEN)? != 0;
        if let Some(b) = self.w.button(root, c"vote_button")? {
            let elector = p.rows.iter().any(|row| row.group == Group::Electors && row.country == Some(p.actor));
            self.w.scripted(b.0, elector)?;
            let enabled = elector && view.may_vote && live_window(self.w.m, picker)?;
            if elector {
                self.w.enabled(b, enabled)?;
            }
            self.tips.tip(b.0, field(&p.tips, Field::ElectoralVote));
            if enabled {
                self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Local(Local::VoteBox { root: picker, show: !open }));
            }
        }
        if open {
            if view.may_vote {
                self.election(picker, h, &view.candidates)?;
            } else {
                self.w.window(picker, false)?;
            }
        }
        if let Some(b) = self.w.button(root, c"join_button")? {
            self.w.visible(b.0, !p.is_member)?;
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
                    self.tips.tip(icon.0, field(&p.tips, Field::EmpireStatus));
                }
            }
        }
        for (name, group) in [(c"join_league_button", Group::League), (c"join_heretic_league_button", Group::Heretics)] {
            if let Some(button) = self.w.button(root, name)? {
                self.w.scripted(button.0, leagues)?;
                if leagues {
                    let joined = (group == Group::League && p.ruler == Some(p.actor)) || p.rows.iter().any(|r| r.group == group && r.country == Some(p.actor));
                    self.w.button_frame(button, 1 + i32::from(joined))?;
                    self.w.enabled(button, true)?;
                    self.wanted.entry(DisplayedObjectId::from_addr(button.0)).or_insert(Intent::Local(Local::Noop));
                }
            }
        }
        let electors_grid = self.w.grid(root, b"hre_electors")?;
        if electors_grid != 0 {
            let electors = p.rows.iter().filter(|r| r.group == Group::Electors).collect::<Vec<_>>();
            let mut items = electors.iter().map(|r| (b"hre_elector".as_slice(), r.key)).collect::<Vec<_>>();
            for i in 0..view.empty_electors {
                items.push((b"hre_empty_elector".as_slice(), u64::MAX - u64::from(i)));
            }
            let live = h.grids.entry(electors_grid).or_default().update_mixed(self.w, electors_grid, &items)?;
            for (at, row) in live.into_iter().zip(electors) {
                if at != 0 {
                    self.row(root, at, row)?;
                }
            }
        }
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
                self.label(child, c"incident_label", &p.description, diet)?;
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
    fn election(&mut self, picker: usize, host: &mut Host, candidates: &[Candidate]) -> Result<()> {
        self.local(picker, c"cancel", Local::VoteBox { root: picker, show: false })?;
        let sort = host.vote_sort;
        let nation = if sort == Sort::Name { Sort::ReverseName } else { Sort::Name };
        let relation = if sort == Sort::BestOpinion { Sort::WorstOpinion } else { Sort::BestOpinion };
        self.local(picker, c"sortby_nation_button", Local::SortVotes(nation))?;
        self.local(picker, c"sortby_relation_button", Local::SortVotes(relation))?;
        let w = self.w;
        let at = w.listbox(picker, b"domestictext_relationlist")?;
        if at == 0 || w.m.ptr(at)? != w.m.at(classes::LIST_BOX) {
            return Ok(());
        }
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        let list = host.lists.entry(at).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(at).unwrap()));
        let mut rows: Vec<_> = candidates.iter().collect();
        rows.sort_by(|a, b| sort.compare(a, b));
        let keys = rows.iter().map(|candidate| candidate.country.0).collect::<Vec<_>>();
        for (live, candidate) in list.update(w, manager, b"hre_vote_entry", &keys)?.iter().zip(rows) {
            let root = live.root.addr();
            self.label(root, c"name", &candidate.name, &GameText::empty())?;
            self.label(root, c"value", &candidate.value, &candidate.value)?;
            let Some(button) = w.button(root, c"hre_vote_shield")? else { continue };
            let country = candidate.country;
            if !w.row_country_shield(self.idler, root, button, country, true)? {
                w.row_scripted(root, button.0, false)?;
                continue;
            }
            w.enabled(button, true)?;
            w.set(button.0, GuiButton::SET_RIGHT_CLICK, &[button.0, 1])?;
            self.tips.tip(button.0, &candidate.vote);
            self.bind_choice(button.0, &candidate.vote, Some(picker));
            host.electoral_shields.insert(DisplayedObjectId::from_addr(button.0), country);
        }
        Ok(())
    }

    pub(super) fn reform_entry(&mut self, root: usize, row: &Row) -> Result<()> {
        if let Some(b) = self.w.button(root, c"reform_button")? {
            sprite(self.w, b.0, &row.sprite)?;
            let enact = row.choice.command.is_some();
            let revoke = row.imperial.revoke.as_deref().and_then(|choice| choice.command.as_ref().zip(choice.prompt.as_ref()));
            self.w.enabled(b, enact || revoke.is_some())?;
            self.w.set(b.0, GuiButton::SET_LEFT_CLICK, &[b.0, usize::from(enact)])?;
            self.w.set(b.0, GuiButton::SET_RIGHT_CLICK, &[b.0, usize::from(revoke.is_some())])?;
            self.tips.tip(b.0, &row.choice);
            self.bind_choice(b.0, &row.choice, None);
            if let Some((command, prompt)) = revoke {
                let click = EmpireClick::Revoke { actor: self.actor, command: command.clone(), prompt: prompt.clone() };
                self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::RightOnly(click));
            }
        }
        // The native reform template looks up a button at 0x1164b21.
        // A toggle in the effective definition uses its own state field.
        let vote = row.imperial.toggle.as_deref();
        let toggle = self.w.checkbox(root, b"reform_checkbox", vote.is_some_and(|v| v.supports))?;
        let control = if toggle.is_some() { toggle } else { self.w.button(root, c"reform_checkbox")? };
        if let Some(b) = control {
            self.w.scripted(b.0, vote.is_some())?;
            if let Some(vote) = vote {
                self.w.enabled(b, vote.choice.command.is_some())?;
                if toggle.is_none() {
                    self.w.button_frame(b, 1 + i32::from(vote.supports))?;
                }
                self.bind_choice(b.0, &vote.choice, None);
                self.tips.tip(b.0, field(&row.tips, Field::ReformToggle));
            }
        }
        self.icon(root, c"reform_selected_frame", row.selected, &row.choice)?;
        if row.branch.is_empty() || row.branch.as_bytes() == b"nodlc" {
            self.label(root, c"name", &row.name, &row.choice)?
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
                if let Some(button) = self.w.button(root, c"select_button")? {
                    let m = self.w.m;
                    if let Some(scene) = GuiManager::current(m)?.map(|g| g.scene(m)).transpose()?.flatten() {
                        let found = game_string::with_string(m, row.sprite.as_bytes(), |key| FIND_SPRITE.call(m, [scene.addr(), key]))?;
                        if found != 0 {
                            sprite(self.w, button.0, &row.sprite)?;
                        } else {
                            let fallback = GameText::from_bytes(format!("GFX_imperial_diet_incident_{}", row.key)).map_err(|_| "invalid incident sprite")?;
                            sprite(self.w, button.0, &fallback)?;
                        }
                    }
                }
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
                    let enabled = row.country != Some(self.actor);
                    self.w.enabled(shield, enabled)?;
                    if !enabled {
                        self.wanted.remove(&DisplayedObjectId::from_addr(shield.0));
                    }
                }
                if let Some(vote) = self.w.button(root, c"elector_vote_shield")? {
                    let enabled = !row.imperial.vote_on_cooldown;
                    self.w.enabled(vote, enabled)?;
                    if !enabled {
                        self.wanted.remove(&DisplayedObjectId::from_addr(vote.0));
                    }
                }
                self.label(root, c"relation", &row.value, field(&row.tips, Field::Rating))?;
            }
            Group::League | Group::Heretics | Group::Members | Group::FreeCities => {
                self.shield(root, c"member_shield", row.country, &row.name)?;
                self.icon(root, c"elector_outliner", row.imperial.elector, &row.name)?;
                self.icon(root, c"free_city_outliner", row.imperial.free_city, &row.name)?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn election_sorts_signed_opinions_and_localized_names_in_both_directions() {
        let candidate = |name: &[u8], opinion| Candidate {
            country: Tag(0),
            name: GameText::from_bytes(name).unwrap(),
            opinion,
            value: GameText::empty(),
            vote: Choice::default(),
        };
        let a = candidate(b"au", -10);
        let b = candidate(b"Bo", 8);
        assert!(Sort::default().compare(&a, &b).is_gt());
        assert!(Sort::WorstOpinion.compare(&a, &b).is_lt());
        assert!(Sort::Name.compare(&a, &b).is_lt());
        assert!(Sort::ReverseName.compare(&a, &b).is_gt());
    }
}
