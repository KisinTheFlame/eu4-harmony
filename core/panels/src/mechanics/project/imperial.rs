use super::*;
use eu4_harmony_core_domain::mechanics::empire::Candidate;
use eu4_harmony_core_native::{
    game_string,
    objects::{gui::functions::FIND_SPRITE, GuiButton},
};

const ROWS: usize = 0x58;
const ROW_WINDOW: usize = 0x60;
pub(in super::super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x115e5c9, "ff 52 58 48 8b 08 48 8b 19", "Smooth list entries").uses(&[ROWS]),
        Point::keep(0x115e632, "48 8b 7b 60", "Smooth list row window").uses(&[ROW_WINDOW]),
    ]
}

// The empire constructor already added a single scrolling grid wrapper.
fn wrapper(w: &WidgetPass, root: usize, name: &[u8], visible: bool) -> Result<Option<GuiWindow>> {
    let list = panels::lists::smooth(w, root, name)?;
    if list == 0 {
        return Ok(None);
    }
    panels::lists::smooth_visible(w, list, visible)?;
    let rows = w.call(list, ROWS, &[list])?;
    if rows == 0 {
        return Ok(None);
    }
    let head = w.m.ptr(rows)?;
    if head == 0 {
        return Ok(None);
    }
    let row = w.m.ptr(head)?;
    if row == 0 {
        return Ok(None);
    }
    let window = w.m.ptr(row + ROW_WINDOW)?;
    Ok(GuiWindow::from_addr(window))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Column {
    Opinion,
    Name,
}

type Sort = TableSort<Column>;
pub(in super::super) const DEFAULT_SORT: Sort = Sort::new(Column::Opinion, true);

fn clicked(mut sort: Sort, by: Column) -> Sort {
    sort.toggle(by, |col| col == Column::Opinion);
    sort
}

fn compare(col: Column, a: &Candidate, b: &Candidate) -> std::cmp::Ordering {
    match col {
        Column::Opinion => a.opinion.cmp(&b.opinion),
        Column::Name => a.name.as_bytes().iter().map(u8::to_ascii_lowercase).cmp(b.name.as_bytes().iter().map(u8::to_ascii_lowercase)),
    }
}

impl Mechanic<'_, '_> {
    pub(super) fn empire(&mut self, p: &Page, sort: Sort) -> Result<()> {
        let view = &p.empire;
        let tip = |key| field(&p.tips, key);
        self.label(c"freecity_label", &view.free_cities)?;
        self.label_tip(c"members_label", &view.princes, tip(Field::Members))?;
        self.label_tip(c"permanent_diet_location", &view.diet_location, tip(Field::DietLocation))?;
        let diet = tip(Field::ImperialDiet);
        self.field(LabelNode::new(c"imperialdiet_label", None, diet))?;
        for name in [c"influence_label", c"imperialauthority_label"] {
            self.field(LabelNode::new(name, None, tip(Field::Authority)))?;
        }
        for (name, key) in [(c"benefits_icon", Field::Benefits), (c"hre_imperial_authority_icon", Field::Authority)] {
            self.image(IconNode::new(name, tip(key)))?;
        }
        let w = self.widgets();
        let picker = vote_box(w.m, w.m.ptr(self.idler().addr() + HRE.slot)?)?;
        let live = live_window(w.m, picker)?;
        let open = live && w.m.u8(picker + GuiWindow::OPEN)? != 0;
        let elector = p.rows.iter().any(|row| row.group == Group::Electors && row.country == Some(p.actor));
        let vote = (elector && view.may_vote && live).then_some(Intent::Local(Local::VoteBox { root: picker, show: !open }));
        self.button(ButtonNode::new(c"vote_button", click(vote), tip(Field::ElectoralVote)).show(Visibility::Scripted(elector)))?;
        if open {
            if view.may_vote {
                // The native controller raises this detached window only on open.
                let window = GuiWindow::from_addr(picker).ok_or("missing electoral picker")?;
                self.at_window(window).election(sort, &view.candidates)?;
            } else {
                w.window(picker, false)?;
            }
        }
        self.button(ButtonNode::new(c"join_button", Click::Inactive, TipSpec::Empty).show(Visibility::Element(!p.is_member)))?;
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
            let status = name == c"hre_status_icon" && show;
            let mut node =
                IconNode::new(name, status.then(|| tip(Field::EmpireStatus))).show(Visibility::Scripted(show)).frame((show && frame != 0).then_some(frame));
            if status {
                node = node.sprite(view.status_sprite.as_bytes());
            }
            self.image(node)?;
        }
        for (name, group, action) in
            [(c"join_league_button", Group::League, Action::OfficialLeague), (c"join_heretic_league_button", Group::Heretics, Action::HereticLeague)]
        {
            let option = p.actions.iter().find(|(a, _)| *a == action).map(|(_, c)| c);
            let intent = option.and_then(|c| choice_intent(p.actor, c)).unwrap_or(Intent::Local(Local::Noop));
            let mut node = ButtonNode::local(name, intent, option).show(Visibility::Scripted(leagues));
            if leagues {
                let joined = (group == Group::League && p.ruler == Some(p.actor)) || p.rows.iter().any(|r| r.group == group && r.country == Some(p.actor));
                node = node.frame(1 + i32::from(joined));
            }
            self.button(node)?;
        }
        let electors: Vec<_> = p.rows.iter().filter(|r| r.group == Group::Electors).collect();
        let occupied = electors.iter().map(|r| RowSpec::new(r.key as usize, b"hre_elector"));
        let vacant = (0..view.empty_electors).map(|i| RowSpec::new(usize::MAX - usize::from(i), b"hre_empty_elector"));
        self.rows(ListSpec::grid(b"hre_electors").replace_native(), occupied.chain(vacant), |scope, i| {
            if let Some(row) = electors.get(i) {
                scope.empire_row(row)?;
            }
            Ok(())
        })?;
        for (name, group) in [
            (b"hre_members".as_slice(), Group::Members),
            (b"hre_free_cities", Group::FreeCities),
            (b"hre_league", Group::League),
            (b"hre_heretic_league", Group::Heretics),
        ] {
            let show = leagues || !matches!(group, Group::League | Group::Heretics);
            if let Some(wrapper) = wrapper(w, self.window().addr(), name, show)? {
                self.at_window(wrapper).entries(p, group, ListSpec::grid(b"gridbox").replace_native(), b"hre_member")?;
            }
        }
        let mut branches = BTreeMap::<&[u8], Vec<&Row>>::new();
        for r in p.rows.iter().filter(|r| r.group == Group::Reforms) {
            let branch = if r.branch.is_empty() { b"nodlc".as_slice() } else { r.branch.as_bytes() };
            branches.entry(branch).or_default().push(r);
        }
        let advanced = branches.keys().any(|&b| b != b"nodlc");
        for (name, show) in [(b"emepror_feature_window".as_slice(), advanced), (b"feature_window", !advanced)] {
            let Some(mut child) = self.subwindow(name, Some(show))? else { continue };
            if advanced {
                child.label_tip(c"incident_label", &p.description, diet)?;
                child.field(LabelNode::new(c"no_incidents_label", None, TipSpec::Empty).show(Visibility::Element(p.description.is_empty())))?;
                child.entries(p, Group::Incidents, ListSpec::overlap(c"incident_options"), b"incident_option_entry")?;
                child.entries(p, Group::PastIncidents, ListSpec::list(b"previous_incidents_container"), b"hre_previous_incident")?;
            }
            let template = if advanced { b"hre_reform_entry_emperor".as_slice() } else { b"hre_reform_entry" };
            for (&branch, rows) in &branches {
                let grid = [b"reform_container_".as_slice(), branch].concat();
                child.rows(ListSpec::grid(&grid).replace_native(), rows.iter().map(|r| RowSpec::new(r.key as usize, template)), |scope, i| {
                    scope.reform_entry(rows[i])
                })?;
            }
        }
        Ok(())
    }

    fn election(&mut self, sort: Sort, candidates: &[Candidate]) -> Result<()> {
        let picker = self.host_id();
        self.local(c"cancel", Local::VoteBox { root: picker.addr(), show: false }, TipSpec::Empty)?;
        self.local(c"sortby_nation_button", Local::SortVotes(clicked(sort, Column::Name)), TipSpec::Empty)?;
        self.local(c"sortby_relation_button", Local::SortVotes(clicked(sort, Column::Opinion)), TipSpec::Empty)?;
        let rows = sort.sorted(candidates, compare, |_, _| std::cmp::Ordering::Equal);
        self.list(b"domestictext_relationlist", b"hre_vote_entry", rows.iter().map(|candidate| candidate.country.0 as usize), |scope, i| {
            let candidate = rows[i];
            scope.label(c"name", &candidate.name)?;
            scope.label_tip(c"value", &candidate.value, &candidate.value)?;
            let country = candidate.country;
            let binding = select(scope.actor(), &candidate.vote, picker, Some(country))
                .map_or(Click::Decorative { enabled: true }, |intent| Click::Action { enabled: true, intent });
            let node = ButtonNode::new(c"hre_vote_shield", binding, &candidate.vote).shield(Some(country), true).show(Visibility::RowScripted(true));
            scope.paint_button(node, |w, b| w.set(b.0, GuiButton::SET_RIGHT_CLICK, &[b.0, 1]))?;
            Ok(())
        })
    }

    fn reform_entry(&mut self, row: &Row) -> Result<()> {
        let enact = row.choice.command.is_some();
        let revoke = row.imperial.revoke.as_deref().and_then(|choice| choice.command.as_ref().zip(choice.prompt.as_ref()));
        let intent = match revoke {
            Some((command, prompt)) => Some(Intent::RightOnly(EmpireClick::Revoke { actor: self.actor(), command: command.clone(), prompt: prompt.clone() })),
            None => choice_intent(self.actor(), &row.choice),
        };
        self.paint_button(ButtonNode::new(c"reform_button", click(intent), &row.choice).sprite(row.sprite.as_bytes()), |w, b| {
            w.set(b.0, GuiButton::SET_LEFT_CLICK, &[b.0, usize::from(enact)])?;
            w.set(b.0, GuiButton::SET_RIGHT_CLICK, &[b.0, usize::from(revoke.is_some())])
        })?;
        // Native definitions use a button here. Mods can use a checkbox.
        let vote = row.imperial.toggle.as_deref();
        let intent = vote.and_then(|v| choice_intent(self.actor(), &v.choice));
        let toggle = ButtonNode::new(c"reform_checkbox", click(intent), field(&row.tips, Field::ReformToggle)).show(Visibility::Scripted(vote.is_some()));
        self.checkbox(CheckboxNode::from_button(toggle, vote.is_some_and(|v| v.supports)))?;
        self.image(shown(c"reform_selected_frame", row.selected, &row.choice))?;
        if row.branch.is_empty() || row.branch.as_bytes() == b"nodlc" {
            self.label_tip(c"name", &row.name, &row.choice)?;
        }
        Ok(())
    }

    pub(super) fn empire_row(&mut self, row: &Row) -> Result<()> {
        let help = &row.choice;
        match row.group {
            Group::PastIncidents => {
                self.label_tip(c"name", &row.name, help)?;
                self.image(IconNode::new(c"incident_icon", help).show(Visibility::RowScripted(true)))?;
            }
            Group::Incidents => {
                let mut node = choice(c"select_button", self.actor(), help);
                let m = self.memory();
                let fallback;
                if let Some(scene) = GuiManager::current(m)?.map(|g| g.scene(m)).transpose()?.flatten() {
                    let found = game_string::with_string(m, row.sprite.as_bytes(), |key| FIND_SPRITE.call(m, [scene.addr(), key]))?;
                    if found != 0 {
                        node = node.sprite(row.sprite.as_bytes());
                    } else {
                        fallback = GameText::from_bytes(format!("GFX_imperial_diet_incident_{}", row.key)).map_err(|_| "invalid incident sprite")?;
                        node = node.sprite(fallback.as_bytes());
                    }
                }
                self.button(node)?;
                self.checkbox(CheckboxNode::from_button(choice(c"checkbox", self.actor(), help), row.selected))?;
                self.label_tip(c"support", &row.value, help)?;
            }
            Group::Electors => {
                for (name, country, tip, enabled) in [
                    (c"elector_shield", row.country, TipSpec::from(help), row.country != Some(self.actor())),
                    (c"elector_vote_shield", row.target, TipSpec::from(&row.detail), !row.imperial.vote_on_cooldown),
                ] {
                    let node = if enabled {
                        shield(name, country, tip).with_enablement(true, Intent::Local(Local::Noop))
                    } else {
                        ButtonNode::new(name, Click::Decorative { enabled: false }, tip).shield(country, true)
                    };
                    self.button(node)?;
                }
                self.label_tip(c"relation", &row.value, field(&row.tips, Field::Rating))?;
            }
            Group::League | Group::Heretics | Group::Members | Group::FreeCities => {
                self.button(shield(c"member_shield", row.country, &row.name))?;
                self.image(shown(c"elector_outliner", row.imperial.elector, &row.name))?;
                self.image(shown(c"free_city_outliner", row.imperial.free_city, &row.name))?;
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
        assert!(DEFAULT_SORT.compare(&a, &b, compare).is_gt());
        assert!(clicked(DEFAULT_SORT, Column::Opinion).compare(&a, &b, compare).is_lt());
        let by_name = clicked(DEFAULT_SORT, Column::Name);
        assert!(by_name.compare(&a, &b, compare).is_lt());
        assert!(clicked(by_name, Column::Name).compare(&a, &b, compare).is_gt());
    }
}
