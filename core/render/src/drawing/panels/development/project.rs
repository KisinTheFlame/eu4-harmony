use super::super::{widgets::FrameTarget, GameText, PublicationSeq};
use super::*;
use eu4_harmony_core_native::objects::{GuiElement, GuiScrollbar};
use eu4_harmony_core_world::domain::development::{Amount, Budget, Effect, Group, Ideas, Offer, PowerKind, Research, Tip};
use rows::Template;
use std::ffi::CStr;

// Build controls before sampling the native pricing events. The viewer
// publication already carries the settings, even before the first answer.
const SLIDERS: [usize; 5] = [sliders::COLONIAL_SLIDER, sliders::MISSIONARY_SLIDER, sliders::CORRUPTION_SLIDER, sliders::LAND_SLIDER, sliders::NAVAL_SLIDER];

pub(super) fn maintenance(w: &WidgetPass, state: &mut State, settings: eu4_harmony_core_world::economy::EconomySliders, mut seed: bool) -> Result<Vec<usize>> {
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
    for (pair, slot) in expenses[5..].chunks_exact(2).zip(SLIDERS) {
        let value = state.rows.entry(pair[0])?;
        if w.m.ptr(state.page + slot + 8)? != value {
            sliders::install(w, state.page, slot, pair[1], value)?;
            seed = true;
        }
    }
    if seed {
        sliders::seed(w, state.page, settings)?;
    }
    Ok(expenses)
}

// The order in the overlapping box determines which item wins a hit test.
fn unlock_order(effect: Effect) -> u8 {
    use Effect::*;
    match effect {
        AllowedIdeaGroups | GoverningCapacity | ProductionEfficiency | AdministrativeEfficiency | DevelopmentCostModifier | AcceptedCultures => 0,
        NavalMorale => 3,
        Maintenance => 4,
        TradeEfficiency | TradeRange | Range | ColonialGrowth => 5,
        MilitaryTactics => 8,
        LandMorale | SupplyLimit | Combatwidth | Engagement => 9,
        InfFire | CavFire | ArtFire => 10,
        InfShock | CavShock | ArtShock => 11,
        Maneuver => 12,
    }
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
        if at != 0 && !(main.is_empty() && delayed.is_empty()) {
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
        if let Some(field) = self.w.label(root, name)? {
            self.w.text(field, value.as_bytes())?;
        }
        Ok(())
    }
    fn label_pair(&mut self, root: usize, name: &CStr, value: &GameText, tip: &Tip) -> Result<()> {
        if let Some(field) = self.w.label(root, name)? {
            self.w.text(field, value.as_bytes())?;
            self.tip_full(field.0, &tip.main, &tip.delayed);
        }
        Ok(())
    }
    fn icon_pair(&mut self, root: usize, name: &CStr, frame: Option<i32>, tip: &Tip) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            if let Some(frame) = frame {
                self.w.frame(FrameTarget::Icon(icon), frame)?;
            }
            self.tip_full(icon.0, &tip.main, &tip.delayed);
        }
        Ok(())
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
    fn button(&mut self, root: usize, name: &CStr, action: Action, enabled: bool, main: &GameText, delayed: &GameText) -> Result<()> {
        if let Some(button) = self.w.button(root, name)? {
            self.w.enabled(button, enabled)?;
            self.tip_full(button.0, main, delayed);
            if enabled {
                self.actions.insert(DisplayedObjectId::from_addr(button.0), action);
            }
        }
        Ok(())
    }
    fn offer(&mut self, root: usize, name: &CStr, o: &Offer) -> Result<()> {
        self.offer_with_shift(root, name, o, None)
    }
    fn offer_with_shift(&mut self, root: usize, name: &CStr, o: &Offer, shifted: Option<&Offer>) -> Result<()> {
        let question = |o: &Offer| o.confirm.clone().map(|text| Question { command: o.command.clone(), text });
        let action = match question(o) {
            Some(ordinary) => Action::Ask(Box::new(Questions { ordinary, shifted: shifted.and_then(question) })),
            None => Action::Post(o.command.clone()),
        };
        self.button(root, name, action, o.enabled, &o.tooltip, &o.delayed)
    }
    fn toggle(&mut self, root: usize, name: &CStr, t: Toggle, enabled: bool, tip: &GameText) -> Result<()> {
        self.button(root, name, Action::Local(t), enabled, tip, &GameText::empty())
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
        self.value(root, c"name", &a.name)?;
        self.label_pair(root, c"value", &a.value, &a.tooltip)?;
        self.label_pair(root, c"value2", &a.secondary, &a.secondary_tooltip)
    }

    pub fn budget(&mut self, b: &Budget, expenses: &[usize]) -> Result<()> {
        let root = self.state.root;
        for (name, value) in [(c"take_loan_sum", &b.loan_size), (c"autonomy", &b.autonomy), (c"treasury", &b.treasury), (c"mercantilism", &b.mercantilism)] {
            self.value(root, name, value)?;
        }
        let h = &b.hovers;
        for (name, value, tip) in [
            (c"incomes_total", &b.income_total, &h.incomes_total),
            (c"expenses_total", &b.expense_total, &h.expenses_total),
            (c"balance", &b.balance, &h.balance),
            (c"war_exhaustion", &b.war_exhaustion, &h.war_exhaustion),
            (c"inflation_info", &b.inflation, &h.inflation_info),
            (c"development_base", &b.development, &h.development_base),
        ] {
            self.label_pair(root, name, value, tip)?;
        }
        self.icon_pair(root, c"inflation_dev_icon", Some(b.inflation_trend), &h.inflation_dev_icon)?;
        self.icon_pair(root, c"inflation_linechart_bg", None, &h.inflation_linechart)?;
        if let Some(icon) = self.w.icon(root, c"inflation_linechart")? {
            self.tip_full(icon.0, &h.inflation_linechart.main, &h.inflation_linechart.delayed);
            if self.state.chart.as_ref().is_none_or(|(id, samples)| *id != icon.0 || *samples != b.inflation_history) {
                chart::show(self.w, icon.0, &b.inflation_history)?;
                self.state.chart = Some((icon.0, b.inflation_history.clone()));
            }
        }
        let keys = (0..b.income.len() as u64).collect::<Vec<_>>();
        let income = self.state.rows.standard(self.w, root, b"incomes_listbox", b"countryeconomyview_listitem", &keys)?;
        for (row, a) in income.into_iter().zip(&b.income) {
            self.amount(row, a)?
        }
        let mut entries = expenses.iter().copied();
        for (index, a) in b.expenses.iter().enumerate() {
            let Some(row) = entries.next() else { break };
            self.amount(row, a)?;
            // The slider and the value above it are separate list entries.
            let Some(&slot) = index.checked_sub(5).and_then(|i| SLIDERS.get(i)) else { continue };
            let Some(slider_row) = entries.next() else { break };
            let tip = &a.slider_tip;
            for name in [c"name", c"value"] {
                if let Some(field) = self.w.label(slider_row, name)? {
                    self.tip_full(field.0, &tip.main, &tip.delayed);
                }
            }
            let bar = self.w.m.ptr(self.state.page + slot)?;
            if bar != 0 {
                self.tip_full(bar, &tip.main, &tip.delayed);
                for child in [GuiScrollbar::THUMB, GuiScrollbar::TRACK, GuiScrollbar::DECREMENT, GuiScrollbar::INCREMENT] {
                    self.tip_full(self.w.m.ptr(bar + child)?, &tip.main, &tip.delayed);
                }
            }
        }
        self.offer_with_shift(root, c"debase_currency", &b.debase, Some(&b.debase_all))?;
        self.offer(root, c"take_loan", &b.take)?;
        self.offer(root, c"repay_all_loans", &b.repay_all)?;
        self.offer(root, c"combat_inflation", &b.reduce)?;
        self.offer(root, c"go_bankrupt", &b.bankrupt)?;
        self.toggle(root, c"repay_loan", Toggle::Open, !b.loans.is_empty(), &b.repay)?;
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
        if let Some(icon) = self.w.icon(root, c"innovativeness_icon")? {
            self.w.scripted(icon.0, t.innovation.is_some())?;
        }
        if let Some(field) = self.w.label(root, c"innovativeness_text")? {
            self.w.scripted(field.0, t.innovation.is_some())?;
        }
        if let Some(v) = &t.innovation {
            self.label_pair(root, c"innovativeness_text", v, &t.innovation_tip)?;
            self.icon_pair(root, c"innovativeness_icon", None, &t.innovation_tip)?;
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
                let history = table.history.effect(total.effect);
                self.label(row, fields.label, &total.value, history)?;
                self.icon(row, fields.icon, None, history)?;
            }
            self.icon(row, c"buildings", None, &table.history.buildings)?;
            self.icon(row, c"tech_enable", None, &table.history.enable)?;
            let mut unlocks = Vec::new();
            let mut icons = Vec::new();
            for building in &table.buildings {
                let item = Template { key: (1 << 32) | building.index as u64, name: b"countrytechnologyview_researchbuildingitem" };
                icons.push((1, item, &building.tooltip, Some(&building.sprite), None));
            }
            for ability in &table.history.abilities {
                let item = Template { key: (3 << 32) | ability.index as u64, name: b"countrytechnologyview_enable_flag" };
                icons.push((6, item, &ability.name, Some(&ability.sprite), None));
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
                let history = &table.history.units[kind];
                self.icon_pair(row, icon, None, history)?;
                if let Some(unit) = t.units.get(kind) {
                    self.label_pair(row, label, &unit.name, &unit.tooltip)?;
                }
                if kind == 2 {
                    if let Some(field) = self.w.label(row, c"tech_unit_artillery_value")? {
                        self.tip_full(field.0, &history.main, &history.delayed);
                    }
                }
                if let Some(badge) = self.w.icon(row, unlock)? {
                    let next = table.units.get(kind).filter(|t| !t.is_empty());
                    self.w.visible(badge.0, next.is_some())?;
                    if let Some(tip) = next {
                        self.tip_full(badge.0, &history.main, &history.delayed);
                        let item = Template { key: (2 << 32) | kind as u64, name: b"countrytechnologyview_researchunititem" };
                        icons.push((if kind < 3 { 7 } else { 2 }, item, tip, None, Some(kind as i32 + 1)));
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
                if icons.iter().any(|(_, u, ..)| u.name == name) || !rows::available(self.w, name)? {
                    continue;
                }
                let item = Template { key: benefit.effect as u64, name };
                icons.push((unlock_order(benefit.effect), item, tip, None, None));
            }
            icons.sort_by_key(|item| item.0);
            unlocks.extend(icons.iter().map(|(_, t, ..)| Template { key: t.key, name: t.name }));
            let items = self.state.rows.unlocks(self.w, row, &unlocks)?;
            for (item, (_, _, tip, sprite, frame)) in items.into_iter().zip(icons) {
                if let Some(sprite) = sprite {
                    self.artwork(item, c"item_icon", sprite, false)?;
                }
                self.icon(item, c"item_icon", frame, tip)?;
            }
            rows::format_box(self.w, row, c"tech_researchitems")?;
            self.label(row, c"current_tech_level", &table.level, &table.current_tip)?;
            self.icon(row, c"current_techlevel_bg", None, &table.current_tip)?;
            self.value(row, c"tech_research_name", &table.next)?;
            self.value(row, c"tech_cost", &table.cost)?;
            self.icon(row, c"power_progress", Some(table.progress), &table.progress_tip)?;
            self.icon(row, c"power_progress_frame", None, &table.progress_tip)?;
            self.icon_pair(row, c"time_icon", None, &table.time_icon_tip)?;
            self.label_pair(row, c"time_value", &table.time, &table.time_value_tip)?;
            self.visible(row, c"power_progress", table.research.is_some())?;
            let keys = table.requirements.iter().map(|i| i.index as u64).collect::<Vec<_>>();
            let icons = self.state.rows.box_items(self.w, row, c"required_institutions_box", b"countrytechnologyview_requiredinstitution", &keys)?;
            for (item, requirement) in icons.into_iter().zip(&table.requirements) {
                self.artwork(item, c"item_icon", &requirement.sprite, false)?;
                self.icon(item, c"item_icon", Some(requirement.frame), &requirement.tooltip)?;
            }
            rows::format_box(self.w, row, c"required_institutions_box")?;
            if let Some(o) = &table.research {
                self.offer(row, c"tech_research", o)?
            } else if let Some(button) = self.w.button(row, c"tech_research")? {
                self.w.enabled(button, false)?;
            }
        }
        self.toggle(root, c"show_institutions", Toggle::Open, !t.institutions.is_empty(), &t.show_institutions)?;
        if let Some(child) = self.child(b"institutions_window")? {
            self.label(child, c"mod_institution_spread", &t.spread, &t.spread_tip)?;
            self.label(child, c"mod_embracement_cost", &t.embrace_cost, &t.embrace_cost_tip)?;
            self.icon(child, c"mod_institution_spread_icon", None, &t.spread_tip)?;
            self.icon(child, c"mod_embracement_cost_icon", None, &t.embrace_cost_tip)?;
            let keys = t.institutions.iter().map(|i| i.index as u64).collect::<Vec<_>>();
            let rows = self.state.rows.box_items(self.w, child, c"institutions", b"countrytechnologyview_institution", &keys)?;
            let selected = t
                .institutions
                .iter()
                .find(|i| Some(i.index) == self.state.local.institution)
                .or_else(|| t.institutions.iter().find(|i| !i.embraced))
                .or_else(|| t.institutions.first());
            if let Some(i) = selected {
                self.state.local.institution = Some(i.index);
                for (row, item) in rows.into_iter().zip(&t.institutions) {
                    self.toggle(row, c"item_button", Toggle::Select(item.index), true, &item.tab_tip)?;
                    if let Some(b) = self.w.button(row, c"item_button")? {
                        self.image(b.0, &item.sprite, false)?;
                        self.w.button_frame(b, 1 + i32::from(i.index == item.index))?
                    }
                }
                rows::format_box(self.w, child, c"institutions")?;
                self.value(child, c"origin", &i.origin_name)?;
                if let Some(icon) = self.w.icon(child, c"spread_info_icon")? {
                    self.w.scripted(icon.0, i.appeared)?;
                }
                if let Some(button) = self.w.button(child, c"goto_origin")? {
                    self.w.scripted(button.0, i.origin.is_some())?;
                }
                if let Some(id) = i.origin {
                    self.button(child, c"goto_origin", Action::Origin(id), i.origin_discovered, &i.origin_tip, &GameText::empty())?;
                }
                self.label(child, c"name", &i.name, &i.desc)?;
                self.icon(child, c"institution_red_banner", None, &i.desc)?;
                self.value(child, c"when_embraced_label", &i.when)?;
                self.value(child, c"when_embraced", &i.bonus)?;
                self.label_pair(child, c"country_progress_label", &t.progress_label, &i.share_tip)?;
                self.icon_pair(child, c"country_progress", Some(i.progress), &i.share_tip)?;
                self.icon_pair(child, c"country_progress_frame", None, &i.share_tip)?;
                if let Some(field) = self.w.label(child, c"embrace_cost")? {
                    self.w.visible(field.0, !i.cost.is_empty())?;
                    // Vanilla leaves the template or last displayed cost in the hidden field.
                    if !i.cost.is_empty() {
                        self.w.text(field, i.cost.as_bytes())?;
                        self.tip_full(field.0, &i.share_tip.main, &i.share_tip.delayed);
                    }
                }
                if let Some(button) = self.w.button(child, c"embrace_button")? {
                    self.w.scripted(button.0, !i.embraced)?;
                }
                if !i.embraced {
                    self.offer(child, c"embrace_button", &i.embrace)?;
                }
            }
        }
        Ok(())
    }

    fn group(&mut self, row: usize, g: &Group, mode: Mode<'_>) -> Result<()> {
        let national = matches!(mode, Mode::National(_));
        let title = if national { c"unique_ideas_idea_title" } else { c"ideas_idea_title" };
        if let Mode::National(tip) = mode {
            self.value(row, title, &g.name)?;
            if let Some(button) = self.w.button(row, c"unique_ideas_category")? {
                self.w.country_shield(super::super::gui_idler_addr(), button, self.actor, true)?;
                self.w.set(button.0, GuiElement::INDEX, &[button.0, self.actor.index() as usize])?;
            }
            let complete = g.unlocked >= g.ideas.len();
            if complete {
                self.artwork(row, c"unique_ideas_bonus_icon", &g.bonus_icon, true)?;
                self.label_pair(row, c"unique_ideas_bonus_desc", &g.bonus, tip)?;
                self.icon_pair(row, c"unique_ideas_bonus_icon", None, tip)?;
            } else {
                self.value(row, c"unique_ideas_bonus_desc", &GameText::empty())?;
            }
            if let Some(icon) = self.w.icon(row, c"unique_ideas_bonus_icon")? {
                self.w.scripted(icon.0, complete)?;
            }
            let mut lines = g.traditions.as_bytes().split(|b| *b == b'\n');
            for ((name, icon), path) in
                [(c"unique_ideas_start_desc_1", c"unique_ideas_start_icon_1"), (c"unique_ideas_start_desc_2", c"unique_ideas_start_icon_2")]
                    .into_iter()
                    .zip(&g.tradition_icons)
            {
                self.artwork(row, icon, path, true)?;
                let line = GameText::from_bytes(lines.next().unwrap_or_default()).map_err(|_| "invalid tradition")?;
                self.label_pair(row, name, &line, tip)?;
                self.icon_pair(row, icon, None, tip)?;
            }
        } else {
            self.artwork(row, c"ideas_category", &g.sprite, false)?;
            self.label_pair(row, title, &g.name, &g.category_tip)?;
            self.icon_pair(row, c"ideas_category", None, &g.category_tip)?;
            if mode == Mode::Taken {
                self.icon_pair(row, c"ideas_category_bg", None, &g.category_tip)?;
            }
            self.artwork(row, c"ideas_cost", &g.power_icon, false)?;
            self.value(row, c"unlocked_count", &g.count)?;
            self.icon(row, c"ideas_cost", None, &g.cost)?;
            self.icon_pair(row, c"ideas_bonus_icon", Some(1 + i32::from(g.unlocked >= g.ideas.len())), &g.bonus_tip)?;
            if let Some(o) = &g.action {
                if mode == Mode::Choice {
                    self.offer(row, c"ideagroup_background", o)?
                } else {
                    self.offer(row, c"abandon_idea_button", o)?
                }
            }
            if mode == Mode::Taken {
                let visible = g.unlocked < g.ideas.len();
                for name in [c"idea_progress", c"progress_frame_army"] {
                    self.visible(row, name, visible)?;
                }
                self.icon(row, c"idea_progress", Some(g.progress), &g.progress_tip)?;
                self.icon(row, c"progress_frame_army", None, &g.progress_tip)?;
            }
        }
        let template: &[u8] = match mode {
            Mode::National(_) => b"countryideaview_uniqueideaitem",
            Mode::Choice => b"countryideaview_selectideaitem",
            Mode::Taken => b"countryideaview_ideaitem",
        };
        let keys = g.ideas.iter().map(|i| u64::from(i.index)).collect::<Vec<_>>();
        let box_name = if national { c"unique_ideas" } else { c"ideas" };
        let entries = self.state.rows.box_items(self.w, row, box_name, template, &keys)?;
        for (pos, (entry, i)) in entries.into_iter().zip(&g.ideas).enumerate() {
            if let Some(icon) = self.w.icon(entry, c"idea_icon")? {
                self.image(icon.0, &i.texture, true)?;
                icons::tint(self.w, icon.0, mode == Mode::Choice || pos < g.unlocked)?;
                self.tip_full(icon.0, &i.tooltip, &i.delayed)
            }
            if mode == Mode::Taken {
                self.visible(entry, c"idea_icon_can_unlock", i.buy.as_ref().is_some_and(|o| o.enabled))?;
                self.visible(entry, c"idea_icon_cannot_unlock", pos >= g.unlocked && i.buy.as_ref().is_none_or(|o| !o.enabled))?;
                if let Some(o) = &i.buy {
                    self.offer(entry, c"idea_button", o)?
                } else if let Some(button) = self.w.button(entry, c"idea_button")? {
                    self.w.enabled(button, false)?;
                    self.tip_full(button.0, &i.tooltip, &i.delayed)
                }
            }
        }
        rows::format_box(self.w, row, box_name)
    }
    pub fn ideas(&mut self, i: &Ideas) -> Result<()> {
        let root = self.state.root;
        if let Some(g) = &i.national {
            self.group(root, g, Mode::National(&i.national_tip))?;
            self.icon(root, c"idea_unique_progress", Some(i.progress), &i.progress_tip)?;
            self.icon(root, c"progress_frame_army", None, &i.progress_tip)?;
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
                    self.group(row, g, Mode::Taken)?
                } else {
                    let slot = &i.slots[n];
                    let available = slot.available;
                    self.label(row, c"txt", &slot.label, &slot.tooltip)?;
                    // The next empty slot also opens a preview before its technology.
                    self.toggle(row, c"unlock", Toggle::Open, available || n == i.groups.len(), &slot.tooltip)?;
                    self.visible(row, c"available_idea_glow", available)?;
                }
            }
        }
        let next = i.slots.get(i.groups.len());
        if self.state.local.open && next.is_none() {
            self.state.local.apply(Toggle::Close);
        }
        let child = self.child(b"countryideaview_ideagroupunlock")?;
        if self.state.picker_visible || child.is_some() {
            self.state.picker_visible = true;
            picker_visibility(self.w, super::super::gui_idler_addr(), root, child.is_some())?;
            self.state.picker_visible = child.is_some();
        }
        if let Some(child) = child {
            if let Some(slot) = next {
                self.value(child, c"header", &slot.header)?;
            }
            for (kind, name) in [
                (PowerKind::Adm, b"adm_ideaunlockgroups_listbox"),
                (PowerKind::Dip, b"dip_ideaunlockgroups_listbox"),
                (PowerKind::Mil, b"mil_ideaunlockgroups_listbox"),
            ] {
                let choices = i.choices.iter().filter(|g| g.kind == kind).collect::<Vec<_>>();
                let keys = choices.iter().map(|g| g.index as u64).collect::<Vec<_>>();
                let rows = self.state.rows.standard(self.w, child, name, b"countryideaview_ideagroupunlocklistitem", &keys)?;
                for (row, g) in rows.into_iter().zip(choices) {
                    self.group(row, g, Mode::Choice)?
                }
            }
        }
        Ok(())
    }
}
#[test]
fn only_nonempty_tooltips_override_the_definition() {
    let memory = Memory { base: 0 };
    let pass = WidgetPass::new(&memory, &|| true);
    let mut state = State::default();
    let mut view = Projection::new(&pass, &mut state, Tag(1));
    let empty = GameText::empty();
    let line = GameText::from_bytes(b"detail").unwrap();
    view.tip_full(1, &empty, &empty);
    view.tip_full(0, &line, &empty);
    assert!(view.tips.is_empty());
    view.tip_full(2, &empty, &line);
    view.tip(2, &empty);
    assert_eq!(view.tips[&DisplayedObjectId::from_addr(2)].delayed, line);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode<'a> {
    National(&'a Tip),
    Taken,
    Choice,
}
