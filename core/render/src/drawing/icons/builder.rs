use super::values::*;
use crate::drawing::{panels::builders::MapRows, publication::Publication};
use eu4_harmony_core_world::domain::{
    builders::{Query, Tab},
    DomainCommand,
};

pub(super) fn icons(page: &MapRows, p: &Publication, icons: &PublishedMapIcons) -> Vec<MapIcon> {
    if page.root.is_null() {
        return vec![];
    }
    let pool = match page.query {
        Query::Building(_) | Query::BuildingWithSubjects(_) => 5,
        Query::Recruit(_) | Query::Hire(_) => 6,
        Query::Train(_) => 7,
        Query::Tab(Tab::Cores | Tab::Missionaries | Tab::Culture) | Query::MissionariesWithSubjects | Query::Culture(_) => 8,
        Query::Tab(Tab::Autonomy) => 16,
        Query::Tab(Tab::Development) | Query::DevelopmentWithSubjects => 17,
        Query::Tab(Tab::Exploit) => 27,
        _ => return vec![],
    };
    let amount = |n: i32| format!("{:.2}", f64::from(n) / 1000.);
    page.rows
        .iter()
        .filter(|r| page.includes(r))
        .filter_map(|r| {
            let id = r.province;
            let mut icon = MapIcon::new(pool, id, icons.centers.get(id.get() as usize).copied().flatten()?);
            let choice =
                |i: usize| r.choices.get(i).and_then(|c| c.order.clone()).map(|order| Action::Order(page.actor, Box::new(DomainCommand::Builders(order))));
            let first = r.choices.first();
            let cost = first.map_or(0, |c| c.cost);
            let gain = first.map_or(0, |c| c.gain);
            let label = first.map_or(&[][..], |c| c.label.as_bytes());
            if matches!(pool, 5 | 17 | 27) {
                icon.shield(c"country_shield", p.provinces().get(id)?.owner.filter(|t| *t != page.actor));
            }
            if pool <= 8 {
                icon.button(c"build_button", choice(0));
            }
            match pool {
                5 => {
                    icon.text(c"building_slots", r.free_slots.to_string());
                    icon.text(c"building_cost", amount(cost));
                    icon.text(c"building_info", amount(gain));
                    icon.show(c"bg", gain != 0);
                    icon.show(c"bg_simple", gain == 0);
                }
                6 | 7 => {
                    icon.text(c"unit_info", if label.is_empty() { amount(cost).into_bytes() } else { label.to_vec() });
                    icon.text(c"duration", r.detail.as_bytes());
                }
                8 => {
                    icon.text(c"info_left", cost.to_string());
                    icon.text(c"info_right", if label.is_empty() { amount(gain).into_bytes() } else { label.to_vec() });
                }
                16 => {
                    icon.button(c"increase_button", choice(0));
                    icon.button(c"decrease_button", choice(1));
                    icon.text(c"autonomy", amount(r.autonomy));
                    icon.text(c"unrest", amount(r.unrest));
                }
                _ => {
                    let exploit = pool == 27;
                    let names = if exploit { [c"tax", c"sailor", c"manpower"] } else { [c"tax", c"production", c"manpower"] };
                    let buttons =
                        if exploit { [c"tax_button", c"sailor_button", c"manpower_button"] } else { [c"tax_button", c"production_button", c"manpower_button"] };
                    for i in 0..3 {
                        icon.button(buttons[i], choice(i));
                        icon.text(
                            names[i],
                            r.choices.get(i).map(|c| if exploit { amount(c.gain).into_bytes() } else { c.label.as_bytes().to_vec() }).unwrap_or_default(),
                        );
                    }
                    if !exploit {
                        icon.text(c"cost", cost.to_string());
                        icon.text(c"building_dev_cost", ((r.development.tax + r.development.production + r.development.manpower) / 1000).to_string());
                        icon.sprite(c"onmap_tradegood_icon", (r.icon > 0).then_some(r.icon));
                    }
                }
            }
            Some(icon)
        })
        .collect()
}
