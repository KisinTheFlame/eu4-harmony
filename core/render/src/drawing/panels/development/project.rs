use super::super::{widgets::FrameTarget, GameText, PublicationSeq};
use super::*;
use eu4_harmony_core_world::domain::development::{Amount, Budget, Effect, Group, Ideas, Offer, PowerKind, Research};
use rows::Template;
use std::ffi::CStr;

// Build controls before sampling the native pricing events. The viewer
// publication already carries the settings, even before the first answer.
pub(super) fn maintenance(w: &WidgetPass, state: &mut State, settings: eu4_harmony_core_world::economy::EconomySliders, mut seed: bool) -> Result<Vec<usize>> {
    let slots = [sliders::COLONIAL_SLIDER, sliders::MISSIONARY_SLIDER, sliders::CORRUPTION_SLIDER, sliders::LAND_SLIDER, sliders::NAVAL_SLIDER];
    let mut templates = Vec::with_capacity(15);
    for i in 0..10 {
        templates.push(Template { key: i * 2, name: b"countryeconomyview_listitem" });
        if i >= 5 {
            templates.push(Template { key: i * 2 + 1, name: b"countryeconomyview_listitem_slider" })
        }
    }
    let expenses = state.rows.mixed(w, state.root, b"expenses_listbox", &templates)?;
    if expenses.is_empty() {
        return Ok(expenses);
    }
    let mut values = expenses[..5].to_vec();
    for (pair, slot) in expenses[5..].chunks_exact(2).zip(slots) {
        values.push(pair[0]);
        let value = state.rows.entry(pair[0])?;
        if w.m.ptr(state.page + slot + 8)? != value {
            sliders::install(w, state.page, slot, pair[1], value)?;
            seed = true;
        }
    }
    if seed {
        sliders::seed(w, state.page, settings)?;
    }
    Ok(values)
}

struct EffectWidgets {
    label: &'static CStr,
    icon: &'static CStr,
    template: &'static [u8],
}
fn effect_widgets(effect: Effect) -> EffectWidgets {
    match effect {
        Effect::AllowedIdeaGroups => EffectWidgets {
            label: c"tech_allowed_idea_groups_value",
            icon: c"tech_allowed_idea_groups",
            template: b"countrytechnologyview_researchallowedideagroupsitem",
        },
        Effect::GoverningCapacity => EffectWidgets {
            label: c"tech_governing_capacity_value",
            icon: c"tech_governing_capacity",
            template: b"countrytechnologyview_researchmaxstatessitem",
        },
        Effect::ProductionEfficiency => EffectWidgets {
            label: c"tech_production_efficiency_value",
            icon: c"tech_production_efficiency",
            template: b"countrytechnologyview_researchproductionefficiencyitem",
        },
        Effect::AdministrativeEfficiency => EffectWidgets {
            label: c"tech_administrative_efficiency_value",
            icon: c"tech_administrative_efficiency",
            template: b"countrytechnologyview_researchadministrativeefficiencyitem",
        },
        Effect::DevelopmentCostModifier => EffectWidgets {
            label: c"tech_development_cost_modifier_value",
            icon: c"tech_development_cost_modifier",
            template: b"countrytechnologyview_researchdevelopmentefficiencyitem",
        },
        Effect::AcceptedCultures => EffectWidgets {
            label: c"tech_accepted_cultures_value",
            icon: c"tech_accepted_cultures",
            template: b"countrytechnologyview_researchacceptedculturesitem",
        },
        Effect::NavalMorale => {
            EffectWidgets { label: c"tech_naval_morale_value", icon: c"tech_naval_morale", template: b"countrytechnologyview_researchnavalmoraleitem" }
        }
        Effect::TradeEfficiency => EffectWidgets {
            label: c"tech_trade_efficiency_value",
            icon: c"tech_trade_efficiency",
            template: b"countrytechnologyview_researchtradeefficiencyitem",
        },
        Effect::TradeRange => {
            EffectWidgets { label: c"tech_trade_range_value", icon: c"tech_trade_range", template: b"countrytechnologyview_researchtraderangeitem" }
        }
        Effect::Range => EffectWidgets { label: c"tech_range_value", icon: c"tech_range", template: b"countrytechnologyview_researchcolonialrangeitem" },
        Effect::ColonialGrowth => {
            EffectWidgets { label: c"tech_colonial_growth_value", icon: c"tech_colonial_growth", template: b"countrytechnologyview_researchcolonialgrowthitem" }
        }
        Effect::Maintenance => {
            EffectWidgets { label: c"tech_maintenance_value", icon: c"tech_maintenance", template: b"countrytechnologyview_researchnavalmaintenanceitem" }
        }
        Effect::LandMorale => {
            EffectWidgets { label: c"tech_land_morale_value", icon: c"tech_land_morale", template: b"countrytechnologyview_researchlandmoraleitem" }
        }
        Effect::SupplyLimit => {
            EffectWidgets { label: c"tech_supply_limit_value", icon: c"tech_supply_limit", template: b"countrytechnologyview_researchsupplylimititem" }
        }
        Effect::MilitaryTactics => {
            EffectWidgets { label: c"tech_military_tactics_value", icon: c"tech_military_tactics", template: b"countrytechnologyview_researchmiltacitem" }
        }
        Effect::Combatwidth => {
            EffectWidgets { label: c"tech_combatwidth_value", icon: c"tech_combatwidth", template: b"countrytechnologyview_researchcombatwidthitem" }
        }
        Effect::Engagement => {
            EffectWidgets { label: c"tech_engagement_value", icon: c"tech_engagement", template: b"countrytechnologyview_researchnavalengagementwidthitem" }
        }
        Effect::Maneuver => EffectWidgets { label: c"tech_maneuver_value", icon: c"tech_maneuver", template: b"countrytechnologyview_researchmaneuveritem" },
        Effect::InfFire => EffectWidgets { label: c"tech_inf_fire_value", icon: c"tech_inf_fire", template: b"countrytechnologyview_researchfireitem" },
        Effect::InfShock => EffectWidgets { label: c"tech_inf_shock_value", icon: c"tech_inf_shock", template: b"countrytechnologyview_researchshockitem" },
        Effect::CavFire => EffectWidgets { label: c"tech_cav_fire_value", icon: c"tech_cav_fire", template: b"countrytechnologyview_researchfireitem" },
        Effect::CavShock => EffectWidgets { label: c"tech_cav_shock_value", icon: c"tech_cav_shock", template: b"countrytechnologyview_researchshockitem" },
        Effect::ArtFire => EffectWidgets { label: c"tech_art_fire_value", icon: c"tech_art_fire", template: b"countrytechnologyview_researchfireitem" },
        Effect::ArtShock => EffectWidgets { label: c"tech_art_shock_value", icon: c"tech_art_shock", template: b"countrytechnologyview_researchshockitem" },
    }
}
pub(super) struct Projection<'a, 'm> {
    w: &'a WidgetPass<'m>,
    state: &'a mut State,
    actor: Tag,
    actions: BTreeMap<DisplayedObjectId, Action>,
    images: BTreeMap<usize, GameText>,
    tips: BTreeMap<DisplayedObjectId, HoverContent>,
}
impl<'a, 'm> Projection<'a, 'm> {
    pub fn new(w: &'a WidgetPass<'m>, state: &'a mut State, actor: Tag) -> Self {
        Self { w, state, actor, images: BTreeMap::new(), actions: BTreeMap::new(), tips: BTreeMap::new() }
    }
    pub fn finish(self, kind: Page, sequence: PublicationSeq) -> Result<()> {
        self.state.rows.finish();
        self.state.images = self.images;
        let host = HostWindowId::from_addr(self.state.root);
        self.w.refresh_scripted_host(self.state.root, self.actor, self.actor)?;
        self.state.receivers.retain(|button, r| self.actions.get(button) == Some(&r.action) && super::super::actions::published(*button).is_some());
        for (button, a) in self.actions {
            if let std::collections::btree_map::Entry::Vacant(entry) = self.state.receivers.entry(button) {
                entry.insert(bind(kind, host, button, self.actor, a)?);
            }
        }
        if !tooltips::publish_host(host, sequence, self.tips) {
            return Err("country tooltip capacity exceeded".into());
        }
        Ok(())
    }
    fn tip(&mut self, at: usize, text: &GameText) {
        self.tip_full(at, text, &GameText::empty());
    }
    fn tip_full(&mut self, at: usize, main: &GameText, delayed: &GameText) {
        if !main.is_empty() || !delayed.is_empty() {
            self.tips.insert(DisplayedObjectId::from_addr(at), HoverContent::new(main.clone(), delayed.clone()));
        }
    }
    fn label(&mut self, root: usize, name: &CStr, text: &GameText, tip: &GameText) -> Result<()> {
        if let Some(field) = self.w.label(root, name)? {
            self.w.text(field, text.as_bytes())?;
            self.tip(field.0, tip)
        }
        Ok(())
    }
    fn value(&mut self, root: usize, name: &CStr, value: &GameText) -> Result<()> {
        self.label(root, name, value, value)
    }
    fn icon(&mut self, root: usize, name: &CStr, frame: Option<i32>, tip: &GameText) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            if let Some(frame) = frame {
                self.w.frame(FrameTarget::Icon(icon), frame)?
            }
            self.tip(icon.0, tip)
        }
        Ok(())
    }
    fn image(&mut self, object: usize, key: &GameText, texture: bool) -> Result<()> {
        if self.state.images.get(&object) != Some(key) {
            if texture {
                icons::texture(self.w, object, key.as_bytes())?
            } else {
                icons::sprite(self.w, object, key.as_bytes())?
            }
        }
        self.images.insert(object, key.clone());
        Ok(())
    }
    fn artwork(&mut self, root: usize, name: &CStr, key: &GameText, texture: bool) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            self.image(icon.0, key, texture)?;
        }
        Ok(())
    }
    fn visible(&self, root: usize, name: &CStr, show: bool) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            self.w.visible(icon.0, show)?
        }
        Ok(())
    }
    fn button(&mut self, root: usize, name: &CStr, action: Action, enabled: bool, tip: &GameText) -> Result<()> {
        if let Some(button) = self.w.button(root, name)? {
            self.w.enabled(button, enabled)?;
            self.tip(button.0, tip);
            if enabled {
                self.actions.insert(DisplayedObjectId::from_addr(button.0), action);
            }
        }
        Ok(())
    }
    fn offer(&mut self, root: usize, name: &CStr, o: &Offer) -> Result<()> {
        self.button(root, name, Action::Post(o.command.clone()), o.enabled, &o.tooltip)
    }
    fn confirm(&mut self, root: usize, name: &CStr, action: Confirmation, o: &Offer, label: &GameText) -> Result<()> {
        if !o.enabled || !self.state.local.armed(action) {
            return self.toggle(root, name, Toggle::Confirm(action), o.enabled, &o.tooltip);
        }
        let text = GameText::from_bytes([label.as_bytes(), b"\n", o.tooltip.as_bytes()].concat()).map_err(|_| "confirmation too long")?;
        self.button(root, name, Action::Post(o.command.clone()), true, &text)
    }
    fn toggle(&mut self, root: usize, name: &CStr, t: Toggle, enabled: bool, tip: &GameText) -> Result<()> {
        self.button(root, name, Action::Local(t), enabled, tip)
    }
    fn child(&mut self, name: &[u8]) -> Result<Option<usize>> {
        let child = self.w.subwindow(self.state.root, name)?;
        if child == 0 {
            return Ok(None);
        }
        self.w.window(child, self.state.local.open)?;
        if !self.state.local.open {
            return Ok(None);
        }
        self.toggle(child, c"back_button", Toggle::Close, true, &GameText::empty())?;
        Ok(Some(child))
    }

    fn amount(&mut self, root: usize, a: &Amount) -> Result<()> {
        self.label(root, c"name", &a.name, &a.tooltip)?;
        self.label(root, c"value", &a.value, &a.tooltip)?;
        self.label(root, c"value2", &a.secondary, &a.tooltip)
    }

    pub fn budget(&mut self, b: &Budget, expenses: &[usize]) -> Result<()> {
        let root = self.state.root;
        for (name, value) in [
            (c"incomes_total", &b.income_total),
            (c"expenses_total", &b.expense_total),
            (c"balance", &b.balance),
            (c"take_loan_sum", &b.loan_size),
            (c"autonomy", &b.autonomy),
            (c"war_exhaustion", &b.war_exhaustion),
            (c"treasury", &b.treasury),
            (c"mercantilism", &b.mercantilism),
        ] {
            self.value(root, name, value)?;
        }
        if let Some(field) = self.w.label(root, c"inflation_info")? {
            self.w.text(field, b.inflation.as_bytes())?;
            self.tip_full(field.0, &b.inflation_tooltip, &b.inflation_delayed);
        }
        if let Some(icon) = self.w.icon(root, c"inflation_dev_icon")? {
            self.w.frame(FrameTarget::Icon(icon), b.inflation_trend)?;
            self.tip_full(icon.0, &b.inflation_tooltip, &b.inflation_delayed);
        }
        if let Some(icon) = self.w.icon(root, c"inflation_linechart")? {
            self.tip_full(icon.0, &b.inflation_tooltip, &b.inflation_delayed);
            if self.state.chart.as_ref().is_none_or(|(id, samples)| *id != icon.0 || *samples != b.inflation_history) {
                chart::show(self.w, icon.0, &b.inflation_history)?;
                self.state.chart = Some((icon.0, b.inflation_history.clone()));
            }
        }
        self.label(root, c"development_base", &b.development, &b.development_info)?;
        let keys = (0..b.income.len() as u64).collect::<Vec<_>>();
        let income = self.state.rows.standard(self.w, root, b"incomes_listbox", b"countryeconomyview_listitem", &keys)?;
        for (row, a) in income.into_iter().zip(&b.income) {
            self.amount(row, a)?
        }
        for (&row, a) in expenses.iter().zip(&b.expenses) {
            self.amount(row, a)?;
        }
        self.icon(root, c"development_icon", None, &b.development_info)?;
        self.icon(root, c"war_exhaustion_icon", None, &b.war_exhaustion)?;
        self.icon(root, c"incomes_total_icon", None, &b.income_total)?;
        self.icon(root, c"expenses_total_icon", None, &b.expense_total)?;
        self.icon(root, c"balance_icon", None, &b.balance)?;
        let debase = if crate::input::modifiers_held().shift { &b.debase_all } else { &b.debase };
        if let Command::Debase(n) = debase.command {
            self.confirm(root, c"debase_currency", Confirmation::Debase(n), debase, &b.confirm)?;
        }
        self.confirm(root, c"take_loan", Confirmation::TakeLoan, &b.take, &b.confirm)?;
        self.offer(root, c"repay_all_loans", &b.repay_all)?;
        self.offer(root, c"combat_inflation", &b.reduce)?;
        self.confirm(root, c"go_bankrupt", Confirmation::Bankruptcy, &b.bankrupt, &b.confirm)?;
        self.toggle(root, c"repay_loan", Toggle::Open, !b.loans.is_empty(), &b.repay_all.tooltip)?;
        if let Some(child) = self.child(b"countryeconomyview_repayloan")? {
            let keys = b.loans.iter().map(|l| u64::from(l.id.kind) << 32 | u64::from(l.id.id)).collect::<Vec<_>>();
            let rows = self.state.rows.standard(self.w, child, b"loans_listbox", b"countryeconomyview_loanrepayitem", &keys)?;
            for (row, l) in rows.into_iter().zip(&b.loans) {
                self.value(row, c"loan_lender", &l.lender)?;
                self.value(row, c"loan_amount_interest", &l.amount)?;
                self.value(row, c"loan_expire", &l.expiry)?;
                self.offer(row, c"pay_button", &l.pay)?;
            }
        }
        Ok(())
    }

    pub fn research(&mut self, t: &Research) -> Result<()> {
        let root = self.state.root;
        self.label(root, c"tech_group", &t.group, &t.penalty)?;
        self.label(root, c"institution_penalty", &t.penalty, &t.penalty)?;
        self.visible(root, c"innovativeness_icon", t.innovation.is_some())?;
        if let Some(v) = &t.innovation {
            self.value(root, c"innovativeness_text", v)?;
            self.icon(root, c"innovativeness_icon", None, v)?;
        } else {
            self.value(root, c"innovativeness_text", &GameText::empty())?
        }
        let mut tables = Vec::new();
        for table in &t.tables {
            let name = format!("countrytechnologyview_table_{}", table.key);
            if rows::available(self.w, name.as_bytes())? {
                tables.push((table, name))
            }
        }
        let templates = tables.iter().map(|(t, name)| Template { key: t.index as u64, name: name.as_bytes() }).collect::<Vec<_>>();
        let rows = self.state.rows.mixed(self.w, root, b"tables", &templates)?;
        for (row, (table, _)) in rows.into_iter().zip(tables) {
            for total in &t.totals {
                let fields = effect_widgets(total.effect);
                self.label(row, fields.label, &total.value, &total.tooltip)?;
                self.icon(row, fields.icon, None, &total.tooltip)?;
            }
            let mut unlocks = Vec::new();
            let mut tips = Vec::new();
            for building in &table.buildings {
                unlocks.push(Template { key: (1 << 32) | building.index as u64, name: b"countrytechnologyview_researchbuildingitem" });
                tips.push((&building.name, Some(&building.sprite), None));
            }
            for (kind, icon, label, unlock) in [
                (3, c"tech_nav_heavy_ship", c"tech_nav_heavy_ship_name", c"tech_nav_heavy_ship_unlock"),
                (4, c"tech_nav_light_ship", c"tech_nav_light_ship_name", c"tech_nav_light_ship_unlock"),
                (5, c"tech_nav_galley", c"tech_nav_galley_name", c"tech_nav_galley_unlock"),
                (6, c"tech_nav_transport", c"tech_nav_transport_name", c"tech_nav_transport_unlock"),
                (0, c"tech_unit_infantry", c"tech_unit_infantry_name", c"tech_unit_infantry_unlock"),
                (1, c"tech_unit_cavalry", c"tech_unit_cavalry_name", c"tech_unit_cavalry_unlock"),
                (2, c"tech_unit_artillery", c"tech_unit_artillery_name", c"tech_unit_artillery_unlock"),
            ] {
                if let Some(name) = t.units.get(kind) {
                    self.value(row, label, name)?;
                    self.icon(row, icon, None, name)?;
                }
                if let Some(badge) = self.w.icon(row, unlock)? {
                    let next = table.units.get(kind).filter(|t| !t.is_empty());
                    self.w.visible(badge.0, next.is_some())?;
                    if let Some(tip) = next {
                        self.tip(badge.0, tip);
                        unlocks.push(Template { key: (2 << 32) | kind as u64, name: b"countrytechnologyview_researchunititem" });
                        tips.push((tip, None, Some(kind as i32 + 1)));
                    }
                }
            }
            // The current game still ships these templates but hides all three government types.
            for (icon, name, unlock) in [
                (c"tech_gov_monarchy", c"tech_gov_monarchy_name", c"tech_gov_monarchy_unlock"),
                (c"tech_gov_republic", c"tech_gov_republic_name", c"tech_gov_republic_unlock"),
                (c"tech_gov_tribal", c"tech_gov_tribal_name", c"tech_gov_tribal_unlock"),
            ] {
                self.visible(row, unlock, false)?;
                self.visible(row, icon, false)?;
                if let Some(label) = self.w.label(row, name)? {
                    self.w.visible(label.0, false)?;
                }
            }
            for benefit in &table.benefits {
                let tip = &benefit.tooltip;
                let name = effect_widgets(benefit.effect).template;
                if unlocks.iter().any(|u: &Template| u.name == name) || !rows::available(self.w, name)? {
                    continue;
                }
                unlocks.push(Template { key: benefit.effect as u64, name });
                tips.push((tip, None, None));
            }
            let items = self.state.rows.unlocks(self.w, row, &unlocks)?;
            for (item, (tip, sprite, frame)) in items.into_iter().zip(tips) {
                if let Some(sprite) = sprite {
                    self.artwork(item, c"item_icon", sprite, false)?;
                }
                self.icon(item, c"item_icon", frame, tip)?;
            }
            let tip = table.research.as_ref().map_or(&table.next, |o| &o.tooltip);
            self.label(row, c"current_tech_level", &table.level, &table.name)?;
            self.label(row, c"tech_research_name", &table.next, tip)?;
            self.label(row, c"tech_cost", &table.cost, tip)?;
            self.icon(row, c"power_progress", Some(table.progress), tip)?;
            self.icon(row, c"time_icon", None, tip)?;
            self.label(row, c"time_value", &table.time, tip)?;
            self.visible(row, c"power_progress", table.research.is_some())?;
            let keys = table.requirements.iter().map(|i| i.index as u64).collect::<Vec<_>>();
            let icons = self.state.rows.box_items(self.w, row, c"required_institutions_box", b"countrytechnologyview_requiredinstitution", &keys)?;
            for (item, requirement) in icons.into_iter().zip(&table.requirements) {
                self.artwork(item, c"item_icon", &requirement.sprite, false)?;
                self.icon(item, c"item_icon", Some(requirement.frame), &requirement.tooltip)?;
            }
            if let Some(o) = &table.research {
                self.offer(row, c"tech_research", o)?
            } else if let Some(button) = self.w.button(row, c"tech_research")? {
                self.w.enabled(button, false)?;
                self.tip(button.0, tip)
            }
        }
        self.toggle(root, c"show_institutions", Toggle::Open, !t.institutions.is_empty(), &t.penalty)?;
        if let Some(child) = self.child(b"institutions_window")? {
            self.value(child, c"mod_institution_spread", &t.spread)?;
            self.value(child, c"mod_embracement_cost", &t.embrace_cost)?;
            self.icon(child, c"mod_institution_spread_icon", None, &t.spread)?;
            self.icon(child, c"mod_embracement_cost_icon", None, &t.embrace_cost)?;
            let keys = t.institutions.iter().map(|i| i.index as u64).collect::<Vec<_>>();
            let rows = self.state.rows.box_items(self.w, child, c"institutions", b"countrytechnologyview_institution", &keys)?;
            let selected = t
                .institutions
                .iter()
                .find(|i| Some(i.index) == self.state.local.institution)
                .or_else(|| t.institutions.iter().find(|i| i.appeared && !i.embraced))
                .or_else(|| t.institutions.first());
            if let Some(i) = selected {
                self.state.local.institution = Some(i.index);
                for (row, item) in rows.into_iter().zip(&t.institutions) {
                    self.toggle(row, c"item_button", Toggle::Select(item.index), true, &item.embrace.tooltip)?;
                    if let Some(b) = self.w.button(row, c"item_button")? {
                        self.image(b.0, &item.sprite, false)?;
                        self.w.button_frame(b, 1 + i32::from(i.index == item.index))?
                    }
                }
                self.value(child, c"origin", &i.origin_name)?;
                if let Some(id) = i.origin {
                    self.button(child, c"goto_origin", Action::Origin(id), true, &i.origin_name)?;
                } else if let Some(button) = self.w.button(child, c"goto_origin")? {
                    self.w.enabled(button, false)?;
                }
                self.value(child, c"name", &i.name)?;
                self.value(child, c"when_embraced_label", &i.when)?;
                self.value(child, c"when_embraced", &i.date)?;
                self.value(child, c"country_progress_label", &i.share)?;
                self.icon(child, c"country_progress", Some(i.progress), &i.embrace.tooltip)?;
                self.value(child, c"embrace_cost", &i.cost)?;
                self.offer(child, c"embrace_button", &i.embrace)?;
            }
        }
        Ok(())
    }

    fn group(&mut self, row: usize, g: &Group, mode: Mode, confirm: &GameText) -> Result<()> {
        let national = mode == Mode::National;
        let title = if national { c"unique_ideas_idea_title" } else { c"ideas_idea_title" };
        self.value(row, title, &g.name)?;
        if national {
            self.artwork(row, c"unique_ideas_category", &g.sprite, false)?;
            self.artwork(row, c"unique_ideas_bonus_icon", &g.bonus_icon, true)?;
            self.value(row, c"unique_ideas_bonus_desc", &g.bonus)?;
            self.icon(row, c"unique_ideas_bonus_icon", None, &g.bonus)?;
            let mut lines = g.traditions.as_bytes().split(|b| *b == b'\n');
            for ((name, icon), path) in
                [(c"unique_ideas_start_desc_1", c"unique_ideas_start_icon_1"), (c"unique_ideas_start_desc_2", c"unique_ideas_start_icon_2")]
                    .into_iter()
                    .zip(&g.tradition_icons)
            {
                self.artwork(row, icon, path, true)?;
                let line = GameText::from_bytes(lines.next().unwrap_or_default()).map_err(|_| "invalid tradition")?;
                self.value(row, name, &line)?;
                self.icon(row, icon, None, &line)?;
            }
        } else {
            self.artwork(row, c"ideas_category", &g.sprite, false)?;
            self.icon(row, c"ideas_category", None, &g.name)?;
            self.artwork(row, c"ideas_cost", &g.power_icon, false)?;
            self.value(row, c"unlocked_count", &g.count)?;
            self.icon(row, c"ideas_cost", None, &g.cost)?;
            self.icon(row, c"ideas_bonus_icon", Some(1 + i32::from(g.unlocked >= g.ideas.len())), &g.bonus)?;
            if let Some(o) = &g.action {
                if mode == Mode::Choice {
                    self.offer(row, c"ideagroup_background", o)?
                } else {
                    self.confirm(row, c"abandon_idea_button", Confirmation::Abandon(g.index), o, confirm)?
                }
            }
            let percent = (g.unlocked * 100).checked_div(g.ideas.len()).unwrap_or(0).min(100);
            self.icon(row, c"idea_progress", Some(percent as i32), &g.cost)?;
        }
        let template: &[u8] = match mode {
            Mode::National => b"countryideaview_uniqueideaitem",
            Mode::Choice => b"countryideaview_selectideaitem",
            Mode::Taken => b"countryideaview_ideaitem",
        };
        let keys = g.ideas.iter().map(|i| u64::from(i.index)).collect::<Vec<_>>();
        let entries = self.state.rows.box_items(self.w, row, if national { c"unique_ideas" } else { c"ideas" }, template, &keys)?;
        for (pos, (entry, i)) in entries.into_iter().zip(&g.ideas).enumerate() {
            let tip = i.buy.as_ref().map_or(&i.tooltip, |o| &o.tooltip);
            if let Some(icon) = self.w.icon(entry, c"idea_icon")? {
                self.image(icon.0, &i.texture, true)?;
                icons::tint(self.w, icon.0, mode == Mode::Choice || pos < g.unlocked)?;
                self.tip(icon.0, tip)
            }
            if mode == Mode::Taken {
                self.visible(entry, c"idea_icon_can_unlock", i.buy.as_ref().is_some_and(|o| o.enabled))?;
                self.visible(entry, c"idea_icon_cannot_unlock", pos >= g.unlocked && i.buy.as_ref().is_none_or(|o| !o.enabled))?;
                if let Some(o) = &i.buy {
                    self.offer(entry, c"idea_button", o)?
                } else if let Some(button) = self.w.button(entry, c"idea_button")? {
                    self.w.enabled(button, false)?;
                    self.tip(button.0, tip)
                }
            }
        }
        Ok(())
    }
    pub fn ideas(&mut self, i: &Ideas) -> Result<()> {
        let root = self.state.root;
        if let Some(g) = &i.national {
            self.group(root, g, Mode::National, &i.confirm)?;
            self.icon(root, c"idea_unique_progress", Some(i.progress), &g.name)?;
        }
        let slots = i.slots.len().max(i.groups.len());
        for (side, name) in [b"ideagroups_listbox_left".as_slice(), b"ideagroups_listbox_right"].into_iter().enumerate() {
            let indices = (side..slots).step_by(2).collect::<Vec<_>>();
            let templates = indices
                .iter()
                .map(|&n| match i.groups.get(n) {
                    Some(g) => Template { key: g.index as u64, name: b"countryideaview_ideagroupitem" },
                    None => Template { key: u64::MAX - n as u64, name: b"countryideaview_ideagroupunlockitem" },
                })
                .collect::<Vec<_>>();
            let rows = self.state.rows.mixed(self.w, root, name, &templates)?;
            for (row, n) in rows.into_iter().zip(indices) {
                if let Some(g) = i.groups.get(n) {
                    self.group(row, g, Mode::Taken, &i.confirm)?
                } else {
                    let slot = &i.slots[n];
                    let available = slot.available;
                    self.label(row, c"txt", &slot.label, &slot.tooltip)?;
                    self.toggle(row, c"unlock", Toggle::Open, available, &slot.tooltip)?;
                    self.visible(row, c"available_idea_glow", available)?;
                }
            }
        }
        if self.state.local.open && !i.slots.iter().skip(i.groups.len()).any(|s| s.available) {
            self.state.local.apply(Toggle::Close);
        }
        if let Some(child) = self.child(b"countryideaview_ideagroupunlock")? {
            for (kind, name) in [
                (PowerKind::Adm, b"adm_ideaunlockgroups_listbox"),
                (PowerKind::Dip, b"dip_ideaunlockgroups_listbox"),
                (PowerKind::Mil, b"mil_ideaunlockgroups_listbox"),
            ] {
                let choices = i.choices.iter().filter(|g| g.kind == kind).collect::<Vec<_>>();
                let keys = choices.iter().map(|g| g.index as u64).collect::<Vec<_>>();
                let rows = self.state.rows.standard(self.w, child, name, b"countryideaview_ideagroupunlocklistitem", &keys)?;
                for (row, g) in rows.into_iter().zip(choices) {
                    self.group(row, g, Mode::Choice, &i.confirm)?
                }
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    National,
    Taken,
    Choice,
}
