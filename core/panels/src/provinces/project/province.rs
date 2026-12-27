use super::*;
impl Pass<'_, '_> {
    fn header(&mut self, top: usize, state: bool) -> Result<()> {
        if top == 0 {
            return Ok(());
        }
        let own = self.page.owner == self.page.actor;
        let data = &self.page.overview;
        for (name, show) in [
            (c"province_banner", own),
            (c"province_banner_foreign", !own),
            (c"have_capital", data.capital),
            (c"have_trade_port", data.trade_port),
            (c"have_parliament", data.seat),
        ] {
            self.icon(top, name, show, None)?;
        }
        for (button, remove) in [(c"add_parliament", false), (c"remove_parliament", true)] {
            let action = Action::Seat(remove);
            let node = if self.page.choices.iter().any(|c| c.action == action) {
                choice_node(self.page, button, action)?.show(Visibility::Scripted(true))
            } else {
                seat_hidden(data.parliament, button)
            };
            self.at(top).button(node)?;
        }
        self.local(top, c"close_button", Local::Close)?;
        self.local(top, c"history", Local::History(!self.page.query.history))?;
        for (name, active, action) in [(c"states_tab_button", true, Local::ToggleState), (c"province_tab_button", false, Local::State(false))] {
            let title = value(self.page, if active { Area } else { Name });
            let node = ButtonNode::local(name, Intent::Local(action), TipSpec::Empty).frame(if state == active { 1 } else { 2 });
            self.at(top).paint_button(node, |w, b| caption(w, b.0, title))?;
        }
        for (name, field) in [(c"area_name", Area), (c"region_name", Region)] {
            let node = LabelNode::new(name, Some(value(self.page, field)), explanation(self.page, field)).show(Visibility::Element(!state));
            self.at(top).field(node)?;
        }
        self.offer_disabling(top, c"move_capital", data.move_capital, Action::MoveCapital)?;
        self.offer_disabling(top, c"move_trade_port", data.move_port, Action::MovePort)?;
        use eu4_harmony_core_domain::dialogs::rename::Place;
        use panels::dialogs::rename::{self, Target};
        for (key, field, place) in [(c"provincename", Name, Place::Province), (c"capitalname", CapitalName, Place::Capital)] {
            let at = self.w.call(top, GuiWindow::FIND_EDIT_BOX, &[top, key.as_ptr() as usize])?;
            let Some(edit) = GuiEditBox::from_addr(at) else { continue };
            let Some((_, name)) = self.page.values.iter().find(|(f, _)| *f == field) else { continue };
            if self.w.m.ptr(at)? != self.w.m.at(classes::EDIT_BOX) {
                continue;
            }
            self.w.check()?;
            if state && edit.focused(self.w.m)? {
                self.w.set(at, GuiEditBox::BLUR, &[at])?;
            }
            self.w.visible(at, !state)?;
            self.w.m.write(at + GuiEditBox::READ_ONLY, &[u8::from(!data.editable)])?;
            if rename::bind(self.w, edit, Target::Place(self.page.province, place), name)? {
                let editor = edit.editor().addr();
                game_string::with_string(self.w.m, name.as_bytes(), |s| self.w.set(editor, SET_EDITOR_TEXT, &[editor, s]))?;
                DRAW_NAME.target().call(self.w.m, [at])?;
                self.w.check()?;
                CARET.target().call(self.w.m, [at])?;
                self.w.check()?;
            }
        }
        Ok(())
    }
    pub(super) fn province(&mut self, root: usize, host: &mut Display) -> Result<()> {
        let page = self.page;
        let local = host.local;
        self.background(root)?;
        self.header(self.child(root, b"top_section_window")?, local.state)?;
        let state = self.show(root, b"state_window", local.state)?;
        let province = self.show_root(root, b"province_window", true)?;
        host.clear_trade_chart();
        let buildings = self.show_root(root, b"buildings_window", !local.state && local.buildings)?;
        let institutions = self.show(root, b"institutions_window", !local.state && local.institutions)?;
        for window in [state, province, buildings] {
            if window != 0 {
                self.outputs.windows.push(HostWindowId::from_addr(window))
            }
        }
        self.details(host, state, buildings, institutions)?;
        self.scope.local(c"institution_icon", Intent::Local(Local::Institutions), explanation(page, Institutions))?;
        self.local(institutions, c"institution_close_button", Local::Institutions)?;
        if state != 0 {
            let sh = &self.page.state_header;
            self.state_background(state)?;
            self.values(
                state,
                &[
                    (c"state_name", StateName),
                    (c"income_label", StateIncomeLabel),
                    (c"income_value", StateIncome),
                    (c"governing_capacity_label", GoverningCapacityLabel),
                    (c"governing_capacity_value", StateCost),
                    (c"current_edict", Edict),
                    (c"current_edict_effect", CurrentEdictEffect),
                ],
            )?;
            self.icon(state, c"edict_overlay", sh.show_edict_overlay, None)?;
            self.icon(state, c"prosperity", sh.show_edict_overlay, Some(sh.prosperity_frame))?;
            self.at(state).image(
                IconNode::new(c"prosperity_progress", TipSpec::Empty)
                    .show(Visibility::Scripted(sh.show_edict_overlay))
                    .progress(Some(i32::from(page.prosperity_percent))),
            )?;
            self.icon(state, c"prosperity_progress_frame", sh.show_edict_overlay, None)?;
            for name in [c"current_edict", c"current_edict_effect"] {
                self.at(state).field(LabelNode::new(name, None, TipSpec::Empty).show(Visibility::Scripted(sh.show_edicts)))?;
            }
            let edict = sh.edict_icon.as_ref().filter(|_| sh.show_edicts);
            let icon = IconNode::new(c"edict_icon", TipSpec::Empty).show(Visibility::Scripted(edict.is_some()));
            self.scope.at_window(GuiWindow::from_addr(state).unwrap()).paint(icon, |w, icon| {
                if let Some(image) = edict {
                    self.outputs.apply_modifier_icon(w, host, icon.0, image)?;
                }
                Ok(())
            })?;
            let click = if sh.can_view_edicts {
                Click::Action { enabled: true, intent: Intent::Local(Local::Edicts) }
            } else {
                Click::Action { enabled: false, intent: Intent::Disabled }
            };
            self.at(state).button(
                ButtonNode::new(c"view_edicts_button", click, TipSpec::Empty)
                    .show(Visibility::Scripted(sh.show_edicts))
                    .hidden(HiddenEnablement::ForceDisabled),
            )?;
            let depots = sh.supply_depots.as_ref();
            self.at(state)
                .image(IconNode::new(c"supply_depots", depots.map(|d| &d.tip)).show(Visibility::Scripted(depots.is_some())).frame(depots.map(|d| d.frame)))?;
        }
        self.state_buttons(state)?;
        self.top_tips(root, state)?;
        self.history(root)?;
        if province == 0 {
            return Ok(());
        }
        self.development(province)?;
        self.settlement_growth(province)?;
        self.overview(host, province)?;
        self.cores(province)?;
        self.military_tips(province)?;
        for (name, field) in [
            (c"client_state_button", ClientState),
            (c"tradepost_button", TradePostTip),
            (c"trading_city_button", CityTip),
            (c"select_allied_objective", Objective),
        ] {
            self.button_explanation(province, name, field)?;
        }
        self.icon_tip(province, c"trade_company_icon", CompanyIcon)?;
        self.icon_tip(province, c"hre_icon", EmpireIcon)?;
        self.society(province, !local.cultures && local.recruit.is_closed())?;
        self.at(province).image(IconNode::new(c"loot_progress", TipSpec::Empty).progress(Some(i32::from(page.loot))))?;
        let bars = self.show(province, b"progress_bar_window", self.page.overview.progress)?;
        self.progress(bars, self.page.recruitment.as_ref(), true)?;
        self.progress(bars, self.page.construction.as_ref(), false)?;
        self.choice(province, c"change_culture_button", Action::CultureOptions)?;
        if !self.page.cultures.is_empty() {
            self.local(province, c"change_culture_button", Local::Cultures)?;
        }
        let cultures = self.show(province, b"change_culture_view", !local.state && local.cultures && !self.page.cultures.is_empty())?;
        self.local(cultures, c"back_button", Local::Cultures)?;
        let keys = self.page.cultures.iter().map(|c| u64::from(c.token)).collect::<Vec<_>>();
        self.list(cultures, b"cultures", b"culture_item", &keys, |pass, at, i| {
            let row = &pass.page.cultures[i];
            pass.scope.label_tip(c"culture_name", &row.name, &row.origin_tip)?;
            pass.scope.label_tip(c"dip_cost", &row.cost, &row.cost_tip)?;
            pass.scope.image(IconNode::new(c"dip_icon", &row.cost_tip))?;
            pass.scope.image(IconNode::new(c"culture_option_bg", &row.origin_tip))?;
            pass.icon(at, c"culture_acceptance_icon", row.acceptance.is_some(), row.acceptance)?;
            pass.choice(at, c"change_culture", Action::Convert(row.token))?;
            Ok(())
        })?;
        // 0x1371220 caches `men` at +0x1668 and only rewrites `garrison_value`
        // when `men` changes or a new province selection sets +0x16b8.
        let text = (host.garrison_cache != Some(page.garrison_raw)).then(|| value(page, Garrison));
        self.at(province).field(LabelNode::new(c"garrison_value", text, explanation(page, Garrison)))?;
        host.garrison_cache = Some(page.garrison_raw);
        self.values(
            province,
            &[
                (c"local_autonomy_value", Autonomy),
                (c"unrest_value", Unrest),
                (c"religion", Religion),
                (c"culture", Culture),
                (c"fort_number", Fort),
                (c"manpower_value", AvailableManpower),
                (c"sailor_value", Sailors),
                (c"supply_value", Supply),
                (c"tradepower_value", TradePower),
                (c"resource_price_value", ResourcePrice),
                (c"tradevalue_value", TradeValue),
                (c"goodsproduced_value", Produced),
            ],
        )?;
        let show_buildings_button = !local.state && (!local.buildings || !local.buildings_button_synced);
        self.at(province).button(
            ButtonNode::local(c"buildings_button", Intent::Local(Local::OpenBuildings), TipSpec::Empty).show(Visibility::Scripted(show_buildings_button)),
        )?;
        let node = page.trade_node.filter(|_| page.overview.node_known).map(|id| Local::TradeNode { id, center: None });
        self.at(province)
            .paint_button(ButtonNode::new(c"tradenode_button", local_click(node), TipSpec::Empty), |w, b| caption(w, b.0, value(page, NodeName)))?;
        self.at(province)
            .button(ButtonNode::local(c"resource_icon", Intent::Local(Local::Goods), explanation(page, GoodDescription)).frame(page.good_frame))?;
        if let Some(b) = self.w.button(province, c"likely_rebel_shield")? {
            if self.page.owner == self.page.actor {
                self.w.set(b.0, GuiElement::INDEX, &[b.0, self.page.province.get() as usize])?;
            }
            self.w.visible(b.0, self.page.rebel_shield.is_some())?;
            if let Some(index) = self.page.rebel_shield {
                self.w.set(b.0, SET_REBEL_FLAG, &[b.0, index as u32 as usize])?;
                self.w.set(b.0, SHOW_REBEL_FLAG, &[b.0])?;
                self.button_tip(b.0, Faction);
            }
        }

        let allies = self.page.choices.iter().filter_map(|c| if let Action::HandOver(tag) = c.action { Some((tag, c)) } else { None }).collect::<Vec<_>>();
        let transfer_visible = self.page.choices.iter().any(|choice| choice.action == Action::Occupation);
        self.offer(province, c"transfer_occupation_button", transfer_visible, Action::Occupation)?;
        if !allies.is_empty() {
            self.local(province, c"transfer_occupation_button", Local::Transfer)?;
        }
        let transfer = self.show(province, b"transfer_occupation_window", !local.state && local.transfer && !allies.is_empty())?;
        if transfer != 0 {
            self.label(transfer, c"transfer_occupation_header", value(self.page, TransferTitle))?;
            self.local(transfer, c"back_button", Local::Transfer)?;
            let keys = allies.iter().map(|(tag, _)| tag.0).collect::<Vec<_>>();
            self.list(transfer, b"eligitable_allies", b"allies_selection_entry", &keys, |pass, row, i| {
                let (tag, c) = allies[i];
                pass.selection_shield(row, c"country_selection_button", tag)?;
                pass.label(row, c"name", c.tip.as_bytes())?;
                pass.choice(row, c"country_selection_button", c.action)?;

                Ok(())
            })?;
        }
        let goods = self.show(province, b"tradegoods_province_window", !local.state && local.goods)?;
        if goods != 0 {
            self.local(goods, c"close_button", Local::Goods)?;
        }
        self.values(
            goods,
            &[
                (c"tradegoods_name", Goods),
                (c"tradegoods_base_price_value", BasePrice),
                (c"tradegoods_current_price_value", MarketPrice),
                (c"tradegoods_production_value", GoodsProduction),
            ],
        )?;
        self.economic_tips(province, goods)?;
        host.trade_chart = self.trade_chart(province)?;
        let occupied = self.page.controller != self.page.owner;
        self.at(province)
            .field(LabelNode::new(c"occupied_by", None, explanation(page, Controller).filter(|_| occupied)).show(Visibility::Scripted(occupied)))?;
        if occupied {
            self.diplomatic_shield(province, c"occupied_by_shield", page.controller)?;
            self.button_explanation(province, c"occupied_by_shield", Controller)?;
        } else {
            self.button_visible(province, c"occupied_by_shield", false)?;
        }
        self.orders(
            province,
            &[
                (c"tax_base_increase_button", Action::Improve(0)),
                (c"prod_base_increase_button", Action::Improve(1)),
                (c"mp_base_increase_button", Action::Improve(2)),
                (c"tax_base_exploit_button", Action::Exploit(0)),
                (c"prod_base_exploit_button", Action::Exploit(1)),
                (c"mp_base_exploit_button", Action::Exploit(2)),
                (c"inc_autonomy_button", Action::Raise),
                (c"dec_autonomy_button", Action::Lower),
                (c"religion_button", Action::Missionary),
            ],
        )
    }
}
