use super::*;
mod regions;
use crate::tooltips::TipSet;
use eu4_harmony_core_domain::{
    units::{BattleView, MissionNode, ShipDeployment, Side},
    Tip,
};
use eu4_harmony_core_native::points::CheckedCall;
use eu4_harmony_core_native::{
    game_string,
    objects::{
        gui::{classes, functions, window_gui},
        GuiButton, GuiEditBox, GuiListBox, GuiManager,
    },
};
use panels::dialogs::rename::{self, Target};
use panels::widgets::{FrameTarget, Icon};
use std::ffi::CStr;

static POSITION_COUNTER: CheckedCall<2> = CheckedCall::direct(0x1051076, "e8 95 4c 53 00", "Position the combat counter");
pub(super) fn points() -> Vec<Point> {
    vec![
        POSITION_COUNTER.point(),
        Point::keep(0x14590c2, "4c 8b 81 a8 00 00 00 ba 03 00 00 00", "Reorganization category icon frame")
            .uses(&[eu4_harmony_core_native::objects::GuiElement::FRAME]),
        Point::keep(0x145938d, "4c 8b 81 70 01 00 00 b2 01", "Right-click a category to transfer half").uses(&[GuiButton::SET_RIGHT_CLICK]),
        Point::keep(0x141a265, "ff 90 70 01 00 00", "Enable right clicks on naval mission shields").uses(&[GuiButton::SET_RIGHT_CLICK]),
        Point::keep(0x141a3fd, "4c 8b 81 68 01 00 00", "Let clicks through merchant indicators").uses(&[GuiButton::SET_LEFT_CLICK]),
        Point::keep(0x1418685, "49 8d 4e 08", "Naval mission list element").uses(&[GuiListBox::ELEMENT]),
        Point::keep(0x146983b, "ff 90 b8 02 00 00", "Read the current unit sprite").uses(&[0x2b8]),
        Point::keep(0x14663a2, "48 8b 98 90 02 00 00", "Set the unit selection caption").uses(&[0x290]),
        Point::keep(0x1050c89, "48 81 c1 c8 00 00 00 48 8b 01 48 8d 54 24 20 ff 50 08", "Combat layout anchors").uses(&[0xc8, 8]),
        Point::keep(0x1050f8f, "48 8b 9f e0 00 00 00", "Combat anchor position").uses(&[0xe0]),
        Point::keep(0x1050fc5, "4c 8b 80 88 00 00 00", "Create combat icon").uses(&[0x88]),
        Point::keep(0x105107f, "48 8b b0 48 01 00 00", "Register combat counter").uses(&[0x148]),
        Point::keep(0x146543f, "48 8b 88 c8 00 00 00 48 8b 99 80 00 00 00", "Unit name editor and text setter").uses(&[GuiEditBox::EDITOR, 0x80]),
        Point::keep(0x1052a99, "48 8b 98 e8 01 00 00", "Battle counter lookup").uses(&[window_gui::FIND_ELEMENT]),
        Point::keep(0x1052b86, "49 8d 4c 24 30 ff d3", "Battle side GUI").uses(&[GuiWindow::GUI]),
    ]
    .into_iter()
    .chain(regions::points())
    .collect()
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
    fn sprite(&self, object: usize, key: &[u8]) -> Result<()> {
        let current = self.w.call(object, 0x2b8, &[object])?;
        if current == 0 || game_string::read(self.w.m, current)? != key {
            panels::development::icons::sprite(self.w, object, key)?;
        }
        Ok(())
    }
    fn sprite_icon(&self, root: usize, key: &CStr, sprite: &GameText) -> Result<()> {
        if let Some(icon) = self.w.icon(root, key)? {
            self.sprite(icon.0, sprite.as_bytes())?;
        }
        Ok(())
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
                self.tips.pair(icon.0, help, delayed)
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
    fn diplomatic_shield(&mut self, root: usize, name: &CStr, tag: Option<Tag>, row: bool, tip: Option<&GameText>) -> Result<()> {
        let Some(button) = self.w.button(root, name)? else { return Ok(()) };
        let tag = tag.filter(|t| t.valid());
        if let Some(tag) = tag {
            if row {
                self.w.row_country_shield(self.idler, root, button, tag, true)?;
            } else {
                self.w.country_shield(self.idler, button, tag, true)?;
            }
            if let Some(tip) = tip {
                self.tips.tip(button.0, tip);
            }
        } else if row {
            self.w.row_scripted(root, button.0, false)?;
        } else {
            self.w.scripted(button.0, false)?;
        }
        let target = tag.filter(|t| t.normal());
        for slot in [GuiButton::SET_LEFT_CLICK, GuiButton::SET_RIGHT_CLICK] {
            self.w.set(button.0, slot, &[button.0, usize::from(target.is_some())])?;
        }
        if let Some(country) = target {
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Diplomacy(country)));
        }
        Ok(())
    }
    fn local_tip(&mut self, root: usize, name: &CStr, action: Option<Local>, tip: &Tip) -> Result<()> {
        if let Some(button) = self.w.button(root, name)? {
            self.tips.tip(button.0, tip);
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
        self.tips.pair(button.0, &choice.help, &choice.delayed);
        self.w.enabled(button, choice.enabled)?;
        if let Some(cmd) = &choice.command {
            let intent = match &choice.confirm {
                Some(prompt) => Intent::Prompt(self.actor, cmd.clone(), prompt.clone()),
                None => Intent::Order(self.actor, cmd.clone()),
            };
            self.wanted.insert(DisplayedObjectId::from_addr(button.0), intent);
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
            let can_reorganize = page.actions.iter().any(|a| matches!(a.action, Action::TransferKind { .. }));
            self.local_tip(root, c"reorganizebutton", can_reorganize.then_some(Local::Reorganize), &page.reorganize)?;
            self.label(root, c"desc", page.desc.as_bytes())?;
            if let Some(c) = page.cards.last() {
                self.sprite_icon(root, c"multiselect_bg", &c.display.multi_bg)?;
            }
            let rows = self.list(host, root, b"unitlist", b"unitpanel", page.cards.iter().map(|c| c.id.id))?;
            for (window, card) in rows.into_iter().zip(&page.cards) {
                let actual = self.w.subwindow(window, b"actual")?;
                if actual != 0 {
                    self.card(actual, card, page)?
                }
            }
        } else if root == windows.single {
            if let [card] = &*page.cards {
                self.single(root, host, card)?;
                let busy = native::recruiting(self.w.m, self.idler)?;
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
                            let show = naval == (i >= 3) && page.actions.iter().any(|v| v.action == Action::Reinforce(i));
                            self.w.visible(b.0, show)?;
                            if show {
                                self.action(root, key, &page.actions, if busy { Action::RecruitmentBusy } else { Action::Reinforce(i) })?;
                            }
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

    fn field(&mut self, root: usize, name: &CStr, show: bool, value: &GameText, tip: &Tip) -> Result<()> {
        if let Some(label) = self.w.label(root, name)? {
            self.w.visible(label.0, show)?;
            if show {
                self.w.text(label, value.as_bytes())?;
                self.tips.tip(label.0, tip);
            }
        }
        Ok(())
    }

    fn card(&mut self, root: usize, c: &Card, page: &Snapshot) -> Result<()> {
        let naval = c.id.kind == MapUnitKind::Navy;
        let company = c.company;
        let d = &c.display;
        self.name(root, c"unitname", Target::Unit(c.id), &c.name)?;
        self.sprite_icon(root, c"unitpanel_bg_pc", &d.card_bg)?;
        if let Some(icon) = self.w.icon(root, c"army_professionalism_level")? {
            self.w.scripted(icon.0, !d.level.is_empty())?;
            if !d.level.is_empty() {
                self.sprite(icon.0, d.level.as_bytes())?;
                self.tips.tip(icon.0, &d.level_tip);
            }
        }
        let cargo = self.w.subwindow(root, b"embarked_unit")?;
        let show = naval && !d.cargo.is_empty();
        self.w.window(cargo, show)?;
        if show && cargo != 0 {
            self.field(cargo, c"free_count", true, &d.free, &d.free_tip)?;
            self.field(cargo, c"regiment_count", true, &d.embarked, &d.embarked_tip)?;
            self.icon_pair(cargo, c"icon_army", true, &d.embarked_tip.main, &d.embarked_tip.delayed)?;
            for key in [c"button_embarked", c"button_embarked2"] {
                self.local_tip(cargo, key, Some(Local::Cargo(c.id, d.cargo.clone())), &d.embarked_tip)?;
            }
        }
        let drilling = c.yellow_morale;
        for (key, percent, tip) in [
            (c"unit_morale", (!drilling).then_some(c.morale), &d.morale_tip),
            (c"unit_morale_yellow", drilling.then_some(c.morale), &d.morale_tip),
            (c"unit_drill", c.drill, &d.drill_tip),
        ] {
            self.bar(root, key, percent)?;
            if let Some(icon) = self.w.icon(root, key)? {
                self.tips.tip(icon.0, tip);
            }
        }
        self.local_tip(root, c"leader_button", d.may_choose.then_some(Local::OpenLeaders(c.id)), &c.leader_tip)?;
        self.field(root, c"unitleader", true, c.leader.as_ref().map_or(&page.no_leader, |l| &l.name), &c.leader_tip)?;
        if let Some(icon) = self.w.icon(root, c"no_leader_glow_button")? {
            self.w.scripted(icon.0, c.leader.is_none() && d.may_choose)?;
            if c.leader.is_none() {
                self.tips.tip(icon.0, &c.leader_tip);
            }
        }
        self.leader_icons(root, c.leader.as_ref(), false)?;
        for (label, icon, show, value, tip) in [
            (c"mercenary_manpower", c"mercenary_manpower_icon", company, &d.company, &d.company_tip),
            (c"unitattrition", c"unit_attrition_icon", true, &d.attrition, &d.attrition_tip),
            (c"loot_capability", c"loot_capability_icon", !naval, &d.loot, &d.loot_tip),
            (c"siege_capability", c"siege_capability_icon", !naval, &d.siege, &d.siege_tip),
            (c"blockade_capacity", c"blockade_icon", naval, &d.blockade, &d.blockade_tip),
        ] {
            self.field(root, label, show, value, tip)?;
            self.icon_pair(root, icon, show, &tip.main, &tip.delayed)?;
        }
        self.field(root, c"unitlocation", true, &d.location, &d.location_tip)?;
        self.field(root, c"unitstrength_land", !naval, &d.strength, &d.strength_tip)?;
        self.field(root, c"unitstrength_ship", naval, &d.strength, &d.strength_tip)?;
        let empty = Tip::default();
        for (key, show, tip) in [
            (c"unit_drill_frame", c.drill.is_some(), &d.drill_tip),
            (c"navy_seperate", naval, &empty),
            (c"unit_low_morale_icon", d.low, &d.low_tip),
            (c"unit_exile_icon", c.exiled, &d.exile_tip),
            (c"unit_shattered_retreat_icon", d.shattered, &d.shattered_tip),
            (c"movement_locked", c.locked, &empty),
            (c"unit_naming_icon", d.naming, &empty),
            (c"conform_to_template_glow", self.selection.conforming == Some(c.id), &empty),
        ] {
            self.icon_pair(root, key, show, &tip.main, &tip.delayed)?;
        }
        if let Some(icon) = self.w.icon(root, c"unit_destination")? {
            self.w.visible(icon.0, true)?;
            self.w.frame(FrameTarget::Icon(icon), d.destination_frame)?;
            self.tips.tip(icon.0, &d.destination_tip);
        }
        let embarked = c.choices.iter().find(|a| a.action == Action::Embark && a.active);
        if let Some(icon) = self.w.icon(root, c"connected_overlay")? {
            self.w.visible(icon.0, embarked.is_some())?;
            if let Some(choice) = embarked {
                self.tips.pair(icon.0, &choice.help, &choice.delayed);
            }
        }
        for (name, show) in [(b"land_units".as_slice(), !naval), (b"naval_units", naval)] {
            let group = self.w.subwindow(root, name)?;
            self.w.window(group, show)?;
            if show && group != 0 {
                for (index, kind) in d.categories.iter().enumerate() {
                    self.label(group, [c"unit1_count", c"unit2_count", c"unit3_count", c"unit4_count"][index], kind.composition.as_bytes())?;
                    let key = [c"unit1_type", c"unit2_type", c"unit3_type", c"unit4_type"][index];
                    let Some(button) = self.w.button(group, key)? else { continue };
                    let id = DisplayedObjectId::from_addr(button.0);
                    let action = Action::DetachKind(index + if naval { 3 } else { 0 });
                    if let Some(choice) = c.choices.iter().find(|a| a.action == action) {
                        if !naval {
                            self.w.enabled(button, !d.shattered && !c.locked)?;
                        }
                        let mut shortcut = crate::host().read_element_shortcut_key(self.w.m, id)?;
                        if shortcut.is_empty() {
                            shortcut.push(b"ZXCV"[index]);
                        }
                        shortcut.make_ascii_uppercase();
                        let delayed = replace_key(&choice.delayed, &shortcut)?;
                        self.tips.pair(button.0, &choice.help, &delayed);
                        let intent = choice.command.as_ref().map_or(Intent::Local(Local::Ignore), |cmd| Intent::Order(self.actor, cmd.clone()));
                        self.wanted.insert(id, intent);
                    }
                }
            }
        }
        let select = if page.cards.len() > 1 { &page.select_unit } else { &page.center_unit };
        self.local_tip(
            root,
            c"select_army_button",
            Some(if page.cards.len() == 1 { Local::Cycle(c.id, Some(c.id)) } else { Local::Units(UnitSelection::Select(c.id)) }),
            select,
        )?;
        if let Some(button) = self.w.button(root, c"select_army_button")? {
            game_string::with_string(self.w.m, page.caption.as_bytes(), |s| self.w.set(button.0, 0x290, &[button.0, s, 0]))?;
        }
        self.local_tip(
            root,
            c"remove_unit_from_selection_button",
            Some(if page.cards.len() == 1 { Local::Clear } else { Local::Units(UnitSelection::Remove(c.id)) }),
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
            if let Some(b) = self.w.button(root, name)? {
                let scripted = matches!(action, Action::Split | Action::ConformToTemplate | Action::DetachSiege);
                let choice = c.choices.iter().find(|a| a.action == action);
                let show = !(scripted && company) && choice.is_some();
                if scripted {
                    self.w.scripted(b.0, show)?;
                } else {
                    self.w.visible(b.0, show)?;
                }
                if show || !matches!(action, Action::DetachDamaged | Action::DetachSiege) {
                    self.action(root, name, &c.choices, action)?;
                }
                if show && action == Action::ConformToTemplate && choice.is_some_and(|a| a.enabled) {
                    self.local(root, name, Local::Conform(c.id))?;
                }
            }
        }
        self.action(root, c"disbandbutton", &c.choices, Action::Disband)
    }
    fn controls(&mut self, root: usize, c: &Card) -> Result<()> {
        use Action::*;
        let naval = c.id.kind == MapUnitKind::Navy;
        let find = |action| c.choices.iter().find(|v| v.action == action);
        if let Some(button) = self.w.button(root, c"reorganize_units_button")? {
            if let Some(choice) = find(NewUnit) {
                self.tips.pair(button.0, &choice.help, &choice.delayed);
                self.w.enabled(button, choice.enabled)?;
                if let Some(cmd) = &choice.command {
                    self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Create(self.actor, c.id, cmd.clone()));
                }
            }
        }
        let suppress = !naval && find(LandExplore).is_none();
        for (action, name, glow) in [
            (March, c"enable_force_march_button", Some(c"enable_force_march_button_glow")),
            (AllowAttach, c"allow_attach", Some(c"allow_attach_button_glow")),
            (GotoSiege, c"goto_siege_button", None),
            (Mothball, c"mothball_button", Some(c"mothball_button_glow")),
            (Raid, c"raidslaves_button", None),
            (Consolidate { keep: false }, c"consolidate_button", None),
            (Upgrade, c"upgrade_fleet_button", None),
            (Scorch, c"scorch_button", None),
            (Burn, c"burncolony_button", None),
            (Seize, c"seizecolony_button", None),
            (Attack, c"attacknatives_button", None),
            (SupplyDepot, c"supply_depot_button", None),
            (RefillGarrison, c"refill_garrison_button", None),
            (AutoTransport, c"enable_autotransport_button", Some(c"enable_autotransport_button_glow")),
            (ForeignArmies, c"toggle_foreign_armies_button", Some(c"toggle_foreign_armies_button_glow")),
            (Drill, c"army_drill_button", Some(c"army_drill_button_glow")),
            (LandExplore, c"enable_land_explore_button", Some(c"enable_land_explore_button_glow")),
            (Rebel, c"enable_rebel_button", Some(c"enable_rebel_button_glow")),
            (Carpet, c"enable_carpet_siege", Some(c"enable_carpet_siege_glow")),
            (HomeAtWar, c"home_at_war", Some(c"home_at_war_button_glow")),
            (DetachSpecial, c"detach_marines_button", None),
            (DetachObsolete, c"detach_obsolete_ships", None),
            (Patrol, c"enable_patrol_button", Some(c"enable_patrol_button_glow")),
            (Evade, c"evade_button", Some(c"evade_button_glow")),
            (Next, c"next_unit_button", None),
            (Previous, c"prev_unit_button", None),
            (FleetMenu, c"select_mission_button", None),
            (Settings, c"mission_settings_button", None),
        ] {
            let choice = find(action);
            let show = match action {
                Rebel => suppress,
                Carpet => !naval && c.display.carpet,
                March => !naval,
                _ => choice.is_some(),
            };
            if let Some(button) = self.w.button(root, name)? {
                if action == FleetMenu && c.display.menu_frame.is_some() {
                    let frame = c.display.menu_frame.unwrap_or_default();
                    if frame > 0 {
                        self.w.frame(FrameTarget::Button(button), frame)?;
                    }
                    self.w.scripted(button.0, show && frame > 0)?;
                } else if action == Carpet {
                    self.w.scripted(button.0, show)?;
                } else {
                    self.w.visible(button.0, show)?;
                }
                if show && action == Settings && self.selection.naval_missions_open() {
                    self.w.enabled(button, false)?;
                    if let Some(v) = choice {
                        self.tips.pair(button.0, &v.help, &v.delayed);
                    }
                } else if show {
                    self.action(root, name, &c.choices, action)?;
                    if choice.is_some_and(|v| v.enabled) {
                        let local = match action {
                            Rebel => Some(Local::Menu(Some(Mission::Suppress))),
                            Carpet => Some(Local::Menu(Some(Mission::Siege))),
                            GotoSiege => Some(Local::GotoSiege),
                            Next | Previous => Some(Local::Cycle(c.id, if action == Next { c.next } else { c.previous })),
                            Settings => Some(Local::Settings),
                            FleetMenu => Some(Local::Menu(Some(Mission::Fleet))),
                            _ => None,
                        };
                        if let Some(local) = local {
                            self.local(root, name, local)?;
                        }
                    }
                } else if !matches!(action, LandExplore | Rebel | Carpet | HomeAtWar | Patrol | Evade | DetachObsolete | DetachSpecial | FleetMenu | Settings) {
                    self.w.enabled(button, choice.is_some_and(|v| v.enabled))?;
                }
            }
            if let Some(glow) = glow {
                if let Some(icon) = self.w.icon(root, glow)? {
                    if action == Carpet {
                        self.w.scripted(icon.0, show)?;
                    }
                    self.w.visible(icon.0, show && choice.is_some_and(|v| v.active))?;
                }
            }
        }
        self.field(root, c"rebel_suppression", suppress, &c.display.suppression, &c.display.suppression_tip)?;
        self.icon_pair(root, c"rebel_suppression_icon", suppress, &c.display.suppression_tip.main, &c.display.suppression_tip.delayed)?;
        let settings = self.w.subwindow(root, b"mission_settings_win")?;
        let open = naval && self.selection.settings;
        self.w.window(settings, open)?;
        if open && settings != 0 {
            self.local(settings, c"close", Local::Settings)?;
            for (key, label, action) in [(c"repair_value", c"repair_label", Repair), (c"aggressiveness_value", c"aggressiveness_label", Aggression)] {
                if let Some(choice) = find(action) {
                    self.label(settings, key, choice.help.as_bytes())?;
                    for name in [key, label] {
                        if let Some(value) = self.w.label(settings, name)? {
                            self.tips.tip(value.0, &choice.delayed);
                        }
                    }
                }
            }
            for (index, name) in [c"repair_up", c"repair_down", c"aggressiveness_up", c"aggressiveness_down"].into_iter().enumerate() {
                if let Some(choice) = c.choices.iter().find(|v| matches!(v.action,Adjust{index:j,..} if j==index)) {
                    self.action(settings, name, &c.choices, choice.action)?;
                    if let Some(b) = self.w.button(settings, name)? {
                        if let Some(setting) = find(if index < 2 { Repair } else { Aggression }) {
                            self.tips.tip(b.0, &setting.delayed);
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn single(&mut self, root: usize, host: &mut Host, c: &Card) -> Result<()> {
        let naval = c.id.kind == MapUnitKind::Navy;
        let d = &c.display;
        self.sprite_icon(root, c"regiment_bg", &d.single_bg)?;
        for (index, key) in
            [c"lu_unit_type_1", c"lu_unit_type_2", c"lu_unit_type_3", c"nu_unit_type_1", c"nu_unit_type_2", c"nu_unit_type_3", c"nu_unit_type_4"]
                .into_iter()
                .enumerate()
        {
            let show = (index >= 3) == naval;
            let cat = show.then(|| &d.categories[if naval { index - 3 } else { index }]);
            if let Some(icon) = self.w.icon(root, key)? {
                self.w.visible(icon.0, show)?;
                if let Some(category) = cat {
                    self.w.frame(FrameTarget::Icon(icon), index as i32 + 1)?;
                    self.tips.tip(icon.0, &category.tip);
                }
            }
            for suffix in ["_count", "_value"] {
                if index >= 3 && suffix == "_value" {
                    continue;
                }
                let name = std::ffi::CString::new([key.to_bytes(), suffix.as_bytes()].concat()).unwrap();
                if let Some(label) = self.w.label(root, &name)? {
                    self.w.visible(label.0, show)?;
                    if let Some(category) = cat {
                        let value = if suffix == "_count" { &category.count } else { &category.value };
                        self.w.text(label, value.as_bytes())?;
                        self.tips.tip(label.0, &category.tip);
                    }
                }
            }
        }
        for key in [c"nu_top_slots_bg", c"ship_load_capacity_bg"] {
            self.icon(root, key, naval, &GameText::empty())?;
        }
        if let Some(icon) = self.w.icon(root, c"sailor_maintenance")? {
            self.w.scripted(icon.0, naval)?;
            self.tips.tip(icon.0, &d.sailors_tip);
        }
        self.field(root, c"load_capacity", naval, &d.load, &d.embarked_tip)?;
        self.field(root, c"mission_desc", true, &d.mission, &d.mission_tip)?;
        if let Some(icon) = self.w.icon(root, c"mission_icon")? {
            self.w.scripted(icon.0, d.mission_frame != 0)?;
            if d.mission_frame != 0 {
                self.w.frame(FrameTarget::Icon(icon), d.mission_frame)?;
                self.tips.tip(icon.0, &d.mission_tip);
            }
        }
        self.controls(root, c)?;
        let show_subunits = !(naval && self.selection.naval_missions_open());
        self.show_list(root, b"subunitlist", show_subunits)?;
        if !show_subunits {
            return Ok(());
        }
        let rows = self.list(host, root, b"subunitlist", b"subunit_entry", c.rows.iter().map(|r| r.id))?;
        for (window, row) in rows.into_iter().zip(&c.rows) {
            self.name(window, c"subunit_name", Target::Subunit(c.id, row.id), &row.name)?;
            let edit = functions::FIND_EDIT_BOX.call(self.w.m, [window, c"subunit_name".as_ptr() as usize])?;
            self.tips.pair(edit, &row.help, &row.delayed);
            let company = c.company;
            let mut band = |key: &CStr, show: bool| -> Result<()> {
                if let Some(icon) = self.w.icon(window, key)? {
                    self.w.row_scripted(window, icon.0, show)?;
                    if show {
                        self.tips.pair(icon.0, &row.help, &row.delayed);
                    }
                }
                Ok(())
            };
            for (index, key) in [
                c"band_regiment",
                c"band_regiment_mercenary",
                c"band_regiment_banner",
                c"band_regiment_streltsy",
                c"band_regiment_cossacks",
                c"band_regiment_janissaries",
                c"band_regiment_rajput",
                c"band_regiment_marines",
                c"band_regiment_revolutionary_guard",
                c"band_regiment_cawa",
                c"band_regiment_carolean",
                c"band_regiment_hussars",
                c"band_regiment_tercio",
                c"band_regiment_musketeer",
                c"band_regiment_samurai",
                c"band_regiment_geobukseon",
                c"band_regiment_man_of_war",
                c"band_regiment_galleon",
                c"band_regiment_galleass",
                c"band_regiment_caravel",
                c"band_regiment_voc_indiamen",
                c"band_regiment_qizilbash",
                c"band_regiment_mamluks",
            ]
            .into_iter()
            .enumerate()
            {
                band(key, !company && !row.flagship && !row.stolen && index == row.special)?;
            }
            band(c"band_regiment_flagship", row.flagship)?;
            band(c"band_regiment_flagship_stolen", row.stolen)?;
            band(c"band_regiment_mercenary_company", company)?;
            for key in [c"flagship_icon", c"icon_flagship_builder"] {
                if let Some(icon) = self.w.icon(window, key)? {
                    self.w.row_scripted(window, icon.0, row.flagship)?;
                    if row.flagship {
                        self.tips.tip(icon.0, &row.flagship_tip);
                    }
                }
            }
            for (index, key) in [c"modification_1", c"modification_2", c"modification_3", c"modification_4", c"modification_5"].into_iter().enumerate() {
                if let Some(icon) = self.w.icon(window, key)? {
                    let item = row.modifications.get(index);
                    self.w.row_scripted(window, icon.0, item.is_some())?;
                    if let Some(item) = item {
                        self.sprite(icon.0, item.texture.as_bytes())?;
                        self.tips.tip(icon.0, &item.tip);
                    }
                }
            }
            for key in [c"subunit_drill", c"subunit_drill_frame"] {
                if let Some(icon) = self.w.icon(window, key)? {
                    self.w.row_scripted(window, icon.0, row.drill.is_some())?;
                    if let Some(drill) = row.drill {
                        if key == c"subunit_drill" {
                            self.w.frame(FrameTarget::Icon(icon), drill.clamp(0, 100))?;
                        }
                        self.tips.tip(icon.0, &row.drill_tip);
                    }
                }
            }
            for (key, value) in [(c"subunit_type", row.model.as_bytes()), (c"subunit_amount", row.amount.as_bytes())] {
                if let Some(label) = self.w.row_label(window, key)? {
                    self.w.text(label, value)?;
                    self.tips.pair(label.0, &row.help, &row.delayed);
                }
            }
            if let Some(icon) = self.w.icon(window, c"icon_type")? {
                self.w.frame(FrameTarget::Icon(icon), row.kind as i32 + 1)?;
                self.tips.pair(icon.0, &row.help, &row.delayed);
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
            self.diplomatic_shield(row, c"country", Some(country), true, None)?;
            self.action(row, c"background", std::slice::from_ref(choice), choice.action)?;
        }
        Ok(())
    }
    fn reorg_categories(&mut self, window: usize, side: reorg::Side, card: &Card, page: &Snapshot) -> Result<()> {
        if window == 0 {
            return Ok(());
        }
        let suffix = match side {
            reorg::Side::Left => "left",
            reorg::Side::Right => "right",
        };
        let naval = card.id.kind == MapUnitKind::Navy;
        let prefix = if naval { "nu" } else { "lu" };
        let transfer = if naval { "naval" } else { "land" };
        let totals = Totals::of(&card.rows);
        for (index, category) in card.display.categories.iter().enumerate() {
            let kind = if naval { index + 3 } else { index };
            let tip = &page.reorg_tips[kind];
            let number = index + 1;
            let key = |field: &str| std::ffi::CString::new(format!("{prefix}_unit_type_{number}{field}_{suffix}")).unwrap();
            if let Some(icon) = self.w.button(window, &key(""))? {
                reorg::Control::Category(kind).apply(self.w, icon)?;
                self.tips.tip(icon.0, tip);
            }
            if let Some(label) = self.w.label(window, &key("_count"))? {
                self.w.text(label, totals.counts[kind].to_string().as_bytes())?;
                self.tips.tip(label.0, tip);
            }
            if !naval {
                if let Some(label) = self.w.label(window, &key("_value"))? {
                    // The single panel already publishes the category sum
                    // through 0xae8c10, before coloring excess cavalry.
                    self.w.text(label, category.composition.as_bytes())?;
                    self.tips.tip(label.0, tip);
                }
            }
            let name = std::ffi::CString::new(format!("{transfer}_transfer_{suffix}{number}")).unwrap();
            if let Some(button) = self.w.button(window, &name)? {
                let action = Action::TransferKind { source: card.id, kind, half: false };
                let choice = page.actions.iter().find(|choice| choice.action == action).ok_or("missing transfer category")?;
                let command = choice.command.clone().ok_or("missing transfer order")?;
                reorg::Control::Transfer.apply(self.w, button)?;
                self.tips.tip(button.0, &choice.help);
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::TransferKind(self.actor, command));
            }
        }
        Ok(())
    }
    fn reorganize(&mut self, root: usize, host: &mut Host, page: &Snapshot) -> Result<()> {
        use reorg::{Column, Side};
        // 0x1571570 starts a captured drag only if the background still
        // accepts presses. Keep this receiver on the native input path.
        let window = GuiWindow::from_addr(root).ok_or("missing reorganization window")?;
        host.drag = eu4_harmony_core_native::objects::gui::drag::window_receiver(self.w.m, window)?.map(|button| DisplayedObjectId::from_addr(button.addr()));
        self.local(root, c"closebutton", Local::Reorganize)?;
        let [left, right] = &*page.cards else { return Ok(()) };
        let navy = self.w.subwindow(root, b"naval_window")?;
        let army = self.w.subwindow(root, b"army_window")?;
        self.w.window(navy, left.id.kind == MapUnitKind::Navy)?;
        self.w.window(army, left.id.kind == MapUnitKind::Army)?;
        let categories = if left.id.kind == MapUnitKind::Navy { navy } else { army };
        for (key, side, column) in [
            (c"sort_type_left", Side::Left, Column::Type),
            (c"sort_condition_left", Side::Left, Column::Condition),
            (c"sort_type_right", Side::Right, Column::Type),
            (c"sort_condition_right", Side::Right, Column::Condition),
        ] {
            self.local(root, key, Local::SortReorg(side, column))?;
        }
        let choices: BTreeMap<_, _> = page
            .actions
            .iter()
            .filter_map(|c| match c.action {
                Action::Transfer(row) => Some((row, c)),
                _ => None,
            })
            .collect();
        for (side, card, list, template, name, select) in [
            (Side::Left, left, b"left_list".as_slice(), b"reorg_entry".as_slice(), c"unitname_1", c"select_button_left"),
            (Side::Right, right, b"right_list", b"reorg_entry_right", c"unitname_2", c"select_button_right"),
        ] {
            self.reorg_categories(categories, side, card, page)?;
            self.name(root, name, Target::Reorganize(card.id), &card.name)?;
            self.local_tip(root, select, (!card.rows.is_empty()).then_some(Local::Units(UnitSelection::Select(card.id))), &page.reorg_select)?;
            let sorted = self.selection.reorg_order[side as usize].sorted(&card.rows);
            let windows = self.list(host, root, list, template, sorted.iter().map(|r| r.id))?;
            for (window, row) in windows.into_iter().zip(sorted) {
                self.label(window, c"subunit_name", row.name.as_bytes())?;
                if let Some(icon) = self.w.icon(window, c"unit_type")? {
                    self.w.frame(FrameTarget::Icon(icon), row.kind as i32 + 1)?;
                }
                self.label(window, c"subunit_type", row.model.as_bytes())?;
                self.label(window, c"subunit_strength", row.amount.as_bytes())?;
                let flagship_band = row.flagship || row.stolen;
                for (index, key) in [
                    c"band_reorg_regiment",
                    c"band_reorg_regiment_mercenary",
                    c"band_reorg_regiment_banner",
                    c"band_reorg_regiment_streltsy",
                    c"band_reorg_regiment_cossacks",
                    c"band_reorg_regiment_janissaries",
                    c"band_reorg_regiment_rajput",
                    c"band_reorg_regiment_marines",
                    c"band_reorg_regiment_revolutionary_guard",
                    c"band_reorg_regiment_cawa",
                    c"band_reorg_regiment_carolean",
                    c"band_reorg_regiment_hussars",
                    c"band_reorg_regiment_tercio",
                    c"band_reorg_regiment_musketeer",
                    c"band_reorg_regiment_samurai",
                    c"band_reorg_regiment_geobukseon",
                    c"band_reorg_regiment_man_of_war",
                    c"band_reorg_regiment_galleon",
                    c"band_reorg_regiment_galleass",
                    c"band_reorg_regiment_caravel",
                    c"band_reorg_regiment_voc_indiamen",
                    c"band_reorg_regiment_qizilbash",
                    c"band_reorg_regiment_mamluks",
                ]
                .into_iter()
                .enumerate()
                {
                    if let Some(icon) = self.w.icon(window, key)? {
                        self.w.row_scripted(window, icon.0, reorg_band_visible(index, row.special, flagship_band))?;
                    }
                }
                if let Some(icon) = self.w.icon(window, c"band_reorg_regiment_flagship")? {
                    self.w.row_scripted(window, icon.0, flagship_band)?;
                }
                for key in [c"subunit_drill", c"subunit_drill_frame"] {
                    if let Some(icon) = self.w.icon(window, key)? {
                        self.w.row_scripted(window, icon.0, row.drill.is_some())?;
                        if let Some(drill) = row.drill {
                            if key == c"subunit_drill" {
                                self.w.frame(FrameTarget::Icon(icon), drill.clamp(0, 100))?;
                            }
                            self.tips.tip(icon.0, &row.drill_tip);
                        }
                    }
                }
                if let Some(icon) = self.w.icon(window, c"flagship_icon")? {
                    self.w.row_scripted(window, icon.0, row.flagship)?;
                    if row.flagship {
                        self.tips.tip(icon.0, &row.flagship_tip);
                    }
                }
                let choice = choices.get(&row.id).map_or(&[][..], |c| std::slice::from_ref(*c));
                self.action(window, c"transferbutton", choice, Action::Transfer(row.id))?;
            }
        }
        Ok(())
    }
    fn leader_icons(&mut self, root: usize, leader: Option<&Commander>, row: bool) -> Result<()> {
        let show = |object, visible| if row { self.w.row_scripted(root, object, visible) } else { self.w.scripted(object, visible) };
        if let Some(icon) = self.w.icon(root, c"leader_types")? {
            show(icon.0, leader.is_some())?;
            if let Some(l) = leader {
                self.w.frame(FrameTarget::Icon(icon), l.frame)?;
                self.tips.tip(icon.0, &l.kind_tip);
            }
        }
        if let Some(icon) = self.w.icon(root, c"leader_personality")? {
            let personality = leader.and_then(|l| l.personality.as_ref());
            show(icon.0, personality.is_some())?;
            if let Some(p) = personality {
                panels::development::icons::texture(self.w, icon.0, p.texture.as_bytes())?;
                self.tips.tip(icon.0, &p.tip);
            }
        }
        Ok(())
    }
    fn assign(&mut self, root: usize, key: &CStr, page: &Snapshot, id: u64) -> Result<()> {
        let Some(b) = self.w.button(root, key)? else { return Ok(()) };
        self.w.enabled(b, true)?;
        let choice = page.actions.iter().find(|c| matches!(c.action,Action::Assign{leader,..} if leader==id));
        let intent = if let Some(cmd) = choice.and_then(|c| c.command.as_ref()) {
            if let Some(prompt) = choice.and_then(|c| c.confirm.as_ref()) {
                Intent::Prompt(self.actor, cmd.clone(), prompt.clone())
            } else {
                Intent::Assign(self.actor, cmd.clone())
            }
        } else if id == 0 {
            Intent::Local(Local::CloseLeaders)
        } else {
            Intent::Local(Local::Ignore)
        };
        self.wanted.insert(DisplayedObjectId::from_addr(b.0), intent);
        if let Some(c) = choice.filter(|_| id != 0) {
            self.tips.pair(b.0, &c.help, &c.delayed);
        }
        Ok(())
    }
    fn leaders(&mut self, root: usize, host: &mut Host, page: &Snapshot) -> Result<()> {
        let [card] = &*page.cards else { return Ok(()) };
        let naval = card.id.kind == MapUnitKind::Navy;
        self.sprite_icon(root, c"regiment_bg", &card.display.leaders_bg)?;
        self.local(root, c"back_button", Local::CloseLeaders)?;
        self.assign(root, c"noleader_button", page, 0)?;
        for ((key, icon, skill), tip) in [
            (c"sort_button_fire", c"fire_icon", Skill::Fire),
            (c"sort_button_shock", c"shock_icon", Skill::Shock),
            (c"sort_button_maneuver", c"maneuver_icon", Skill::Maneuver),
            (c"sort_button_siege", c"siege_icon", Skill::Siege),
        ]
        .into_iter()
        .zip(&page.headers)
        {
            self.local_tip(root, key, Some(Local::Sort(skill)), tip)?;
            if let Some(icon) = self.w.icon(root, icon)? {
                self.tips.tip(icon.0, tip);
            }
        }
        let can = |index| page.actions.iter().any(|v| v.action == Action::Recruit(index) && v.command.is_some());
        let consort = can(6) && !can(4);
        for (index, name) in [
            c"recruit_general",
            c"recruit_admiral",
            c"recruit_conquistador",
            c"recruit_explorer",
            c"convert_ruler_to_general",
            c"convert_heir_to_general",
            c"convert_consort_to_general",
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(b) = self.w.button(root, name)? {
                let show = match index {
                    1 | 3 => naval,
                    4 => !naval && !consort,
                    6 => !naval && consort,
                    _ => !naval,
                };
                if index >= 4 {
                    self.w.scripted(b.0, show)?;
                } else {
                    self.w.visible(b.0, show)?;
                }
                if show {
                    let choice = page.actions.iter().find(|v| v.action == Action::Recruit(index));
                    self.w.enabled(b, choice.is_some_and(|v| v.enabled && v.command.is_some()))?;
                    if let Some(choice) = choice {
                        self.tips.pair(b.0, &choice.help, &choice.delayed);
                        if choice.enabled && choice.command.is_some() {
                            let request = panels::map_prompts::leader::Request::new(index, Some(card.id)).ok_or("invalid leader choice for unit")?;
                            self.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Recruit(self.actor, request));
                        }
                    }
                } else {
                    let enabled = page.actions.iter().any(|v| v.action == Action::Recruit(index) && v.enabled);
                    self.w.enabled(b, enabled)?;
                }
            }
        }
        let leaders = self.selection.sorted(&page.leaders);
        let rows = self.list(host, root, b"leaderlist", b"leader_entry", leaders.iter().map(|l| (l.id << 1) | u64::from(l.unassigned)))?;
        for (window, l) in rows.into_iter().zip(leaders) {
            let Some(choice) = page.actions.iter().find(|c| matches!(c.action,Action::Assign{leader,..} if leader==l.id)) else { continue };
            if let Some(label) = self.w.row_label(window, c"leader_name")? {
                self.w.text(label, l.name.as_bytes())?;
                self.tips.pair(label.0, &choice.help, &choice.delayed);
            }
            self.leader_icons(window, Some(l), true)?;
            for (key, frame) in [
                (c"leader_fire", l.fire + 1),
                (c"leader_shock", l.shock + 1),
                (c"leader_maneuever", l.maneuver + 1),
                (c"leader_siege", l.siege + 1),
                (c"leader_gender", if l.female { 1 } else { 2 }),
            ] {
                if let Some(icon) = self.w.icon(window, key)? {
                    self.w.frame(FrameTarget::Icon(icon), frame)?;
                    self.tips.pair(icon.0, &choice.help, &choice.delayed);
                }
            }
            if let Some(icon) = self.w.icon(window, c"leader_drill")? {
                self.w.row_scripted(window, icon.0, l.drilling.is_some())?;
                if let Some(tip) = &l.drilling {
                    self.tips.tip(icon.0, tip);
                }
            }
            if l.unassigned {
                if let Some(b) = self.w.button(window, c"leader_entry_button")? {
                    self.sprite(b.0, b"GFX_unitPanel_assign_leader_entry_bg_green")?;
                }
            }
            self.assign(window, c"leader_entry_button", page, l.id)?;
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
                    self.tips.tip(button.0, &b.retreat_help);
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
            self.diplomatic_shield(window, c"shield", s.country, false, None)?;
            self.label(window, c"leader_name", s.leader.as_ref().map_or(&[][..], |l| l.name.as_bytes()))?;
            let t = Totals::of(&s.troops);
            self.label(window, c"morale_label", b.morale_label.as_bytes())?;
            self.bar(window, c"morale", Some(s.morale_percent))?;
            if !b.naval {
                self.label(window, c"maxmorale_value", format!("{:.2}", s.max_morale as f64 / 1000.0))?;
                self.label(window, c"militarytactics_value", format!("{:.1}", s.tactics as f64 / 1000.0))?;
                if let Some(label) = self.w.label(window, c"dicipline_value")? {
                    self.w.text(label, format!("{:.0}%", s.discipline as f64 / 10.0).as_bytes())?;
                    self.tips.tip(label.0, &s.discipline_help);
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
                        self.tips.pair(icon.0, &r.help, &r.delayed);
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
                let mut at = game_string::with_string(self.w.m, key.as_bytes(), |s| self.w.call(gui, window_gui::FIND_ELEMENT, &[gui, s]))?;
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
                    self.tips.pair(at, &r.help, &r.delayed);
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
    fn each_naval_mission_shows_only_its_own_list() {
        assert_eq!(node_list(Mission::Trade), Some(b"tradenodelist".as_slice()));
        for mode in [Mission::Pirates, Mission::Privateer] {
            assert_eq!(node_list(mode), Some(b"privateernodelist".as_slice()));
        }
        for mode in [Mission::Fleet, Mission::Explore, Mission::Hunt, Mission::Retreat] {
            assert_eq!(node_list(mode), None);
        }
    }
    #[test]
    fn node_sorting_keeps_the_fleet_and_preserves_ties_and_node_identity() {
        let fleet = MapUnitId { id: 12, kind: MapUnitKind::Navy };
        let mut selection = Selection { cards: vec![fleet], ..Default::default() };
        selection.apply(&Local::Menu(Some(Mission::Trade)));
        let node = |index, name: &[u8], trader_rank, income_rank, shield_rank, power| MissionNode {
            index,
            location: ProvinceId::new(index as u32).unwrap(),
            name: GameText::from_bytes(name).unwrap(),
            trader_rank,
            income_rank,
            shield_rank,
            power,
            leader: None,
            leader_tip: GameText::empty(),
            trader_frame: 1,
            income_frame: None,
            trader_tip: Tip::default(),
            income_tip: Tip::default(),
            power_tip: Tip::default(),
            power_label: GameText::empty(),
            send_tip: GameText::empty(),
            command: None,
        };
        let nodes = [node(4, b"A", 0, 1, 5, 3), node(5, b"C", 3, 0, 6, 2), node(2, b"B", 0, 2, 7, 4)];
        let order = |s: &Selection| s.node_order.sorted(&nodes).iter().map(|n| n.index).collect::<Vec<_>>();
        assert_eq!(order(&selection), [5, 4, 2]);
        for (column, sorted) in [
            (NodeColumn::Trader, [4, 2, 5]),
            (NodeColumn::Shield, [2, 5, 4]),
            (NodeColumn::Name, [5, 2, 4]),
            (NodeColumn::Income, [2, 4, 5]),
            (NodeColumn::Power, [2, 4, 5]),
            (NodeColumn::Power, [5, 4, 2]),
        ] {
            selection.apply(&Local::SortNodes(column));
            assert_eq!(order(&selection), sorted);
            assert_eq!(selection.mission, Some(Mission::Trade));
            assert_eq!(selection.cards, [fleet]);
        }
        selection.apply(&Local::Menu(Some(Mission::Privateer)));
        assert_eq!(order(&selection), [5, 4, 2]);
        assert_eq!(nodes.each_ref().map(|n| n.index), [4, 5, 2]);
    }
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
        Mission::Templates(_) => windows.keys().copied().find(|k| matches!(k, Mission::Templates(_))).unwrap_or(v),
        Mission::Suppress | Mission::Siege | Mission::Retreat => v,
        _ => Mission::Fleet,
    });
    for (&key, &popup) in windows.iter() {
        let region_dialog = key == Mission::Explore && menu.is_some_and(Mission::selects_region);
        if Some(key) != kind && !region_dialog && w.m.u8(popup + GuiWindow::OPEN)? != 0 {
            w.window(popup, false)?;
            retire(popup);
        }
    }
    let Some(kind) = kind else { return Ok(0) };
    open_picker(w, windows, kind)
}

fn open_picker(w: &WidgetPass<'_>, windows: &mut BTreeMap<Mission, usize>, kind: Mission) -> Result<usize> {
    let name: &[u8] = match kind {
        Mission::Explore => b"naval_explore_window",
        Mission::Templates(_) => b"unit_view_template_list_win",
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum NodeColumn {
    Shield,
    Name,
    #[default]
    Trader,
    Income,
    Power,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(super) struct NodeOrder {
    column: NodeColumn,
    reverse: bool,
}
impl NodeOrder {
    pub(super) fn select(&mut self, column: NodeColumn) {
        self.reverse = self.column == column && !self.reverse;
        self.column = column;
    }

    fn sorted(self, nodes: &[MissionNode]) -> Vec<&MissionNode> {
        let mut rows: Vec<_> = nodes.iter().collect();
        rows.sort_by(|a, b| {
            let order = match self.column {
                NodeColumn::Shield => b.shield_rank.cmp(&a.shield_rank),
                NodeColumn::Name => b.name.cmp(&a.name),
                NodeColumn::Trader => b.trader_rank.cmp(&a.trader_rank),
                NodeColumn::Income => b.income_rank.cmp(&a.income_rank),
                NodeColumn::Power => b.power.cmp(&a.power),
            };
            if self.reverse {
                order.reverse()
            } else {
                order
            }
        });
        rows
    }
}

const NODE_SORTS: [(&CStr, NodeColumn); 5] = [
    (c"sort_shield", NodeColumn::Shield),
    (c"sort_name", NodeColumn::Name),
    (c"sort_trader", NodeColumn::Trader),
    (c"sort_income_indicator", NodeColumn::Income),
    (c"sort_current_power", NodeColumn::Power),
];

fn node_list(mode: Mission) -> Option<&'static [u8]> {
    match mode {
        Mission::Trade => Some(b"tradenodelist"),
        Mission::Privateer | Mission::Pirates => Some(b"privateernodelist"),
        _ => None,
    }
}

impl Paint<'_> {
    fn show_list(&self, host: usize, name: &[u8], show: bool) -> Result<()> {
        let list = self.w.listbox(host, name)?;
        if list != 0 && self.w.m.ptr(list)? == self.w.m.at(classes::LIST_BOX) {
            self.w.visible(list + GuiListBox::ELEMENT, show)?;
        }
        Ok(())
    }

    fn set_trade_node_chrome(&self, root: usize, show: bool) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        for (name, _) in NODE_SORTS {
            if let Some(button) = self.w.button(root, name)? {
                self.w.visible(button.0, show)?;
            }
        }
        if let Some(icon) = self.w.icon(root, c"sort_nothing")? {
            self.w.visible(icon.0, show)?;
        }
        Ok(())
    }

    fn trade_nodes(&mut self, host: &mut Host, root: usize, mode: Mission, list: &[u8], page: &Snapshot) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        self.set_trade_node_chrome(root, true)?;
        for name in [b"tradenodelist".as_slice(), b"privateernodelist"] {
            self.show_list(root, name, list == name)?;
        }
        for (name, column) in NODE_SORTS {
            self.local(root, name, Local::SortNodes(column))?;
        }
        if let Some(button) = self.w.button(root, c"sort_shield")? {
            self.tips.tip(button.0, &page.node_sort_help);
        }
        let nodes = self.selection.node_order.sorted(&page.mission_nodes);
        let rows = self.list(host, root, list, b"tradenode_entry", nodes.iter().map(|n| menu_key((mode, n.index))))?;
        for (row, node) in rows.into_iter().zip(nodes) {
            self.local(row, c"goto_tradenode_button", Local::NodeCenter(node.location))?;
            self.diplomatic_shield(row, c"shield", node.leader, true, Some(&node.leader_tip))?;
            self.label(row, c"location", &node.name)?;
            if let Some(label) = self.w.row_label(row, c"current_power")? {
                self.w.text(label, node.power_label.as_bytes())?;
                self.tips.tip(label.0, &node.power_tip);
            }
            for (name, frame, tip) in
                [(c"trader_mission", Some(node.trader_frame), &node.trader_tip), (c"income_indicator", node.income_frame, &node.income_tip)]
            {
                if let Some(icon) = self.w.icon(row, name)? {
                    self.w.row_scripted(row, icon.0, frame.is_some())?;
                    self.w.set(icon.0, GuiButton::SET_LEFT_CLICK, &[icon.0, 0])?;
                    if let Some(frame) = frame {
                        self.w.frame(FrameTarget::Icon(icon), frame)?;
                        self.tips.tip(icon.0, tip);
                    }
                }
            }
            if let Some(button) = self.w.button(row, c"send_merchant")? {
                self.w.enabled(button, node.command.is_some())?;
                self.tips.tip(button.0, &node.send_tip);
                if let Some(command) = &node.command {
                    self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::SendFleet(self.actor, command.clone()));
                }
            }
        }
        Ok(())
    }

    pub(super) fn menu(&mut self, popup: usize, pickers: &mut BTreeMap<Mission, usize>, host: &mut Host, page: &Snapshot) -> Result<()> {
        let Some(mode) = self.selection.mission else { return Ok(()) };
        if let Mission::Templates(id) = mode {
            self.local(popup, c"close", Local::Menu(None))?;
            let naval = id.kind == MapUnitKind::Navy;
            let choices: Vec<_> = page
                .actions
                .iter()
                .filter_map(|v| match v.action {
                    Action::Template { index, plan } => Some((index, plan, v)),
                    _ => None,
                })
                .collect();
            let rows = self.list(
                host,
                popup,
                b"template_list_box",
                if naval { b"navy_template_list_item" } else { b"army_template_list_item" },
                choices.iter().map(|(index, _, _)| *index as u64),
            )?;
            for (window, (_, plan, choice)) in rows.into_iter().zip(choices) {
                self.label(window, c"unit_name", choice.help.as_bytes())?;
                let labels: &[(&CStr, &str)] = if naval {
                    &[(c"heavy", "big_ship"), (c"light", "light_ship"), (c"galley", "galley"), (c"transport", "transport")]
                } else {
                    &[(c"inf", "infantry"), (c"cav", "cavalry"), (c"art", "artillery")]
                };
                for ((key, icon), count) in labels.iter().zip(plan.counts) {
                    self.label(window, key, [count.to_string().as_bytes(), b" \xa3", icon.as_bytes(), b"_icon_small\xa3"].concat())?;
                }
                if let Some(button) = self.w.button(window, c"build_button")? {
                    self.w.enabled(button, choice.enabled)?;
                    self.tips.pair(button.0, &choice.help, &choice.delayed);
                    if let Some(cmd) = &choice.command {
                        self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Template(self.actor, cmd.clone()));
                    }
                }
            }
            return Ok(());
        }
        let areas = matches!(mode, Mission::Suppress | Mission::Siege);
        let (list, template, button): (&[u8], &[u8], &CStr) = if areas {
            let action = if page.actions.iter().any(|a| a.action == Action::Stop(mode)) { Action::Stop(mode) } else { Action::Apply(mode) };
            self.action(popup, c"accept_button", &page.actions, action)?;
            self.local(popup, c"cancel_button", Local::Menu(None))?;
            self.label(popup, c"click_map_text", b"")?;
            (b"arealist", if mode == Mission::Siege { b"carpet_item" } else { b"area_item" }, c"button")
        } else {
            self.local(popup, c"close", Local::Menu((!matches!(mode, Mission::Fleet | Mission::Retreat)).then_some(Mission::Fleet)))?;
            let nodes = self.w.subwindow(popup, b"tradenodelists")?;
            let list = node_list(mode);
            self.show_list(popup, b"mission_listbox", list.is_none() && !mode.selects_region())?;
            self.w.window(nodes, true)?;
            if let Some(list) = list {
                return self.trade_nodes(host, nodes, mode, list, page);
            }
            if nodes != 0 {
                for name in [b"tradenodelist".as_slice(), b"privateernodelist"] {
                    self.show_list(nodes, name, false)?;
                }
                self.set_trade_node_chrome(nodes, false)?;
            }
            if mode.selects_region() {
                if let Some(dialog) = page.mission_dialog.as_deref() {
                    self.regions(pickers, host, nodes, dialog)?;
                }
                return Ok(());
            }
            (b"mission_listbox", b"select_mission_entry", c"select_button")
        };
        let choices: Vec<_> = page
            .actions
            .iter()
            .filter_map(|c| {
                Some((
                    match c.action {
                        Action::Retreat { unit, destination } => menu_key((unit, destination)),
                        Action::Pick(m) => menu_key(m),
                        Action::Target(m, n) => menu_key((m, n)),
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
                self.tips.pair(b.0, &choice.help, &choice.delayed);
            }
            match choice.action {
                Action::Area(i) => self.local(row, button, Local::Area(i))?,
                Action::Pick(_) | Action::Target(Mission::Fleet, _) => self.fleet_choice(row, choice)?,
                _ => self.action(row, button, &page.actions, choice.action)?,
            }
        }
        Ok(())
    }
}

fn menu_key(id: impl std::hash::Hash) -> u64 {
    std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(), id)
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

fn reorg_band_visible(index: usize, special: usize, flagship_or_stolen: bool) -> bool {
    index == special && !(index == 0 && flagship_or_stolen)
}

#[test]
fn reorg_bands_hide_default_banner_only_for_flagships() {
    assert!(reorg_band_visible(0, 0, false));
    assert!(!reorg_band_visible(0, 0, true));
    assert!(!reorg_band_visible(19, 0, false));
    assert!(reorg_band_visible(19, 19, false));
    assert!(reorg_band_visible(19, 19, true));
}

fn replace_key(t: &GameText, key: &[u8]) -> Result<GameText> {
    let mut input = t.as_bytes();
    let mut bytes = Vec::new();
    while let Some(i) = input.windows(5).position(|v| v == b"$KEY$") {
        bytes.extend(&input[..i]);
        bytes.extend(key);
        input = &input[i + 5..];
    }
    bytes.extend(input);
    GameText::from_bytes(bytes).map_err(|_| "unit shortcut text exceeds capacity".into())
}
