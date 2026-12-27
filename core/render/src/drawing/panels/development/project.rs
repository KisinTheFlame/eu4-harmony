use super::super::{widgets::FrameTarget, GameText, PublicationSeq};
use super::*;
use eu4_harmony_core_native::objects::{GuiElement, GuiScrollbar};
use eu4_harmony_core_world::domain::development::{Amount, Budget, Effect, Group, Ideas, Offer, PowerKind, Research, Tip};
use rows::Template;
use std::ffi::CStr;
use tooltips::{HoverSource, TipSet};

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
        self.state.receivers.sync(host, self.actions, |button, action| bind(kind, host, button, self.actor, action))?;
        if !tooltips::publish_host(host, sequence, self.tips) {
            return Err("country tooltip capacity exceeded".into());
        }
        Ok(())
    }
    fn label(&mut self, root: usize, name: &CStr, text: &GameText, tip: &impl HoverSource) -> Result<()> {
        if let Some(field) = self.w.label(root, name)? {
            self.w.text(field, text.as_bytes())?;
            self.tips.tip(field.0, tip)
        }
        Ok(())
    }
    fn value(&mut self, root: usize, name: &CStr, value: &GameText) -> Result<()> {
        if let Some(field) = self.w.label(root, name)? {
            self.w.text(field, value.as_bytes())?;
        }
        Ok(())
    }
    fn icon(&mut self, root: usize, name: &CStr, frame: Option<i32>, tip: &impl HoverSource) -> Result<()> {
        if let Some(icon) = self.w.icon(root, name)? {
            if let Some(frame) = frame {
                self.w.frame(FrameTarget::Icon(icon), frame)?
            }
            self.tips.tip(icon.0, tip)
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
            self.tips.pair(button.0, main, delayed);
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
        self.label(root, c"value", &a.value, &a.tooltip)?;
        self.label(root, c"value2", &a.secondary, &a.secondary_tooltip)
    }

    fn taxes(&mut self, taxes: &eu4_harmony_core_world::domain::development::WarTaxes) -> Result<()> {
        if let Some(button) = self.w.button(self.state.root, c"raise_wartaxes")? {
            // Vanilla leaves this enabled so the player can read the reason.
            self.w.enabled(button, true)?;
            self.w.button_frame(button, 1 + i32::from(taxes.raised))?;
            self.tips.tip(button.0, &taxes.tip);
            let action = if taxes.eligible {
                Action::Post(Command::WarTaxes { expected_raised: taxes.raised, target_raised: !taxes.raised })
            } else {
                Action::Ineligible
            };
            self.actions.insert(DisplayedObjectId::from_addr(button.0), action);
        }
        if self.state.page != 0 {
            let at = self.state.page + guards::PAGE_WAR_TAXES_INVERSE;
            let inverse = u8::from(!taxes.raised);
            if self.w.m.u8(at)? != inverse {
                self.w.m.write(at, &[inverse])?;
            }
        }
        Ok(())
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
            self.label(root, name, value, tip)?;
        }
        self.icon(root, c"inflation_dev_icon", Some(b.inflation_trend), &h.inflation_dev_icon)?;
        self.icon(root, c"inflation_linechart_bg", None, &h.inflation_linechart)?;
        if let Some(icon) = self.w.icon(root, c"inflation_linechart")? {
            self.tips.tip(icon.0, &h.inflation_linechart);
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
                    self.tips.tip(field.0, tip);
                }
            }
            let bar = self.w.m.ptr(self.state.page + slot)?;
            if bar != 0 {
                self.tips.tip(bar, tip);
                for child in [GuiScrollbar::THUMB, GuiScrollbar::TRACK, GuiScrollbar::DECREMENT, GuiScrollbar::INCREMENT] {
                    self.tips.tip(self.w.m.ptr(bar + child)?, tip);
                }
            }
        }
        self.taxes(&b.war_taxes)?;
        if let Some(button) = self.w.button(root, c"debase_currency")? {
            self.w.scripted(button.0, b.debase.is_some())?;
            if let Some(debase) = &b.debase {
                self.offer_with_shift(root, c"debase_currency", &debase.ordinary, debase.shifted.as_ref())?;
            }
        }
        self.offer(root, c"take_loan", &b.take)?;
        self.offer(root, c"repay_all_loans", &b.repay_all)?;
        self.offer(root, c"combat_inflation", &b.reduce)?;
        self.offer(root, c"go_bankrupt", &b.bankrupt)?;
        self.toggle(root, c"repay_loan", Toggle::Open, !b.loans.is_empty(), &b.repay)?;
        if let Some(child) = self.child(b"countryeconomyview_repayloan")? {
            self.value(child, c"title", &b.repay_title)?;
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

    pub fn research(&mut self, t: &Research, lease: &PublicationLease<'_>) -> Result<()> {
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
            self.label(root, c"innovativeness_text", v, &t.innovation_tip)?;
            self.icon(root, c"innovativeness_icon", None, &t.innovation_tip)?;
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
                self.icon(row, icon, None, history)?;
                if let Some(unit) = t.units.get(kind) {
                    self.label(row, label, &unit.name, &unit.tooltip)?;
                }
                if kind == 2 {
                    if let Some(field) = self.w.label(row, c"tech_unit_artillery_value")? {
                        self.tips.tip(field.0, history);
                    }
                }
                if let Some(badge) = self.w.icon(row, unlock)? {
                    let next = table.units.get(kind).filter(|t| !t.is_empty());
                    self.w.visible(badge.0, next.is_some())?;
                    if let Some(tip) = next {
                        self.tips.tip(badge.0, history);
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
            self.icon(row, c"time_icon", None, &table.time_icon_tip)?;
            self.label(row, c"time_value", &table.time, &table.time_value_tip)?;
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
                let tips = self.state.institution_tips(i.index, lease)?;
                if let Some(label) = self.w.label(child, c"origin")? {
                    self.w.text(label, i.origin_name.as_bytes())?;
                    if let Some(tips) = tips.filter(|_| i.origin.is_none()) {
                        self.tips.tip(label.0, &tips.origin);
                    }
                }
                if let Some(icon) = self.w.icon(child, c"spread_info_icon")? {
                    self.w.scripted(icon.0, i.appeared)?;
                    if let Some(tips) = tips.filter(|_| i.appeared) {
                        self.tips.tip(icon.0, &tips.spread);
                    }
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
                self.label(child, c"country_progress_label", &t.progress_label, &i.share_tip)?;
                self.icon(child, c"country_progress", Some(i.progress), &i.share_tip)?;
                self.icon(child, c"country_progress_frame", None, &i.share_tip)?;
                if let Some(field) = self.w.label(child, c"embrace_cost")? {
                    self.w.visible(field.0, !i.cost.is_empty())?;
                    // Vanilla leaves the template or last displayed cost in the hidden field.
                    if !i.cost.is_empty() {
                        self.w.text(field, i.cost.as_bytes())?;
                        self.tips.tip(field.0, &i.share_tip);
                    }
                }
                if let Some(button) = self.w.button(child, c"embrace_button")? {
                    self.w.scripted(button.0, !i.embraced)?;
                }
                if !i.embraced {
                    self.offer(child, c"embrace_button", &i.embrace)?;
                }
            } else {
                self.state.detail.reset();
            }
        } else {
            self.state.detail.reset();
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
                self.w.enabled(button, true)?;
                self.actions.insert(DisplayedObjectId::from_addr(button.0), Action::NationalIdeas(self.actor));
            }
            let complete = g.unlocked >= g.ideas.len();
            if complete {
                self.artwork(row, c"unique_ideas_bonus_icon", &g.bonus_icon, true)?;
                self.label(row, c"unique_ideas_bonus_desc", &g.bonus, tip)?;
                self.icon(row, c"unique_ideas_bonus_icon", None, tip)?;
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
                self.label(row, name, &line, tip)?;
                self.icon(row, icon, None, tip)?;
            }
        } else {
            self.artwork(row, c"ideas_category", &g.sprite, false)?;
            self.label(row, title, &g.name, &g.category_tip)?;
            self.icon(row, c"ideas_category", None, &g.category_tip)?;
            if mode == Mode::Taken {
                self.icon(row, c"ideas_category_bg", None, &g.category_tip)?;
            }
            self.artwork(row, c"ideas_cost", &g.power_icon, false)?;
            self.value(row, c"unlocked_count", &g.count)?;
            self.icon(row, c"ideas_cost", None, &g.cost)?;
            self.icon(row, c"ideas_bonus_icon", Some(1 + i32::from(g.unlocked >= g.ideas.len())), &g.bonus_tip)?;
            if mode == Mode::Taken {
                if let Some(button) = self.w.button(row, c"abandon_idea_button")? {
                    self.w.scripted(button.0, g.action.is_some())?;
                }
            }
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
                self.tips.pair(icon.0, &i.tooltip, &i.delayed)
            }
            if mode == Mode::Taken {
                self.visible(entry, c"idea_icon_can_unlock", i.buy.as_ref().is_some_and(|o| o.enabled))?;
                self.visible(entry, c"idea_icon_cannot_unlock", pos >= g.unlocked && i.buy.as_ref().is_none_or(|o| !o.enabled))?;
                if let Some(o) = &i.buy {
                    self.offer(entry, c"idea_button", o)?
                } else if let Some(button) = self.w.button(entry, c"idea_button")? {
                    self.w.enabled(button, false)?;
                    self.tips.pair(button.0, &i.tooltip, &i.delayed)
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
    view.tips.pair(1, &empty, &empty);
    view.tips.pair(0, &line, &empty);
    assert!(view.tips.is_empty());
    view.tips.pair(2, &empty, &line);
    view.tips.tip(2, &empty);
    assert_eq!(view.tips[&DisplayedObjectId::from_addr(2)].delayed, line);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode<'a> {
    National(&'a Tip),
    Taken,
    Choice,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn war_taxes_keep_hover_and_only_sound_after_submission() {
        use crate::drawing::{
            animations::APP_SERVICES,
            audio::{ACTIVE_VOICE, LOOK_UP_SOUND, PLAY_SOUND},
            panels::{self, world_executor, Revision, SessionId, Viewer, BUTTON},
        };
        use eu4_harmony_core_native::{
            objects::{application, gui::classes, GuiButton},
            points::register_checked,
            test_image::{Image, Object},
        };
        use eu4_harmony_core_world::domain::development::WarTaxes;
        thread_local! {
            static VOICE_ACTIVE: Cell<bool> = const { Cell::new(false) };
            static PLAYED_COUNT: Cell<usize> = const { Cell::new(0) };
        }
        extern "C" fn find(root: usize, name: *const std::ffi::c_char, out: &mut usize) -> usize {
            assert_eq!(unsafe { CStr::from_ptr(name) }, c"raise_wartaxes");
            *out = Memory { base: 0 }.ptr(root + 8).unwrap();
            1
        }
        extern "C" fn enable(button: usize, value: usize) {
            Memory { base: 0 }.write(button + GuiButton::TRANSPARENT, &[u8::from(value == 0)]).unwrap();
        }
        let _lock = panels::test_publication_lock();
        extern "C" fn lookup_sound(_system: usize, name_ptr: usize, flag: u8) -> usize {
            let text = unsafe { std::ffi::CStr::from_ptr(name_ptr as *const std::ffi::c_char) }.to_bytes();
            assert_eq!(text, b"war_taxes");
            assert_eq!(flag, 1);
            0xdead_beef
        }
        extern "C" fn active_voice(sound: usize) -> u8 {
            assert_eq!(sound, 0xdead_beef);
            u8::from(VOICE_ACTIVE.get())
        }
        extern "C" fn play_sound(_system: usize, sound: usize, flags: u32, volume: f32, pan: f32) {
            assert_eq!(sound, 0xdead_beef);
            assert_eq!(flags, 0);
            assert_eq!(volume.to_bits(), 1.0f32.to_bits());
            assert_eq!(pan.to_bits(), 0.0f32.to_bits());
            PLAYED_COUNT.set(PLAYED_COUNT.get() + 1);
        }

        register_checked(&crate::drawing::tests::declared());
        PLAYED_COUNT.set(0);
        let audio_sys = Object::new(0x20).u64(0, 1);
        let holder = Object::new(0x10).u64(0, audio_sys.at() as u64);
        let app = Object::new(APP_SERVICES + 8).u64(APP_SERVICES, holder.at() as u64);
        let image = Image::new();
        image
            .u64(application::globals::APP, app.at() as u64)
            .function(LOOK_UP_SOUND.rva(), lookup_sound as *const ())
            .function(ACTIVE_VOICE.rva(), active_voice as *const ())
            .function(PLAY_SOUND, play_sound as *const ());
        let m = image.memory();

        image
            .u64(classes::WINDOW + 0x78, m.at(BUTTON) as u64)
            .u64(classes::BUTTON + GuiElement::ENABLE, enable as *const () as usize as u64)
            .u64(classes::BUTTON + GuiElement::FRAME, 0)
            .function(BUTTON.rva(), find as *const ());
        let button = Object::new(0x300).u64(0, m.at(classes::BUTTON) as u64).u8(GuiButton::TRANSPARENT, 1);
        let root = Object::new(0x100).u64(0, m.at(classes::WINDOW) as u64).u64(8, button.at() as u64);
        let page = Object::new(0x600);
        let actor = Tag(0x0100_0001_0041_5246);
        let bus = world_executor();
        bus.install_world(true, SessionId::FIRST, Viewer::Player(actor)).unwrap();
        bus.publish_initial(Revision::new(1), |_| Ok(())).unwrap();
        let _pass = GuiPassGuard::enter(m, None);
        let widgets = WidgetPass::new(m, &|| true);
        let mut state = State { page: page.at(), root: root.at(), ..Default::default() };
        let id = DisplayedObjectId::from_addr(button.at());
        let host = HostWindowId::from_addr(root.at());
        let tip = Tip::new(GameText::from_bytes("Tax").unwrap(), GameText::from_bytes("Cost").unwrap());
        let mut previous = None;
        for (raised, eligible, active, queued, played) in [(false, false, false, 0, 0), (false, true, true, 1, 0), (true, true, false, 2, 1)] {
            VOICE_ACTIVE.set(active);
            let mut projection = Projection::new(&widgets, &mut state, actor);
            projection.taxes(&WarTaxes { raised, eligible, tip: tip.clone() }).unwrap();
            assert_eq!(projection.tips[&id], tip.hover());
            projection.state.receivers.sync(host, projection.actions, |button, action| bind(Page::Economy, host, button, actor, action)).unwrap();
            assert_eq!(m.u8(button.at() + GuiButton::TRANSPARENT), Ok(0));
            assert_eq!(m.i32(button.at() + GuiButton::FRAME), Ok(1 + i32::from(raised)));
            assert_eq!(m.u8(page.at() + guards::PAGE_WAR_TAXES_INVERSE), Ok(u8::from(!raised)));
            if let Some(old) = previous.take() {
                assert!(!panels::PressCredential::valid_stamp(&old));
            }
            let action = crate::drawing::actions::Action::resolve(0, button.at()).unwrap();
            let credential = action.credential(m, id).unwrap();
            assert_eq!(action.is_local_gui(), !eligible);
            action.apply(m, 0, credential.press_stamp).unwrap();
            previous = Some(credential);
            assert_eq!(bus.metrics().pending_ordered_inputs, queued);
            assert_eq!(PLAYED_COUNT.get(), played);
        }
    }
}
