use super::*;
use eu4_harmony_core_world::domain::builders::Selection;
const HEADERS: [&[u8]; 13] = [
    b"land_units_header",
    b"",
    b"building_province_list_header",
    b"core_header",
    b"missionary_header",
    b"autonomy_header",
    b"culture_header",
    b"land_template_header",
    b"navy_template_header",
    b"development_header",
    b"states_header",
    b"diplomacy_header",
    b"exploit_header",
];
const TABS: [&CStr; 13] = [
    c"land_units_button",
    c"navy_units_button",
    c"buildings_button",
    c"core_button",
    c"missionary_button",
    c"autonomy_button",
    c"culture_button",
    c"",
    c"",
    c"development_button",
    c"states_button",
    c"diplomacy_button",
    c"exploit_button",
];
pub(super) fn tab(q: Query) -> Option<Tab> {
    Some(match q {
        Query::Tab(t) => t,
        Query::Train(plan) => {
            if plan.fleet {
                Tab::Navy
            } else {
                Tab::Land
            }
        }
        Query::Building(_) | Query::BuildingWithSubjects(_) => Tab::Buildings,
        Query::DevelopmentWithSubjects => Tab::Development,
        Query::MissionariesWithSubjects => Tab::Missionaries,
        Query::Cultures | Query::Culture(_) => Tab::Culture,
        Query::Invest(_) | Query::Investments | Query::Edicts | Query::PickEdict(_) | Query::Estates => Tab::States,
        Query::Diplomacy(_) => Tab::Diplomacy,
        Query::Recruit(0..=2) | Query::Companies | Query::Hire(_) => Tab::Land,
        Query::Recruit(_) => Tab::Navy,
        Query::Ledger { .. } => return None,
    })
}
pub(super) fn query(index: u32, current: Option<Query>) -> Option<Query> {
    let active = *Tab::ALL.get(index as usize)?;
    Some(current.filter(|q| tab(*q) == Some(active)).unwrap_or(Query::Tab(active)))
}

pub(super) fn map_tool(query: Query) -> bool {
    matches!(
        query,
        Query::Tab(Tab::Cores | Tab::Missionaries | Tab::Culture)
            | Query::Culture(_)
            | Query::MissionariesWithSubjects
            | Query::Recruit(_)
            | Query::Building(_)
            | Query::BuildingWithSubjects(_)
            | Query::Hire(_)
            | Query::Train(_)
    )
}
// The ledger and builder have separate hosts. Each province list keeps
// its own checkboxes as the player switches tools.
const BUILD_SUBJECTS: u16 = 1;
const DEVELOP_SUBJECTS: u16 = 2;
const MISSION_SUBJECTS: u16 = 4;
const HIDE_DEVELOP_TERRITORIES: u16 = 8;
const HIDE_EXPLOIT_TERRITORIES: u16 = 16;
pub(super) fn demand(q: Query, groups: u16) -> Query {
    match q {
        Query::Building(index) if groups & BUILD_SUBJECTS != 0 => Query::BuildingWithSubjects(index),
        Query::Tab(Tab::Development) if groups & DEVELOP_SUBJECTS != 0 => Query::DevelopmentWithSubjects,
        Query::Tab(Tab::Missionaries) if groups & MISSION_SUBJECTS != 0 => Query::MissionariesWithSubjects,
        _ => q,
    }
}
pub(super) fn territories(t: Tab, groups: u16) -> bool {
    let hide = match t {
        Tab::Development => HIDE_DEVELOP_TERRITORIES,
        Tab::Exploit => HIDE_EXPLOIT_TERRITORIES,
        _ => 0,
    };
    groups & hide == 0
}
fn filters(p: &mut Pass, at: usize, t: Tab, groups: u16) -> Result<()> {
    for (tab, name, bit, default) in [
        (Tab::Buildings, c"show_subjects", BUILD_SUBJECTS, false),
        (Tab::Development, c"show_subjects", DEVELOP_SUBJECTS, false),
        (Tab::Missionaries, c"show_subjects", MISSION_SUBJECTS, false),
        (Tab::Development, c"show_territories", HIDE_DEVELOP_TERRITORIES, true),
        (Tab::Exploit, c"show_territories", HIDE_EXPLOIT_TERRITORIES, true),
    ] {
        if tab != t {
            continue;
        }
        if let Some(button) = p.local(at, name, Local::Filter(bit))? {
            p.w.button_frame(button, 1 + i32::from(default ^ (groups & bit != 0)))?;
        }
    }
    Ok(())
}
#[cfg(test)]
#[test]
fn province_filters_stay_with_the_selected_tool() {
    let development = Query::Tab(Tab::Development);
    let missions = Query::Tab(Tab::Missionaries);
    let filters = DEVELOP_SUBJECTS | HIDE_EXPLOIT_TERRITORIES;
    assert_eq!(demand(development, filters), Query::DevelopmentWithSubjects);
    assert_eq!(demand(missions, filters), missions);
    assert_eq!(demand(missions, MISSION_SUBJECTS), Query::MissionariesWithSubjects);
    assert_eq!(demand(Query::Building(9), BUILD_SUBJECTS), Query::BuildingWithSubjects(9));
    assert_eq!(demand(Query::Tab(Tab::Buildings), BUILD_SUBJECTS), Query::Tab(Tab::Buildings));
    assert!(territories(Tab::Development, filters));
    assert!(!territories(Tab::Exploit, filters));
    assert_eq!(demand(development, HIDE_DEVELOP_TERRITORIES), development);
}
fn total(row: &Row) -> i32 {
    let d = &row.development;
    d.tax + d.production + d.manpower
}
pub(super) fn sorted(rows: &[Row], sort: Sort) -> Vec<&Row> {
    let mut order = rows.iter().collect::<Vec<_>>();
    if let Some(i) = sort.column {
        let value = |r: &Row| match i {
            1 => total(r),
            2 => r.choices.first().map_or(0, |c| c.cost),
            3 => r.autonomy,
            4 => r.unrest,
            5..=7 => r.choices.get(i - 5).map_or(0, |c| c.gain),
            8 => r.development.tax,
            9 => r.development.production,
            10 => r.development.manpower,
            12 => r.free_slots,
            13 => r.icon,
            _ => 0,
        };
        order.sort_by(|a, b| {
            sort.compare(match i {
                0 => a.name.as_bytes().cmp(b.name.as_bytes()),
                11 => a.detail.as_bytes().cmp(b.detail.as_bytes()),
                _ => value(a).cmp(&value(b)),
            })
        });
    }
    order
}
fn menu(p: &mut Pass, host: &mut Host, list: usize, active: Tab, items: &[Selection]) -> Result<()> {
    if active == Tab::Buildings {
        let live = host.rows(p.w, list, b"new_buildings_entry", std::iter::once(0))?;
        if let Some(&root) = live.first() {
            for item in items {
                let mut name = b"build_".to_vec();
                name.extend(item.key.as_bytes());
                if let Ok(name) = CString::new(name) {
                    p.local(root, &name, Local::Select(item.query))?;
                }
            }
        }
    } else {
        let template: &[u8] = if active == Tab::Land { b"window_for_land_units" } else { b"window_for_naval_units" };
        let mut live = host.rows(p.w, list, template, 0..items.len() + 1)?;
        if let Some(root) = live.pop() {
            let designer = if active == Tab::Land { Tab::ArmyTemplate } else { Tab::FleetTemplate };
            let title = if active == Tab::Land { c"MACRO_CREATE_LAND_TEMPLATE" } else { c"MACRO_CREATE_NAVY_TEMPLATE" };
            p.label(root, c"unit_name", game_string::localized(p.w.m, title.as_ptr() as usize)?)?;
            p.local(root, c"build_button", Local::Select(Query::Tab(designer)))?;
        }
        for (root, item) in live.into_iter().zip(items) {
            p.label(root, c"unit_name", item.name.as_bytes())?;
            p.local(root, c"build_button", Local::Select(item.query))?;
        }
    }
    Ok(())
}
pub(super) fn amount(value: i32) -> String {
    format!("{:.2}", f64::from(value) / 1000.)
}
fn content(p: &mut Pass, host: &mut Host, list: usize, active: Tab, rows: &[Row]) -> Result<()> {
    let (template, buttons): (&[u8], &[&CStr]) = match active {
        Tab::Cores => (b"build_core_entry", &[c"send"]),
        Tab::Missionaries => (b"send_missionary_entry", &[c"send"]),
        Tab::Autonomy => (b"local_autonomy_entry", &[c"increase", c"decrease"]),
        Tab::Culture => (b"change_culture_entry", &[c"send"]),
        Tab::Development => (b"development_entry", &[c"tax_button", c"production_button", c"manpower_button"]),
        Tab::Exploit => (b"exploit_entry", &[c"tax_button", c"sailor_button", c"manpower_button"]),
        Tab::Buildings | Tab::Land | Tab::Navy | Tab::States => (b"building_province_list_entry", &[c"province_button"]),
        _ => return Ok(()),
    };
    host.province_rows = rows.iter().enumerate().map(|(i, r)| (r.province.get(), i)).collect();
    let mut rows = sorted(rows, host.sort);
    if !territories(active, host.groups) {
        rows.retain(|row| !row.territory);
    }
    if let (Tab::Autonomy, Some(i)) = (active, host.autonomy) {
        rows.retain(|row| row.choices.get(i).is_some_and(|c| c.order.is_some()));
    }
    let live = host.rows(p.w, list, template, rows.iter().map(|r| r.province.get() as usize))?;
    for (root, row) in live.into_iter().zip(rows) {
        let cost = row.choices.first().map_or(0, |x| x.cost);
        p.label(root, if active == Tab::Cores { c"core_name" } else { c"province_name" }, row.name.as_bytes())?;
        if matches!(active, Tab::Cores | Tab::Development | Tab::Exploit) {
            p.label(root, c"development", (total(row) / 1000).to_string())?
        }
        if matches!(active, Tab::Development | Tab::Missionaries) {
            let icon = if active == Tab::Development { c"trade_good" } else { c"province_religion" };
            if let Some(at) = p.w.icon(root, icon)? {
                p.w.visible(at.0, row.icon > 0)?;
                if row.icon > 0 {
                    p.w.frame(panels::widgets::FrameTarget::Icon(at), row.icon)?;
                }
            }
        }
        match active {
            Tab::Autonomy => {
                p.label(root, c"autonomy", amount(row.autonomy))?;
                p.label(root, c"unrest", amount(row.unrest))?;
            }
            Tab::Development => {
                p.label(root, c"cost", cost.to_string())?;
                p.label(root, c"autonomy", amount(row.autonomy))?;
                for (name, choice) in [c"tax", c"production", c"manpower"].into_iter().zip(&row.choices) {
                    if let Some(l) = p.w.row_label(root, name)? {
                        p.w.text(l, choice.label.as_bytes())?;
                        p.tips.insert(DisplayedObjectId::from_addr(l.0), HoverContent::new(choice.modifier.clone(), choice.modifier_delayed.clone()));
                    }
                }
            }
            Tab::Exploit => {
                for (name, c) in [c"tax", c"sailor", c"manpower"].into_iter().zip(&row.choices) {
                    p.label(root, name, amount(c.gain))?
                }
            }
            Tab::Cores => {
                p.label(root, c"coring_cost", cost.to_string())?;
                if let Some(c) = row.choices.first() {
                    p.label(root, c"overextension", format!("{}%", amount(c.gain)))?;
                }
            }
            Tab::Missionaries => {
                p.label(root, c"religion", row.detail.as_bytes())?;
                if let Some(c) = row.choices.first() {
                    if let Some(l) = p.w.row_label(root, c"time")? {
                        let value = row.progress.map(|n| format!("{}%", amount(n)));
                        p.w.text(
                            l,
                            value.as_ref().map_or_else(|| if c.label.is_empty() { c.modifier.as_bytes() } else { c.label.as_bytes() }, |s| s.as_bytes()),
                        )?;
                        p.tips.insert(DisplayedObjectId::from_addr(l.0), HoverContent::new(c.delayed.clone(), c.tooltip.clone()));
                    }
                }
            }
            Tab::Culture => {
                p.label(root, c"culture", row.detail.as_bytes())?;
                p.label(root, c"cost", cost.to_string())?;
            }
            Tab::States => {
                p.label(root, c"province_name", row.detail.as_bytes())?;
                p.label(root, c"building_cost", amount(cost))?;
            }
            Tab::Buildings => {
                p.label(root, c"building_cost", amount(cost))?;
                p.label(root, c"free_slots", row.free_slots.to_string())?;
                if let Some(c) = row.choices.first() {
                    p.label(root, c"improvement_text", amount(c.gain))?
                }
            }
            _ => (),
        }
        for (name, choice) in buttons.iter().zip(&row.choices) {
            let Some(button) = p.w.button(root, name)? else { continue };
            let key = DisplayedObjectId::from_addr(button.0);
            p.w.enabled(button, choice.order.is_some())?;
            if host.query.is_some_and(map_tool) {
                host.targets.insert(row.province.get(), key);
            }
            if !choice.tooltip.is_empty() || !choice.delayed.is_empty() {
                let tip = if choice.tooltip.is_empty() {
                    HoverContent::new(choice.delayed.clone(), GameText::empty())
                } else {
                    HoverContent::new(choice.tooltip.clone(), choice.delayed.clone())
                };
                p.tips.insert(key, tip);
            }
            if let Some(cmd) = &choice.order {
                p.wanted.insert(key, Intent::Order(p.actor, cmd.clone()));
            }
        }
    }
    Ok(())
}
pub(super) fn project(p: &mut Pass, idler: usize, host: &mut Host, data: Option<&Snapshot>) -> Result<()> {
    let root = host.root.addr();
    let active = host.query.and_then(tab);
    host.targets.clear();
    host.province_rows.clear();
    p.local(root, c"close_button", Local::Close)?;
    for t in Tab::ALL {
        let name = TABS[t as usize];
        if !name.is_empty() {
            p.local(root, name, Local::Select(Query::Tab(t)))?;
        }
        let header = HEADERS[t as usize];
        if header.is_empty() {
            continue;
        }
        let shown = active == Some(t) && (t != Tab::Buildings || matches!(host.query, Some(Query::Building(_))));
        let at = p.child(root, header, shown)?;
        if !shown || at == 0 {
            continue;
        }
        filters(p, at, t, host.groups)?;
        if matches!(t, Tab::ArmyTemplate | Tab::FleetTemplate) {
            let back = if t == Tab::ArmyTemplate { Tab::Land } else { Tab::Navy };
            p.local(at, c"back_template_button", Local::Select(Query::Tab(back)))?;
            templates::edit(p, host, at, t == Tab::FleetTemplate)?;
        } else if t == Tab::Land {
            land::header(p, host, at, data)?;
        } else if t == Tab::Culture {
            p.local(at, c"select", Local::Select(Query::Cultures))?;
        } else if t == Tab::Autonomy {
            for (i, name) in [c"can_increase_button", c"can_decrease_button"].into_iter().enumerate() {
                if let Some(button) = p.local(at, name, Local::Autonomy(i))? {
                    p.w.button_frame(button, 1 + i32::from(host.autonomy == Some(i)))?;
                }
            }
        } else if t == Tab::Buildings {
            p.local(at, c"close_button", Local::Select(Query::Tab(t)))?;
        }
        for (name, column) in [
            (c"name_button", 0),
            (c"development_button", 1),
            (c"cost_button", 2),
            (c"autonomy_button", 3),
            (c"unrest_button", 4),
            (c"improvement_value_button", 5),
            (c"improvement_amount_button", 5),
            (c"free_slots_button", 12),
            (c"trade_good_button", 13),
            (c"religion_button", 11),
            (c"tax_button", 5),
            (c"sailor_button", 6),
            (c"manpower_button", 7),
            (c"tax_modifier_button", 5),
            (c"production_modifier_button", 6),
            (c"manpower_modifier_button", 7),
            (c"time_button", 5),
            (c"overextension_button", 5),
            (c"tax_value_button", 8),
            (c"production_value_button", 9),
            (c"manpower_value_button", 10),
            (c"culture_button", 11),
        ] {
            p.local(at, name, Local::Sort(column))?;
        }
    }
    let choosing = host.query == Some(Query::Cultures);
    let picker = p.child(root, b"select_culture_window", choosing)?;
    let investing = active == Some(Tab::States);
    let tc = p.child(root, b"states_tab_trade_companies", investing && matches!(host.query, Some(Query::Investments | Query::Invest(_))))?;

    let diplomatic = active == Some(Tab::Diplomacy);
    let action_types = p.child(root, b"select_diplo_action_type_window", diplomatic)?;
    let targets = p.child(root, b"diplomacy_target_list_window", diplomatic && matches!(host.query, Some(Query::Diplomacy(_))))?;
    let companies = host.query == Some(Query::Companies);
    let panel = p.child(root, b"hire_mercenary_company_window", companies)?;
    p.child(root, b"improve_relations_window", diplomatic && host.query == Some(Query::Tab(Tab::Diplomacy)))?;
    if !investing {
        p.child(root, b"states_tab_states", false)?;
        p.child(root, b"states_tab_edicts", false)?;
    }
    if let Some(Snapshot::Land(menu)) = data {
        return land::project(p, host, menu);
    }
    if active != Some(Tab::Land) || companies {
        host.land.retire(p.w.m)?;
        for name in [c"force_limit", c"units_in_production"] {
            if let Some(field) = p.w.row_label(root, name)? {
                p.w.visible(field.0, false)?;
            }
        }
    }
    let list = p.w.listbox(root, b"content_list")?;
    if list != 0 {
        p.w.visible(list + GuiListBox::ELEMENT, !choosing && !companies && !diplomatic && !investing)?;
    }
    if choosing && picker != 0 {
        p.local(picker, c"cancel_button", Local::Select(Query::Tab(Tab::Culture)))?;
        let choices = p.w.listbox(picker, b"listbox")?;
        let items = match data {
            Some(Snapshot::Menu(items)) => items.as_ref(),
            _ => &[],
        };
        let live = host.rows(p.w, choices, b"culture_item", 0..items.len())?;
        for (at, item) in live.into_iter().zip(items) {
            p.label(at, c"culture_name", item.name.as_bytes())?;
            p.local(at, c"change_culture", Local::Select(item.query))?;
        }
        return Ok(());
    }
    if investing && (list != 0 || host.query != Some(Query::Estates)) && areas::project(p, host, true, list, data)? {
        return Ok(());
    }
    if investing && tc != 0 {
        let list = p.w.listbox(tc, b"investments_listbox")?;
        match data {
            Some(Snapshot::Menu(items)) => {
                let live = host.rows(p.w, list, b"building_province_list_entry", 0..items.len())?;
                for (at, item) in live.into_iter().zip(items) {
                    p.label(at, c"province_name", item.name.as_bytes())?;
                    p.local(at, c"province_button", Local::Select(item.query))?;
                }
            }
            Some(Snapshot::Provinces(rows)) => content(p, host, list, Tab::States, rows)?,
            _ => {
                if let Some(rows) = host.lists.get_mut(&list) {
                    rows.retire(p.w.m)?
                }
            }
        }
        return Ok(());
    }
    if diplomatic {
        return diplomacy::project(p, idler, host, action_types, targets, data);
    }
    if companies && panel != 0 {
        let offers = p.w.listbox(panel, b"mercenary_company_list")?;
        let items = match data {
            Some(Snapshot::Companies(items)) => items.as_ref(),
            _ => &[],
        };
        let live = host.rows(p.w, offers, b"mercenary_company_entry", 0..items.len())?;
        for (at, c) in live.into_iter().zip(items) {
            p.label(at, c"list_item_label", c.name.as_bytes())?;
            p.label(at, c"hiring_cost", amount(c.price))?;
            for (name, value) in [(c"infantry_count", c.infantry), (c"cavalry_count", c.cavalry), (c"artillery_count", c.artillery), (c"manpower", c.manpower)]
            {
                p.label(at, name, value.to_string())?;
            }
            for name in [c"list_button1", c"list_button2"] {
                if let Some(b) = p.w.button(at, name)? {
                    let key = DisplayedObjectId::from_addr(b.0);
                    p.w.enabled(b, c.available)?;
                    if c.available {
                        p.wanted.insert(key, Intent::Local(Local::Select(Query::Hire(c.id))));
                    }
                    if !c.tooltip.is_empty() {
                        p.tips.insert(key, HoverContent::new(c.tooltip.clone(), GameText::empty()));
                    }
                }
            }
        }
        return Ok(());
    }
    if list == 0 {
        return Ok(());
    }
    match (active, data) {
        (Some(t), Some(Snapshot::Templates(items))) => templates::project(p, host, list, t == Tab::FleetTemplate, items),
        (Some(t), Some(Snapshot::Menu(items))) => menu(p, host, list, t, items),
        (Some(t), Some(Snapshot::Provinces(rows))) => content(p, host, list, t, rows),
        _ => {
            if let Some(control) = host.lists.get_mut(&list) {
                control.retire(p.w.m)?
            }
            Ok(())
        }
    }
}
