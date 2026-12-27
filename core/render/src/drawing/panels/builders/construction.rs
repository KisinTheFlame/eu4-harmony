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
        Query::Building(_) | Query::BuildingWithSubjects(_) | Query::Manufactory | Query::ManufactoryWithSubjects => Tab::Buildings,
        Query::DevelopmentWithSubjects => Tab::Development,
        Query::MissionariesWithSubjects => Tab::Missionaries,
        Query::Cultures | Query::Culture(_) => Tab::Culture,
        Query::Invest(_) | Query::Investments | Query::Edicts | Query::PickEdict(_) | Query::Estates => Tab::States,
        Query::Diplomacy(_) => Tab::Diplomacy,
        Query::Recruit(0..=2) | Query::SpecialLand { .. } | Query::Companies | Query::Hire(_) => Tab::Land,
        Query::Recruit(_) | Query::SpecialNavy { .. } | Query::Flagship => Tab::Navy,
        Query::Ledger { .. } | Query::Design(_) | Query::DesignName(_) => return None,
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
            | Query::SpecialLand { .. }
            | Query::SpecialNavy { .. }
            | Query::Flagship
            | Query::Building(_)
            | Query::BuildingWithSubjects(_)
            | Query::Manufactory
            | Query::ManufactoryWithSubjects
            | Query::Hire(_)
            | Query::Train(_)
    )
}
// The ledger and builder have separate hosts. Each province list keeps
// its own checkboxes as the player switches tools.
const BUILD_SUBJECTS: u16 = 1;
const DEVELOP_SUBJECTS: u16 = 2;
const MISSION_SUBJECTS: u16 = 4;
const SHOW_DEVELOP_TERRITORIES: u16 = 8;
const SHOW_EXPLOIT_TERRITORIES: u16 = 16;
pub(super) fn initial_sort(query: Option<Query>) -> Sort {
    match query {
        Some(Query::Ledger { .. }) => ledger::initial_sort(query),
        Some(
            Query::Tab(Tab::Cores | Tab::Missionaries | Tab::Autonomy | Tab::Culture | Tab::Development | Tab::Exploit)
            | Query::Culture(_)
            | Query::DevelopmentWithSubjects
            | Query::MissionariesWithSubjects,
        ) => Sort { column: Some(0), descending: true },
        _ => Sort::default(),
    }
}
pub(super) fn demand(q: Query, groups: u16) -> Query {
    match q {
        Query::Building(index) if groups & BUILD_SUBJECTS != 0 => Query::BuildingWithSubjects(index),
        Query::Manufactory if groups & BUILD_SUBJECTS != 0 => Query::ManufactoryWithSubjects,
        Query::Tab(Tab::Development) if groups & DEVELOP_SUBJECTS != 0 => Query::DevelopmentWithSubjects,
        Query::Tab(Tab::Missionaries) if groups & MISSION_SUBJECTS != 0 => Query::MissionariesWithSubjects,
        _ => q,
    }
}
pub(super) fn territories(t: Tab, groups: u16) -> bool {
    let show = match t {
        Tab::Development => SHOW_DEVELOP_TERRITORIES,
        Tab::Exploit => SHOW_EXPLOIT_TERRITORIES,
        _ => return true,
    };
    groups & show != 0
}
fn filters(p: &mut Pass, at: usize, t: Tab, groups: u16) -> Result<()> {
    for (tab, name, bit, default) in [
        (Tab::Buildings, c"show_subjects", BUILD_SUBJECTS, false),
        (Tab::Development, c"show_subjects", DEVELOP_SUBJECTS, false),
        (Tab::Missionaries, c"show_subjects", MISSION_SUBJECTS, false),
        (Tab::Development, c"show_territories", SHOW_DEVELOP_TERRITORIES, false),
        (Tab::Exploit, c"show_territories", SHOW_EXPLOIT_TERRITORIES, false),
    ] {
        if tab != t {
            continue;
        }
        if let Some(button) = p.w.checkable(at, name, default ^ (groups & bit != 0))? {
            p.w.enabled(button, true)?;
            p.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Filter(bit)));
        }
    }
    Ok(())
}
#[cfg(test)]
#[test]
fn province_filters_stay_with_the_selected_tool() {
    let development = Query::Tab(Tab::Development);
    let missions = Query::Tab(Tab::Missionaries);
    let filters = DEVELOP_SUBJECTS | SHOW_EXPLOIT_TERRITORIES;
    assert_eq!(demand(development, filters), Query::DevelopmentWithSubjects);
    assert_eq!(demand(missions, filters), missions);
    assert_eq!(demand(missions, MISSION_SUBJECTS), Query::MissionariesWithSubjects);
    assert_eq!(demand(Query::Building(9), BUILD_SUBJECTS), Query::BuildingWithSubjects(9));
    assert_eq!(demand(Query::Manufactory, BUILD_SUBJECTS), Query::ManufactoryWithSubjects);
    for query in [Query::Manufactory, Query::ManufactoryWithSubjects] {
        assert!(map_tool(query));
        assert_eq!(tab(query), Some(Tab::Buildings));
    }
    assert_eq!(demand(Query::Tab(Tab::Buildings), BUILD_SUBJECTS), Query::Tab(Tab::Buildings));
    assert!(!territories(Tab::Development, filters));
    assert!(territories(Tab::Exploit, filters));
    assert_eq!(demand(development, SHOW_DEVELOP_TERRITORIES), development);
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
            14 => r.choices.first().map_or(0, |c| c.improvement_value),
            15 => i32::from(r.choices.first().is_some_and(|c| c.order.is_some())),
            16 => i32::from(r.choices.get(1).is_some_and(|c| c.order.is_some())),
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
    Ok(())
}
pub(super) fn amount(value: i32) -> String {
    format!("{:.2}", f64::from(value) / 1000.)
}
pub(in crate::drawing) fn exploit_tax(gain: i32) -> String {
    let sign = if gain < 0 { "-" } else { "" };
    let abs = gain.unsigned_abs();
    if gain < 100_000 {
        format!("{sign}{}.{}", abs / 1000, (abs % 1000) / 100)
    } else {
        format!("{sign}{}", abs / 1000)
    }
}
pub(in crate::drawing) fn exploit_sailors(gain: i32) -> String {
    format!("{}", gain / 1000)
}
pub(in crate::drawing) fn exploit_manpower(gain: i32) -> String {
    let sign = if gain < 0 { "-" } else { "" };
    let abs = gain.unsigned_abs();
    if abs >= 100_000 {
        format!("{sign}{}k", abs / 1000)
    } else if abs >= 1_000 {
        format!("{sign}{},{:03}", abs / 1000, abs % 1000)
    } else {
        format!("{gain}")
    }
}
fn content(p: &mut Pass, host: &mut Host, list: usize, active: Tab, rows: &[Row]) -> Result<()> {
    use panels::tooltips::TipSet;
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
    if active == Tab::Autonomy {
        rows.retain(|row| row.autonomy > row.autonomy_floor || row.unrest > 0);
    }
    let live = host.rows(p.w, list, template, rows.iter().map(|r| r.province.get() as usize))?;
    for (root, row) in live.into_iter().zip(rows) {
        let cost = row.choices.first().map_or(0, |x| x.cost);
        if matches!(active, Tab::Cores | Tab::Missionaries | Tab::Autonomy | Tab::Culture | Tab::Development | Tab::Exploit) {
            if let Some(banner) = p.local(root, c"category_banner_icon", Local::Center(row.province))? {
                p.w.set(banner.0, eu4_harmony_core_native::objects::GuiButton::SET_RIGHT_CLICK, &[banner.0, 1])?;
            }
        }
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
                p.label(root, c"rebels", row.rebel_name.as_bytes())?;
                p.label(root, c"autonomy", format!("{}%", row.autonomy / 1000))?;
                p.label(root, c"unrest", row.unrest_text.as_bytes())?;
                for name in [c"rebels", c"province_name", c"autonomy", c"unrest"] {
                    if let Some(field) = p.w.row_label(root, name)? {
                        p.tips.tip(field.0, &row.autonomy_tooltip);
                    }
                }
                if let Some(banner) = p.w.button(root, c"category_banner_icon")? {
                    p.tips.tip(banner.0, &row.autonomy_tooltip);
                } else if let Some(banner) = p.w.icon(root, c"category_banner_icon")? {
                    p.tips.tip(banner.0, &row.autonomy_tooltip);
                }
            }
            Tab::Development => {
                p.label(root, c"cost", cost.to_string())?;
                if let Some(field) = p.w.row_label(root, c"autonomy")? {
                    p.w.text(field, format!("{}%", row.autonomy / 1000).as_bytes())?;
                    insert_plain_tip(p, field.0, c"local_autonomy")?;
                }
                if let Some(field) = p.w.row_label(root, c"development")? {
                    insert_plain_tip(p, field.0, c"TOTAL_DEVELOPMENT")?;
                }
                for (name, choice) in [c"tax", c"production", c"manpower"].into_iter().zip(&row.choices) {
                    if let Some(l) = p.w.row_label(root, name)? {
                        p.w.text(l, choice.label.as_bytes())?;
                        p.tips.insert(DisplayedObjectId::from_addr(l.0), HoverContent::new(choice.modifier.clone(), choice.modifier_delayed.clone()));
                    }
                }
            }
            Tab::Exploit => {
                if let Some(c) = row.choices.first() {
                    p.label(root, c"tax", [exploit_tax(c.gain).as_bytes(), b"\xa4"].concat())?;
                }
                if let Some(c) = row.choices.get(1) {
                    p.label(root, c"sailor", exploit_sailors(c.gain))?;
                }
                if let Some(c) = row.choices.get(2) {
                    p.label(root, c"manpower", exploit_manpower(c.gain))?;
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
                if let Some(field) = p.w.row_label(root, c"culture")? {
                    p.w.text(field, row.detail.as_bytes())?;
                    p.tips.pair(field.0, &row.culture_tooltip, &row.culture_delayed);
                }
                if let Some(icon) = p.w.icon(root, c"culture_acceptance_icon")? {
                    p.w.row_scripted(root, icon.0, row.culture_status_frame.is_some())?;
                    if let Some(frame) = row.culture_status_frame {
                        p.w.frame(panels::widgets::FrameTarget::Icon(icon), frame)?;
                        p.tips.pair(icon.0, &row.culture_tooltip, &row.culture_delayed);
                    }
                }
                p.label(root, c"cost", cost.to_string())?;
                let converting = row.progress.is_some();
                if let Some(icon) = p.w.icon(root, c"culture_progress")? {
                    p.w.row_scripted(root, icon.0, converting)?;
                    if let Some(progress) = row.progress {
                        p.w.frame(panels::widgets::FrameTarget::Icon(icon), progress)?;
                    }
                }
                if let Some(icon) = p.w.icon(root, c"culture_progress_frame")? {
                    p.w.row_scripted(root, icon.0, converting)?;
                }
                if let Some(cancel) = p.w.button(root, c"province_cultureprogress_cancel")? {
                    p.w.row_scripted(root, cancel.0, converting)?;
                    let cancel_choice = row.choices.get(1);
                    let enabled = converting && cancel_choice.is_some_and(|c| c.order.is_some());
                    p.w.enabled(cancel, !converting || enabled)?;
                    if let Some(choice) = cancel_choice.filter(|_| enabled) {
                        if let Some(cmd) = &choice.order {
                            let key = DisplayedObjectId::from_addr(cancel.0);
                            let intent = match &choice.confirm {
                                Some(prompt) => Intent::Prompt(p.actor, cmd.clone(), prompt.clone()),
                                None => Intent::Order(p.actor, cmd.clone()),
                            };
                            p.wanted.insert(key, intent);
                        }
                    }
                }
            }
            Tab::States => {
                p.label(root, c"province_name", row.detail.as_bytes())?;
                p.label(root, c"building_cost", amount(cost))?;
            }
            Tab::Buildings => {
                p.label(root, c"building_cost", row.detail.as_bytes())?;
                p.label(root, c"free_slots", row.free_slots.to_string())?;
                if let Some(c) = row.choices.first() {
                    if let Some(l) = p.w.row_label(root, c"improvement_text")? {
                        p.w.row_scripted(root, l.0, !c.label.is_empty())?;
                        if !c.label.is_empty() {
                            p.w.text(l, c.label.as_bytes())?;
                        }
                    }
                }
                if let Some(icon) = p.w.icon(root, c"tradegood_icon")? {
                    p.w.row_scripted(root, icon.0, row.icon > 0)?;
                    if row.icon > 0 {
                        p.w.frame(panels::widgets::FrameTarget::Icon(icon), row.icon)?;
                    }
                }
            }
            _ => (),
        }
        for (name, choice) in buttons.iter().zip(&row.choices) {
            let Some(button) = p.w.button(root, name)? else { continue };
            let key = DisplayedObjectId::from_addr(button.0);
            if active == Tab::Culture {
                p.w.row_scripted(root, button.0, row.progress.is_none())?;
            }
            p.w.enabled(button, choice.order.is_some())?;
            if active == Tab::Buildings {
                p.w.set(button.0, eu4_harmony_core_native::objects::GuiButton::SET_RIGHT_CLICK, &[button.0, usize::from(choice.order.is_some())])?;
            }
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
const TAB_TIPS: [Option<&CStr>; 13] = [
    Some(c"MACRO_LAND_UNITS"),
    Some(c"MACRO_NAVAL_UNITS"),
    Some(c"PW_BUILDINGS"),
    Some(c"CV_BUILD_CORE"),
    Some(c"CONFIRMMISSIONTITLE"),
    Some(c"local_autonomy"),
    Some(c"CHANGE_CULTURE"),
    None,
    None,
    Some(c"DEVELOPMENT_TEXT"),
    Some(c"HEADER_STATES"),
    Some(c"HEADER_DIPLOMACY"),
    Some(c"exploit_development"),
];

fn insert_yellow_tip(p: &mut Pass, control: usize, key: &CStr) -> Result<()> {
    let m = p.w.m;
    if m.base == 0 || m.u8(m.at(eu4_harmony_core_native::game_string::LOCALIZE_AT)).unwrap_or(0) == 0 {
        return Ok(());
    }
    let localized = eu4_harmony_core_native::game_string::localized(m, key.as_ptr() as usize)?;
    let mut main = Vec::with_capacity(localized.len() + 4);
    main.extend_from_slice(b"\xa7Y");
    main.extend_from_slice(&localized);
    main.extend_from_slice(b"\xa7!");
    if let Ok(main) = GameText::from_vec(main) {
        p.tips.insert(DisplayedObjectId::from_addr(control), HoverContent::new(main, GameText::empty()));
    }
    Ok(())
}

fn insert_plain_tip(p: &mut Pass, control: usize, key: &CStr) -> Result<()> {
    let m = p.w.m;
    if m.base == 0 || m.u8(m.at(eu4_harmony_core_native::game_string::LOCALIZE_AT)).unwrap_or(0) == 0 {
        return Ok(());
    }
    let localized = eu4_harmony_core_native::game_string::localized(m, key.as_ptr() as usize)?;
    if let Ok(main) = GameText::from_vec(localized) {
        p.tips.insert(DisplayedObjectId::from_addr(control), HoverContent::new(main, GameText::empty()));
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
            if let Some(button) = p.w.checkable(root, name, active == Some(t))? {
                p.w.enabled(button, true)?;
                p.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Local(Local::Select(Query::Tab(t))));
                if let Some(key) = TAB_TIPS[t as usize] {
                    insert_yellow_tip(p, button.0, key)?;
                }
            }
        }
        let header = HEADERS[t as usize];
        if header.is_empty() {
            continue;
        }
        let shown = active == Some(t) && (t != Tab::Buildings || host.query.is_some_and(map_tool));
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
            for (name, column, tip) in [(c"can_increase_button", 15, c"can_increase_autonomy"), (c"can_decrease_button", 16, c"can_decrease_autonomy")] {
                if let Some(button) = p.local(at, name, Local::Sort(column))? {
                    insert_plain_tip(p, button.0, tip)?;
                }
            }
        } else if t == Tab::Buildings {
            if let Some(button) = p.local(at, c"close_button", Local::Select(Query::Tab(t)))? {
                insert_plain_tip(p, button.0, c"MACRO_BUILDING_LIST_WINDOW_CLOSE")?;
            }
        }
        for (name, column, tip, plain) in [
            (c"name_button", 0, (t == Tab::Buildings).then_some(c"SORT_BY_NAME"), true),
            (c"development_button", 1, Some(c"DEVELOPMENT_TEXT"), false),
            (c"cost_button", 2, Some(c"HEADER_COST"), false),
            (c"autonomy_button", 3, Some(c"local_autonomy"), false),
            (c"unrest_button", 4, Some(c"unrest"), false),
            (c"rebels_button", 4, Some(c"unrest"), false),
            (c"improvement_value_button", 14, Some(c"SORT_BY_IMPROVEMENT_VALUE"), true),
            (c"improvement_amount_button", 5, Some(c"SORT_BY_IMPROVEMENT_AMOUNT"), true),
            (c"free_slots_button", 12, Some(c"SORT_BY_FREE_SLOTS"), true),
            (c"trade_good_button", 13, Some(c"SORT_BY_TRADE_GOOD"), true),
            (c"religion_button", 11, None, false),
            (c"mission_button", 5, None, false),
            (c"tax_button", 5, None, false),
            (c"sailor_button", 6, None, false),
            (c"manpower_button", 7, None, false),
            (c"tax_modifier_button", 5, Some(c"LOCAL_TAX_MODIFIER"), false),
            (c"production_modifier_button", 6, Some(c"LOCAL_PRODUCTION_EFFICIENCY"), false),
            (c"manpower_modifier_button", 7, Some(c"LOCAL_MANPOWER"), false),
            (c"time_button", 5, None, false),
            (c"overextension_button", 5, Some(c"over_extension"), false),
            (c"tax_value_button", 8, Some(c"LOCAL_TAX_VALUE"), false),
            (c"production_value_button", 9, Some(c"LOCAL_PRODUCTION_VALUE"), false),
            (c"manpower_value_button", 10, Some(c"LOCAL_MANPOWER_VALUE"), false),
            (c"culture_button", 11, Some(c"CHANGE_CULTURE"), false),
        ] {
            if let Some(button) = p.local(at, name, Local::Sort(column))? {
                if let Some(key) = tip {
                    if plain {
                        insert_plain_tip(p, button.0, key)?;
                    } else {
                        insert_yellow_tip(p, button.0, key)?;
                    }
                }
            }
        }
    }
    let choosing = host.query == Some(Query::Cultures);
    let picker = p.child(root, b"select_culture_window", choosing)?;
    let investing = active == Some(Tab::States);
    let tc = p.child(root, b"states_tab_trade_companies", investing && matches!(host.query, Some(Query::Investments | Query::Invest(_))))?;

    let diplomatic = active == Some(Tab::Diplomacy);
    let improve = diplomatic && !host.diplomacy_actions && host.query == Some(Query::Tab(Tab::Diplomacy));
    let action_types = p.child(root, b"select_diplo_action_type_window", diplomatic && !improve)?;
    let targets = p.child(root, b"diplomacy_target_list_window", diplomatic && matches!(host.query, Some(Query::Diplomacy(_))))?;
    let companies = host.query == Some(Query::Companies);
    let panel = p.child(root, b"hire_mercenary_company_window", companies)?;
    let rules = p.child(root, b"improve_relations_window", improve)?;
    if improve && rules != 0 {
        diplomacy::improve(p, host, rules, data)?;
    }
    if !investing {
        p.child(root, b"states_tab_states", false)?;
        p.child(root, b"states_tab_edicts", false)?;
    }
    let list = super::find_list(p.w, root, b"content_list")?;
    if matches!(active, Some(Tab::Land | Tab::Navy | Tab::Buildings)) && !companies {
        if let Some(smooth) = host.smooth_lists.remove(&list) {
            smooth.retire(p.w.m)?;
        }
    }
    if active != Some(Tab::Buildings) {
        host.buildings.retire(p.w.m)?;
    }
    if active != Some(Tab::Navy) {
        host.navy.retire(p.w.m)?;
    }
    if active != Some(Tab::Land) || companies {
        host.land.retire(p.w.m)?;
    }
    if let Some(Snapshot::Provinces(page)) = data {
        if active == Some(Tab::Culture) && !page.title.is_empty() {
            host.culture_title = page.title.clone();
        }
    }
    if (active != Some(Tab::Land) || companies) && active != Some(Tab::Navy) {
        if let Some(field) = p.w.row_label(root, c"units_in_production")? {
            p.w.scripted(field.0, false)?;
        }
        if let Some(field) = p.w.row_label(root, c"force_limit")? {
            if active == Some(Tab::Cores) {
                if let Some(Snapshot::Provinces(page)) = data {
                    if !page.overextension.is_empty() {
                        p.w.text(field, page.overextension.as_bytes())?;
                    }
                }
                p.w.scripted(field.0, true)?;
            } else {
                p.w.scripted(field.0, false)?;
            }
        }
    }
    if !matches!(active, Some(Tab::Land | Tab::Navy | Tab::Buildings)) || companies {
        let province_title = data.filter(|_| !companies).and_then(|d| match d {
            Snapshot::Provinces(page) if !page.title.is_empty() => Some(&page.title),
            _ => None,
        });
        if let Some(title) = province_title {
            p.label(root, c"macro_title", title.as_bytes())?;
        } else if active == Some(Tab::Culture) && !host.culture_title.is_empty() {
            p.label(root, c"macro_title", host.culture_title.as_bytes())?;
        } else if let Some(key) = match active {
            _ if companies => Some(c"MACRO_LAND_UNITS"),
            Some(Tab::Cores) => Some(c"CV_BUILD_CORE"),
            Some(Tab::Missionaries) => Some(c"CONFIRMMISSIONTITLE"),
            Some(Tab::Autonomy) => Some(c"local_autonomy"),
            Some(Tab::Culture) => Some(c"CHANGE_CULTURE"),
            Some(Tab::ArmyTemplate) => Some(c"MACRO_ARMY_BUILDER"),
            Some(Tab::FleetTemplate) => Some(c"MACRO_NAVY_BUILDER"),
            Some(Tab::Development) => Some(c"DEVELOP_PROVINCE"),
            Some(Tab::States) => Some(c"HEADER_STATES"),
            Some(Tab::Diplomacy) => Some(c"HEADER_DIPLOMACY"),
            Some(Tab::Exploit) => Some(c"EXPLOIT_PROVINCE"),
            _ => None,
        } {
            let m = p.w.m;
            if m.base != 0 && m.u8(m.at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0 {
                p.label(root, c"macro_title", game_string::localized(m, key.as_ptr() as usize)?)?;
            }
        }
    }
    if let Some(Snapshot::Land(menu)) = data {
        return land::project(p, host, menu);
    }
    if let Some(Snapshot::Navy(menu)) = data {
        return flagship::navy(p, host, menu);
    }
    if active == Some(Tab::Buildings) {
        if let Some(Snapshot::Buildings(menu)) = data {
            buildings::header(p, root, menu)?;
            let list = buildings::list(p.w, root)?;
            if list == 0 {
                return Ok(());
            }
            if host.query == Some(Query::Tab(Tab::Buildings)) {
                return buildings::grid(p, host, list, menu);
            }
            if host.sort.column.is_none() {
                host.sort = Sort { column: Some(usize::from(menu.default_sort_column)), descending: true };
            }
            return content(p, host, list, Tab::Buildings, &menu.rows);
        }
        host.buildings.retire(p.w.m)?;
        return Ok(());
    }
    let template_editor = matches!(active, Some(Tab::ArmyTemplate | Tab::FleetTemplate));
    super::set_list_visible(p.w, list, !choosing && !companies && !diplomatic && !template_editor)?;
    if choosing && picker != 0 {
        p.local(picker, c"cancel_button", Local::Select(Query::Tab(Tab::Culture)))?;
        let choices = super::find_list(p.w, picker, b"listbox")?;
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
    if investing && host.query != Some(Query::Estates) {
        host.retire_list(p.w.m, list)?;
    }
    if investing && (list != 0 || host.query != Some(Query::Estates)) && areas::project(p, host, true, list, data)? {
        return Ok(());
    }
    if investing && tc != 0 {
        let list = super::find_list(p.w, tc, b"investments_listbox")?;
        match data {
            Some(Snapshot::Menu(items)) => {
                let live = host.rows(p.w, list, b"building_province_list_entry", 0..items.len())?;
                for (at, item) in live.into_iter().zip(items) {
                    p.label(at, c"province_name", item.name.as_bytes())?;
                    p.local(at, c"province_button", Local::Select(item.query))?;
                }
            }
            Some(Snapshot::Provinces(page)) => content(p, host, list, Tab::States, &page.rows)?,
            _ => host.retire_list(p.w.m, list)?,
        }
        return Ok(());
    }
    if diplomatic {
        host.retire_list(p.w.m, list)?;
        return diplomacy::project(p, idler, host, improve, action_types, targets, data);
    }
    if companies && panel != 0 {
        let offers = super::find_list(p.w, panel, b"mercenary_company_list")?;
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
    if template_editor {
        return host.retire_list(p.w.m, list);
    }
    match (active, data) {
        (Some(t), Some(Snapshot::Menu(items))) => menu(p, host, list, t, items),
        (Some(t), Some(Snapshot::Provinces(page))) => content(p, host, list, t, &page.rows),
        _ => host.retire_list(p.w.m, list),
    }
}
