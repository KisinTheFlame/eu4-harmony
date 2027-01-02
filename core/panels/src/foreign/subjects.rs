//! Project only owned labels, hover text and orders. Smooth list windows
//! retain their addresses as long as the displayed targets stay in order.
mod companies;
use super::*;
use crate::actions;
#[cfg(test)]
use crate::host::PanelBus as _;
use crate::map_prompts;
use crate::widgets::IconClicks;

pub(super) use companies::company_points;
use companies::Entry;
use eu4_harmony_core_base::{called_by_game, log_once, Result};
use eu4_harmony_core_domain::foreign::InteractionAction;
use eu4_harmony_core_domain::{
    foreign::{Government, Metric, Ongoing, Subject, Subjects},
    Tip,
};
use eu4_harmony_core_native::objects::GuiElement;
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

static CLICKS: IconClicks = IconClicks::new(clicked);

#[called_by_game]
extern "system" fn clicked(_: usize, sender: usize) {
    if !panels::on_gui_thread() || !panels::uses_ordered_inputs() {
        return;
    }
    let id = DisplayedObjectId::from_addr(sender);
    let Some(order) = actions::published(id) else { return };
    let action = actions::Action::from(order);
    let live = DISPLAYS.with_borrow(|pages| {
        pages.get(&Page::Subjects).is_some_and(|page| {
            page.canvas.owner().is_some_and(|(host, root)| host == action.host() && panels::ordered_root().is_some_and(|r| root.same_context(&r)))
                && matches!(page.canvas.intent(id), Some(Binding::Center(_) | Binding::CenterOpt(_) | Binding::Customize(_)))
        })
    });
    if !live || !action.is_local_gui() {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let stamp = panels::panel_bus().capture_press(action.lifetime());
    if let Err(error) = action.apply(&m, panels::gui_idler_addr(), stamp) {
        log_once!("drawing: subject page icon click failed: {error}");
    }
}

fn interaction_keys(s: &Subject) -> Vec<u64> {
    s.ongoing.iter().map(|i| u64::from(i.token)).collect()
}

impl State {
    fn reconcile(&mut self, s: &Subjects) {
        self.overlord_mode = s.has_overlord && (self.overlord_mode || !s.has_subjects_or_companies);
        if self.overlord_mode {
            self.change(&Local::Subject(None));
        } else {
            if self.subject() != s.selected {
                self.change(&Local::Subject(s.selected))
            }
            if (self.menu.is_open(Menu::Focus) && (!s.can_set_mil_focus || s.entries.is_empty()))
                || (self.menu.is_open(Menu::Colonies) && !s.may_release_colony)
            {
                self.menu.close();
            }
            if !s
                .interactions
                .iter()
                .any(|i| Some(i.token) == self.interaction && i.can && matches!(i.action, InteractionAction::Provinces(_) | InteractionAction::Dialog(_)))
            {
                self.interaction = None
            }
        }
    }
}
impl View<'_, '_> {
    fn metric(&mut self, name: &CStr, metric: Option<&Metric>) -> Result<()> {
        let text = metric.filter(|m| !m.label.is_empty()).map(|m| m.label.as_bytes());
        self.field(LabelNode::new(name, text, metric.map(|m| &m.tip)).show(Scripted(metric.is_some()))).map(drop)
    }
    fn subject_icon(&mut self, name: &CStr, show: bool, frame: Option<i32>, tip: Option<&Tip>) -> Result<()> {
        self.image(IconNode::new(name, tip.filter(|_| show)).frame(frame.filter(|_| show)).show(Scripted(show))).map(drop)
    }
    fn subject_icons(&mut self, name: &CStr, s: &Subject, tip: &Tip, indexed: bool) -> Result<()> {
        let idler = self.idler().addr();
        self.paint(IconNode::new(c"flag", indexed.then_some(tip)), |w, flag| w.icon_shield(idler, flag, s.tag).map(drop))?;
        let node = IconNode::new(name, indexed.then_some(tip)).sprite(s.sprite.as_bytes()).show(Scripted(true));
        self.paint(node, |w, icon| {
            if indexed {
                w.set(icon.0, GuiElement::INDEX, &[icon.0, s.tag.index() as i32 as usize])?;
            }
            Ok(())
        })?;
        Ok(())
    }
    fn ongoing_icon(&mut self, i: &Ongoing) -> Result<()> {
        for name in [c"interaction_icon", c"interact_icon"] {
            if self.image(IconNode::new(name, &i.tip).sprite(i.sprite.as_bytes()).show(Scripted(true)))? {
                break;
            }
        }
        Ok(())
    }
    fn subject_row(&mut self, s: &Subject, selected: Option<Tag>) -> Result<()> {
        for key in [c"customize", c"customize_button"] {
            self.button(ButtonNode::local(key, Binding::Customize(s.tag), s.customize.as_ref()).show(Scripted(s.customize.is_some())))?;
        }
        self.subject_icons(c"subject_type_icon", s, &s.tip, true)?;
        self.label_tip(c"name", &s.name, &s.tip)?;
        self.metric(c"relation", Some(&s.opinion))?;
        self.metric(c"liberty_value", Some(&s.desire))?;
        self.metric(c"armysize", Some(&s.army))?;
        self.metric(c"income", (s.income >= 0).then_some(&s.payment))?;
        self.metric(c"tariff_efficiency", s.tariff.as_ref())?;
        self.subject_icon(c"icon_mil_focus", s.show_mil_focus, Some(s.focus.clamp(0, 5) + 1), Some(&s.focus_tip))?;
        self.subject_icon(c"isolationism_icon", s.isolationism_frame.is_some(), s.isolationism_frame, None)?;
        self.subject_icon(c"icon_tribute", s.tribute_frame.is_some(), s.tribute_frame, Some(&s.tribute_tip))?;
        self.subject_icon(c"treasure_fleet_progress", s.treasure_fleet.is_some(), s.treasure_fleet, None)?;
        self.subject_icon(c"treasure_fleet_progressframe", s.treasure_fleet.is_some(), None, None)?;
        self.paint(IconNode::new(c"icon_strong_merchant", s.bonus.as_ref()), |w, icon| {
            if !s.sprite.is_empty() {
                panels::development::icons::sprite(w, icon.0, s.sprite.as_bytes())?;
            }
            w.scripted(icon.0, true)?;
            let scale = w.m.f32(w.m.at(BONUS_SCALE))?;
            w.set_f32(icon.0, ICON_SCALE_SLOT, scale)?;
            w.scripted(icon.0, s.bonus.is_some())?;
            if s.bonus.is_some() {
                w.set(icon.0, BONUS_STATE, &[icon.0, if s.bonus_active { 0 } else { 3 }])?;
            }
            Ok(())
        })?;
        let at = self.widgets().overlapping_box(self.window().addr(), c"interaction_icons")?;
        if at != 0 {
            let keys = interaction_keys(s);
            let specs = keys.into_iter().enumerate().map(|(i, k)| RowSpec::new(i, b"interaction_icon_item").slot(k));
            self.widgets().visible(at, true)?;
            self.group_at(at, specs, |row, i| row.ongoing_icon(&s.ongoing[i]))?;
        }
        let next = (selected != Some(s.tag)).then_some(s.tag);
        self.local(c"interactions_dropdown_button", Local::Subject(next), &s.tip.main)
    }
    fn subject_info(&mut self, s: &Subjects, state: &State, metrics: &mut Metrics) -> Result<()> {
        let mode = state.overlord_mode;
        let incomes = [s.info.colony_income_raw, s.info.vassal_income_raw];
        let write_incomes = metrics.incomes != incomes;
        if write_incomes {
            metrics.incomes = incomes;
        }
        for (name, metric) in [(c"colony_income_value", &s.info.colony), (c"vassal_income_value", &s.info.vassal), (c"total_subjects_income", &s.info.total)] {
            self.field(LabelNode::new(name, write_incomes.then_some(metric.label.as_bytes()), &metric.tip).show(Scripted(true)))?;
        }
        for (slot, name, raw, metric) in [
            (0, c"colony_income_efficiency_value", s.info.colony_efficiency_raw, &s.info.colony_efficiency),
            (1, c"vassal_income_efficiency_value", s.info.vassal_efficiency_raw, &s.info.vassal_efficiency),
        ] {
            let text = (metrics.efficiencies[slot] != raw).then_some(metric.label.as_bytes());
            if self.field(LabelNode::new(name, text, &metric.tip).show(Scripted(true)))? {
                metrics.efficiencies[slot] = raw;
            }
        }
        for name in [c"colony_income_label", c"vassal_income_label", c"total_subjects_income_label"] {
            self.field(LabelNode::new(name, None, TipSpec::Empty).show(Scripted(true)))?;
        }
        for name in [c"tariff_income", c"vassal_income"] {
            self.subject_icon(name, true, None, None)?;
        }
        let release = available(s.may_release_colony.then_some(Local::Colonies(true).into()));
        self.button(ButtonNode::new(c"release_colony", release, &s.info.release).show(Scripted(true)))?;
        let focus = available((!s.entries.is_empty()).then_some(Local::AllFocus(!state.menu.is_open(Menu::Focus)).into()));
        self.button(ButtonNode::new(c"subject_military_focus", focus, &s.info.focus).show(Scripted(s.can_set_mil_focus)))?;
        let toggle = s.has_overlord && (!mode || s.has_subjects_or_companies);
        self.button(
            ButtonNode::local(c"toggle_overlord", Local::ToggleOverlord, if mode { &s.info.show_subjects } else { &s.info.show_overlord })
                .show(Scripted(toggle)),
        )?;
        Ok(())
    }
    fn focus_buttons(&mut self, s: &Subjects, all: bool) -> Result<()> {
        for focus in &s.focus {
            let name = CString::new(focus.button.as_bytes()).map_err(|e| e.to_string())?;
            let show = focus.allowed && (all || s.tribute.is_empty());
            let click = if all && show { available(Some(Binding::SubmitAndClose(focus.all.clone(), Local::AllFocus(false)))) } else { focus.choice.click() };
            self.button(ButtonNode::new(&name, click, focus.choice.tip()).show(Scripted(show)))?;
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
                let choice = s.tribute.get(index);
                self.button(ButtonNode::action(name, choice).show(Scripted(choice.is_some())))?;
            }
        }
        Ok(())
    }
    fn interaction_icon(&mut self, sprite: &GameText, can: bool) -> Result<()> {
        self.paint(IconNode::new(c"interact_icon", TipSpec::Empty).sprite(sprite.as_bytes()).show(Scripted(true)), |w, icon| {
            w.set(icon.0, GuiElement::ENABLE, &[icon.0, usize::from(can)])
        })
        .map(drop)
    }
    fn selected(&mut self, picker: bool, s: &Subjects, subject: &Subject) -> Result<()> {
        let Some(d) = &s.details else { return Ok(()) };
        self.local(c"close_button", Local::Subject(None), TipSpec::Empty)?;
        self.metric(c"subject_name", Some(&d.heading))?;
        self.subject_icons(c"subject_type", subject, &d.heading.tip, false)?;
        self.subject_icon(c"subject_actions_bg", true, None, None)?;
        self.subject_icon(c"subject_actions_blank_bg", false, None, None)?;
        self.subject_icon(c"governing_capacity_icon", false, None, None)?;
        self.metric(c"governing_capacity_value", None)?;
        for (name, icon, value) in [
            (c"development", c"development_icon", &d.development),
            (c"manpower", c"manpower_icon", &d.manpower),
            (c"sailors", c"sailors_icon", &d.sailors),
            (c"treasury", c"treasury_icon", &d.treasury),
        ] {
            self.metric(name, Some(value))?;
            self.subject_icon(icon, true, None, Some(&value.tip))?;
        }
        for (name, label, value) in
            [(c"income", c"income_label", &d.income), (c"expenses", c"expenses_label", &d.expenses), (c"balance", c"balance_label", &d.balance)]
        {
            self.metric(name, Some(value))?;
            self.field(LabelNode::new(label, None, &value.tip))?;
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
            self.metric(name, value)?;
            self.subject_icon(icon, value.is_some(), None, value.map(|v| &v.tip))?;
        }
        self.focus_buttons(s, false)?;
        let specs = s.interactions.iter().map(|i| RowSpec::new(i.token as usize, b"subject_interaction_item").slot(subject.tag.0));
        self.rows(ListSpec::smooth(b"list").visible(true), specs, |row, i| {
            let action = &s.interactions[i];
            row.label(c"name", &action.name)?;
            row.interaction_icon(&action.sprite, action.can)?;
            let intent = if !action.can {
                None
            } else {
                match &action.action {
                    InteractionAction::Customize => Some(Binding::Customize(subject.tag)),
                    InteractionAction::Direct(command) => command.clone().map(Binding::Order),
                    InteractionAction::Provinces(_) if !picker => None,
                    InteractionAction::Provinces(_) | InteractionAction::Dialog(_) => Some(Local::Interaction(Some(action.token)).into()),
                }
            };
            row.button(ButtonNode::new(c"interact_button", available(intent), &action.tip)).map(drop)
        })
    }
    fn popups(&mut self, s: &Subjects, state: &mut State, context: panels::PublicationRoot) -> Result<()> {
        if let Some(mut focus) = self.subwindow(b"subject_military_focus_window", Some(state.menu.is_open(Menu::Focus)))? {
            focus.local(c"close_button", Local::AllFocus(false), TipSpec::Empty)?;
            focus.focus_buttons(s, true)?;
        }
        if let Some(mut colonies) = self.subwindow(b"colony_select_window", Some(state.menu.is_open(Menu::Colonies)))? {
            colonies.local(c"back_button", Local::Colonies(false), TipSpec::Empty)?;
            let entries: Vec<_> = s.entries.iter().filter_map(|e| Some((e, e.release.as_ref()?))).collect();
            let specs = entries.iter().map(|(e, _)| RowSpec::new(e.tag.0 as usize, b"colony_selection_entry"));
            colonies.rows(ListSpec::smooth(b"colony_select_list").visible(true), specs, |row, i| {
                let (e, choice) = entries[i];
                row.label(c"name", &e.name)?;
                let click =
                    available(choice.confirm.as_ref().map(|text| Binding::Colony { tag: e.tag, colony: true, can_play: choice.can_play, text: text.clone() }));
                row.button(shield(c"colony_selection_button", e.tag, click, &choice.tooltip).show(Visibility::Keep))?;
                row.label(c"provinces", &e.provinces)
            })?;
        }
        let panel = self.subwindow(b"selected_subject_window", None)?.map(|v| v.window());
        let picker = self.subwindow(b"subject_interaction_window", None)?.map(|v| v.window());
        let subject = s.entries.iter().find(|e| Some(e.tag) == state.subject());
        let action = s.interactions.iter().find(|i| Some(i.token) == state.interaction && i.can);
        let selected = action.and_then(|i| match &i.action {
            InteractionAction::Provinces(rows) => Some((i, rows, picker?)),
            _ => None,
        });
        if let Some(window) = picker {
            self.widgets().window(window.addr(), selected.is_some())?;
        }
        if let Some(window) = panel {
            self.widgets().window(window.addr(), subject.is_some() && selected.is_none())?;
        }
        if let (Some((action, candidates, window)), Some(subject)) = (selected, subject) {
            let mut picker = self.at_window(window);
            picker.label(c"description", &action.name)?;
            picker.local(c"back_button", Local::Interaction(None), TipSpec::Empty)?;
            let specs =
                candidates.iter().map(|p| RowSpec::new(((action.token as usize) << 32) | p.id as usize, b"subject_interaction_item").slot(subject.tag.0));
            picker.rows(ListSpec::smooth(b"subject_interaction_list").visible(true), specs, |row, i| {
                let p = &candidates[i];
                row.label(c"name", &p.name)?;
                row.interaction_icon(&action.sprite, p.choice.command.is_some())?;
                let click = available(p.choice.command.as_ref().map(|cmd| Binding::SubmitAndClose(Box::new([cmd.clone()]), Local::Interaction(None))));
                row.button(ButtonNode::new(c"interact_button", click, (&action.tip.main, &p.choice.tooltip))).map(drop)
            })?;
        } else if let (Some(subject), Some(panel)) = (subject, panel) {
            self.at_window(panel).selected(picker.is_some(), s, subject)?;
            if let Some(action) = action.filter(|i| matches!(i.action, InteractionAction::Dialog(_))) {
                // The popup owns the published choices after construction.
                state.change(&Local::Interaction(None));
                map_prompts::subject::show(self.memory(), self.idler().addr(), context, &s.actor_name, subject.tag, &subject.name, action)?;
            }
        }
        Ok(())
    }
    pub(super) fn subjects(&mut self, s: &Subjects, state: &mut State, metrics: &mut Metrics, context: panels::PublicationRoot) -> Result<()> {
        self.button_tips(&s.buttons)?;
        state.reconcile(s);
        let mode = state.overlord_mode;
        let overlord = s.overlord.as_ref().filter(|_| mode);
        let title = overlord.map_or(&s.title, |o| &o.title);
        self.label(c"window_title", title)?;
        self.subject_icon(c"subject_overlay_bg", mode, None, None)?;
        self.subject_icon(c"liberty_desire_icon", mode, None, overlord.map(|o| &o.liberty.tip))?;
        self.metric(c"liberty_desire_value", overlord.map(|o| &o.liberty))?;
        for (name, value) in [(c"interactions", overlord.map(|o| &o.interactions)), (c"tribute_desc", overlord.and_then(|o| o.tribute.as_ref()))] {
            self.field(LabelNode::new(name, value.map(GameText::as_bytes), TipSpec::Empty).show(Scripted(value.is_some())))?;
        }
        for (name, sort) in SORTS {
            self.button(ButtonNode::local(name, Local::Sort(sort), TipSpec::Empty).show(Scripted(!mode)))?;
        }
        let viewer = self.actor();
        let ongoing = overlord.map_or(&[][..], |o| &o.ongoing);
        let specs = ongoing.iter().map(|i| RowSpec::new(i.token as usize, b"interaction_item").slot(viewer.0));
        self.rows(ListSpec::smooth(b"interactions_listbox").visible(!ongoing.is_empty()), specs, |row, i| {
            let item = &ongoing[i];
            if !row.field(LabelNode::new(c"interaction_name", Some(item.name.as_bytes()), &item.tip))? {
                row.label_tip(c"name", &item.name, &item.tip)?;
            }
            row.ongoing_icon(item)
        })?;
        let rows = state.sorted_rows(s);
        let specs = rows.iter().enumerate().map(|(i, row)| row.spec(i));
        // Hidden subjects still receive their current values in overlord mode.
        self.list_visible(ListSpec::smooth(b"subjects_listbox"), !mode)?;
        self.rows(ListSpec::smooth(b"subjects_listbox"), specs, |row, i| match rows[i] {
            Entry::Company(company) => row.company_row(company),
            Entry::Subject(subject) => row.subject_row(subject, state.subject()),
        })?;
        let root = self.window();
        let info = self.subwindow(b"country_subjects_info", Some(true))?.map_or(root, |v| v.window());
        self.at_window(info).subject_info(s, state, metrics)?;
        self.popups(s, state, context)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interaction_icons_only_list_ongoing_subject_interactions() {
        let mut subject = Subject {
            ongoing: [7, u32::MAX].map(|token| Ongoing { token, name: GameText::default(), sprite: GameText::default(), tip: Tip::default() }).into(),
            ..Default::default()
        };
        let tokens = [7, u64::from(u32::MAX)];
        assert_eq!(interaction_keys(&subject), tokens);
        subject.customize = Some(GameText::default());
        assert_eq!(interaction_keys(&subject), tokens);
        assert_eq!(subject.ongoing.len(), 2);
        subject.ongoing = Box::default();
        assert!(interaction_keys(&subject).is_empty());
    }

    #[test]
    fn french_subjects_start_in_descending_name_order() {
        let mut state = State::for_page(Page::Subjects);
        let expected = ["Orleans", "Foix", "Bourbonnais", "Auvergne", "Armagnac"];
        let mut rows = expected.map(|name| Subject { name: GameText::from_bytes(name).unwrap(), ..Default::default() });
        rows.reverse();
        rows.sort_by(|a, b| state.compare(Entry::Subject(a), Entry::Subject(b)));
        assert!(rows.iter().zip(expected).all(|(row, name)| row.name.as_bytes() == name.as_bytes()));
        state.change(&Local::Sort(Sort::Name));
        rows.sort_by(|a, b| state.compare(Entry::Subject(a), Entry::Subject(b)));
        assert_eq!(rows[0].name.as_bytes(), b"Armagnac");
    }

    #[test]
    fn only_a_viewer_with_both_roles_can_choose_the_mode() {
        let mut state = State::for_page(Page::Subjects);
        let mut data = Subjects { has_overlord: true, ..Subjects::default() };
        state.change(&Local::Colonies(true));
        state.reconcile(&data);
        assert!(state.overlord_mode && !state.menu.is_open(Menu::Colonies));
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
