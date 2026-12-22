use super::*;
use eu4_harmony_core_world::domain::internal::{Decisions, Military, Religion, Stability};

const FIND_GROUP: usize = 0xe8;
const CLEAR: usize = 0x278;
const ADD: usize = 0x260;
const UNIT_PICKER: usize = 0x660;
const DOCTRINES: usize = 0x668;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xfb2f2b, "48 8b b9 90 02 00 00", "Set the land unit button caption"),
        Point::keep(0xfb2f4d, "ff 92 98 02 00 00", "Preserve the land unit button font"),
        Point::keep(0xfc4bb2, "ff 90 e8 00 00 00", "Find overlapping elements by name").uses(&[FIND_GROUP]),
        Point::keep(0xfc4be0, "ff 92 78 02 00 00", "Clear overlapping elements").uses(&[CLEAR]),
        Point::keep(0xfc4f1a, "41 b0 01 49 8b d4 48 8b ce ff 90 60 02 00 00", "Append an ordinary row to overlapping elements").uses(&[ADD]),
        Point::keep(0xfba625, "48 8b 89 60 06 00 00", "Military unit selection window").uses(&[UNIT_PICKER]),
        Point::keep(0xfaf650, "48 8b 8b 68 06 00 00 48 8b 01", "Military doctrine chooser back button").uses(&[DOCTRINES]),
    ]
}

pub(super) fn close_pickers(m: &Memory, page: usize, host: HostWindowId) {
    let valid = || {
        panels::on_gui_thread()
            && m.ptr(page) == Ok(m.at(classes::DOMESTIC_VIEW))
            && m.ptr(page + panels::ROOT) == Ok(host.addr())
            && m.u8(host.addr() + GuiWindow::DEAD) == Ok(0)
    };
    let widgets = WidgetPass::new(m, &valid);
    for offset in [UNIT_PICKER, DOCTRINES] {
        if !valid() {
            break;
        }
        let Ok(picker) = m.ptr(page + offset) else { continue };
        if picker != 0 && m.u8(picker + GuiWindow::DEAD) == Ok(0) {
            let _ = widgets.window(picker, false);
        }
    }
}
// Database indices grow from zero. Reserve descending identities for empty
// slots so an insertion never reuses an active policy's button as a picker.
fn policy_slots(active: impl Iterator<Item = u64>, maximum: usize) -> Vec<u64> {
    let mut ids = active.collect::<Vec<_>>();
    ids.extend((ids.len()..maximum).map(|slot| u64::MAX - slot as u64));
    ids
}

impl Pass<'_> {
    fn caption(&self, b: Button, value: &GameText) -> Result<()> {
        let font = self.widgets.call(b.0, 0x298, &[b.0])?;
        eu4_harmony_core_native::game_string::with_string(self.widgets.m, value.as_bytes(), |caption| self.widgets.set(b.0, 0x290, &[b.0, caption, font]))
    }
    pub(super) fn sprite(&self, icon: usize, sprite: &[u8]) -> Result<()> {
        eu4_harmony_core_native::game_string::with_string(self.widgets.m, sprite, |name| self.widgets.set(icon, 0x2b0, &[icon, name]))
    }
    // An overlapping box takes the whole 0x50-byte entry, whereas a
    // standard list uses its embedded interface.
    pub(super) fn group(&mut self, window: usize, name: &CStr, ids: Vec<u64>, template: impl Fn(u64) -> &'static [u8]) -> Result<Vec<usize>> {
        let w = &self.widgets;
        let group = w.call(window, FIND_GROUP, &[window, name.as_ptr() as usize])?;
        if group == 0 {
            return Ok(Vec::new());
        }
        let view = self.state.groups.entry(group).or_default();
        if view.ids != ids || view.roots.is_empty() {
            let manager = GuiManager::current(w.m)?.ok_or("missing GUI manager")?;
            w.set(group, CLEAR, &[group])?;
            view.roots.clear();
            for &id in &ids {
                let row = lists::create(w, manager.addr(), template(id))?;
                w.set(group, ADD, &[group, row.entry.addr(), 1])?;
                view.roots.push(row.root.addr());
            }
            view.ids = ids;
        }
        Ok(view.roots.clone())
    }
    fn frame(&self, root: usize, name: &CStr, frame: i32) -> Result<()> {
        if let Some(icon) = self.widgets.icon(root, name)? {
            self.widgets.frame(FrameTarget::Icon(icon), frame)?
        }
        Ok(())
    }
    fn labels(&mut self, root: usize, fields: &[(&CStr, &GameText)]) -> Result<()> {
        for &(name, text) in fields {
            self.label(root, name, text)?
        }
        Ok(())
    }
    pub(super) fn decisions(&mut self, root: usize, d: &Decisions) -> Result<()> {
        let window = self.widgets.subwindow(root, b"decisions_window")?;
        let mut notices = d.notices.iter();
        self.list(window, b"decisions_listbox", b"countrydecisionsview_decision_entry", &d.decisions, |pass, row, item| {
            pass.label(row, c"title", &item.choice.title)?;
            if let Some(banner) = pass.widgets.icon(row, c"decisions_banner")? {
                pass.sprite(banner.0, if item.frame == 2 { b"GFX_nation_major_decisions_banner" } else { b"GFX_nation_decisions_banner" })?;
            }
            for name in [c"info_icon", c"decision_icon"] {
                if let Some(icon) = pass.widgets.icon(row, name)? {
                    pass.tip(icon.0, &item.choice)
                }
            }
            if let Some(notice) = notices.next() {
                pass.command(row, c"decision_checkbox", notice)?;
                if let Some(button) = pass.widgets.button(row, c"decision_checkbox")? {
                    pass.widgets.button_frame(button, if item.values[0].as_bytes() == b"2" { 2 } else { 1 })?;
                }
            }
            pass.command(row, c"select_button", &item.choice)
        })?;
        let policies = self.widgets.subwindow(root, b"policies_window")?;
        let popup = self.window(root, b"new_policy_window", self.state.selection.popup == Some(Local::Policies))?;
        if popup != 0 {
            self.local(popup, c"back", Local::Back)?
        }
        let groups = [c"adminstrative_policies", c"diplomacy_policies", c"military_policies"];
        let lists: [&[u8]; 3] = [b"adm_list", b"dip_list", b"mil_list"];
        for (i, c) in d.policies.iter().enumerate() {
            let cost = [c"adm_cost", c"dip_cost", c"mil_cost"][i];
            self.label(policies, [c"adm_capacity", c"dip_capacity", c"mil_capacity"][i], &c.capacity)?;
            self.label(policies, cost, &c.cost)?;
            let keys = policy_slots(c.active.iter().map(|r| r.id), c.maximum);
            let rows = self.group(policies, groups[i], keys, |id| {
                if id > u64::MAX / 2 {
                    b"countrydecisionsview_possiblepolicy"
                } else {
                    b"countrydecisionsview_activepolicy"
                }
            })?;
            for (j, row) in rows.into_iter().enumerate() {
                if let Some(active) = c.active.get(j) {
                    self.command(row, c"button1", &active.choice)?;
                    self.command(row, c"button2", &active.choice)?;
                } else {
                    if let Some(b) = self.widgets.button(row, c"button")? {
                        self.sprite(b.0, if j < c.free { b"GFX_policy_icon_frame_free" } else { b"GFX_policy_icon_frame_empty" })?;
                    }
                    self.local(row, c"button", Local::Policies)?
                }
            }
            if popup != 0 {
                self.label(popup, [c"adm_count", c"dip_count", c"mil_count"][i], &c.capacity)?;
                self.label(popup, cost, &c.cost)?;
                self.list(popup, lists[i], b"countrydecisionsview_pickpolicy", &c.available, |pass, row, item| {
                    pass.labels(row, &[(c"title", &item.choice.title), (c"effect", &item.choice.detail)])?;
                    pass.command(row, c"select", &item.choice)
                })?;
            }
        }
        Ok(())
    }
    pub(super) fn religion(&mut self, root: usize, r: &Religion) -> Result<()> {
        self.labels(
            root,
            &[
                (c"current_religion_name", &r.faith),
                (c"religiousunity_value", &r.unity),
                (c"missionary_strength_value", &r.strength),
                (c"val_tolerance_own", &r.tolerance[0]),
                (c"val_tolerance_heretic", &r.tolerance[1]),
                (c"val_tolerance_heathen", &r.tolerance[2]),
            ],
        )?;
        self.frame(root, c"current_religion_icon", r.icon)?;
        self.faith_controls(root, r)?;
        self.command(root, c"defender_of_the_faith_button", &r.claim)?;
        if let Some(b) = self.widgets.button(root, c"defender_of_the_faith_shield")? {
            if let Some(tag) = r.defender {
                self.widgets.scripted(b.0, true)?;
                self.widgets.country_shield(self.idler, b, tag, true)?;
            } else {
                self.widgets.scripted(b.0, false)?
            }
            self.tip(b.0, &r.claim);
        }
        let catholic = self.window(root, b"catholic_specific_window", r.influence.is_some())?;
        if let Some(value) = &r.influence {
            self.label(catholic, c"papal_influence_value", value)?
        }
        let muslim = self.window(root, b"muslim_specific_window", r.piety.is_some())?;
        if let Some([high, low]) = &r.piety {
            self.command(muslim, c"high_piety_action", high)?;
            self.command(muslim, c"low_piety_action", low)?;
        }
        self.local(root, c"sort_name", Local::SortName)?;
        self.local(root, c"sort_religion", Local::SortReligion)?;
        self.local(root, c"sort_mission", Local::SortMission)?;
        self.local(root, c"show_subjects", Local::Subjects)?;
        if let Some(b) = self.widgets.button(root, c"show_subjects")? {
            self.widgets.button_frame(b, 1 + i32::from(self.state.selection.subjects))?;
        }
        let mut rows = r.provinces.clone();
        match self.state.selection.sort {
            Some(Local::SortName) => rows.sort_by(|a, b| a.row.choice.title.cmp(&b.row.choice.title)),
            Some(Local::SortReligion) => rows.sort_by(|a, b| a.row.values.first().cmp(&b.row.values.first())),
            Some(Local::SortMission) => rows.sort_by_key(|row| std::cmp::Reverse(row.progress)),
            _ => (),
        }
        if self.state.selection.reversed {
            rows.reverse()
        }
        self.list(root, b"province_listbox", b"countryreligionview_provincelistitem", &rows, |pass, row, conversion| {
            let item = &conversion.row;
            for name in [c"missionary_progress", c"missionary_progress_frame"] {
                if let Some(icon) = pass.widgets.icon(row, name)? {
                    pass.widgets.scripted(icon.0, conversion.progress.is_some())?
                }
            }
            if let Some(progress) = conversion.progress {
                pass.frame(row, c"missionary_progress", progress / 1000)?
            }
            pass.labels(row, &[(c"name", &item.choice.title), (c"religion", &item.values[0]), (c"send_missionary_text", &item.values[1])])?;
            pass.frame(row, c"province_religion", item.frame)?;
            pass.command(row, c"send_missionary", &item.choice)
        })
    }
    pub(super) fn stability(&mut self, root: usize, s: &Stability) -> Result<()> {
        self.labels(
            root,
            &[
                (c"stability_value", &s.stability),
                (c"warex_progress_value", &s.exhaustion),
                (c"govcap_progress_value", &s.capacity),
                (c"overex_progress_value", &s.overextension),
                (c"administrative_efficiency_value", &s.efficiency),
                (c"colonial_range_value", &s.range),
                (c"colonial_growth_value", &s.growth),
                (c"base_unrest_value", &s.unrest),
            ],
        )?;
        if let Some(icon) = self.widgets.icon(root, c"colonial_exp_icon")? {
            self.tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(s.colonists.clone(), s.growth.clone()));
        }
        self.frame(root, c"govcap_progress", s.capacity_frame)?;
        let disasters = self.group(root, c"disasters_box", s.disasters.iter().map(|d| d.id).collect(), |_| b"disaster_item")?;
        for (row, disaster) in disasters.into_iter().zip(&s.disasters) {
            if let Some(icon) = self.widgets.icon(row, c"icon")? {
                self.sprite(icon.0, disaster.values[0].as_bytes())?;
                self.widgets.frame(FrameTarget::Icon(icon), if disaster.frame >= 0 { 1 } else { -disaster.frame })?;
                self.tip(icon.0, &disaster.choice);
            }
            for name in [c"progress", c"progress_frame"] {
                if let Some(icon) = self.widgets.icon(row, name)? {
                    self.widgets.scripted(icon.0, disaster.frame >= 0)?;
                }
            }
            self.frame(row, c"progress", disaster.frame.max(0))?;
        }
        self.frame(root, c"stability_positive_progress", s.stability_frame.max(0))?;
        self.frame(root, c"stability_negative_progress", (-s.stability_frame).max(0))?;
        self.command(root, c"stability_boost", &s.boost)?;
        self.command(root, c"reduce_warex", &s.reduce)?;
        for (name, choice) in [c"native_policy_coexist", c"native_policy_trade", c"native_policy_hostile"].into_iter().zip(&s.native) {
            self.command(root, name, choice)?;
        }
        self.local(root, c"overex_manage", Local::Overextension)?;
        let popup = self.window(root, b"manage_overext_window", self.state.selection.popup == Some(Local::Overextension))?;
        if popup != 0 {
            self.local(popup, c"back", Local::Back)?;
            let mut orders = Vec::new();
            self.list(popup, b"list", b"countrystabilityview_overext_item", &s.provinces, |pass, row, item| {
                pass.labels(row, &[(c"name", &item.choice.title), (c"tax", &item.values[0]), (c"cost", &item.choice.detail)])?;
                pass.command(row, c"build", &item.choice)?;
                if item.frame == 1 {
                    if let Some(button) = pass.widgets.button(row, c"build")? {
                        if let Some(order) = crate::drawing::actions::published(DisplayedObjectId::from_addr(button.0)) {
                            orders.push(order)
                        }
                    }
                }
                Ok(())
            })?;
            if let Some(button) = self.widgets.button(popup, c"core_all")? {
                self.widgets.enabled(button, !orders.is_empty())?;
                if !orders.is_empty() {
                    self.bind(button, Action::CoreAll(orders.into()))?
                }
            }
        }
        self.list(root, b"revolters_listbox", b"countrystabilityview_nonactiverevolterlistitem", &s.rebels, |pass, row, item| {
            pass.labels(row, &[(c"name", &item.name), (c"uprising_progress", &item.progress)])?;
            pass.local(row, c"handlethem", Local::Rebel(item.id))
        })?;
        let selected = s.rebels.iter().find(|r| self.state.selection.popup == Some(Local::Rebel(r.id)));
        let dialog = self.window(root, b"cv_governmentrebels_handlerebels", selected.is_some())?;
        if let Some(rebel) = selected.filter(|_| dialog != 0) {
            self.local(dialog, c"back_button", Local::Back)?;
            self.label(dialog, c"rebels_header", &rebel.name)?;
            self.list(dialog, b"handle_listbox", b"cv_governmentrebels_handlerebels_harshtreatments", &rebel.actions, |pass, row, item| {
                if let Some(b) = pass.widgets.button(row, c"accept")? {
                    pass.caption(b, &item.choice.title)?;
                }
                pass.command(row, c"accept", &item.choice)
            })?;
        }
        Ok(())
    }
    pub(super) fn military(&mut self, root: usize, page: usize, s: &Military) -> Result<()> {
        self.labels(
            root,
            &[
                (c"army_tradition_value", &s.army_tradition),
                (c"navy_tradition_value", &s.navy_tradition),
                (c"discipline_value", &s.discipline),
                (c"land_morale_value", &s.land_morale),
                (c"naval_morale_value", &s.naval_morale),
                (c"land_support_limit_value", &s.army_limit),
                (c"naval_support_limit_value", &s.navy_limit),
                (c"defensiveness_value", &s.defense),
                (c"siegeability_value", &s.siege),
                (c"combat_width_value", &s.width),
                (c"military_tactics_value", &s.tactics),
            ],
        )?;
        for (name, value) in [c"ship1_type_label", c"ship2_type_label", c"ship3_type_label", c"ship4_type_label"].into_iter().zip(&s.units[3..]) {
            self.label(root, name, value)?;
        }
        for (i, (name, value)) in [c"infantry_type_button", c"cavalry_type_button", c"artillery_type_button"].into_iter().zip(&s.units).enumerate() {
            self.local(root, name, Local::Units(i))?;
            if let Some(b) = self.widgets.button(root, name)? {
                self.caption(b, value)?;
                self.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(value.clone(), GameText::empty()));
            }
        }
        for (name, choice) in
            [c"button_recruit_general", c"button_recruit_admiral", c"button_recruit_conquistador", c"button_recruit_explorer"].into_iter().zip(&s.recruit)
        {
            self.command(root, name, choice)?;
        }
        for (name, choice) in [c"button_makerulergeneral", c"button_makeheirgeneral", c"button_makeconsortgeneral"].into_iter().zip(&s.royal) {
            self.command(root, name, choice)?;
        }
        self.state.military_page = Some(page);
        let unit_window = self.widgets.m.ptr(page + UNIT_PICKER)?;
        if unit_window != 0 {
            self.widgets.window(unit_window, matches!(self.state.selection.popup, Some(Local::Units(_))))?;
            if let Some(Local::Units(i)) = self.state.selection.popup {
                self.local(unit_window, c"back_button", Local::Back)?;
                self.local(unit_window, c"show_outdated_checkbox", Local::Outdated)?;
                let outdated = self.state.selection.outdated;
                if let Some(b) = self.widgets.button(unit_window, c"show_outdated_checkbox")? {
                    self.widgets.button_frame(b, 1 + i32::from(outdated))?
                }
                let options = &s.available[i];
                let top = options.first().map(|item| item.frame);
                let rows: Vec<_> = options.iter().filter(|item| outdated || Some(item.frame) == top).cloned().collect();
                self.list(unit_window, b"domesticpanel_unit_select_list", b"domesticpanel_unit_selection_entry", &rows, |pass, row, item| {
                    pass.labels(row, &[(c"name", &item.choice.title), (c"level_required", &item.values[0])])?;
                    pass.command(row, c"unit_selection_button", &item.choice)
                })?;
            }
        }
        self.command(root, c"mothball_all", &s.forts[0])?;
        self.command(root, c"activate_all", &s.forts[1])?;
        self.command(root, c"slacken_button", &s.slacken)?;
        if let Some(b) = self.widgets.button(root, c"slacken_button")? {
            self.widgets.button_frame(b, 1 + i32::from(s.slackening))?
        }
        let prof = self.widgets.subwindow(root, b"army_professionalism")?;
        if let Some(icon) = self.widgets.icon(prof, c"army_professionalism_progress")? {
            self.widgets.frame(FrameTarget::Icon(icon), s.professionalism_frame)?;
            self.tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(s.professionalism.clone(), GameText::empty()));
        }
        let window = self.widgets.subwindow(root, b"leaderlist_window")?;
        for (name, pool) in [c"army_label", c"navy_label"].into_iter().zip(&s.upkeep) {
            if let Some(label) = self.widgets.label(window, name)? {
                self.widgets.text(label, pool.title.as_bytes())?;
                self.tip(label.0, pool);
            }
        }
        self.list(window, b"leaderlist", b"leader_list_entry", &s.leaders, |pass, row, item| {
            pass.label(row, c"leader_name", &item.choice.title)?;
            if let Some(kind) = pass.widgets.button(row, c"leader_types")? {
                pass.widgets.button_frame(kind, item.frame)?
            }
            for (name, value) in [c"leader_fire", c"leader_shock", c"leader_maneuever", c"leader_siege"].into_iter().zip(&item.values) {
                if let Some(icon) = pass.widgets.icon(row, name)? {
                    pass.tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(value.clone(), GameText::empty()));
                }
            }
            pass.command(row, c"leader_dismiss", &item.choice)
        })?;
        let popup = self.widgets.m.ptr(page + DOCTRINES)?;
        if popup != 0 {
            self.local(root, c"naval_doctrine_button", Local::Doctrine)?;
            let show = self.state.selection.popup == Some(Local::Doctrine);
            self.widgets.window(popup, show)?;
            if show {
                self.local(popup, c"back_button", Local::Back)?;
                self.list(
                    popup,
                    b"domesticpanel_naval_doctrine_select_list",
                    b"domesticpanel_naval_doctrine_selection_entry",
                    &s.doctrines,
                    |pass, row, item| pass.command(row, c"naval_doctrine_selection_button", &item.choice),
                )?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::policy_slots;
    #[test]
    fn policy_slots_preserve_active_policies_above_a_reduced_limit() {
        assert_eq!(policy_slots([3, 4].into_iter(), 1), [3, 4]);
        assert!(policy_slots(std::iter::empty(), 0).is_empty());
        let initial = policy_slots([3].into_iter(), 3);
        let added = policy_slots([3, 4].into_iter(), 3);
        assert_eq!(initial.len(), 3);
        assert_ne!(initial[1], added[1]);
        assert_ne!(initial[1], initial[2]);
        assert_eq!(initial[2], added[2]);
    }
}
