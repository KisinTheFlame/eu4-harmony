use super::*;
impl Pass<'_> {
    pub(super) fn top_tips(&mut self, root: usize, state: usize) -> Result<()> {
        let data = &self.page.overview;
        let top = self.child(root, b"top_section_window")?;
        if top != 0 {
            for (name, field, visible) in [
                (c"have_capital", CapitalIcon, data.capital),
                (c"have_trade_port", TradePortIcon, data.trade_port),
                (c"have_parliament", SeatIcon, data.seat),
                (c"strait_indicator", Straits, self.page.strait),
                (c"river_indicator", Rivers, self.page.river && self.page.strait),
                (c"river_indicator_2", Rivers, self.page.river && !self.page.strait),
            ] {
                if visible {
                    self.icon_tip(top, name, field)?;
                }
            }
            if let Some(button) = self.w.button(top, c"history")? {
                self.button_tip(button.0, History);
            }
        }
        if state == 0 {
            if self.page.query.detail.has_institutions() {
                let panel = self.child(root, b"institutions_window")?;
                if panel != 0 {
                    if let Some(label) = self.w.label(panel, c"growth_mod")? {
                        self.button_tip(label.0, GrowthModifier);
                    }
                }
            }
            return Ok(());
        }
        let sh = &self.page.state_header;
        let kind = if data.state { c"is_state" } else { c"is_territory" };
        self.icon_tip(state, kind, StateKind)?;
        if sh.show_edict_overlay {
            self.icon_tip(state, c"prosperity", Prosperity)?;
            self.icon_tip(state, c"prosperity_progress", ProsperityProgress)?;
            self.icon_tip(state, c"prosperity_progress_frame", ProsperityProgress)?;
        }
        if sh.show_edicts {
            self.icon_tip(state, c"edict_icon", Edict)?;
            if let Some(label) = self.w.label(state, c"current_edict_effect")? {
                self.button_tip(label.0, Edict);
            }
        }
        for (name, field) in [(c"income_label", StateIncome), (c"governing_capacity_label", StateCost)] {
            if let Some(label) = self.w.label(state, name)? {
                self.button_tip(label.0, field);
            }
        }
        for (name, field, visible) in [
            (c"view_edicts_button", ToggleEdicts, sh.show_edicts),
            (c"core_all", CoreCost, true),
            (c"centralize_state", CentralizeState, data.state_tools),
            (c"concentrate_development", ConcentrateDevelopment, data.state_tools),
        ] {
            if visible {
                if let Some(button) = self.w.button(state, name)? {
                    self.button_tip(button.0, field);
                }
            }
        }
        for (index, name) in [
            c"sort_state_core",
            c"sort_state_province_name",
            c"sort_state_shield",
            c"sort_state_development",
            c"sort_state_religion",
            c"sort_state_province_culture",
            c"sort_state_unrest",
            c"sort_state_fort",
            c"sort_state_devastation",
        ]
        .into_iter()
        .enumerate()
        {
            if let Some(button) = self.w.button(state, name)? {
                self.button_tip(button.0, SortState(index as u8));
            }
        }
        Ok(())
    }
}
