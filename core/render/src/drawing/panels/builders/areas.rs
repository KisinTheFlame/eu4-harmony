use super::*;
use eu4_harmony_core_native::{containers, objects::gui::grid};
use eu4_harmony_core_world::domain::{
    builders::{Area, Choice},
    governance,
};
use panels::{tooltips::TipSet, widgets::FrameTarget};

const STATES: usize = 0x50;
const ADMIN: usize = 0xc0;
const EDICTS: usize = 0xc8;
const INVESTMENTS: usize = 0xd0;
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x11c31c2, "48 8b 4e 08 48 89 41 50", "State tool in the construction window").uses(&[8, STATES]),
        Point::keep(0x11d4140, "4d 89 a7 c0 00 00 00", "State administration tab").uses(&[ADMIN]),
        Point::keep(0x11d41ee, "4d 89 a7 c8 00 00 00", "Edicts tab").uses(&[EDICTS]),
        Point::keep(0x11d429c, "4d 89 a7 d0 00 00 00", "Investment tab").uses(&[INVESTMENTS]),
    ]
}
fn tabs(p: &mut Pass, h: &mut Host) -> Result<()> {
    let w = p.w;
    let header = w.subwindow(h.root.addr(), b"states_header")?;
    if header == 0 {
        return Ok(());
    }
    let at = w.grid(header, b"tabs_gridbox")?;
    if at == 0 {
        return Ok(());
    }
    let entries = containers::pointers(w.m, at + grid::ENTRIES, 16)?;
    let tools = w.m.ptr(h.owner + 8)?;
    if tools == 0 {
        return Ok(());
    }
    let states = w.m.ptr(tools + STATES)?;
    if states == 0 {
        return Ok(());
    }
    // Edicts and investments are installed independently. Match the
    // buttons in the live window even when just one expansion is active.
    let tabs = [
        (w.m.ptr(states + ADMIN)?, Query::Tab(Tab::States), c"STATES_TAB_TOOLTIP"),
        (w.m.ptr(states + EDICTS)?, Query::Edicts, c"EDICTS_TAB_TOOLTIP"),
        (w.m.ptr(states + INVESTMENTS)?, Query::Investments, c"TRADE_COMPANY_TAB_TOOLTIP"),
    ];
    for entry in entries {
        let root = w.m.ptr(entry + grid::ROOT)?;
        let Some(button) = w.button(root, c"button")? else { continue };
        let Some(&(_, q, tip_key)) = tabs.iter().find(|(at, ..)| *at == button.0) else { continue };
        if let Some(b) = p.local(root, c"button", Local::Select(q))? {
            let active = match q {
                Query::Tab(Tab::States) => h.query == Some(Query::Tab(Tab::States)),
                Query::Edicts => matches!(h.query, Some(Query::Edicts | Query::PickEdict(_))),
                Query::Investments => matches!(h.query, Some(Query::Investments | Query::Invest(_))),
                _ => false,
            };
            w.button_frame(b, 1 + i32::from(active))?;
            if w.m.base != 0 && w.m.u8(w.m.at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0 {
                let localized = game_string::localized(w.m, tip_key.as_ptr() as usize)?;
                if let Ok(main) = GameText::from_vec(localized) {
                    p.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(main, GameText::empty()));
                }
            }
        }
    }
    Ok(())
}
fn bind(p: &mut Pass, b: Button, cmd: Option<Command>, tip: &GameText, delayed: &GameText) -> Result<()> {
    let key = DisplayedObjectId::from_addr(b.0);
    p.w.enabled(b, cmd.is_some())?;
    if tip.is_empty() {
        p.tips.tip(b.0, delayed);
    } else {
        p.tips.pair(b.0, tip, delayed);
    }
    if let Some(c) = cmd {
        p.wanted.insert(key, Intent::Order(p.actor, c));
    }
    Ok(())
}
fn choice(p: &mut Pass, root: usize, name: &CStr, c: Option<&Choice>) -> Result<()> {
    if let Some(b) = p.w.button(root, name)? {
        p.w.visible(b.0, c.is_some())?;
        if let Some(c) = c {
            bind(p, b, c.order.clone(), &c.tooltip, &c.delayed)?;
        }
    }
    Ok(())
}
fn estates(p: &mut Pass, h: &mut Host, list: usize, data: Option<&Snapshot>) -> Result<()> {
    let Some(Snapshot::Estates(governance::Snapshot::Estates(s))) = data else { return clear(p, h, list) };
    let selected = s.estates.iter().find(|e| Some(e.id) == h.estate);
    let count = s.estates.len() + s.interactions.len() + selected.map_or(0, |e| e.privileges.len());
    let live = h.rows(p.w, list, b"macro_estates_entry", 0..count)?;
    for (&root, e) in live.iter().zip(&s.estates) {
        p.label(root, c"unit_name", e.name.as_bytes())?;
        p.label(root, c"loyalty", e.loyalty.as_bytes())?;
        p.label(root, c"influence", e.influence.as_bytes())?;
        p.label(root, c"territory", e.land.as_bytes())?;
        if let Some(icon) = p.w.icon(root, c"icon_type")? {
            p.w.visible(icon.0, true)?;
            p.w.frame(FrameTarget::Icon(icon), e.icon)?;
        }
        if let Some(b) = p.local(root, c"build_button", Local::Estate(e.id))? {
            p.w.button_frame(b, 1 + i32::from(h.estate == Some(e.id)))?;
        }
    }
    let actions = s
        .interactions
        .iter()
        .map(|a| (&a.name, &a.action, false))
        .chain(selected.into_iter().flat_map(|e| e.privileges.iter().map(|v| (&v.name, &v.action, v.granted))));
    for (root, (name, a, granted)) in live.into_iter().skip(s.estates.len()).zip(actions) {
        p.label(root, c"unit_name", name.as_bytes())?;
        for label in [c"loyalty", c"influence", c"territory"] {
            p.label(root, label, [])?
        }
        if let Some(icon) = p.w.icon(root, c"icon_type")? {
            p.w.visible(icon.0, false)?
        }
        if let Some(b) = p.w.button(root, c"build_button")? {
            p.w.button_frame(b, 1 + i32::from(granted))?;
            bind(p, b, Command::estate(p.actor, a), &a.tooltip, &GameText::empty())?;
        }
    }
    Ok(())
}
fn clear(p: &Pass, h: &mut Host, list: usize) -> Result<()> {
    h.retire_list(p.w.m, list)
}
pub(super) fn project(p: &mut Pass, h: &mut Host, active: bool, list: usize, data: Option<&Snapshot>) -> Result<bool> {
    let root = h.root.addr();
    let states = p.child(root, b"states_tab_states", active && h.query == Some(Query::Tab(Tab::States)))?;
    let edicts = p.child(root, b"states_tab_edicts", active && matches!(h.query, Some(Query::Edicts | Query::PickEdict(_))))?;
    if !active {
        return Ok(false);
    }
    tabs(p, h)?;
    if h.query == Some(Query::Estates) {
        super::set_list_visible(p.w, list, true)?;
        estates(p, h, list, data)?;
        return Ok(true);
    }
    if matches!(h.query, Some(Query::Investments | Query::Invest(_))) {
        return Ok(false);
    }
    let admin = h.query == Some(Query::Tab(Tab::States));
    let window = if admin { states } else { edicts };
    if window == 0 {
        return Ok(true);
    }
    let list = super::find_list(p.w, window, b"listbox")?;
    let Some(Snapshot::Areas(rows)) = data else {
        clear(p, h, list)?;
        return Ok(true);
    };
    if matches!(h.query, Some(Query::PickEdict(_))) {
        let choices = rows.first().map_or(&[][..], |r| &*r.choices);
        let live = h.rows(p.w, list, b"states_tab_edicts_entry", 0..choices.len())?;
        for (root, c) in live.into_iter().zip(choices) {
            p.label(root, c"state_name", c.label.as_bytes())?;
            choice(p, root, c"pick_edict", Some(c))?;
        }
        return Ok(true);
    }
    let can_localize = p.w.m.base != 0 && p.w.m.u8(p.w.m.at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0;
    for (name, col, what) in [
        (c"name_button", 0, c"NAME"),
        (c"status_button", 1, c"STATUS"),
        (c"provinces_button", 2, c"PROVINCES"),
        (c"development_button_top", 3, c"DEVELOPMENT_TEXT"),
        (c"income_button", 4, c"INCOME"),
        (c"prosperity_button", 5, c"PROSPERITY"),
        (c"edict_button", 6, c"EDICT"),
        (c"time_button", 7, c"TIME"),
    ] {
        if let Some(b) = p.local(window, name, Local::Sort(col))? {
            if can_localize {
                let label = game_string::localized(p.w.m, what.as_ptr() as usize)?;
                let tip = game_string::localized_with(p.w.m, c"SORT_BY".as_ptr() as usize, &[(c"WHAT", &label)])?;
                if let Ok(main) = GameText::from_vec(tip) {
                    p.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(main, GameText::empty()));
                }
            }
        }
    }
    let mut rows = rows.iter().collect::<Vec<_>>();
    if let Some(column) = h.sort.column {
        rows.sort_by(|a, b| h.sort.compare(compare(a, b, column)))
    }
    let template: &[u8] = if admin { b"states_tab_administration_entry" } else { b"states_tab_edicts_entry" };
    let live = h.rows(p.w, list, template, rows.iter().map(|r| r.province.get() as usize))?;
    for (root, r) in live.into_iter().zip(rows) {
        p.label(root, c"state_name", r.name.as_bytes())?;
        if !admin {
            p.label(root, c"current_edict", r.edict.as_bytes())?;
            p.label(root, c"time", r.time.as_bytes())?;
            p.local(root, c"pick_edict", Local::Select(Query::PickEdict(r.province.get())))?;
            continue;
        }
        let state = r.prosperity.is_some();
        for (name, show) in [(c"is_state_status", state), (c"is_territory_status", !state && !r.company), (c"is_trade_company_status", r.company)] {
            if let Some(icon) = p.w.icon(root, name)? {
                p.w.visible(icon.0, show)?;
                if show {
                    p.tips.tip(icon.0, &r.status_tooltip);
                }
            }
        }
        p.label(root, c"provinces", r.provinces_text.as_bytes())?;
        p.label(root, c"development", r.development_text.as_bytes())?;
        p.label(root, c"income", r.income_text.as_bytes())?;
        if let Some(field) = p.w.row_label(root, c"prosperity")? {
            p.w.row_scripted(root, field.0, r.prosperity_text.is_some())?;
            if let Some(text) = &r.prosperity_text {
                p.w.text(field, text.as_bytes())?;
            }
        }
        choice(p, root, c"make_state", r.choices.first().filter(|_| !state))?;
        choice(p, root, c"abandon_state", r.choices.first().filter(|_| state))?;
        choice(p, root, c"concentrate_development", r.choices.get(1).filter(|_| r.leviathan))?;
        choice(p, root, c"centralize_state", r.choices.get(2).filter(|_| r.leviathan))?;
        if let Some(b) = p.w.button(root, c"core_all")? {
            p.w.enabled(b, !r.cores.is_empty())?;
            p.tips.tip(b.0, &r.core_all_tooltip);
            if !r.cores.is_empty() {
                p.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Batch(p.actor, r.cores.clone()));
            }
        }
    }
    Ok(true)
}
fn compare(a: &Area, b: &Area, column: usize) -> std::cmp::Ordering {
    match column {
        1 => (a.prosperity.is_some(), a.company).cmp(&(b.prosperity.is_some(), b.company)),
        2 => a.count.cmp(&b.count),
        3 => a.development.cmp(&b.development),
        4 => a.income.cmp(&b.income),
        5 => a.prosperity.cmp(&b.prosperity),
        6 => a.edict.as_bytes().cmp(b.edict.as_bytes()),
        7 => a.days.cmp(&b.days),
        _ => a.name.as_bytes().cmp(b.name.as_bytes()),
    }
}
