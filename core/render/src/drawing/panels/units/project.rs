use super::*;
use eu4_harmony_core_native::{
    game_string,
    objects::{
        gui::{classes, functions},
        GuiEditBox, GuiListBox, GuiManager,
    },
};
use eu4_harmony_core_world::domain::{
    units::{BattleView, ShipDeployment, Side},
    CheckedCall, Tip,
};
use panels::dialogs::rename::{self, Target};
use panels::widgets::{FrameTarget, Icon};
use std::ffi::CStr;

static POSITION_COUNTER: CheckedCall<2> = CheckedCall::direct(0x1051076, "e8 95 4c 53 00", "Position the combat counter");
pub(super) fn points() -> Vec<Point> {
    vec![
        POSITION_COUNTER.point(),
        Point::keep(0x1050c89, "48 81 c1 c8 00 00 00 48 8b 01 48 8d 54 24 20 ff 50 08", "Combat layout anchors").uses(&[0xc8, 8]),
        Point::keep(0x1050f8f, "48 8b 9f e0 00 00 00", "Combat anchor position").uses(&[0xe0]),
        Point::keep(0x1050fc5, "4c 8b 80 88 00 00 00", "Create combat icon").uses(&[0x88]),
        Point::keep(0x105107f, "48 8b b0 48 01 00 00", "Register combat counter").uses(&[0x148]),
        Point::keep(0x146543f, "48 8b 88 c8 00 00 00 48 8b 99 80 00 00 00", "Unit name editor and text setter").uses(&[GuiEditBox::EDITOR, 0x80]),
        Point::keep(0x1052a99, "48 8b 98 e8 01 00 00", "Battle counter lookup").uses(&[0x1e8]),
        Point::keep(0x1052b86, "49 8d 4c 24 30 ff d3", "Battle side GUI").uses(&[GuiWindow::GUI]),
    ]
}
pub(super) struct Paint<'a> {
    w: &'a WidgetPass<'a>,
    idler: usize,
    actor: Tag,
    selection: &'a Selection,
    pub wanted: BTreeMap<DisplayedObjectId, Intent>,
    pub tips: BTreeMap<DisplayedObjectId, HoverContent>,
}
#[derive(Default, Debug, PartialEq, Eq)]
struct Totals {
    counts: [usize; 7],
    strength: [i64; 7],
    morale: i64,
}
impl Totals {
    fn of(rows: &[Subunit]) -> Self {
        let mut result = Self::default();
        for r in rows {
            result.counts[r.kind] += 1;
            result.strength[r.kind] += i64::from(r.strength);
            result.morale += i64::from(r.morale);
        }
        if !rows.is_empty() {
            result.morale /= rows.len() as i64;
        }
        result
    }
}
impl<'a> Paint<'a> {
    pub fn new(w: &'a WidgetPass<'a>, idler: usize, actor: Tag, selection: &'a Selection) -> Self {
        Self { w, idler, actor, selection, wanted: BTreeMap::new(), tips: BTreeMap::new() }
    }
    fn tip(&mut self, object: usize, text: &GameText) {
        self.tip_pair(object, text, &GameText::empty());
    }
    fn tip_pair(&mut self, object: usize, main: &GameText, delayed: &GameText) {
        if object != 0 && (!main.is_empty() || !delayed.is_empty()) {
            self.tips.insert(DisplayedObjectId::from_addr(object), HoverContent::new(main.clone(), delayed.clone()));
        }
    }
    fn label(&self, root: usize, name: &CStr, value: impl AsRef<[u8]>) -> Result<()> {
        if let Some(label) = self.w.row_label(root, name)? {
            self.w.text(label, value.as_ref())?
        }
        Ok(())
    }
    fn name(&mut self, root: usize, key: &CStr, target: Target, value: &GameText) -> Result<()> {
        let m = self.w.m;
        self.w.check()?;
        let edit = functions::FIND_EDIT_BOX.call(m, [root, key.as_ptr() as usize])?;
        let Some(box_view) = GuiEditBox::from_addr(edit) else {
            return self.label(root, key, value.as_bytes());
        };
        if m.ptr(edit)? == m.at(classes::EDIT_BOX) && rename::bind(self.w, box_view, target, value)? {
            let editor = edit + GuiEditBox::EDITOR;
            game_string::with_string(m, value.as_bytes(), |s| self.w.set(editor, 0x80, &[editor, s]))?;
            rename::REFRESH.target().call(m, [edit])?;
            self.tip(edit, value);
        }
        self.w.check()
    }
    fn icon(&mut self, root: usize, name: &CStr, show: bool, help: &GameText) -> Result<()> {
        self.icon_pair(root, name, show, help, &GameText::empty())
    }
    fn icon_pair(&mut self, root: usize, name: &CStr, show: bool, help: &GameText, delayed: &GameText) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            self.w.visible(icon.0, show)?;
            if show {
                self.tip_pair(icon.0, help, delayed)
            }
        }
        Ok(())
    }
    fn bar(&self, root: usize, key: &CStr, value: Option<i32>) -> Result<()> {
        if let Some(icon) = self.w.icon(root, key)? {
            self.w.visible(icon.0, value.is_some())?;
            if let Some(percent) = value {
                self.w.frame(FrameTarget::Icon(icon), percent.clamp(0, 100))?;
            }
        }
        Ok(())
    }
    fn local(&mut self, root: usize, name: &CStr, action: Local) -> Result<()> {
        self.local_tip(root, name, Some(action), &Tip::default())
    }
    fn local_tip(&mut self, root: usize, name: &CStr, action: Option<Local>, tip: &Tip) -> Result<()> {
        if let Some(button) = self.w.button(root, name)? {
            self.tip_pair(button.0, &tip.main, &tip.delayed);
            self.w.enabled(button, action.is_some())?;
            if let Some(action) = action {
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(action));
            }
        }
        Ok(())
    }
    fn action(&mut self, root: usize, name: &CStr, choices: &[Choice], action: Action) -> Result<()> {
        let Some(button) = self.w.button(root, name)? else { return Ok(()) };
        let Some(choice) = choices.iter().find(|c| c.action == action) else { return self.w.enabled(button, false) };
        self.tip_pair(button.0, &choice.help, &choice.delayed);
        self.w.enabled(button, choice.enabled)?;
        if let Some(cmd) = &choice.command {
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Order(self.actor, cmd.clone()));
        }
        Ok(())
    }
    fn list(&self, host: &mut Host, root: usize, name: &[u8], template: &[u8], ids: impl Iterator<Item = u64>) -> Result<Vec<usize>> {
        let list = self.w.listbox(root, name)?;
        if list == 0 || self.w.m.ptr(list)? != self.w.m.at(classes::LIST_BOX) {
            return Ok(vec![]);
        }
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(vec![]) };
        if host.lists.len() >= 16 && !host.lists.contains_key(&list) {
            return Err("unit list capacity".into());
        }
        let control = host.lists.entry(list).or_insert_with(|| ManagedList::new(GuiListBox::from_addr(list).unwrap()));
        Ok(control.update(self.w, manager, template, &ids.collect::<Vec<_>>())?.iter().map(|r| r.root.addr()).collect())
    }
    pub fn draw(&mut self, root: usize, windows: Windows, host: &mut Host, page: &Snapshot) -> Result<()> {
        if root == windows.bar {
            self.local_tip(root, c"deselect_all", Some(Local::Clear), &page.deselect_all)?;
            self.action(root, c"mergebutton", &page.actions, Action::Merge)?;
            let can_reorganize = page.actions.iter().any(|a| matches!(a.action, Action::Transfer(_)));
            self.local_tip(root, c"reorganizebutton", can_reorganize.then_some(Local::Reorganize), &page.reorganize)?;
            self.label(root, c"desc", page.cards.len().to_string())?;
            let rows = self.list(host, root, b"unitlist", b"unitpanel", page.cards.iter().map(|c| c.id.id))?;
            for (window, card) in rows.into_iter().zip(&page.cards) {
                self.w.window(self.w.subwindow(window, b"embarked_unit")?, false)?;
                let actual = self.w.subwindow(window, b"actual")?;
                if actual != 0 {
                    self.card(actual, card, page)?
                }
            }
        } else if root == windows.single {
            self.w.window(self.w.subwindow(root, b"mission_settings_win")?, false)?;
            if let [card] = &*page.cards {
                self.single(root, host, card)?;
                let naval = card.id.kind == MapUnitKind::Navy;
                for (i, keys) in [
                    [c"lu_build_unit_1_button", c"add_infantry"],
                    [c"lu_build_unit_2_button", c"add_cavalry"],
                    [c"lu_build_unit_3_button", c"add_artillery"],
                    [c"nu_build_unit_1_button", c"add_heavy_ship"],
                    [c"nu_build_unit_2_button", c"add_light_ship"],
                    [c"nu_build_unit_3_button", c"add_galley"],
                    [c"nu_build_unit_4_button", c"add_transport"],
                ]
                .into_iter()
                .enumerate()
                {
                    for key in keys {
                        if let Some(b) = self.w.button(root, key)? {
                            let show = naval == (i >= 3);
                            self.w.visible(b.0, show)?;
                            if show {
                                self.action(root, key, &page.actions, Action::Reinforce(i))?;
                            }
                        }
                    }
                }
                for (name, menu) in
                    [(c"enable_rebel_button", Mission::Suppress), (c"enable_carpet_siege", Mission::Siege), (c"select_mission_button", Mission::Fleet)]
                {
                    if let Some(b) = self.w.button(root, name)? {
                        let show = naval == (menu == Mission::Fleet);
                        self.w.visible(b.0, show)?;
                        if show {
                            self.local(root, name, Local::Menu(Some(menu)))?;
                        }
                    }
                }
                self.attachments(root, host, card, &page.actions)?;
            }
        } else if root == windows.leaders {
            self.leaders(root, host, page)?;
        } else if root == windows.reorg {
            self.reorganize(root, host, page)?;
        } else if let Some(b) = &page.battle {
            self.combat(root, host, b)?;
        }
        Ok(())
    }

    fn card(&mut self, root: usize, c: &Card, page: &Snapshot) -> Result<()> {
        let naval = c.id.kind == MapUnitKind::Navy;
        let t = Totals::of(&c.rows);
        self.name(root, c"unitname", Target::Unit(c.id), &c.name)?;
        let drilling = c.choices.iter().any(|a| a.action == Action::Drill && a.active);
        self.bar(root, c"unit_morale", (!drilling).then_some(c.morale))?;
        self.bar(root, c"unit_morale_yellow", drilling.then_some(c.morale))?;
        self.bar(root, c"unit_drill", c.drill)?;
        self.icon(root, c"unit_drill_frame", c.drill.is_some(), &c.name)?;
        self.local_tip(root, c"leader_button", Some(Local::OpenLeaders(c.id)), &c.leader_tip)?;
        self.icon_pair(root, c"no_leader_glow_button", c.leader.is_none(), &c.leader_tip.main, &c.leader_tip.delayed)?;
        let company = c.company_manpower.is_some();
        if let Some(label) = self.w.label(root, c"mercenary_manpower")? {
            self.w.visible(label.0, company)?;
            if let Some(manpower) = c.company_manpower {
                self.w.text(label, manpower.to_string().as_bytes())?;
            }
        }
        self.icon(root, c"mercenary_manpower_icon", company, &GameText::empty())?;
        self.icon(root, c"conform_to_template_glow", false, &GameText::empty())?;
        self.icon(root, c"unit_low_morale_icon", c.morale < 50, &GameText::empty())?;
        let embarked = c.choices.iter().find(|a| a.action == Action::Embark && a.active);
        if let Some(icon) = self.w.icon(root, c"connected_overlay")? {
            self.w.visible(icon.0, embarked.is_some())?;
            if let Some(choice) = embarked {
                self.tip_pair(icon.0, &choice.help, &choice.delayed);
            }
        }
        self.label(root, c"unitlocation", c.location.as_bytes())?;
        self.label(root, c"unitattrition", format!("{:.1}%", c.attrition as f64 / 1000.0))?;
        self.icon(root, c"unit_attrition_icon", c.attrition > 0, &c.location)?;
        for (key, icon, value) in [
            (c"loot_capability", c"loot_capability_icon", c.loot.map(|x| format!("{:.1}", x as f64 / 1000.0))),
            (c"blockade_capacity", c"blockade_icon", c.blockade.map(|x| x.to_string())),
        ] {
            self.icon(root, icon, value.is_some(), &c.location)?;
            if let Some(label) = self.w.label(root, key)? {
                self.w.visible(label.0, value.is_some())?;
                if let Some(v) = value {
                    self.w.text(label, v.as_bytes())?;
                }
            }
        }
        self.label(root, c"unitleader", c.leader.as_ref().map_or(&[][..], |l| l.name.as_bytes()))?;
        self.icon(root, c"unit_destination", !c.destination.is_empty(), &c.destination)?;
        self.icon(root, c"unit_exile_icon", c.exiled, &c.location)?;
        self.icon(root, c"unit_shattered_retreat_icon", c.retreating, &c.destination)?;
        self.icon(root, c"movement_locked", c.locked, &c.destination)?;
        for (name, show, value) in [(c"unitstrength_ship", naval, c.rows.len() as i64), (c"unitstrength_land", !naval, t.strength.iter().sum())] {
            if let Some(label) = self.w.label(root, name)? {
                self.w.visible(label.0, show)?;
                if show {
                    self.w.text(label, value.to_string().as_bytes())?
                }
            }
        }
        for (name, show) in [(b"land_units".as_slice(), !naval), (b"naval_units", naval)] {
            let group = self.w.subwindow(root, name)?;
            self.w.window(group, show)?;
            if show && group != 0 {
                for (i, key) in [c"unit1_count", c"unit2_count", c"unit3_count", c"unit4_count"].into_iter().take(if naval { 4 } else { 3 }).enumerate() {
                    let kind = i + if naval { 3 } else { 0 };
                    self.label(group, key, t.counts[kind].to_string())?;
                    let button = [c"unit1_type", c"unit2_type", c"unit3_type", c"unit4_type"][i];
                    self.action(group, button, &c.choices, Action::DetachKind(kind))?;
                }
            }
        }
        let select = if self.selection.cards.len() > 1 { &page.select_unit } else { &page.center_unit };
        self.local_tip(root, c"select_army_button", Some(Local::Units(UnitSelection::Select(c.id))), select)?;
        self.local_tip(
            root,
            c"remove_unit_from_selection_button",
            Some(if self.selection.cards.len() == 1 { Local::Clear } else { Local::Units(UnitSelection::Remove(c.id)) }),
            &page.close_unit,
        )?;
        for (name, action) in [
            (c"newunitbutton02", Action::Split),
            (c"conform_to_template_button", Action::ConformToTemplate),
            (c"detach_siege_button", Action::DetachSiege),
            (c"detach_blockade_button", Action::DetachBlockade),
            (c"detach_damaged_button", Action::DetachDamaged),
            (c"attach_to_transport_button", Action::Embark),
        ] {
            if let Some(button) = self.w.button(root, name)? {
                let hidden = company && matches!(action, Action::Split | Action::DetachSiege | Action::ConformToTemplate);
                let show = !hidden && c.choices.iter().any(|a| a.action == action);
                self.w.visible(button.0, show)?;
                if !show {
                    continue;
                }
            }
            self.action(root, name, &c.choices, action)?;
        }
        self.action(root, c"disbandbutton", &c.choices, Action::Disband)?;
        if let Some(button) = self.w.button(root, c"disbandbutton")? {
            if self.selection.confirmed == Some(c.id.id) {
                self.tip(button.0, &c.disband_prompt);
            } else if c.choices.iter().any(|v| v.action == Action::Disband && v.enabled) {
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Confirm(c.id.id)));
            }
        }
        Ok(())
    }

    fn single(&mut self, root: usize, host: &mut Host, c: &Card) -> Result<()> {
        let naval = c.id.kind == MapUnitKind::Navy;
        let t = Totals::of(&c.rows);
        for (index, key) in
            [c"lu_unit_type_1", c"lu_unit_type_2", c"lu_unit_type_3", c"nu_unit_type_1", c"nu_unit_type_2", c"nu_unit_type_3", c"nu_unit_type_4"]
                .into_iter()
                .enumerate()
        {
            if let Some(icon) = self.w.icon(root, key)? {
                self.w.visible(icon.0, (index >= 3) == naval)?;
                self.w.frame(FrameTarget::Icon(icon), index as i32 + 1)?;
            }
        }
        for key in [c"nu_top_slots_bg", c"ship_load_capacity_bg", c"sailor_maintenance"] {
            self.icon(root, key, naval, &c.name)?;
        }
        if let Some(label) = self.w.label(root, c"load_capacity")? {
            self.w.visible(label.0, naval)?;
            if let Some(room) = c.transport_room {
                self.w.text(label, room.to_string().as_bytes())?;
            }
        }
        for (i, key) in [
            c"lu_unit_type_1_count",
            c"lu_unit_type_2_count",
            c"lu_unit_type_3_count",
            c"nu_unit_type_1_count",
            c"nu_unit_type_2_count",
            c"nu_unit_type_3_count",
            c"nu_unit_type_4_count",
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(label) = self.w.label(root, key)? {
                self.w.visible(label.0, (i >= 3) == naval)?;
                self.w.text(label, t.counts[i].to_string().as_bytes())?;
            }
        }
        for (i, key) in [c"lu_unit_type_1_value", c"lu_unit_type_2_value", c"lu_unit_type_3_value"].into_iter().enumerate() {
            if let Some(label) = self.w.label(root, key)? {
                self.w.visible(label.0, !naval)?;
                if !naval {
                    self.w.text(label, t.strength[i].to_string().as_bytes())?;
                }
            }
        }
        for (name, action) in [
            (c"consolidate_button", Action::Consolidate { keep: crate::input::modifiers_held().shift }),
            (c"burncolony_button", Action::Burn),
            (c"seizecolony_button", Action::Seize),
            (c"scorch_button", Action::Scorch),
            (c"attacknatives_button", Action::Attack),
            (c"army_drill_button", Action::Drill),
            (c"detach_marines_button", Action::DetachSpecial),
            (c"enable_force_march_button", Action::March),
            (c"enable_autotransport_button", Action::AutoTransport),
            (c"mothball_button", Action::Mothball),
            (c"enable_patrol_button", Action::Patrol),
            (c"evade_button", Action::Evade),
            (c"upgrade_fleet_button", Action::Upgrade),
        ] {
            if let Some(button) = self.w.button(root, name)? {
                self.w.visible(button.0, c.choices.iter().any(|a| a.action == action))?;
            }
            self.action(root, name, &c.choices, action)?;
        }
        if self.selection.upgrading != Some(c.id.id) && c.choices.iter().any(|v| v.action == Action::Upgrade && v.enabled) {
            self.local(root, c"upgrade_fleet_button", Local::Upgrade(c.id.id))?;
        }
        for (key, action) in [
            (c"army_drill_button_glow", Action::Drill),
            (c"enable_force_march_button_glow", Action::March),
            (c"enable_autotransport_button_glow", Action::AutoTransport),
            (c"mothball_button_glow", Action::Mothball),
        ] {
            self.icon(root, key, c.choices.iter().any(|v| v.action == action && v.active), &c.name)?;
        }
        self.icon(root, c"enable_rebel_button_glow", c.mission == Some(Mission::Suppress), &c.name)?;
        self.icon(root, c"enable_carpet_siege_glow", c.mission == Some(Mission::Siege), &c.name)?;
        let rows = self.list(host, root, b"subunitlist", b"subunit_entry", c.rows.iter().map(|r| r.id))?;
        for (window, row) in rows.into_iter().zip(&c.rows) {
            self.name(window, c"subunit_name", Target::Subunit(c.id, row.id), &row.name)?;
            self.bar(window, c"subunit_drill", row.drill)?;
            self.icon(window, c"subunit_drill_frame", row.drill.is_some(), &row.name)?;
            self.icon(window, c"flagship_icon", row.flagship, &row.name)?;
            self.icon_pair(window, c"band_regiment", !row.flagship && !row.mercenary, &row.help, &row.delayed)?;
            self.icon_pair(window, c"band_regiment_flagship", row.flagship, &row.help, &row.delayed)?;
            self.icon_pair(window, c"band_regiment_mercenary", row.mercenary, &row.help, &row.delayed)?;
            let amount = if naval { format!("{}%", row.strength / 10) } else { row.strength.to_string() };
            for (key, value) in [(c"subunit_type", row.model.as_bytes()), (c"subunit_amount", amount.as_bytes())] {
                if let Some(label) = self.w.row_label(window, key)? {
                    self.w.text(label, value)?;
                    self.tip_pair(label.0, &row.help, &row.delayed);
                }
            }
            if let Some(icon) = self.w.icon(window, c"icon_type")? {
                self.w.frame(FrameTarget::Icon(icon), row.kind as i32 + 1)?;
                self.tip_pair(icon.0, &row.help, &row.delayed);
            }
        }
        Ok(())
    }
    fn attachments(&mut self, root: usize, host: &mut Host, card: &Card, choices: &[Choice]) -> Result<()> {
        let attached = choices.iter().any(|a| a.action == Action::Detach);
        let window = self.w.subwindow(root, b"attach_unit_window")?;
        let offered = choices.iter().any(|a| a.action == Action::ChooseAttachment && a.enabled);
        for (name, show, action) in [(c"attach_unit_button", !attached, Action::ChooseAttachment), (c"detach_unit_button", attached, Action::Detach)] {
            if let Some(button) = self.w.button(root, name)? {
                self.w.visible(button.0, show)?;
                if show {
                    self.action(root, name, choices, action)?;
                    if action == Action::ChooseAttachment {
                        if offered && window != 0 {
                            self.local(root, name, Local::Attachment(card.id))?;
                        } else {
                            self.w.enabled(button, false)?;
                        }
                    }
                }
            }
        }
        let open = self.selection.attaching && offered;
        self.w.window(window, open)?;
        if !open || window == 0 {
            return Ok(());
        }
        let targets: Vec<_> = choices
            .iter()
            .filter_map(|a| match a.action {
                Action::Attach { target, country } => Some((target, country, a)),
                _ => None,
            })
            .collect();
        let rows = self.list(host, window, b"list", b"attachable_army_entry", targets.iter().map(|row| row.0))?;
        for (row, (_, country, choice)) in rows.into_iter().zip(targets) {
            self.label(row, c"name", choice.help.as_bytes())?;
            if let Some(shield) = self.w.button(row, c"country")? {
                self.w.country_shield(self.idler, shield, country, false)?;
            }
            self.action(row, c"background", std::slice::from_ref(choice), choice.action)?;
        }
        Ok(())
    }
    fn reorganize(&mut self, root: usize, host: &mut Host, page: &Snapshot) -> Result<()> {
        self.local(root, c"closebutton", Local::Reorganize)?;
        let [left, right] = &*page.cards else { return Ok(()) };
        self.w.window(self.w.subwindow(root, b"naval_window")?, left.id.kind == MapUnitKind::Navy)?;
        self.w.window(self.w.subwindow(root, b"army_window")?, left.id.kind == MapUnitKind::Army)?;
        let choices: BTreeMap<_, _> = page
            .actions
            .iter()
            .filter_map(|c| match c.action {
                Action::Transfer(row) => Some((row, c)),
                _ => None,
            })
            .collect();
        for (card, list, template, name, select) in [
            (left, b"left_list".as_slice(), b"reorg_entry".as_slice(), c"unitname_1", c"select_button_left"),
            (right, b"right_list", b"reorg_entry_right", c"unitname_2", c"select_button_right"),
        ] {
            self.name(root, name, Target::Reorganize(card.id), &card.name)?;
            self.local(root, select, Local::Units(UnitSelection::Select(card.id)))?;
            let windows = self.list(host, root, list, template, card.rows.iter().map(|r| r.id))?;
            for (window, row) in windows.into_iter().zip(&card.rows) {
                self.label(window, c"subunit_name", row.name.as_bytes())?;
                self.label(window, c"subunit_type", row.model.as_bytes())?;
                self.label(window, c"subunit_strength", row.strength.to_string())?;
                let choice = choices.get(&row.id).map_or(&[][..], |c| std::slice::from_ref(*c));
                self.action(window, c"transferbutton", choice, Action::Transfer(row.id))?;
            }
        }
        Ok(())
    }
    fn leaders(&mut self, root: usize, host: &mut Host, page: &Snapshot) -> Result<()> {
        self.local(root, c"back_button", Local::CloseLeaders)?;
        self.action(root, c"noleader_button", &page.actions, Action::Assign(0))?;
        for (key, skill) in [
            (c"sort_button_fire", Skill::Fire),
            (c"sort_button_shock", Skill::Shock),
            (c"sort_button_maneuver", Skill::Maneuver),
            (c"sort_button_siege", Skill::Siege),
        ] {
            self.local(root, key, Local::Sort(skill))?;
        }
        for (i, key) in [c"recruit_general", c"recruit_admiral", c"recruit_conquistador", c"recruit_explorer"].into_iter().enumerate() {
            self.action(root, key, &page.actions, Action::Recruit(i))?;
        }
        let leaders = self.selection.sorted(&page.leaders);
        let rows = self.list(host, root, b"leaderlist", b"leader_entry", leaders.iter().map(|l| l.id))?;
        for (window, l) in rows.into_iter().zip(leaders) {
            self.label(window, c"leader_name", l.name.as_bytes())?;
            for (key, pips) in [(c"leader_fire", l.fire), (c"leader_shock", l.shock), (c"leader_maneuever", l.maneuver), (c"leader_siege", l.siege)] {
                if let Some(icon) = self.w.icon(window, key)? {
                    self.w.frame(FrameTarget::Icon(icon), pips + 1)?
                }
            }
            self.action(window, c"leader_entry_button", &page.actions, Action::Assign(l.id))?;
        }
        Ok(())
    }

    fn combat(&mut self, root: usize, host: &mut Host, b: &BattleView) -> Result<()> {
        self.icon(root, c"combat_may_retreat", !b.may_retreat, &b.retreat_help)?;
        for key in [c"retreat_button", c"retreat"] {
            if let Some(button) = self.w.button(root, key)? {
                if b.may_retreat {
                    self.local(root, key, Local::Menu(Some(Mission::Retreat)))?;
                } else {
                    self.w.enabled(button, false)?;
                    self.tip(button.0, &b.retreat_help);
                }
            }
        }
        self.label(root, c"label_battlename", b.location.as_bytes())?;
        self.label(root, c"phase_name", b.phase_name.as_bytes())?;
        self.icon(root, c"combat_width", !b.naval, &b.width_help)?;
        self.icon(root, c"combat_bg", !b.naval, &b.location)?;
        self.icon(root, c"combat_naval_bg", b.naval, &b.location)?;
        self.icon(root, c"phase_naval", b.naval, &b.location)?;
        for (key, side) in [(c"flagship_1", &b.attacker), (c"flagship_2", &b.defender)] {
            let flagship = side.troops.iter().find(|s| s.flagship);
            self.icon(root, key, flagship.is_some(), flagship.map_or(&b.location, |s| &s.name))?;
        }
        let naval = self.w.subwindow(root, b"naval")?;
        self.w.window(naval, b.naval)?;
        for (name, list, s) in [(b"attacker".as_slice(), b"left_side".as_slice(), &b.attacker), (b"defender", b"right_side", &b.defender)] {
            let window = self.w.subwindow(root, name)?;
            if window == 0 {
                continue;
            }
            if let (Some(button), Some(tag)) = (self.w.button(window, c"shield")?, s.country) {
                self.w.country_shield(self.idler, button, tag, false)?;
            }
            self.label(window, c"leader_name", s.leader.as_ref().map_or(&[][..], |l| l.name.as_bytes()))?;
            let t = Totals::of(&s.troops);
            self.label(window, c"morale_label", b.morale_label.as_bytes())?;
            self.bar(window, c"morale", Some(s.morale_percent))?;
            if !b.naval {
                self.label(window, c"maxmorale_value", format!("{:.2}", s.max_morale as f64 / 1000.0))?;
                self.label(window, c"militarytactics_value", format!("{:.1}", s.tactics as f64 / 1000.0))?;
                if let Some(label) = self.w.label(window, c"dicipline_value")? {
                    self.w.text(label, format!("{:.0}%", s.discipline as f64 / 10.0).as_bytes())?;
                    self.tip(label.0, &s.discipline_help);
                }
            }
            self.label(window, c"modifier_value", s.roll.to_string())?;
            if let Some(label) = self.w.label(window, c"engagement_width_value")? {
                self.w.visible(label.0, b.naval)?;
                if b.naval {
                    self.w.text(label, s.engagement_width.to_string().as_bytes())?;
                }
            }
            if b.naval {
                for (i, key) in
                    [c"unit_type_1_value_naval", c"unit_type_2_value_naval", c"unit_type_3_value_naval", c"unit_type_4_value_naval"].into_iter().enumerate()
                {
                    self.label(window, key, ship_counts(s.ships[i]))?;
                }
                if naval == 0 {
                    continue;
                }
                let mut order: Vec<_> = s.formation.back.iter().flatten().copied().collect();
                let engaged: std::collections::BTreeSet<_> = order.iter().copied().collect();
                order.extend((0..s.troops.len()).filter(|i| !engaged.contains(i)));
                let ships = self.list(host, naval, list, b"ship_unit", order.iter().map(|&i| s.troops[i].id))?;

                for (ship, r) in ships.into_iter().zip(order.iter().map(|&i| &s.troops[i])) {
                    let state = ship_state(r, r.target.is_some());
                    for key in [c"disengagement_bg", c"demoralized_bg", c"engagement_bg", c"reserve_bg"] {
                        self.icon_pair(ship, key, key == state, &r.help, &r.delayed)?;
                    }
                    self.bar(ship, c"morale", Some((r.morale as i64 * 100 / s.max_morale.max(1) as i64) as i32))?;
                    self.bar(ship, c"strength", Some(r.strength / 10))?;
                    self.icon(ship, c"flagship_icon", r.flagship, &r.name)?;
                    self.label(ship, c"ship_name", r.name.as_bytes())?;
                    self.label(ship, c"ship_str", format!("{}%", r.strength / 10))?;
                    if let Some(icon) = self.w.icon(ship, c"navy_icon")? {
                        self.w.frame(FrameTarget::Icon(icon), r.kind as i32 + 1)?;
                        self.tip_pair(icon.0, &r.help, &r.delayed);
                    }
                }
            } else {
                for (i, key) in [c"unit_type_1_value", c"unit_type_2_value", c"unit_type_3_value"].into_iter().enumerate() {
                    self.label(window, key, t.strength[i].to_string())?;
                }
                self.ranks(window, s, name == b"attacker")?;
            }
        }
        Ok(())
    }
    fn ranks(&mut self, window: usize, side: &Side, attacker: bool) -> Result<()> {
        let Some(manager) = GuiManager::current(self.w.m)? else { return Ok(()) };
        let manager = manager.addr();
        let anchor = |key: &[u8]| -> Result<Option<Anchor>> {
            let positions = manager + 0xc8;
            let at = game_string::with_string(self.w.m, key, |name| self.w.call(positions, 8, &[positions, name]))?;
            if at == 0 {
                return Ok(None);
            }
            Ok(Some(Anchor { x: self.w.m.i32(at + 0xe0)?, y: self.w.m.i32(at + 0xe4)? }))
        };
        let start = anchor(if attacker { b"counter_start" } else { b"counter_start2" })?;
        let step = anchor(if attacker { b"counter_offset" } else { b"counter_offset2" })?;

        let gui = window + GuiWindow::GUI;
        for (rank, cells) in [("front", &side.formation.front), ("back", &side.formation.back)] {
            for (column, (key, troop)) in deployment(rank, cells, &side.troops).enumerate() {
                let mut at = game_string::with_string(self.w.m, key.as_bytes(), |s| self.w.call(gui, 0x1e8, &[gui, s]))?;
                if at == 0 && troop.is_some() {
                    let (Some(start), Some(step)) = (start, step) else { continue };
                    at = game_string::with_string(self.w.m, b"counter", |s| self.w.call(manager, 0x88, &[manager, s]))?;
                    if at == 0 {
                        continue;
                    }
                    POSITION_COUNTER.target().call(self.w.m, [at, start.cell(step, column, rank == "back")])?;
                    game_string::with_string(self.w.m, key.as_bytes(), |s| self.w.set(window, 0x148, &[window, s, at]))?;
                }
                if at == 0 {
                    continue;
                }
                self.w.visible(at, troop.is_some())?;
                if let Some(r) = troop {
                    self.w.frame(FrameTarget::Icon(Icon(at)), r.kind as i32 + 1)?;
                    self.tip_pair(at, &r.help, &r.delayed);
                }
            }
        }
        Ok(())
    }
}

fn ship_counts(ships: ShipDeployment) -> String {
    format!("{} / {} / {}", ships.engaged, ships.reserve, ships.disengaged)
}

fn deployment<'a>(rank: &'a str, cells: &'a [Option<usize>], troops: &'a [Subunit]) -> impl Iterator<Item = (String, Option<&'a Subunit>)> {
    cells.iter().skip(1).enumerate().map(move |(column, cell)| (format!("{rank}_{column}"), cell.and_then(|i| troops.get(i))))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ship_categories_show_all_three_states() {
        assert_eq!(ship_counts(ShipDeployment { engaged: 7, reserve: 2, disengaged: 1 }), "7 / 2 / 1");
    }
    #[test]
    fn counters_keep_holes_and_ignore_retired_regiments() {
        let rows = [Subunit { id: 23, ..Default::default() }];
        for rank in ["front", "back"] {
            let cells = [None, None, Some(0), Some(1)];
            let projected: Vec<_> = deployment(rank, &cells, &rows).map(|(name, row)| (name, row.map(|r| r.id))).collect();
            assert_eq!(projected, [(format!("{rank}_0"), None), (format!("{rank}_1"), Some(23)), (format!("{rank}_2"), None)]);
        }
    }
    #[test]
    fn army_and_fleet_counters_separate_count_from_strength() {
        let troops =
            [Subunit { kind: 1, strength: 745, morale: 137, ..Default::default() }, Subunit { kind: 1, strength: 355, morale: 159, ..Default::default() }];
        let army = Totals::of(&troops);
        assert_eq!(army.strength[1], 1100);
        assert_eq!(army.counts[1], 2);
        assert_eq!(army.morale, 148);
        let fleet = Totals::of(&[Subunit { kind: 6, strength: 978, ..Default::default() }]);
        assert_eq!(fleet.counts, [0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(Totals::of(&[]), Totals::default());
    }
}

pub(super) fn picker(w: &WidgetPass<'_>, windows: &mut BTreeMap<Mission, usize>, menu: Option<Mission>) -> Result<usize> {
    windows.retain(|_, popup| w.m.u8(*popup + GuiWindow::DEAD) == Ok(0));
    let kind = menu.map(|v| match v {
        Mission::Suppress | Mission::Siege | Mission::Retreat => v,
        _ => Mission::Fleet,
    });
    for (&key, &popup) in windows.iter() {
        if Some(key) != kind && w.m.u8(popup + GuiWindow::OPEN)? != 0 {
            w.window(popup, false)?;
            retire(popup);
        }
    }
    let Some(kind) = kind else { return Ok(0) };
    let name: &[u8] = match kind {
        Mission::Suppress => b"rebel_supression_panel",
        Mission::Siege => b"carpet_siege_panel",
        _ => b"navalmissions",
    };
    let popup = if let Some(&popup) = windows.get(&kind) {
        popup
    } else {
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(0) };
        let at = manager.addr();
        let popup = game_string::with_string(w.m, name, |n| w.call(at, GuiManager::CREATE_WINDOW, &[at, n]))?;
        if popup == 0 {
            return Ok(0);
        }
        windows.insert(kind, popup);
        popup
    };
    w.window(popup, true)?;
    Ok(popup)
}

impl Paint<'_> {
    pub(super) fn menu(&mut self, popup: usize, host: &mut Host, page: &Snapshot) -> Result<()> {
        let Some(mode) = self.selection.mission else { return Ok(()) };
        let areas = matches!(mode, Mission::Suppress | Mission::Siege);
        let (list, template, button): (&[u8], &[u8], &CStr) = if areas {
            let action = if page.actions.iter().any(|a| a.action == Action::Stop(mode)) { Action::Stop(mode) } else { Action::Apply(mode) };
            self.action(popup, c"accept_button", &page.actions, action)?;
            self.local(popup, c"cancel_button", Local::Menu(None))?;
            self.label(popup, c"click_map_text", b"")?;
            (b"arealist", if mode == Mission::Siege { b"carpet_item" } else { b"area_item" }, c"button")
        } else {
            self.local(popup, c"close", Local::Menu((!matches!(mode, Mission::Fleet | Mission::Retreat)).then_some(Mission::Fleet)))?;
            self.w.window(self.w.subwindow(popup, b"tradenodelists")?, false)?;
            (b"mission_listbox", b"select_mission_entry", c"select_button")
        };
        let choices: Vec<_> = page
            .actions
            .iter()
            .filter_map(|c| {
                Some((
                    match c.action {
                        Action::Retreat { unit, destination } => {
                            std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(), (unit, destination))
                        }
                        Action::Pick(m) => m as u64,
                        Action::Target(m, n) => ((m as u64 + 1) << 32) | n as u32 as u64,
                        Action::Area(i) => i as u64,
                        _ => return None,
                    },
                    c,
                ))
            })
            .collect();
        let rows = self.list(host, popup, list, template, choices.iter().map(|&(i, _)| i))?;
        for (row, (_, choice)) in rows.into_iter().zip(choices) {
            let mut name = Vec::new();
            if choice.active {
                name.extend(b"+ ");
            }
            name.extend(choice.help.as_bytes());
            self.label(row, c"name", name)?;
            if let Some(b) = self.w.button(row, button)? {
                self.tip_pair(b.0, &choice.help, &choice.delayed);
            }
            match choice.action {
                Action::Area(i) => self.local(row, button, Local::Area(i))?,
                Action::Pick(m) => self.local(row, button, Local::Menu(Some(m)))?,
                _ => self.action(row, button, &page.actions, choice.action)?,
            }
        }
        Ok(())
    }
}

fn ship_state(ship: &Subunit, engaged: bool) -> &'static CStr {
    if ship.disengaged {
        c"disengagement_bg"
    } else if engaged && ship.morale <= 0 {
        c"demoralized_bg"
    } else if engaged {
        c"engagement_bg"
    } else {
        c"reserve_bg"
    }
}
#[test]
fn ship_row_has_one_background() {
    let mut ship = Subunit { morale: 100, ..Default::default() };
    assert_eq!(ship_state(&ship, false), c"reserve_bg");
    assert_eq!(ship_state(&ship, true), c"engagement_bg");
    ship.morale = 0;
    assert_eq!(ship_state(&ship, true), c"demoralized_bg");
    ship.disengaged = true;
    assert_eq!(ship_state(&ship, false), c"disengagement_bg");
}

#[derive(Clone, Copy)]
struct Anchor {
    x: i32,
    y: i32,
}
impl Anchor {
    fn cell(self, step: Self, column: usize, back: bool) -> usize {
        let x = self.x.saturating_add(step.x.saturating_mul(column as i32));
        let y = self.y.saturating_add(if back { step.y } else { 0 });
        x as u32 as usize | ((y as u32 as usize) << 32)
    }
}
#[test]
fn deployment_follows_signed_template_offsets() {
    let start = Anchor { x: 30, y: 12 };
    let step = Anchor { x: 5, y: -4 };
    assert_eq!(start.cell(step, 2, true), 40 | (8 << 32));
    assert_eq!(start.cell(step, 3, false), 45 | (12 << 32));
}
