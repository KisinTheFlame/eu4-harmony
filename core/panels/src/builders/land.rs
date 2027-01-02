use super::*;

use eu4_harmony_core_domain::builders::LandMenu;

pub(super) fn header(p: &mut Pass, host: &Host, data: Option<&Snapshot>) -> Result<()> {
    let selected = if matches!(host.query, Some(Query::Companies | Query::Hire(_))) {
        1
    } else if host.templates {
        2
    } else {
        0
    };
    let buttons = [
        (c"build_troops_button", Local::LandTemplates(false)),
        (c"recruit_mercs_button", Local::Select(Query::Companies)),
        (c"land_templates_button", Local::LandTemplates(true)),
    ];
    for (i, (name, action)) in buttons.into_iter().enumerate() {
        let tip = match data {
            Some(Snapshot::Land(menu)) => Some(&menu.tabs[i]),
            _ => None,
        };
        p.button(ButtonNode::local(name, action, tip).frame(1 + i32::from(selected == i)))?;
    }
    Ok(())
}

pub(super) fn unit_key(kind: u8, category: u8) -> usize {
    usize::from(u16::from_le_bytes([kind, category]))
}

#[cfg(test)]
#[test]
fn special_regiments_keep_their_own_rows_and_land_map_tool() {
    assert_ne!(unit_key(0, 0), unit_key(0, 2));
    assert_ne!(unit_key(0, 2), unit_key(1, 2));
    assert_ne!(unit_key(0, 2), unit_key(0, 8));
    let tool = Query::SpecialLand { kind: 1, category: 2 };
    assert!(construction::map_tool(tool));
    assert_eq!(construction::query(Tab::Land as u32, Some(tool)), Some(tool));
    assert_eq!(construction::query(Tab::Navy as u32, Some(tool)), Some(Query::Tab(Tab::Navy)));
}

pub(super) fn limits(p: &mut Pass, title: &GameText, limit: &GameText, production: &GameText) -> Result<()> {
    for (name, value) in [(c"macro_title", title), (c"force_limit", limit), (c"units_in_production", production)] {
        p.field(LabelNode::new(name, Some(value.as_bytes()), TipSpec::Empty).row().show(Scripted(true)))?;
    }
    Ok(())
}
pub(super) fn project(p: &mut Pass, host: &mut Host, menu: &LandMenu) -> Result<()> {
    if matches!(host.query, Some(Query::Train(plan)) if !plan.fleet && !menu.templates.iter().any(|t| t.plan == plan)) {
        host.select(Some(Query::Tab(Tab::Land)));
    }
    limits(p, &menu.title, &menu.limit, &menu.production)?;
    let templates = host.templates;
    let banner: &[u8] = if templates { b"build_category_entry_land_template" } else { b"build_category_entry_land" };
    let sections = [RowSpec::new(0, banner), RowSpec::new(1, b"build_content_entry")];
    let mut resized = false;
    p.rows(ListSpec::smooth(b"content_list").visible(true), sections, |p, i| {
        if i == 0 {
            let (title, icons, tips) = if templates {
                (&menu.template_title, [c"infantry_icon", c"cavalry_icon", c"artillery_icon"], &menu.classes)
            } else {
                (&menu.title, [c"fire_icon", c"shock_icon", c"morale_icon"], &menu.stats)
            };
            p.text(c"title", title.as_bytes())?;
            for (icon, help) in icons.into_iter().zip(tips) {
                p.image(IconNode::new(icon, help))?;
            }
            return Ok(());
        }
        if templates {
            p.list(b"list_to_fill", b"window_for_army_template", 0..=menu.templates.len(), |p, i| {
                let item = menu.templates.get(i);
                p.text(c"unit_name", item.map_or(&menu.create, |t| &t.name).as_bytes())?;
                for (j, field) in [c"inf", c"cav", c"art"].into_iter().enumerate() {
                    p.text(field, item.map(|t| t.plan.counts[j].to_string()).unwrap_or_default())?;
                }
                let delete = item
                    .zip(menu.template_deletes.get(i))
                    .and_then(|(t, prompt)| t.delete(p.actor()).map(|cmd| Intent::Prompt(p.actor(), cmd, Box::new(prompt.clone()))));
                p.button(ButtonNode::new(c"delete_button", click(delete), TipSpec::Empty).show(Scripted(item.is_some())))?;
                let query = item.map_or(Query::Tab(Tab::ArmyTemplate), |t| Query::Train(t.plan));
                let selected = item.is_some() && host.query == Some(query);
                let action = if selected { Local::LandTemplates(true) } else { Local::Select(query) };
                if let Some(key) = p.toggle_build(selected, action, TipSpec::Empty, false, None)?.filter(|_| selected) {
                    for (index, destination) in menu.destinations.iter().enumerate() {
                        host.province_rows.insert(destination.province.get(), index);
                        host.targets.insert(destination.province.get(), key);
                    }
                }
                Ok(())
            })
        } else {
            p.list(b"list_to_fill", b"window_for_land_units", menu.units.iter().map(|u| unit_key(u.kind, u.category)), |p, i| {
                let unit = &menu.units[i];
                p.text(c"unit_name", unit.name.as_bytes())?;
                p.text(c"base_cost", unit.cost.as_bytes())?;
                p.text(c"amount", unit.amount.as_bytes())?;
                let show = Element(!unit.sailors.is_empty());
                p.image(IconNode::new(c"icon_sailors", TipSpec::Empty).show(show))?;
                p.field(LabelNode::new(c"sailors", Some(unit.sailors.as_bytes()), TipSpec::Empty).row().show(show))?;
                p.image(IconNode::new(c"icon_type", TipSpec::Empty).frame(Some(i32::from(unit.kind) + 1)))?;
                for (name, value) in [c"fire_offensive", c"fire_defensive", c"shock_offensive", c"shock_defensive", c"morale_offensive", c"morale_defensive"]
                    .into_iter()
                    .zip(unit.pips)
                {
                    p.image(IconNode::new(name, TipSpec::Empty).frame(Some(value + 1)))?;
                }
                let query = unit.query();
                let selected = host.query == Some(query);
                let next = if selected { Query::Tab(Tab::Land) } else { query };
                if let Some(key) = p.toggle_build(selected, Local::Select(next), (&unit.tooltip, &unit.delayed), false, None)?.filter(|_| selected) {
                    for (index, destination) in menu.destinations.iter().enumerate() {
                        host.province_rows.insert(destination.province.get(), index);
                        host.targets.insert(destination.province.get(), key);
                    }
                }
                Ok(())
            })
        }?;
        resized |= construction::fit_list_to_fill(p)?;
        Ok(())
    })?;
    if resized {
        construction::relayout_content(p)?;
    }
    Ok(())
}
