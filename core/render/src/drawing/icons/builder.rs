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
        Query::Building(_) | Query::BuildingWithSubjects(_) | Query::Manufactory | Query::ManufactoryWithSubjects => 5,
        Query::Recruit(_) | Query::SpecialLand { .. } | Query::SpecialNavy { .. } | Query::Flagship => 6,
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
        .filter(|r| r.map_icon && page.includes(r))
        .filter_map(|r| {
            let id = r.province;
            let mut icon = MapIcon::new(pool, id, icons.centers.get(id.get() as usize).copied().flatten()?);
            let choice = |i: usize| {
                let order = r.choices.get(i)?.order.as_ref()?;
                Some(if page.query == Query::Flagship {
                    Action::Flagship(id)
                } else {
                    Action::Order(page.actor, Box::new(DomainCommand::Builders(order.clone())))
                })
            };
            let first = r.choices.first();
            let cost = first.map_or(0, |c| c.cost);
            let gain = first.map_or(0, |c| c.gain);
            let label = first.map_or(&[][..], |c| c.label.as_bytes());
            let attach_tip = |icon: &mut MapIcon, control: &'static std::ffi::CStr, i: usize| {
                if let Some(c) = r.choices.get(i) {
                    let (main, delayed) = if c.tooltip.is_empty() { (c.delayed.as_bytes(), &[][..]) } else { (c.tooltip.as_bytes(), c.delayed.as_bytes()) };
                    icon.tooltip(control, main, delayed);
                }
            };
            if matches!(pool, 5 | 17 | 27) {
                icon.shield(c"country_shield", p.provinces().get(id)?.owner.filter(|t| *t != page.actor));
            }
            if pool <= 8 {
                icon.button(c"build_button", choice(0));
                attach_tip(&mut icon, c"build_button", 0);
            }
            match pool {
                5 => {
                    icon.text(c"building_slots", r.free_slots.to_string());
                    icon.text(c"building_cost", r.detail.as_bytes());
                    icon.text(c"building_info", label);
                    icon.show(c"bg", gain != 0);
                    icon.show(c"bg_simple", gain == 0);
                }
                6 | 7 => {
                    let mut info = if label.is_empty() { amount(cost).into_bytes() } else { label.to_vec() };
                    if !r.detail.is_empty() {
                        info.extend_from_slice(b"   ");
                        info.extend_from_slice(r.detail.as_bytes());
                    }
                    icon.text(c"unit_info", info);
                    icon.text(c"duration", r.detail.as_bytes());
                }
                8 => {
                    let color: &[u8] = if first.is_some_and(|c| c.order.is_some()) { b"\xa7G" } else { b"\xa7R" };
                    let (left, right) = match page.tab {
                        Tab::Cores => (
                            [format!("{}% ", gain / 1000).as_bytes(), b"\xa3icon_overextension_text"].concat(),
                            [color, cost.to_string().as_bytes(), b"\xa3adm"].concat(),
                        ),
                        Tab::Missionaries => {
                            let monthly = first.map_or(0, |c| c.improvement_value);
                            let left = if gain < 1 { b"---\xa3time".to_vec() } else { [format!("{}", gain / 1000).as_bytes(), b"\xa3time"].concat() };
                            (left, [format!("{}% ", monthly / 1000).as_bytes(), b"\xa3change_religion_icon_text"].concat())
                        }
                        _ => ([label, b"\xa3time"].concat(), [color, cost.to_string().as_bytes(), b"\xa7!\xa3dip"].concat()),
                    };
                    icon.text(c"info_left", left);
                    icon.text(c"info_right", right);
                }
                16 => {
                    icon.button(c"increase_button", choice(0));
                    attach_tip(&mut icon, c"increase_button", 0);
                    icon.button(c"decrease_button", choice(1));
                    attach_tip(&mut icon, c"decrease_button", 1);
                    icon.text(c"autonomy", format!("{}%", r.autonomy / 1000));
                    icon.text(c"unrest", r.unrest_text.as_bytes());
                }
                _ => {
                    let exploit = pool == 27;
                    let names = if exploit { [c"tax", c"sailor", c"manpower"] } else { [c"tax", c"production", c"manpower"] };
                    let buttons =
                        if exploit { [c"tax_button", c"sailor_button", c"manpower_button"] } else { [c"tax_button", c"production_button", c"manpower_button"] };
                    for i in 0..3 {
                        icon.button(buttons[i], choice(i));
                        attach_tip(&mut icon, buttons[i], i);
                        icon.text(
                            names[i],
                            r.choices
                                .get(i)
                                .map(|c| {
                                    if exploit {
                                        match i {
                                            0 => crate::drawing::panels::builders::exploit_tax(c.gain).into_bytes(),
                                            1 => crate::drawing::panels::builders::exploit_sailors(c.gain).into_bytes(),
                                            _ => crate::drawing::panels::builders::exploit_manpower(c.gain).into_bytes(),
                                        }
                                    } else {
                                        c.label.as_bytes().to_vec()
                                    }
                                })
                                .unwrap_or_default(),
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
