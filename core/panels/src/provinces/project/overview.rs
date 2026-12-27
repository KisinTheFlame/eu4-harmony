use super::*;

impl Pass<'_, '_> {
    pub(super) fn icon(&mut self, root: usize, name: &CStr, show: bool, frame: Option<i32>) -> Result<()> {
        if root != 0 {
            self.at(root).image(IconNode::new(name, TipSpec::Empty).show(Visibility::Scripted(show)).frame(frame.filter(|_| show)))?;
        }
        Ok(())
    }
    pub(super) fn button_visible(&mut self, root: usize, name: &CStr, show: bool) -> Result<()> {
        self.at(root).button(ButtonNode::new(name, Click::Inactive, TipSpec::Empty).show(Visibility::Scripted(show)))?;
        Ok(())
    }
    pub(super) fn offer(&mut self, root: usize, name: &CStr, show: bool, kind: Action) -> Result<()> {
        let node = choice_node(self.page, name, kind)?.show(Visibility::Scripted(show));
        self.at(root).button(node)?;
        Ok(())
    }
    pub(super) fn offer_disabling(&mut self, root: usize, name: &CStr, show: bool, kind: Action) -> Result<()> {
        let node = choice_node(self.page, name, kind)?.show(Visibility::Scripted(show)).hidden(HiddenEnablement::ForceDisabled);
        self.at(root).button(node)?;
        Ok(())
    }
    pub(super) fn state_buttons(&mut self, root: usize) -> Result<()> {
        if root == 0 {
            return Ok(());
        }
        let data = &self.page.overview;
        self.icon(root, c"is_state", data.state, None)?;
        self.icon(root, c"is_territory", !data.state, None)?;
        self.offer_disabling(root, c"make_state", !data.state, Action::State)?;
        self.offer_disabling(root, c"abandon_state", data.state, Action::Territory)?;
        self.offer(root, c"concentrate_development", data.state_tools, Action::Concentrate)?;
        self.offer(root, c"centralize_state", data.state_tools, Action::Centralize)
    }
    pub(super) fn right_diplomacy(&mut self, button: usize, tag: panels::Tag, enabled: bool) -> Result<()> {
        self.w.set(button, scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[button, usize::from(enabled)])?;
        if enabled {
            self.outputs.right_clicks.insert(DisplayedObjectId::from_addr(button), RightClick::Diplomacy(tag));
        }
        Ok(())
    }
    // Client selection and occupation transfer have their own left-click
    // commands. Right click still goes to the country displayed on the row.
    pub(super) fn selection_shield(&mut self, root: usize, name: &CStr, tag: panels::Tag) -> Result<()> {
        self.project_shield(root, name, tag, ShieldAction::Selection)
    }
    pub(super) fn diplomatic_shield(&mut self, root: usize, name: &CStr, tag: panels::Tag) -> Result<()> {
        self.project_shield(root, name, tag, ShieldAction::Diplomacy)
    }
    pub(super) fn project_shield(&mut self, root: usize, name: &CStr, tag: panels::Tag, action: ShieldAction) -> Result<()> {
        let Some(button) = self.w.button(root, name)? else { return Ok(()) };
        let visible = tag.valid() && self.w.country_shield(self.scope.idler().addr(), button, tag, true)?;
        if !visible {
            self.w.visible(button.0, false)?;
        }
        let enabled = visible && !matches!(action, ShieldAction::Inactive) && tag.normal();
        self.right_diplomacy(button.0, tag, enabled)?;
        if !matches!(action, ShieldAction::Selection) {
            let click = if enabled { Click::Action { enabled, intent: Intent::Local(Local::Diplomacy(tag)) } } else { Click::Decorative { enabled } };
            self.scope.button_at(button, ButtonNode::new(name, click, TipSpec::Empty), |_, _| Ok(()))?;
        }
        Ok(())
    }
    pub(super) fn overview(&mut self, host: &mut Display, root: usize) -> Result<()> {
        let data = &self.page.overview;
        let local = host.local;
        let free = !local.cultures && local.recruit.is_closed();
        for (name, show) in [
            (c"tax_base_icon", false),
            (c"prod_base_icon", false),
            (c"mp_base_icon", false),
            (c"improve_icon", true),
            (c"loot_progress", free),
            (c"loot_icon", free),
            (c"loot_progress_frame", free),
            (c"devastation_icon", free),
            (c"bad_religion_icon", data.bad_religion),
            (c"province_religious_conversion_progress", data.conversion),
            (c"province_view_fort_nr_bg", !value(self.page, Fort).is_empty()),
            (c"maintenance_icon", data.maintenance.is_some()),
            (c"maintenance_lock_icon", data.maintenance.is_some()),
            (c"tradepost_allready_present", data.trade_post == Some(true)),
            (c"no_building_fort", !data.fort),
        ] {
            self.icon(root, name, show, None)?;
        }
        for (name, show) in [(c"improve_value", true), (c"devastation_value", free)] {
            self.at(root).field(LabelNode::new(name, None, TipSpec::Empty).show(Visibility::Scripted(show)))?;
        }
        self.values(
            root,
            &[
                (c"improve_value", ImproveCost),
                (c"tax_value", TaxIncome),
                (c"production_value", ProductionIncome),
                (c"total_value", TotalIncome),
                (c"attrition_value", Attrition),
                (c"defensiveness_value", Defense),
                (c"warscore_value", WarScore),
            ],
        )?;
        self.icon(root, c"religion_icon", true, Some(data.religion))?;
        self.icon(root, c"latent_resource_icon", data.latent.is_some(), data.latent)?;
        self.fort_sprite(root, data.fort)?;
        self.icon(root, c"building_fort", data.fort, None)?;
        if let Some(tag) = data.trade_leader {
            self.diplomatic_shield(root, c"trade_shield", tag)?;
        } else {
            self.button_visible(root, c"trade_shield", false)?;
        }
        self.mechanics(root)?;
        self.clients(host, root)?;
        self.offer(root, c"settle_tribe_button", data.settle.is_some(), Action::Settle)?;
        self.military(host, root)?;
        let queue = self.show(root, b"queue_window", data.queue)?;
        self.values(queue, &[(c"land_amount", LandQueue), (c"naval_amount", NavalQueue)])?;
        self.icon_tip(queue, c"land_amount_icon", LandQueue)?;
        self.icon_tip(queue, c"naval_amount_icon", NavalQueue)?;
        let foreign = self.show(root, b"foreign_province_window", self.page.owner != self.page.actor)?;
        if foreign != 0 {
            self.foreign(foreign)?;
        }
        Ok(())
    }
    fn mechanics(&mut self, root: usize) -> Result<()> {
        let data = &self.page.overview;
        let own = self.page.actor == self.page.owner;
        self.offer_disabling(root, c"raze_button", data.raze, Action::Raze)?;
        self.offer(root, c"tradepost_button", data.trade_post.is_some(), Action::TradePost)?;
        self.offer(root, c"add_core_button", data.core, Action::Core)?;
        self.offer(root, c"abandon_core_button", data.abandon, Action::Abandon)?;
        self.offer(root, c"claim_province_button", !data.core && !data.abandon, Action::Claim)?;
        self.button_visible(root, c"return_province_button", data.returnable)?;
        if let Some(c) = self.page.choices.iter().find(|c| matches!(c.action, Action::Return(_))) {
            self.choice(root, c"return_province_button", c.action)?;
        }
        self.offer(root, c"trading_city_button", data.trading_city.is_some(), Action::TradingCity)?;
        self.at(root).button(
            ButtonNode::new(c"client_state_button", Click::Decorative { enabled: data.client_allowed }, TipSpec::Empty).show(Visibility::Scripted(data.client)),
        )?;
        for (button, icon, member, kind) in [
            (c"hre_button", c"hre_icon", data.empire, Action::Empire(data.empire == Some(true))),
            (c"trade_company_button", c"trade_company_icon", data.company, Action::Company(data.company == Some(true))),
        ] {
            self.icon(root, icon, !own && member.is_some(), member.map(|yes| if yes { 1 } else { 2 }))?;
            let mut node = choice_node(self.page, button, kind)?.show(Visibility::Scripted(own && member.is_some()));
            node.frame = member.filter(|_| own).map(|yes| if yes { 4 } else { 3 });
            self.at(root).button(node)?;
        }
        Ok(())
    }
    fn military(&mut self, host: &mut Display, root: usize) -> Result<()> {
        let data = &self.page.overview;
        for (name, lock) in [(c"fort_maintenance_checkbox", false), (c"fort_maintenance_lock_checkbox", true)] {
            // Both fort check marks are frames on ordinary buttons.
            if let Some(mode) = data.maintenance {
                let checked = if lock { mode == 0 } else { mode != 2 };
                let action = if lock { Action::LockFort(mode) } else { Action::Mothball(mode == 2) };
                let node = choice_node(self.page, name, action)?.show(Visibility::Scripted(true)).frame(if checked { 2 } else { 1 });
                self.at(root).button(node)?;
            } else {
                self.button_visible(root, name, false)?;
            }
        }
        let siege = local_click(data.siege.then_some(Local::Siege(self.page.province)));
        self.at(root).button(ButtonNode::new(c"open_siege_window", siege, TipSpec::Empty))?;
        let peaceful = self.page.controller == self.page.owner;
        for (name, mode, field, allowed, show) in [
            (c"build_landunit_button", Recruitment::Army, RecruitArmy, data.army, peaceful),
            (c"build_merc_button", Recruitment::Mercenaries, HireMercenaries, data.mercenaries, peaceful || self.page.controller == self.page.actor),
            (c"build_navy_button", Recruitment::Navy, BuildNavy, data.navy, peaceful),
        ] {
            let node = ButtonNode::new(name, local_click(allowed.then_some(Local::Recruit(mode))), explanation(self.page, field))
                .show(Visibility::Scripted(show))
                .hidden(HiddenEnablement::Sync(allowed));
            self.at(root).button(node)?;
        }
        for (name, mode) in [(b"build_army_view".as_slice(), Recruitment::Army), (b"build_navy_view", Recruitment::Navy)] {
            let navy = mode == Recruitment::Navy;
            let allowed = if navy { data.navy } else { data.army };
            let open = allowed && !host.local.state && host.local.recruit.is_open(mode);
            let at = self.child(root, name)?;
            let view = if open {
                self.w.window(at, true)?;
                at
            } else {
                self.w.hide_root(at)?;
                0
            };
            if view != 0 {
                self.local(view, c"back_button", Local::Recruit(mode))?;
                self.recruit_panel(view, navy)?;
            }
        }
        let select = c"select_allied_objective";
        let click = local_click((data.objective == Some(true)).then_some(Local::Objectives));
        let title = value(self.page, Objective);
        self.at(root).paint_button(ButtonNode::new(select, click, TipSpec::Empty).show(Visibility::Scripted(data.objective.is_some())), |w, b| {
            if data.objective.is_some() {
                caption(w, b.0, title)?;
            }
            Ok(())
        })?;
        let list = self.show(root, b"allied_objectives_list", host.local.objectives && data.objective == Some(true))?;
        if list != 0 {
            let choices = self
                .page
                .choices
                .iter()
                .filter_map(|c| if let Action::AlliedObjective(tag) = c.action { Some((tag.0, c.action)) } else { None })
                .collect::<Vec<_>>();
            let keys = choices.iter().map(|v| v.0).collect::<Vec<_>>();
            self.list(list, b"list", b"allied_objective_country", &keys, |pass, _, i| {
                let action = choices[i].1;
                let node = choice_node(pass.page, c"select_button", action)?;
                pass.scope.paint_button(node, |w, b| {
                    if let Some(c) = pass.page.choices.iter().find(|c| c.action == action && !c.tip.is_empty()) {
                        caption(w, b.0, c.tip.as_bytes().split(|&b| b == b'\n').next().unwrap_or_default())?;
                    }
                    Ok(())
                })?;
                Ok(())
            })?;
        }
        Ok(())
    }
    fn foreign(&mut self, root: usize) -> Result<()> {
        let data = &self.page.overview;
        self.diplomatic_shield(root, c"shield", self.page.owner)?;
        if let Some(button) = self.w.button(root, c"shield")? {
            if self.w.m.u8(button.0 + GuiElement::VISIBLE)? != 0 {
                self.button_tip(button.0, ForeignName);
            }
        }
        let templates = vec![b"foreignviewview_diplistitem".as_slice(); self.page.statuses.len()];
        let at = self.w.overlapping_box(root, c"diplostatus_box")?;
        if at != 0 {
            self.overlap(root, c"diplostatus_box", &templates, |pass, _, i| {
                let item = &pass.page.statuses[i];
                pass.scope.paint(IconNode::new(c"icon", &item.tip).show(Visibility::Scripted(true)), |w, icon| {
                    geography::sprite_if_changed(w, icon.0, item.sprite.as_bytes())
                })?;
                Ok(())
            })?;
            self.w.set(at, overlapping::FORMAT, &[at])?;
            self.w.visible(at, true)?;
        }
        // The diplomacy button uses only the text supplied by the .gui.
        self.local(root, c"button_diploaction", Local::Diplomacy(self.page.owner))?;
        self.values(root, &[(c"country_name", ForeignName), (c"opinion_box", Opinion), (c"miltech_value", MilitaryTech)])?;
        self.icon(root, c"government_type_icon", true, Some(data.government))?;
        self.icon_tip(root, c"government_type_icon", ForeignGovernment)?;
        self.icon_tip(root, c"miltech_icon", MilitaryTech)?;
        self.icon(root, c"foreign_attitude_icons_strip", data.attitude.is_some(), data.attitude)?;
        if data.attitude.is_some() {
            self.icon_tip(root, c"foreign_attitude_icons_strip", ForeignAttitude)?;
        }
        let active = data.integration.as_ref();
        self.icon(root, c"integrate_icon", active.is_some_and(|v| v.integrating), None)?;
        self.icon(root, c"annex_icon", active.is_some_and(|v| !v.integrating), None)?;
        self.icon(root, c"integrate_annex_progress_frame", active.is_some(), None)?;
        if let Some(progress) = active {
            self.icon_tip(root, if progress.integrating { c"integrate_icon" } else { c"annex_icon" }, ForeignSubject)?;
            self.icon_tip(root, c"integrate_annex_progress_frame", ForeignProgress)?;
        }
        let tip = active.and_then(|_| explanation(self.page, ForeignProgress));
        self.at(root)
            .image(IconNode::new(c"integrate_annex_progress", tip).show(Visibility::Scripted(active.is_some())).progress(active.map(|p| p.percent)))?;
        self.offer(root, c"cancel_integrate_annex_button", active.is_some(), Action::StopIntegration(active.is_some_and(|v| v.integrating)))?;
        Ok(())
    }
}
