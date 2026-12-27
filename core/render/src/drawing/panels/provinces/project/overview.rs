use super::*;
use panels::widgets::FrameTarget;

impl Pass<'_> {
    pub(super) fn caption(&self, at: usize, field: Field) -> Result<()> {
        game_string::with_string(self.w.m, value(self.page, field), |s| self.w.set(at, ROW_CAPTION, &[at, s, 0]))
    }
    pub(super) fn icon(&self, root: usize, name: &CStr, show: bool, frame: Option<i32>) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            self.w.scripted(icon.0, show)?;
            if let Some(frame) = frame.filter(|_| show) {
                self.w.frame(FrameTarget::Icon(icon), frame)?;
            }
        }
        Ok(())
    }
    pub(super) fn button_visible(&self, root: usize, name: &CStr, show: bool) -> Result<()> {
        if let Some(b) = self.w.button(root, name)? {
            self.w.scripted(b.0, show)?;
        }
        Ok(())
    }
    pub(super) fn offer(&mut self, root: usize, name: &CStr, show: bool, kind: Action) -> Result<()> {
        self.button_visible(root, name, show)?;
        if show {
            self.choice(root, name, kind, false)?;
        }
        Ok(())
    }
    pub(super) fn offer_disabling(&mut self, root: usize, name: &CStr, show: bool, kind: Action) -> Result<()> {
        self.offer(root, name, show, kind)?;
        if !show {
            if let Some(b) = self.w.button(root, name)? {
                self.w.enabled(b, false)?;
            }
        }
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
            self.right_clicks.insert(DisplayedObjectId::from_addr(button), RightClick::Diplomacy(tag));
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
        let visible = tag.valid() && self.w.country_shield(self.idler, button, tag, true)?;
        if !visible {
            self.w.visible(button.0, false)?;
        }
        let enabled = visible && !matches!(action, ShieldAction::Inactive) && tag.normal();
        self.right_diplomacy(button.0, tag, enabled)?;
        if !matches!(action, ShieldAction::Selection) {
            self.w.enabled(button, enabled)?;
            if enabled {
                self.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Diplomacy(tag)));
            }
        }
        Ok(())
    }
    pub(super) fn overview(&mut self, host: &mut Host, root: usize) -> Result<()> {
        let data = &self.page.overview;
        let local = host.local;
        let free = !local.cultures && local.recruit.is_none();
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
            if let Some(label) = self.w.label(root, name)? {
                self.w.scripted(label.0, show)?;
            }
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
            self.foreign(host, foreign)?;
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
            self.choice(root, c"return_province_button", c.action, false)?;
        }
        self.offer(root, c"trading_city_button", data.trading_city.is_some(), Action::TradingCity)?;
        if let Some(b) = self.w.button(root, c"client_state_button")? {
            self.w.scripted(b.0, data.client)?;
            if data.client {
                self.w.enabled(b, data.client_allowed)?;
            }
        }
        for (button, icon, member, kind) in [
            (c"hre_button", c"hre_icon", data.empire, Action::Empire(data.empire == Some(true))),
            (c"trade_company_button", c"trade_company_icon", data.company, Action::Company(data.company == Some(true))),
        ] {
            self.icon(root, icon, !own && member.is_some(), member.map(|yes| if yes { 1 } else { 2 }))?;
            self.offer(root, button, own && member.is_some(), kind)?;
            if let Some(yes) = member.filter(|_| own) {
                if let Some(b) = self.w.button(root, button)? {
                    self.w.button_frame(b, if yes { 4 } else { 3 })?;
                }
            }
        }
        Ok(())
    }
    fn military(&mut self, host: &mut Host, root: usize) -> Result<()> {
        let data = &self.page.overview;
        for (name, lock) in [(c"fort_maintenance_checkbox", false), (c"fort_maintenance_lock_checkbox", true)] {
            self.button_visible(root, name, data.maintenance.is_some())?;
            if let Some(mode) = data.maintenance {
                if let Some(b) = self.w.button(root, name)? {
                    let checked = if lock { mode == 0 } else { mode != 2 };
                    self.w.button_frame(b, if checked { 2 } else { 1 })?;
                    self.choice(root, name, if lock { Action::LockFort(mode) } else { Action::Mothball(mode == 2) }, false)?;
                }
            }
        }
        if let Some(b) = self.w.button(root, c"open_siege_window")? {
            self.w.enabled(b, data.siege)?;
            if data.siege {
                self.local(root, c"open_siege_window", Local::Siege(self.page.province))?;
            }
        }
        let peaceful = self.page.controller == self.page.owner;
        for (name, mode, field, allowed, show) in [
            (c"build_landunit_button", Recruitment::Army, RecruitArmy, data.army, peaceful),
            (c"build_merc_button", Recruitment::Mercenaries, HireMercenaries, data.mercenaries, peaceful || self.page.controller == self.page.actor),
            (c"build_navy_button", Recruitment::Navy, BuildNavy, data.navy, peaceful),
        ] {
            if let Some(b) = self.w.button(root, name)? {
                self.w.scripted(b.0, show)?;
                self.w.enabled(b, allowed)?;
                if show {
                    self.button_tip(b.0, field);
                }
                if allowed && show {
                    self.local(root, name, Local::Recruit(mode))?;
                }
            }
        }
        for (name, mode) in [(b"build_army_view".as_slice(), Recruitment::Army), (b"build_navy_view", Recruitment::Navy)] {
            let navy = mode == Recruitment::Navy;
            let allowed = if navy { data.navy } else { data.army };
            let open = allowed && !host.local.state && host.local.recruit == Some(mode);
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
                self.recruit_panel(host, view, navy)?;
            }
        }
        let select = c"select_allied_objective";
        if let Some(b) = self.w.button(root, select)? {
            self.w.scripted(b.0, data.objective.is_some())?;
            if let Some(allowed) = data.objective {
                self.caption(b.0, Objective)?;
                self.w.enabled(b, allowed)?;
                if allowed {
                    self.local(root, select, Local::Objectives)?;
                }
            }
        }
        let list = self.show(root, b"allied_objectives_list", host.local.objectives && data.objective == Some(true))?;
        if list != 0 {
            let choices = self
                .page
                .choices
                .iter()
                .filter_map(|c| if let Action::AlliedObjective(tag) = c.action { Some((tag.0, c.action)) } else { None })
                .collect::<Vec<_>>();
            let keys = choices.iter().map(|v| v.0).collect::<Vec<_>>();
            for (row, (_, kind)) in self.list(host, list, b"list", b"allied_objective_country", &keys)?.into_iter().zip(choices) {
                self.choice(row, c"select_button", kind, true)?;
            }
        }
        Ok(())
    }
    fn foreign(&mut self, host: &mut Host, root: usize) -> Result<()> {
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
            for (row, item) in self.overlap(host, root, c"diplostatus_box", &templates)?.into_iter().zip(&self.page.statuses) {
                if let Some(icon) = self.w.icon(row, c"icon")? {
                    self.sprite(icon.0, item.sprite.as_bytes())?;
                    self.w.scripted(icon.0, true)?;
                    if !item.tip.main.is_empty() || !item.tip.delayed.is_empty() {
                        self.tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(item.tip.main.clone(), item.tip.delayed.clone()));
                    }
                }
            }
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
        if let Some(strip) = self.w.icon(root, c"integrate_annex_progress")? {
            self.w.scripted(strip.0, active.is_some())?;
            if let Some(progress) = active {
                self.w.set(strip.0, SET_PROGRESS, &[strip.0, progress.percent as usize])?;
                self.button_tip(strip.0, ForeignProgress);
            }
        }
        self.offer(root, c"cancel_integrate_annex_button", active.is_some(), Action::StopIntegration(active.is_some_and(|v| v.integrating)))?;
        Ok(())
    }
}
