use super::*;
use eu4_harmony_core_domain::builders::Selection;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::objects::gui::classes;
use panels::lists::{self, RowSize};

const BASE_CONTENT_SIZE: usize = 0xa8;
const BASE_CONTENT_POS: usize = 0xb0;
const CONTENT_SMOOTH_LIST: usize = 0x4d8;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(hooks::LAYOUT_CONTENT_LIST, "40 57 48 83 ec 20 48 8b f9 48 8b 89 d8 04 00 00", "Layout macrobuilder content_list for active tab")
            .uses(&[CONTENT_SMOOTH_LIST]),
        Point::keep(0x11c492f, "48 8b 97 a8 00 00 00 e8 b5 f8 3b 00 48 8b 97 b0 00 00 00", "Default macrobuilder content_list size and position")
            .uses(&[BASE_CONTENT_SIZE, BASE_CONTENT_POS]),
        Point::keep(0x11c4aa5, "48 8b 8f d8 04 00 00 48 8b 01 ff 90 90 00 00 00", "Place the macrobuilder content list")
            .uses(&[CONTENT_SMOOTH_LIST, GuiListBox::SET_POSITION]),
        Point::keep(
            0x11cd55b,
            "48 8b 7f 60 48 8b 07 48 8b 98 60 01 00 00 48 8d 4e 08 48 8b 01 48 8d 54 24 50 ff 90 e0 00 00 00",
            "Resize macrobuilder content entry to list_to_fill size",
        )
        .uses(&[lists::SMOOTH_WINDOW, lists::SET_ROW_SIZE, GuiListBox::ELEMENT, lists::ELEMENT_SIZE]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ContentLayout {
    list: usize,
    size: RowSize,
    pos: GuiPos,
}

impl ContentLayout {
    fn for_tab(mut self, active: Tab, query: Option<Query>, native_buildings: Option<bool>) -> Option<Self> {
        let (dw, dh, dy) = match active {
            Tab::ArmyTemplate | Tab::FleetTemplate => return None,
            Tab::Land => (0, -15, 15),
            Tab::Navy => (0, 35, -35),
            Tab::Buildings if query != Some(Query::Tab(Tab::Buildings)) => (30, 17, -12),
            Tab::Buildings if native_buildings == Some(false) => (30, 77, -22),
            Tab::Culture => (0, -30, 30),
            _ => (0, 0, 0),
        };
        let [x, y] = self.pos.xy();
        self.pos = GuiPos::new(x, y.saturating_add(dy));
        self.size.width = self.size.width.saturating_add(dw);
        self.size.height = self.size.height.saturating_add(dh);
        Some(self)
    }
}

fn layout_content_list(w: &WidgetPass, host: &mut Host, active: Option<Tab>, native_buildings: Option<bool>) -> Result<()> {
    let Some(active) = active else { return Ok(()) };
    let m = w.m;
    if m.base == 0 || host.owner == 0 {
        return Ok(());
    }
    let list = m.ptr(host.owner + CONTENT_SMOOTH_LIST)?;
    if list == 0 || m.ptr(list)? != m.at(classes::SMOOTH_LIST_BOX) {
        host.content_layout = None;
        return Ok(());
    }
    let size = m.u64(host.owner + BASE_CONTENT_SIZE)?;
    let pos = m.u64(host.owner + BASE_CONTENT_POS)?;
    let base = ContentLayout { list, size: RowSize { width: size as i32, height: (size >> 32) as i32 }, pos: GuiPos::new(pos as i32, (pos >> 32) as i32) };
    let Some(layout) = base.for_tab(active, host.query, native_buildings) else { return Ok(()) };
    if host.content_layout != Some(layout) {
        layout.size.set_smooth(w, list)?;
        w.set(list, GuiListBox::SET_POSITION, &[list, packed(layout.pos)])?;
        host.content_layout = Some(layout);
    }
    Ok(())
}

pub(super) fn fit_list_to_fill(p: &mut Pass) -> Result<bool> {
    let w = p.widgets();
    let window = p.window().addr();
    let list = w.listbox(window, b"list_to_fill")?;
    if list == 0 {
        return Ok(false);
    }
    let size = RowSize::element(w, list + GuiListBox::ELEMENT)?;
    if RowSize::window(w, window)? == size {
        return Ok(false);
    }
    size.set_window(w, window)?;
    Ok(true)
}

pub(super) fn relayout_content(p: &Pass) -> Result<()> {
    let w = p.widgets();
    lists::relayout_smooth(w, lists::smooth(w, p.window().addr(), CONTENT)?)
}

#[test]
fn each_content_layout_uses_the_original_dimensions_and_position() {
    let base = ContentLayout { list: 1, size: RowSize { width: 400, height: 500 }, pos: GuiPos::new(12, 70) };
    for (query, native, width, height, y) in [
        (Query::Tab(Tab::Land), None, 400, 485, 85),
        (Query::Tab(Tab::Navy), None, 400, 535, 35),
        (Query::Tab(Tab::Culture), None, 400, 470, 100),
        (Query::Tab(Tab::Buildings), Some(false), 430, 577, 48),
        (Query::Tab(Tab::Buildings), Some(true), 400, 500, 70),
        (Query::Tab(Tab::Buildings), None, 400, 500, 70),
        (Query::Building(1), Some(false), 430, 517, 58),
        (Query::Manufactory, Some(true), 430, 517, 58),
        (Query::Tab(Tab::Cores), None, 400, 500, 70),
    ] {
        let layout = base.for_tab(tab(query).unwrap(), Some(query), native).unwrap();
        assert_eq!(layout.size, RowSize { width, height });
        assert_eq!(layout.pos, GuiPos::new(12, y));
    }
    for editor in [Tab::ArmyTemplate, Tab::FleetTemplate] {
        assert_eq!(base.for_tab(editor, Some(Query::Tab(editor)), None), None);
    }
}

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
        Query::TemplateEditor(plan) => {
            if plan.fleet {
                Tab::FleetTemplate
            } else {
                Tab::ArmyTemplate
            }
        }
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
        Query::DiplomacyGroup(_) | Query::Diplomacy(_, _) => Tab::Diplomacy,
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
        ) => Sort { by: Some(0), descending: true },
        _ => Sort::default(),
    }
}
pub(super) fn demand(q: Query, groups: u16, plans: &[Composition; 2]) -> Query {
    match q {
        Query::Building(index) if groups & BUILD_SUBJECTS != 0 => Query::BuildingWithSubjects(index),
        Query::Manufactory if groups & BUILD_SUBJECTS != 0 => Query::ManufactoryWithSubjects,
        Query::Tab(Tab::Development) if groups & DEVELOP_SUBJECTS != 0 => Query::DevelopmentWithSubjects,
        Query::Tab(Tab::Missionaries) if groups & MISSION_SUBJECTS != 0 => Query::MissionariesWithSubjects,
        Query::Tab(Tab::ArmyTemplate) => Query::TemplateEditor(plans[0]),
        Query::Tab(Tab::FleetTemplate) => Query::TemplateEditor(plans[1]),
        Query::TemplateEditor(plan) => Query::TemplateEditor(plans[usize::from(plan.fleet)]),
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

fn filters(p: &mut Pass, t: Tab, groups: u16) -> Result<()> {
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

        p.checkbox(CheckboxNode::new(name, default ^ (groups & bit != 0), Click::Action { enabled: true, intent: Local::Filter(bit).into() }, TipSpec::Empty))?;
    }
    Ok(())
}
#[cfg(test)]
#[test]
fn province_filters_stay_with_the_selected_tool() {
    let development = Query::Tab(Tab::Development);
    let missions = Query::Tab(Tab::Missionaries);
    let plans = [Composition::new(false), Composition::new(true)];
    let filters = DEVELOP_SUBJECTS | SHOW_EXPLOIT_TERRITORIES;
    assert_eq!(demand(development, filters, &plans), Query::DevelopmentWithSubjects);
    assert_eq!(demand(missions, filters, &plans), missions);
    assert_eq!(demand(missions, MISSION_SUBJECTS, &plans), Query::MissionariesWithSubjects);
    assert_eq!(demand(Query::Building(9), BUILD_SUBJECTS, &plans), Query::BuildingWithSubjects(9));
    assert_eq!(demand(Query::Manufactory, BUILD_SUBJECTS, &plans), Query::ManufactoryWithSubjects);
    assert_eq!(demand(Query::Tab(Tab::ArmyTemplate), 0, &plans), Query::TemplateEditor(plans[0]));
    assert_eq!(demand(Query::Tab(Tab::FleetTemplate), 0, &plans), Query::TemplateEditor(plans[1]));
    for query in [Query::Manufactory, Query::ManufactoryWithSubjects] {
        assert!(map_tool(query));
        assert_eq!(tab(query), Some(Tab::Buildings));
    }
    assert_eq!(demand(Query::Tab(Tab::Buildings), BUILD_SUBJECTS, &plans), Query::Tab(Tab::Buildings));
    assert!(!territories(Tab::Development, filters));
    assert!(territories(Tab::Exploit, filters));
    assert_eq!(demand(development, SHOW_DEVELOP_TERRITORIES, &plans), development);
}
fn total(row: &Row) -> i32 {
    let d = &row.development;
    d.tax + d.production + d.manpower
}
pub(super) fn sorted(rows: &[Row], sort: Sort) -> Vec<&Row> {
    let mut order = rows.iter().collect::<Vec<_>>();
    if let Some(i) = sort.by {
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
            sort.compare(*a, *b, |_, a, b| match i {
                0 => a.name.as_bytes().cmp(b.name.as_bytes()),
                11 => a.detail.as_bytes().cmp(b.detail.as_bytes()),
                _ => value(a).cmp(&value(b)),
            })
        });
    }
    order
}

fn menu(p: &mut Pass, host: &Host, active: Tab, items: &[Selection]) -> Result<()> {
    let template: &[u8] = if active == Tab::Land { b"window_for_land_units" } else { b"window_for_naval_units" };

    p.page_rows(CONTENT, host.query, template, 0..=items.len(), |p, i| {
        if let Some(item) = items.get(i) {
            p.text(c"unit_name", item.name.as_bytes())?;
            p.local(c"build_button", Local::Select(item.query), TipSpec::Empty)
        } else {
            let designer = if active == Tab::Land { Tab::ArmyTemplate } else { Tab::FleetTemplate };
            let title = if active == Tab::Land { c"MACRO_CREATE_LAND_TEMPLATE" } else { c"MACRO_CREATE_NAVY_TEMPLATE" };

            p.text(c"unit_name", game_string::localized(p.memory(), title.as_ptr() as usize)?)?;
            p.local(c"build_button", Local::Select(Query::Tab(designer)), TipSpec::Empty)
        }
    })
}
pub(super) fn amount(value: i32) -> String {
    format!("{:.2}", f64::from(value) / 1000.)
}
fn fixed_2(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let abs = value.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 1000, (abs % 1000) / 10)
}
pub fn exploit_tax(gain: i32) -> String {
    let sign = if gain < 0 { "-" } else { "" };
    let abs = gain.unsigned_abs();
    if gain < 100_000 {
        format!("{sign}{}.{}", abs / 1000, (abs % 1000) / 100)
    } else {
        format!("{sign}{}", abs / 1000)
    }
}
pub fn exploit_sailors(gain: i32) -> String {
    format!("{}", gain / 1000)
}
pub fn exploit_manpower(gain: i32) -> String {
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

pub(super) fn choice_tip(c: &eu4_harmony_core_domain::builders::Choice) -> TipSpec<'_> {
    if c.tooltip.is_empty() {
        (&c.delayed).into()
    } else {
        (&c.tooltip, &c.delayed).into()
    }
}
fn content(p: &mut Pass, host: &mut Host, list: &[u8], active: Tab, rows: &[Row]) -> Result<()> {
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

    p.page_rows(list, host.query, template, rows.iter().map(|r| r.province.get() as usize), |p, i| {
        let row = rows[i];
        let autonomy = (active == Tab::Autonomy).then_some(&row.autonomy_tooltip);
        let cost = row.choices.first().map_or(0, |x| x.cost);
        if matches!(active, Tab::Cores | Tab::Missionaries | Tab::Autonomy | Tab::Culture | Tab::Development | Tab::Exploit) {
            let name = c"category_banner_icon";
            if !p.paint_button(ButtonNode::local(name, Local::Center(row.province), autonomy), |w, b| {
                w.set(b.0, eu4_harmony_core_native::objects::GuiButton::SET_RIGHT_CLICK, &[b.0, 1])
            })? && autonomy.is_some()
            {
                p.image(IconNode::new(name, autonomy))?;
            }
        }
        let name = if active == Tab::Cores { c"core_name" } else { c"province_name" };
        p.field(LabelNode::new(name, Some(row.name.as_bytes()), autonomy).row())?;
        if matches!(active, Tab::Cores | Tab::Development | Tab::Exploit) {
            let tip = localized_tip(p.memory(), (active == Tab::Development).then_some(c"TOTAL_DEVELOPMENT"), true)?;
            p.field(LabelNode::new(c"development", Some((total(row) / 1000).to_string().as_bytes()), tip.as_ref()).row())?;
        }
        if matches!(active, Tab::Development | Tab::Missionaries) {
            let icon = if active == Tab::Development { c"trade_good" } else { c"province_religion" };
            p.icon(icon, (row.icon > 0).then_some(row.icon), TipSpec::Empty)?;
        }
        match active {
            Tab::Autonomy => {
                for (name, value) in [
                    (c"rebels", row.rebel_name.as_bytes()),
                    (c"autonomy", format!("{}%", row.autonomy / 1000).as_bytes()),
                    (c"unrest", row.unrest_text.as_bytes()),
                ] {
                    p.field(LabelNode::new(name, Some(value), autonomy).row())?;
                }
            }
            Tab::Development => {
                p.text(c"cost", cost.to_string())?;
                let tip = localized_tip(p.memory(), Some(c"local_autonomy"), true)?;
                p.field(LabelNode::new(c"autonomy", Some(format!("{}%", row.autonomy / 1000).as_bytes()), tip.as_ref()).row())?;
                for (name, choice) in [c"tax", c"production", c"manpower"].into_iter().zip(&row.choices) {
                    p.field(LabelNode::new(name, Some(choice.label.as_bytes()), (&choice.modifier, &choice.modifier_delayed)).row())?;
                }
            }
            Tab::Exploit => {
                if let Some(c) = row.choices.first() {
                    p.text(c"tax", [exploit_tax(c.gain).as_bytes(), b"\xa4"].concat())?;
                }
                if let Some(c) = row.choices.get(1) {
                    p.text(c"sailor", exploit_sailors(c.gain))?;
                }
                if let Some(c) = row.choices.get(2) {
                    p.text(c"manpower", exploit_manpower(c.gain))?;
                }
            }
            Tab::Cores => {
                p.text(c"coring_cost", cost.to_string())?;
                if let Some(c) = row.choices.first() {
                    p.text(c"overextension", format!("{}%", amount(c.gain)))?;
                }
                let coring = row.progress.is_some();
                for (key, frame) in [(c"province_coreprogress_bar", row.progress), (c"province_coreprogress_frame", None)] {
                    p.image(IconNode::new(key, TipSpec::Empty).show(RowScripted(coring)).frame(frame))?;
                }
                let intent = row.choices.get(1).and_then(|c| {
                    let cmd = c.order.clone()?;
                    Some(match &c.confirm {
                        Some(prompt) => Intent::Prompt(p.actor(), cmd, prompt.clone()),
                        None => Intent::Order(p.actor(), cmd),
                    })
                });
                let can_cancel = intent.is_some();
                p.button(
                    ButtonNode::new(c"province_coreprogress_cancel", click(intent), TipSpec::Empty)
                        .show(RowScripted(coring))
                        .hidden(HiddenEnablement::Sync(can_cancel)),
                )?;
            }
            Tab::Missionaries => {
                p.text(c"religion", row.detail.as_bytes())?;
                if let Some(c) = row.choices.first() {
                    let value = row.progress.map(|n| format!("{}%", amount(n)));
                    let text = value.as_ref().map_or_else(|| if c.label.is_empty() { c.modifier.as_bytes() } else { c.label.as_bytes() }, |s| s.as_bytes());
                    p.field(LabelNode::new(c"time", Some(text), (&c.delayed, &c.tooltip)).row())?;
                }
                let converting = row.progress.is_some();
                let bar_frame = row.progress.map(|n| (n / 1000).clamp(0, 100));
                for (key, frame) in [(c"missionary_progress", bar_frame), (c"missionary_progress_frame", None)] {
                    p.image(IconNode::new(key, TipSpec::Empty).show(RowScripted(converting)).frame(frame))?;
                }
                let cancel_choice = row.choices.first().filter(|_| converting);
                let intent = cancel_choice.and_then(|c| {
                    let cmd = c.order.clone()?;
                    Some(match &c.confirm {
                        Some(prompt) => Intent::Prompt(p.actor(), cmd, prompt.clone()),
                        None => Intent::Order(p.actor(), cmd),
                    })
                });
                let can_cancel = intent.is_some();
                p.button(
                    ButtonNode::new(c"province_missionaryprogress_cancel", click(intent), cancel_choice.map_or(TipSpec::Empty, choice_tip))
                        .show(RowScripted(converting))
                        .hidden(HiddenEnablement::Sync(can_cancel)),
                )?;
            }
            Tab::Culture => {
                let tip = (&row.culture_tooltip, &row.culture_delayed);
                p.field(LabelNode::new(c"culture", Some(row.detail.as_bytes()), tip).row())?;
                let frame = row.culture_status_frame;
                p.image(IconNode::new(c"culture_acceptance_icon", frame.map(|_| tip)).show(RowScripted(frame.is_some())).frame(frame))?;
                p.text(c"cost", cost.to_string())?;
                let converting = row.progress.is_some();
                for (key, frame) in [(c"culture_progress", row.progress), (c"culture_progress_frame", None)] {
                    p.image(IconNode::new(key, TipSpec::Empty).show(RowScripted(converting)).frame(frame))?;
                }
                let intent = row.choices.get(1).and_then(|c| {
                    let cmd = c.order.clone()?;
                    Some(match &c.confirm {
                        Some(prompt) => Intent::Prompt(p.actor(), cmd, prompt.clone()),
                        None => Intent::Order(p.actor(), cmd),
                    })
                });
                p.button(
                    ButtonNode::new(c"province_cultureprogress_cancel", click(intent), TipSpec::Empty)
                        .show(RowScripted(converting))
                        .hidden(HiddenEnablement::Sync(true)),
                )?;
            }
            Tab::States => {
                p.text(c"province_name", row.detail.as_bytes())?;
                p.text(c"building_cost", amount(cost))?;
            }
            Tab::Buildings => {
                p.text(c"building_cost", row.detail.as_bytes())?;
                p.text(c"free_slots", row.free_slots.to_string())?;
                if let Some(c) = row.choices.first() {
                    let show = !c.label.is_empty();
                    p.field(LabelNode::new(c"improvement_text", show.then_some(c.label.as_bytes()), TipSpec::Empty).row().show(RowScripted(show)))?;
                }
                let frame = (row.icon > 0).then_some(row.icon);
                p.image(IconNode::new(c"tradegood_icon", TipSpec::Empty).show(RowScripted(frame.is_some())).frame(frame))?;
            }
            _ => (),
        }
        for (name, choice) in buttons.iter().zip(&row.choices) {
            let in_progress = matches!(active, Tab::Cores | Tab::Missionaries | Tab::Culture) && row.progress.is_some();
            let intent = choice.order.clone().map(|cmd| match &choice.confirm {
                Some(prompt) => Intent::Prompt(p.actor(), cmd, prompt.clone()),
                None => Intent::Order(p.actor(), cmd),
            });
            let button_click = if active == Tab::Missionaries && in_progress { Click::Inactive } else { click(intent) };
            let tip = if active == Tab::Missionaries && in_progress { TipSpec::Empty } else { choice_tip(choice) };
            let mut node = ButtonNode::new(name, button_click, tip);
            if active == Tab::Missionaries && !choice.button_caption.is_empty() {
                node = node.caption(&choice.button_caption);
            }
            if matches!(active, Tab::Cores | Tab::Missionaries | Tab::Culture) {
                node.visibility = RowScripted(!in_progress);
                node.keep_receiver = true;
            }
            p.paint_button(node, |w, b| {
                if active == Tab::Buildings {
                    w.set(b.0, eu4_harmony_core_native::objects::GuiButton::SET_RIGHT_CLICK, &[b.0, usize::from(choice.order.is_some())])?;
                }
                if host.query.is_some_and(map_tool) && !in_progress {
                    host.targets.insert(row.province.get(), DisplayedObjectId::from_addr(b.0));
                }
                Ok(())
            })?;
        }
        Ok(())
    })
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

pub(super) fn localized_tip(m: &Memory, key: Option<&CStr>, plain: bool) -> Result<Option<GameText>> {
    let Some(key) = key else { return Ok(None) };
    if m.base == 0 || m.u8(m.at(game_string::LOCALIZE_AT)).unwrap_or(0) == 0 {
        return Ok(None);
    }
    let value = game_string::localized(m, key.as_ptr() as usize)?;
    let bytes = if plain { value } else { [b"\xa7Y".as_slice(), &value, b"\xa7!"].concat() };
    Ok(GameText::from_vec(bytes).ok())
}
pub(super) const CONTENT: &[u8] = b"content_list";
pub(super) fn project(p: &mut Pass, host: &mut Host, data: Option<&Snapshot>) -> Result<()> {
    let active = host.query.and_then(tab);
    host.targets.clear();
    host.province_rows.clear();

    p.local(c"close_button", Local::Close, TipSpec::Empty)?;
    for t in Tab::ALL {
        let name = TABS[t as usize];
        if !name.is_empty() {
            let tip = localized_tip(p.memory(), TAB_TIPS[t as usize], false)?;
            p.checkbox(CheckboxNode::new(name, active == Some(t), Click::Action { enabled: true, intent: Local::Select(Query::Tab(t)).into() }, tip.as_ref()))?;
        }
        let header = HEADERS[t as usize];
        if header.is_empty() {
            continue;
        }
        let shown = active == Some(t) && (t != Tab::Buildings || host.query.is_some_and(map_tool));

        let Some(mut header) = p.subwindow(header, Some(shown))? else { continue };
        let p = &mut header;
        filters(p, t, host.groups)?;
        if matches!(t, Tab::ArmyTemplate | Tab::FleetTemplate) {
            let back = if t == Tab::ArmyTemplate { Tab::Land } else { Tab::Navy };
            p.local(c"back_template_button", Local::Select(Query::Tab(back)), TipSpec::Empty)?;
            templates::edit(p, host, t == Tab::FleetTemplate, data)?;
        } else if t == Tab::Land {
            land::header(p, host, data)?;
        } else if t == Tab::Culture {
            p.local(c"select", Local::Select(Query::Cultures), TipSpec::Empty)?;
        } else if t == Tab::Autonomy {
            for (name, column, tip) in [(c"can_increase_button", 15, c"can_increase_autonomy"), (c"can_decrease_button", 16, c"can_decrease_autonomy")] {
                p.local(name, Local::Sort(column), localized_tip(p.memory(), Some(tip), true)?.as_ref())?;
            }
        } else if t == Tab::Buildings {
            p.local(c"close_button", Local::Select(Query::Tab(t)), localized_tip(p.memory(), Some(c"MACRO_BUILDING_LIST_WINDOW_CLOSE"), true)?.as_ref())?;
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
            p.local(name, Local::Sort(column), localized_tip(p.memory(), tip, plain)?.as_ref())?;
        }
    }
    let choosing = host.query == Some(Query::Cultures);
    let picker = p.panel(b"select_culture_window", choosing)?;
    let investing = active == Some(Tab::States);
    let tc = p.panel(b"states_tab_trade_companies", investing && matches!(host.query, Some(Query::Investments | Query::Invest(_))))?;

    let diplomatic = active == Some(Tab::Diplomacy);
    let improve = diplomatic && host.query == Some(Query::Tab(Tab::Diplomacy));
    let action_types = p.panel(b"select_diplo_action_type_window", diplomatic && !improve)?;
    let targets = p.panel(b"diplomacy_target_list_window", diplomatic && matches!(host.query, Some(Query::Diplomacy(_, _))))?;
    let companies = matches!(host.query, Some(Query::Companies | Query::Hire(_)));
    let panel = p.panel(b"hire_mercenary_company_window", companies)?;
    let rules = p.panel(b"improve_relations_window", improve)?;

    if let Some(rules) = rules.filter(|_| improve) {
        diplomacy::improve(&mut p.at_window(rules), host, data)?;
    }
    if !investing {
        p.panel(b"states_tab_states", false)?;
        p.panel(b"states_tab_edicts", false)?;
    }

    if active != Some(Tab::Buildings) || host.query != Some(Query::Tab(Tab::Buildings)) {
        host.buildings = Default::default();
    }
    if let Some(Snapshot::Provinces(page)) = data {
        if active == Some(Tab::Culture) && !page.title.is_empty() {
            host.culture_title = page.title.clone();
        }
    }
    if (active != Some(Tab::Land) || companies) && active != Some(Tab::Navy) {
        p.field(LabelNode::new(c"units_in_production", None, TipSpec::Empty).row().show(Scripted(false)))?;
        let cores = active == Some(Tab::Cores);
        let text = match data {
            Some(Snapshot::Provinces(page)) if cores && !page.overextension.is_empty() => Some(page.overextension.as_bytes()),
            _ => None,
        };
        p.field(LabelNode::new(c"force_limit", text, TipSpec::Empty).row().show(Scripted(cores)))?;
    }
    if !matches!(active, Some(Tab::Land | Tab::Navy | Tab::Buildings)) || companies {
        let province_title = data.filter(|_| !companies).and_then(|d| match d {
            Snapshot::Provinces(page) if !page.title.is_empty() => Some(&page.title),
            _ => None,
        });
        if let Some(title) = province_title {
            p.text(c"macro_title", title.as_bytes())?;
        } else if active == Some(Tab::Culture) && !host.culture_title.is_empty() {
            p.text(c"macro_title", host.culture_title.as_bytes())?;
        } else if let Some(key) = match active {
            _ if companies => Some(c"MACRO_LAND_UNITS"),
            Some(Tab::Cores) => Some(c"CV_BUILD_CORE"),
            Some(Tab::Missionaries) => Some(c"CONFIRMMISSIONTITLE"),
            Some(Tab::Autonomy) => Some(c"local_autonomy"),
            Some(Tab::Culture) => Some(c"CHANGE_CULTURE"),
            Some(Tab::ArmyTemplate | Tab::FleetTemplate) => Some(c"MACRO_ARMY_BUILDER"),
            Some(Tab::Development) => Some(c"DEVELOP_PROVINCE"),
            Some(Tab::States) => Some(c"HEADER_STATES"),
            Some(Tab::Diplomacy) => Some(c"HEADER_DIPLOMACY"),
            Some(Tab::Exploit) => Some(c"EXPLOIT_PROVINCE"),
            _ => None,
        } {
            let m = p.memory();
            if m.base != 0 && m.u8(m.at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0 {
                p.text(c"macro_title", game_string::localized(m, key.as_ptr() as usize)?)?;
            }
        }
    }
    let native_buildings = match data {
        Some(Snapshot::Buildings(menu)) => Some(menu.native),
        _ => None,
    };
    layout_content_list(p.widgets(), host, active, native_buildings)?;
    if let Some(Snapshot::Land(menu)) = data {
        return land::project(p, host, menu);
    }
    if let Some(Snapshot::Navy(menu)) = data {
        return navy::project(p, host, menu);
    }

    let content_list = ListSpec::auto(CONTENT);
    if active == Some(Tab::Buildings) {
        let Some(Snapshot::Buildings(menu)) = data else {
            host.buildings = Default::default();
            return p.clear_list(content_list);
        };
        buildings::header(p, menu)?;
        p.list_visible(content_list, true)?;
        if host.query == Some(Query::Tab(Tab::Buildings)) {
            return buildings::grid(p, host, menu);
        }
        if host.sort.by.is_none() {
            host.sort = Sort::new(Some(usize::from(menu.default_sort_column)), true);
        }
        return content(p, host, CONTENT, Tab::Buildings, &menu.rows);
    }
    let editor = matches!(active, Some(Tab::ArmyTemplate | Tab::FleetTemplate));
    p.list_visible(content_list, !choosing && !companies && !diplomatic && !editor)?;
    if let Some(picker) = picker.filter(|_| choosing) {
        let mut p = p.at_window(picker);
        p.local(c"cancel_button", Local::Select(Query::Tab(Tab::Culture)), TipSpec::Empty)?;
        let items = match data {
            Some(Snapshot::Menu(items)) => items.as_ref(),
            _ => &[],
        };
        return p.page_rows(b"listbox", host.query, b"culture_item", 0..items.len(), |p, i| {
            p.text(c"culture_name", items[i].name.as_bytes())?;
            p.local(c"change_culture", Local::Select(items[i].query), TipSpec::Empty)
        });
    }
    if investing {
        if host.query != Some(Query::Estates) {
            p.clear_list(ListSpec::auto(CONTENT))?;
        }
        if areas::project(p, host, data)? {
            return Ok(());
        }
        if let Some(tc) = tc {
            let mut p = p.at_window(tc);
            let list = b"investments_listbox";
            return match data {
                Some(Snapshot::Menu(items)) => p.page_rows(list, host.query, b"building_province_list_entry", 0..items.len(), |p, i| {
                    p.text(c"province_name", items[i].name.as_bytes())?;
                    p.local(c"province_button", Local::Select(items[i].query), TipSpec::Empty)
                }),
                Some(Snapshot::Provinces(page)) => content(&mut p, host, list, Tab::States, &page.rows),
                _ => p.clear_list(ListSpec::auto(list)),
            };
        }
    }
    if diplomatic {
        p.clear_list(ListSpec::auto(CONTENT))?;
        return diplomacy::project(p, host, improve, action_types, targets, data);
    }
    if let Some(panel) = panel.filter(|_| companies) {
        p.clear_list(ListSpec::auto(CONTENT))?;
        let items = match data {
            Some(Snapshot::Companies(menu)) => {
                land::limits(p, &menu.title, &menu.limit, &menu.production)?;
                if matches!(host.query, Some(Query::Hire(_))) {
                    for (index, destination) in menu.destinations.iter().enumerate() {
                        host.province_rows.insert(destination.province.get(), index);
                    }
                }
                menu.items.as_ref()
            }
            _ => &[],
        };

        return p.at_window(panel).page_rows(b"mercenary_company_list", host.query, b"mercenary_company_entry", 0..items.len(), |p, i| {
            let c = &items[i];
            let is_odd = i % 2 == 1;
            p.text(c"list_item_label", c.name.as_bytes())?;
            p.text(c"origin", c.origin.as_bytes())?;
            p.text(c"company_leader", c.leader.as_bytes())?;
            p.text(c"company_leader_skill", c.leader_skill.as_bytes())?;
            p.image(IconNode::new(c"available_time", c.cooldown_tooltip.as_ref()).show(RowScripted(c.cooldown_tooltip.is_some())))?;
            for (slot, icon_name, text_name) in [
                (0, c"modifier_1_icon", c"modifier_1_text"),
                (1, c"modifier_2_icon", c"modifier_2_text"),
                (2, c"modifier_3_icon", c"modifier_3_text"),
                (3, c"modifier_4_icon", c"modifier_4_text"),
            ] {
                if let Some(modifier) = &c.modifiers[slot] {
                    p.image(IconNode::new(icon_name, TipSpec::Empty).texture(Some(modifier.texture.as_bytes())).show(RowScripted(true)))?;
                    p.text(text_name, modifier.value.as_bytes())?;
                } else {
                    p.image(IconNode::new(icon_name, TipSpec::Empty).show(RowScripted(false)))?;
                    p.text(text_name, b"")?;
                }
            }
            for (name, value) in [(c"infantry_count", c.infantry), (c"cavalry_count", c.cavalry), (c"artillery_count", c.artillery)] {
                p.text(name, value.to_string())?;
            }
            p.field(LabelNode::new(c"manpower", Some(c.manpower_text.as_bytes()), &c.manpower_tooltip).row())?;
            p.image(IconNode::new(c"manpower_icon", &c.manpower_tooltip))?;
            let upkeep = fixed_2(c.upkeep);
            p.field(LabelNode::new(c"maintenance_cost", Some(upkeep.as_bytes()), &c.upkeep_tooltip).row())?;
            p.image(IconNode::new(c"maintenance_cost_icon", &c.upkeep_tooltip))?;
            let price = fixed_2(c.price);
            p.field(LabelNode::new(c"hiring_cost", Some(price.as_bytes()), &c.price_tooltip).row())?;
            p.image(IconNode::new(c"hiring_cost_icon", &c.price_tooltip))?;
            for (name, active) in [(c"list_button1", !is_odd), (c"list_button2", is_odd)] {
                let button_click = if active { click(c.available.then_some(Intent::Local(Local::Select(Query::Hire(c.id))))) } else { Click::Inactive };
                let tip = if active {
                    if c.delayed_tooltip.is_empty() {
                        TipSpec::from(&c.tooltip)
                    } else {
                        TipSpec::from((&c.tooltip, &c.delayed_tooltip))
                    }
                } else {
                    TipSpec::Empty
                };
                p.button(ButtonNode::new(name, button_click, tip).show(RowScripted(active)))?;
            }
            Ok(())
        });
    }
    match (active, data) {
        (Some(t), Some(Snapshot::Menu(items))) if !editor => menu(p, host, t, items),
        (Some(t), Some(Snapshot::Provinces(page))) if !editor => content(p, host, CONTENT, t, &page.rows),
        _ => p.clear_list(ListSpec::auto(CONTENT)),
    }
}
