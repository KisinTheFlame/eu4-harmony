use super::*;

impl View<'_, '_> {
    pub(super) fn card(&mut self, c: &Card, page: &Snapshot, selection: &Selection) -> Result<()> {
        let naval = c.id.kind == MapUnitKind::Navy;
        let company = c.company;
        let d = &c.display;
        self.name(c"unitname", Target::Unit(c.id), &c.name)?;
        self.sprite_icon(c"unitpanel_bg_pc", &d.card_bg)?;

        let level = !d.level.is_empty();
        self.paint(IconNode::new(c"army_professionalism_level", level.then_some(&d.level_tip)).show(Scripted(level)), |w, icon| {
            if level {
                sprite(w, icon.0, d.level.as_bytes())?;
            }
            Ok(())
        })?;
        if let Some(mut cargo) = self.subwindow(b"embarked_unit", Some(naval && !d.cargo.is_empty()))? {
            cargo.value(c"free_count", true, &d.free, &d.free_tip)?;
            cargo.value(c"regiment_count", true, &d.embarked, &d.embarked_tip)?;

            cargo.marker(c"icon_army", true, &d.embarked_tip)?;
            for key in [c"button_embarked", c"button_embarked2"] {
                cargo.local_tip(key, Some(Local::Cargo(c.id, d.cargo.clone())), &d.embarked_tip)?;
            }
        }
        let drilling = c.yellow_morale;
        for (key, percent, tip) in [
            (c"unit_morale", (!drilling).then_some(c.morale), &d.morale_tip),
            (c"unit_morale_yellow", drilling.then_some(c.morale), &d.morale_tip),
            (c"unit_drill", c.drill, &d.drill_tip),
        ] {
            self.image(IconNode::new(key, tip).show(Element(percent.is_some())).frame(percent.map(|v| v.clamp(0, 100))))?;
        }
        self.local_tip(c"leader_button", d.may_choose.then_some(Local::OpenLeaders(c.id)), &c.leader_tip)?;
        self.value(c"unitleader", true, c.leader.as_ref().map_or(&page.no_leader, |l| &l.name), &c.leader_tip)?;

        self.image(IconNode::new(c"no_leader_glow_button", c.leader.is_none().then_some(&c.leader_tip)).show(Scripted(c.leader.is_none() && d.may_choose)))?;
        self.leader_icons(c.leader.as_ref(), false)?;
        for (label, icon, show, value, tip) in [
            (c"mercenary_manpower", c"mercenary_manpower_icon", company, &d.company, &d.company_tip),
            (c"unitattrition", c"unit_attrition_icon", true, &d.attrition, &d.attrition_tip),
            (c"loot_capability", c"loot_capability_icon", !naval, &d.loot, &d.loot_tip),
            (c"siege_capability", c"siege_capability_icon", !naval, &d.siege, &d.siege_tip),
            (c"blockade_capacity", c"blockade_icon", naval, &d.blockade, &d.blockade_tip),
        ] {
            self.value(label, show, value, tip)?;

            self.marker(icon, show, tip)?;
        }
        self.value(c"unitlocation", true, &d.location, &d.location_tip)?;
        self.value(c"unitstrength_land", !naval, &d.strength, &d.strength_tip)?;
        self.value(c"unitstrength_ship", naval, &d.strength, &d.strength_tip)?;
        let empty = Tip::default();
        for (key, show, tip) in [
            (c"unit_drill_frame", c.drill.is_some(), &d.drill_tip),
            (c"navy_seperate", naval, &empty),
            (c"unit_low_morale_icon", d.low, &d.low_tip),
            (c"unit_exile_icon", c.exiled, &d.exile_tip),
            (c"unit_shattered_retreat_icon", d.shattered, &d.shattered_tip),
            (c"movement_locked", c.locked, &empty),
            (c"unit_naming_icon", d.naming, &empty),
            (c"conform_to_template_glow", selection.conforming == Some(c.id), &empty),
        ] {
            self.marker(key, show, tip)?;
        }
        self.icon(c"unit_destination", Some(d.destination_frame), &d.destination_tip)?;
        let embarked = c.choices.iter().find(|a| a.action == Action::Embark && a.active);

        self.marker(c"connected_overlay", embarked.is_some(), embarked.map(help))?;
        for (name, show) in [(b"land_units".as_slice(), !naval), (b"naval_units", naval)] {
            if let Some(mut group) = self.subwindow(name, Some(show))? {
                for (index, kind) in d.categories.iter().enumerate() {
                    group.text([c"unit1_count", c"unit2_count", c"unit3_count", c"unit4_count"][index], kind.composition.as_bytes())?;
                    let key = [c"unit1_type", c"unit2_type", c"unit3_type", c"unit4_type"][index];

                    let Some(button) = group.widgets().button(group.window().addr(), key)? else { continue };
                    let id = DisplayedObjectId::from_addr(button.0);
                    let action = Action::DetachKind(index + if naval { 3 } else { 0 });
                    if let Some(choice) = c.choices.iter().find(|a| a.action == action) {
                        let mut shortcut = crate::host().read_element_shortcut_key(group.memory(), id)?;
                        if shortcut.is_empty() {
                            shortcut.push(b"ZXCV"[index]);
                        }
                        shortcut.make_ascii_uppercase();
                        let delayed = replace_key(&choice.delayed, &shortcut)?;

                        let intent = choice.command.as_ref().map_or(Intent::Local(Local::Ignore), |cmd| Intent::Order(group.actor(), cmd.clone()));

                        let click = if naval { Click::Bound(intent) } else { Click::Action { enabled: !d.shattered && !c.locked, intent } };
                        group.button_at(button, ButtonNode::new(key, click, (&choice.help, &delayed)), |_, _| Ok(()))?;
                    }
                }
            }
        }
        let select = if page.cards.len() > 1 { &page.select_unit } else { &page.center_unit };

        let action = if page.cards.len() == 1 { Local::Cycle(c.id, Some(c.id)) } else { Local::Units(UnitSelection::Select(c.id)) };
        self.paint_button(ButtonNode::local(c"select_army_button", action, select), |w, b| {
            game_string::with_string(w.m, page.caption.as_bytes(), |s| w.set(b.0, 0x290, &[b.0, s, 0]))
        })?;
        self.local_tip(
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
            let scripted = matches!(action, Action::Split | Action::ConformToTemplate | Action::DetachSiege);
            let choice = c.choices.iter().find(|a| a.action == action);
            let show = !(scripted && company) && choice.is_some();

            let local = (show && action == Action::ConformToTemplate).then_some(Local::Conform(c.id));
            let mut node = order(self.actor(), name, choice, local).show(if scripted { Scripted(show) } else { Element(show) });
            node.keep_receiver = !matches!(action, Action::DetachDamaged | Action::DetachSiege);
            self.button(node)?;
        }
        self.button(order(self.actor(), c"disbandbutton", c.choices.iter().find(|v| v.action == Action::Disband), None)).map(drop)
    }

    fn controls(&mut self, c: &Card, selection: &Selection) -> Result<()> {
        use Action::*;
        let naval = c.id.kind == MapUnitKind::Navy;
        let find = |action| c.choices.iter().find(|v| v.action == action);

        if let Some(choice) = find(NewUnit) {
            let intent = choice.command.clone().map(|cmd| Intent::Create(self.actor(), c.id, cmd));
            self.button(ButtonNode::new(c"reorganize_units_button", click(choice.enabled, intent), help(choice)))?;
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

            let local = match action {
                Rebel => Some(Local::Menu(Some(Mission::Suppress))),
                Carpet => Some(Local::Menu(Some(Mission::Siege))),
                GotoSiege => Some(Local::GotoSiege),
                Next | Previous => Some(Local::Cycle(c.id, if action == Next { c.next } else { c.previous })),
                Settings => Some(Local::Settings),
                FleetMenu => Some(Local::Menu(Some(Mission::Fleet))),
                _ => None,
            };

            let frame = c.display.menu_frame.filter(|_| action == FleetMenu);
            let visibility = match frame {
                Some(n) => Scripted(show && n > 0),
                None if action == Carpet => Scripted(show),
                None => Element(show),
            };
            let mut node = if action == Settings && selection.naval_missions_open() {
                ButtonNode::new(name, Click::Decorative { enabled: false }, choice.map(help))
            } else {
                order(self.actor(), name, choice, local)
            }
            .show(visibility);
            node.keep_receiver = show;
            if !matches!(action, LandExplore | Rebel | Carpet | HomeAtWar | Patrol | Evade | DetachObsolete | DetachSpecial | FleetMenu | Settings) {
                node.hidden = HiddenEnablement::Sync(choice.is_some_and(|v| v.enabled));
            }
            self.paint_button(node, |w, b| {
                if let Some(n) = frame.filter(|n| *n > 0) {
                    w.frame(FrameTarget::Button(b), n)?;
                }
                Ok(())
            })?;
            if let Some(glow) = glow {
                self.paint(IconNode::new(glow, TipSpec::Empty).show(Element(show && choice.is_some_and(|c| c.active))), |w, i| {
                    if action == Carpet {
                        w.scripted(i.0, show)?;
                    }
                    Ok(())
                })?;
            }
        }
        self.value(c"rebel_suppression", suppress, &c.display.suppression, &c.display.suppression_tip)?;
        self.marker(c"rebel_suppression_icon", suppress, &c.display.suppression_tip)?;
        if let Some(mut settings) = self.subwindow(b"mission_settings_win", Some(naval && selection.panel.is_open(Panel::Settings)))? {
            settings.local(c"close", Local::Settings, TipSpec::Empty)?;
            for (key, label, action) in [(c"repair_value", c"repair_label", Repair), (c"aggressiveness_value", c"aggressiveness_label", Aggression)] {
                if let Some(choice) = find(action) {
                    settings.text(key, choice.help.as_bytes())?;
                    for name in [key, label] {
                        settings.field(LabelNode::new(name, None, &choice.delayed))?;
                    }
                }
            }
            for (index, name) in [c"repair_up", c"repair_down", c"aggressiveness_up", c"aggressiveness_down"].into_iter().enumerate() {
                if let Some(choice) = c.choices.iter().find(|v| matches!(v.action,Adjust{index:j,..}if j==index)) {
                    let mut node = order(settings.actor(), name, Some(choice), None);
                    if let Some(setting) = find(if index < 2 { Repair } else { Aggression }).filter(|s| !s.delayed.is_empty()) {
                        node = node.tip(&setting.delayed);
                    }
                    settings.button(node)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn single(&mut self, c: &Card, selection: &Selection) -> Result<()> {
        let naval = c.id.kind == MapUnitKind::Navy;
        let d = &c.display;
        self.sprite_icon(c"regiment_bg", &d.single_bg)?;
        for (index, key) in
            [c"lu_unit_type_1", c"lu_unit_type_2", c"lu_unit_type_3", c"nu_unit_type_1", c"nu_unit_type_2", c"nu_unit_type_3", c"nu_unit_type_4"]
                .into_iter()
                .enumerate()
        {
            let show = (index >= 3) == naval;
            let cat = show.then(|| &d.categories[if naval { index - 3 } else { index }]);

            self.icon(key, show.then_some(index as i32 + 1), cat.map(|c| &c.tip))?;
            for suffix in ["_count", "_value"] {
                if index >= 3 && suffix == "_value" {
                    continue;
                }
                let name = std::ffi::CString::new([key.to_bytes(), suffix.as_bytes()].concat()).unwrap();

                self.optional_label(&name, cat.map(|category| if suffix == "_count" { &category.count } else { &category.value }), cat.map(|c| &c.tip))?;
            }
        }
        for key in [c"nu_top_slots_bg", c"ship_load_capacity_bg"] {
            self.marker(key, naval, &GameText::empty())?;
        }

        self.image(IconNode::new(c"sailor_maintenance", &d.sailors_tip).show(Scripted(naval)))?;
        self.value(c"load_capacity", naval, &d.load, &d.embarked_tip)?;
        self.value(c"mission_desc", true, &d.mission, &d.mission_tip)?;

        let frame = (d.mission_frame != 0).then_some(d.mission_frame);
        self.image(IconNode::new(c"mission_icon", frame.map(|_| &d.mission_tip)).show(Scripted(frame.is_some())).frame(frame))?;
        self.controls(c, selection)?;
        let show = !(naval && selection.naval_missions_open());
        self.list_visible(ListSpec::list(b"subunitlist"), show)?;
        if !show {
            return Ok(());
        }
        self.list(b"subunitlist", b"subunit_entry", c.rows.iter().map(|r| r.id as usize), |v, i| {
            let row = &c.rows[i];
            v.name(c"subunit_name", Target::Subunit(c.id, row.id), &row.name)?;
            let edit = functions::FIND_EDIT_BOX.call(v.memory(), [v.window().addr(), c"subunit_name".as_ptr() as usize])?;
            let tip = (&row.help, &row.delayed);
            v.element_tip(DisplayedObjectId::from_addr(edit), tip);
            let company = c.company;
            let mut band = |key: &CStr, show: bool| v.image(IconNode::new(key, show.then_some(tip)).show(RowScripted(show)));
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
                v.image(IconNode::new(key, row.flagship.then_some(&row.flagship_tip)).show(RowScripted(row.flagship)))?;
            }
            for (index, key) in [c"modification_1", c"modification_2", c"modification_3", c"modification_4", c"modification_5"].into_iter().enumerate() {
                let item = row.modifications.get(index);
                v.paint(IconNode::new(key, item.map(|x| &x.tip)).show(RowScripted(item.is_some())), |w, i| {
                    if let Some(item) = item {
                        sprite(w, i.0, item.texture.as_bytes())?;
                    }
                    Ok(())
                })?;
            }
            v.drill(row)?;
            for (key, value) in [(c"subunit_type", &row.model), (c"subunit_amount", &row.amount)] {
                v.field(LabelNode::new(key, Some(value.as_bytes()), tip).row())?;
            }
            v.image(IconNode::new(c"icon_type", tip).frame(Some(row.kind as i32 + 1)))?;
            Ok(())
        })
    }
    pub(super) fn drill(&mut self, row: &Subunit) -> Result<()> {
        for key in [c"subunit_drill", c"subunit_drill_frame"] {
            let frame = row.drill.filter(|_| key == c"subunit_drill").map(|d| d.clamp(0, 100));
            self.image(IconNode::new(key, row.drill.map(|_| &row.drill_tip)).show(RowScripted(row.drill.is_some())).frame(frame))?;
        }
        Ok(())
    }
    pub(super) fn attachments(&mut self, card: &Card, choices: &[Choice], selection: &Selection) -> Result<()> {
        let attached = choices.iter().any(|a| a.action == Action::Detach);

        let available = self.subwindow(b"attach_unit_window", None)?.is_some();
        let offered = choices.iter().any(|a| a.action == Action::ChooseAttachment && a.enabled);
        for (name, show, action) in [(c"attach_unit_button", !attached, Action::ChooseAttachment), (c"detach_unit_button", attached, Action::Detach)] {
            let choice = choices.iter().find(|c| c.action == action);
            let node = if action == Action::ChooseAttachment {
                let enabled = offered && available;
                ButtonNode::new(name, click(enabled, enabled.then_some(Intent::Local(Local::Attachment(card.id)))), choice.map(help))
            } else {
                order(self.actor(), name, choice, None)
            };
            self.button(node.show(Element(show)))?;
        }
        let Some(mut panel) = self.subwindow(b"attach_unit_window", Some(selection.panel.is_open(Panel::Attachment) && offered))? else { return Ok(()) };
        let targets: Vec<_> = choices
            .iter()
            .filter_map(|a| match a.action {
                Action::Attach { target, country } => Some((target, country, a)),
                _ => None,
            })
            .collect();

        panel.list(b"list", b"attachable_army_entry", targets.iter().map(|t| t.0 as usize), |row, i| {
            let (_, country, choice) = targets[i];
            row.text(c"name", choice.help.as_bytes())?;
            row.diplomatic_shield(c"country", Some(country), true, None)?;
            row.button(order(row.actor(), c"background", Some(choice), None))?;
            Ok(())
        })
    }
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
