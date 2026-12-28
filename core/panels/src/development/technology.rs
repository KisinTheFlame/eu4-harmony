//! Research tables follow the active templates. Only the selected
//! institution subscribes to the expensive province tooltips.
use super::*;
use eu4_harmony_core_domain::development::{Effect, Institution, Research, Table};
use Visibility::{Element, Scripted};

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
struct Unlock<'a> {
    order: u8,
    key: usize,
    template: &'static [u8],
    tip: &'a GameText,
    sprite: Option<&'a GameText>,
    frame: Option<i32>,
}

impl View<'_, '_> {
    pub(super) fn research(&mut self, state: &mut State, t: &Research, lease: &PublicationLease<'_>) -> Result<()> {
        self.label_tip(c"tech_group", &t.group, &t.penalty)?;
        self.label_tip(c"institution_penalty", &t.penalty, &t.penalty)?;
        let innovation = t.innovation.as_ref();
        let tip = innovation.map(|_| &t.innovation_tip);
        let visible = Scripted(innovation.is_some());
        self.image(IconNode::new(c"innovativeness_icon", tip).show(visible))?;
        self.field(LabelNode::new(c"innovativeness_text", innovation.map(GameText::as_bytes), tip).show(visible))?;

        let mut tables = Vec::new();
        for table in &t.tables {
            let name = format!("countrytechnologyview_table_{}", table.key);
            if rows::available(self.widgets(), name.as_bytes())? {
                tables.push((table, name));
            }
        }
        let templates = tables.iter().map(|(table, name)| RowSpec::new(table.index as usize, name.as_bytes()));
        self.rows(ListSpec::list(b"tables"), templates, |row, i| row.research_table(t, tables[i].0, &mut state.artwork))?;
        self.open_menu(c"show_institutions", Menu::Institutions(None), !t.institutions.is_empty(), &t.show_institutions)?;
        let selection = match state.menu.current() {
            Some(Menu::Institutions(index)) => Some(index),
            _ => None,
        };
        if let Some(mut child) = self.drawer(b"institutions_window", selection.is_some())? {
            let win = child.window().addr();
            child.widgets().set(win, GuiWindow::RAISE_NODE, &[win])?;
            child.institutions(state, t, selection.flatten(), lease)?;
        } else {
            state.detail.reset();
        }
        Ok(())
    }

    fn research_table(&mut self, t: &Research, table: &Table, artwork: &mut icons::Artwork) -> Result<()> {
        for total in &t.totals {
            let fields = effect_widgets(total.effect);
            let history = table.history.effect(total.effect);
            self.label_tip(fields.label, &total.value, history)?;
            self.image(IconNode::new(fields.icon, history))?;
        }
        self.image(IconNode::new(c"buildings", &table.history.buildings))?;
        self.image(IconNode::new(c"tech_enable", &table.history.enable))?;
        self.unlocks(t, table, artwork)?;
        self.label_tip(c"current_tech_level", &table.level, &table.current_tip)?;
        self.image(IconNode::new(c"current_techlevel_bg", &table.current_tip))?;
        self.label(c"tech_research_name", &table.next)?;
        self.label(c"tech_cost", &table.cost)?;
        self.image(IconNode::new(c"power_progress", &table.progress_tip).frame(Some(table.progress)).show(Element(table.research.is_some())))?;
        self.image(IconNode::new(c"power_progress_frame", &table.progress_tip))?;
        self.image(IconNode::new(c"time_icon", &table.time_icon_tip))?;
        self.label_tip(c"time_value", &table.time, &table.time_value_tip)?;
        let requirements = table.requirements.iter().map(|i| RowSpec::new(i.index as usize, b"countrytechnologyview_requiredinstitution"));
        self.artwork_group(c"required_institutions_box", requirements, |item, index| {
            let requirement = &table.requirements[index];
            artwork.image(item, IconNode::new(c"item_icon", &requirement.tooltip).frame(Some(requirement.frame)), &requirement.sprite)
        })?;
        if let Some(o) = &table.research {
            self.offer(c"tech_research", o)?;
        } else {
            self.button(ButtonNode::new(c"tech_research", Click::Decorative { enabled: false }, TipSpec::Empty))?;
        }
        Ok(())
    }

    fn unlocks(&mut self, t: &Research, table: &Table, artwork: &mut icons::Artwork) -> Result<()> {
        let mut icons = Vec::new();
        for building in &table.buildings {
            icons.push(Unlock {
                order: 1,
                key: (1 << 32) | building.index as usize,
                template: b"countrytechnologyview_researchbuildingitem",
                tip: &building.tooltip,
                sprite: Some(&building.sprite),
                frame: None,
            });
        }
        for ability in &table.history.abilities {
            icons.push(Unlock {
                order: 6,
                key: (3 << 32) | ability.index,
                template: b"countrytechnologyview_enable_flag",
                tip: &ability.name,
                sprite: Some(&ability.sprite),
                frame: None,
            });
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
            self.image(IconNode::new(icon, history))?;
            if let Some(unit) = t.units.get(kind) {
                self.label_tip(label, &unit.name, &unit.tooltip)?;
            }
            if kind == 2 {
                self.field(LabelNode::new(c"tech_unit_artillery_value", None, history))?;
            }
            let next = table.units.get(kind).filter(|t| !t.is_empty());
            let badge = IconNode::new(unlock, next.map(|_| history)).show(Element(next.is_some()));
            if self.image(badge)? {
                if let Some(tip) = next {
                    icons.push(Unlock {
                        order: if kind < 3 { 7 } else { 2 },
                        key: (2 << 32) | kind,
                        template: b"countrytechnologyview_researchunititem",
                        tip,
                        sprite: None,
                        frame: Some(kind as i32 + 1),
                    });
                }
            }
        }
        // The current game still ships these templates but hides all three government types.
        for (icon, name, unlock) in [
            (c"tech_gov_monarchy", c"tech_gov_monarchy_name", c"tech_gov_monarchy_unlock"),
            (c"tech_gov_republic", c"tech_gov_republic_name", c"tech_gov_republic_unlock"),
            (c"tech_gov_tribal", c"tech_gov_tribal_name", c"tech_gov_tribal_unlock"),
        ] {
            self.image(IconNode::new(unlock, TipSpec::Empty).show(Element(false)))?;
            self.image(IconNode::new(icon, TipSpec::Empty).show(Element(false)))?;
            self.field(LabelNode::new(name, None, TipSpec::Empty).show(Element(false)))?;
        }
        for benefit in &table.benefits {
            let template = effect_widgets(benefit.effect).template;
            if icons.iter().any(|u| u.template == template) || !rows::available(self.widgets(), template)? {
                continue;
            }
            icons.push(Unlock {
                order: unlock_order(benefit.effect),
                key: benefit.effect as usize,
                template,
                tip: &benefit.tooltip,
                sprite: None,
                frame: None,
            });
        }
        icons.sort_by_key(|item| item.order);
        let mut slot_width = None;
        let rows = icons.iter().map(|u| RowSpec::new(u.key, u.template));
        self.artwork_group(c"tech_researchitems", rows, |row, index| {
            let width = match slot_width {
                Some(width) => width,
                None => {
                    let first = row.window().addr();
                    let mut size = [0i32; 2];
                    row.widgets().call(first, GuiWindow::GET_SIZE, &[first, size.as_mut_ptr() as usize])?;
                    *slot_width.insert(size[0])
                }
            };
            let icon = &icons[index];
            let node = IconNode::new(c"item_icon", icon.tip).frame(icon.frame);
            row.paint(node, |w, item| {
                if let Some(sprite) = icon.sprite {
                    artwork.sprite(w, item.0, sprite)?;
                }
                let mut size = [0i32; 2];
                w.call(item.0, crate::widgets::ICON_SIZE, &[item.0, size.as_mut_ptr() as usize])?;
                let pos =
                    eu4_harmony_core_domain::input::GuiPos::new(((width as f32 - size[0] as f32) * 0.5) as i32, ((width as f32 - size[1] as f32) * 0.5) as i32);
                w.set(item.0, eu4_harmony_core_native::objects::GuiElement::PLACE, &[item.0, packed(pos)])
            })?;
            Ok(())
        })
    }

    fn institutions(&mut self, state: &mut State, t: &Research, index: Option<i32>, lease: &PublicationLease<'_>) -> Result<()> {
        self.label_tip(c"mod_institution_spread", &t.spread, &t.spread_tip)?;
        self.label_tip(c"mod_embracement_cost", &t.embrace_cost, &t.embrace_cost_tip)?;
        self.image(IconNode::new(c"mod_institution_spread_icon", &t.spread_tip))?;
        self.image(IconNode::new(c"mod_embracement_cost_icon", &t.embrace_cost_tip))?;
        let selected =
            t.institutions.iter().find(|i| Some(i.index) == index).or_else(|| t.institutions.iter().find(|i| !i.embraced)).or_else(|| t.institutions.first());
        let rows = t.institutions.iter().map(|i| RowSpec::new(i.index as usize, b"countrytechnologyview_institution"));
        self.artwork_group(c"institutions", rows, |row, index| {
            let item = &t.institutions[index];
            let action = Action::Local(Subpanel::Open(Menu::Institutions(Some(item.index))));
            let frame = 1 + i32::from(selected.is_some_and(|i| i.index == item.index));
            let node = ButtonNode::local(c"item_button", action, &item.tab_tip).frame(frame);
            row.paint_button(node, |w, button| state.artwork.sprite(w, button.0, &item.sprite))?;
            Ok(())
        })?;
        if let Some(i) = selected {
            state.menu = Subpanel::Open(Menu::Institutions(Some(i.index)));
            self.institution(t, i, state.institution_tips(i.index, lease)?)?;
        } else {
            state.detail.reset();
        }
        Ok(())
    }

    fn institution(&mut self, t: &Research, i: &Institution, tips: Option<&InstitutionTips>) -> Result<()> {
        self.label_tip(c"origin", &i.origin_name, tips.filter(|_| i.origin.is_none()).map(|t| &t.origin))?;
        self.image(IconNode::new(c"spread_info_icon", tips.filter(|_| i.appeared).map(|t| &t.spread)).show(Scripted(i.appeared)))?;
        let origin = i.origin.map_or(Click::Inactive, |id| click(Action::Origin(id), i.origin_discovered));
        self.button(ButtonNode::new(c"goto_origin", origin, &i.origin_tip).show(Scripted(i.origin.is_some())))?;
        self.label_tip(c"name", &i.name, &i.desc)?;
        self.image(IconNode::new(c"institution_red_banner", &i.desc))?;
        self.label(c"when_embraced_label", &i.when)?;
        self.label(c"when_embraced", &i.bonus)?;
        self.label_tip(c"country_progress_label", &t.progress_label, &i.share_tip)?;
        self.image(IconNode::new(c"country_progress", &i.share_tip).frame(Some(i.progress)))?;
        self.image(IconNode::new(c"country_progress_frame", &i.share_tip))?;
        // Vanilla leaves the template or last displayed cost in the hidden field.
        self.optional_label(c"embrace_cost", (!i.cost.is_empty()).then_some(&i.cost), &i.share_tip)?;
        self.button(ButtonNode::action(c"embrace_button", Some(&i.embrace)).show(Scripted(!i.embraced)))?;
        Ok(())
    }
}
