use super::*;
use eu4_harmony_core_domain::{
    builders::{Area, Choice},
    governance,
};
use eu4_harmony_core_native::{containers, objects::gui::grid};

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
    let w = p.widgets();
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

        let active = match q {
            Query::Tab(Tab::States) => h.query == Some(Query::Tab(Tab::States)),
            Query::Edicts => matches!(h.query, Some(Query::Edicts | Query::PickEdict(_))),
            Query::Investments => matches!(h.query, Some(Query::Investments | Query::Invest(_))),
            _ => false,
        };

        let tip = construction::localized_tip(w.m, Some(tip_key), true)?;
        p.button_at(button, ButtonNode::local(c"button", Local::Select(q), tip.as_ref()).frame(1 + i32::from(active)), |_, _| Ok(()))?;
    }
    Ok(())
}
fn choice(p: &mut Pass, name: &CStr, c: Option<&Choice>) -> Result<()> {
    let intent = c.and_then(|c| {
        let cmd = c.order.clone()?;
        Some(match &c.confirm {
            Some(prompt) => Intent::Prompt(p.actor(), cmd, prompt.clone()),
            None => Intent::Order(p.actor(), cmd),
        })
    });
    p.button(ButtonNode::new(name, click(intent), c.map(construction::choice_tip)).show(Element(c.is_some()))).map(drop)
}
fn estates(p: &mut Pass, h: &Host, data: Option<&Snapshot>) -> Result<()> {
    let Some(Snapshot::Estates(governance::Snapshot::Estates(s))) = data else { return p.clear_list(ListSpec::auto(construction::CONTENT)) };
    let selected = s.estates.iter().find(|e| h.estate.is_open(e.id));
    let count = s.estates.len() + s.interactions.len() + selected.map_or(0, |e| e.privileges.len());

    let mut actions = s
        .interactions
        .iter()
        .map(|a| (&a.name, &a.action, false))
        .chain(selected.into_iter().flat_map(|e| e.privileges.iter().map(|v| (&v.name, &v.action, v.granted))));

    p.page_rows(construction::CONTENT, h.query, b"macro_estates_entry", 0..count, |p, i| {
        if let Some(e) = s.estates.get(i) {
            p.text(c"unit_name", e.name.as_bytes())?;
            p.text(c"loyalty", e.loyalty.as_bytes())?;
            p.text(c"influence", e.influence.as_bytes())?;
            p.text(c"territory", e.land.as_bytes())?;

            p.icon(c"icon_type", Some(e.icon), TipSpec::Empty)?;
            p.button(ButtonNode::local(c"build_button", Local::Estate(e.id), TipSpec::Empty).frame(1 + i32::from(h.estate.is_open(e.id))))?;
        } else if let Some((name, a, granted)) = actions.next() {
            p.text(c"unit_name", name.as_bytes())?;
            for label in [c"loyalty", c"influence", c"territory"] {
                p.text(label, [])?
            }

            p.icon(c"icon_type", None, TipSpec::Empty)?;
            let intent = Command::estate(p.actor(), a).map(|c| match &a.confirm {
                Some(prompt) => Intent::Prompt(p.actor(), c, Box::new(prompt.clone())),
                None => Intent::Order(p.actor(), c),
            });
            p.button(ButtonNode::new(c"build_button", click(intent), &a.tooltip).frame(1 + i32::from(granted)))?;
        }
        Ok(())
    })
}
pub(super) fn project(p: &mut Pass, h: &mut Host, data: Option<&Snapshot>) -> Result<bool> {
    let admin = h.query == Some(Query::Tab(Tab::States));
    let states = p.panel(b"states_tab_states", admin)?;
    let edicts = p.panel(b"states_tab_edicts", matches!(h.query, Some(Query::Edicts | Query::PickEdict(_))))?;
    tabs(p, h)?;
    if h.query == Some(Query::Estates) {
        estates(p, h, data)?;
        return Ok(true);
    }
    if matches!(h.query, Some(Query::Investments | Query::Invest(_))) {
        return Ok(false);
    }
    let Some(window) = (if admin { states } else { edicts }) else { return Ok(true) };
    let mut p = p.at_window(window);
    let list = b"listbox";
    let Some(Snapshot::Areas(rows)) = data else {
        p.clear_list(ListSpec::auto(list))?;
        return Ok(true);
    };
    if matches!(h.query, Some(Query::PickEdict(_))) {
        let choices = rows.first().map_or(&[][..], |r| &*r.choices);
        p.page_rows(list, h.query, b"states_tab_edicts_entry", 0..choices.len(), |p, i| {
            let c = &choices[i];
            p.text(c"state_name", c.label.as_bytes())?;
            choice(p, c"pick_edict", Some(c))
        })?;
        return Ok(true);
    }
    let can_localize = p.memory().base != 0 && p.memory().u8(p.memory().at(game_string::LOCALIZE_AT)).unwrap_or(0) != 0;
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
        let tip = if can_localize {
            let label = game_string::localized(p.memory(), what.as_ptr() as usize)?;
            GameText::from_vec(game_string::localized_with(p.memory(), c"SORT_BY".as_ptr() as usize, &[(c"WHAT", &label)])?).ok()
        } else {
            None
        };
        p.local(name, Local::Sort(col), tip.as_ref())?;
    }
    let rows = h.sort.sorted(rows, |col, a, b| col.map_or(std::cmp::Ordering::Equal, |i| compare(a, b, i)), |_, _| std::cmp::Ordering::Equal);
    let template: &[u8] = if admin { b"states_tab_administration_entry" } else { b"states_tab_edicts_entry" };

    p.page_rows(list, h.query, template, rows.iter().map(|r| r.province.get() as usize), |p, i| {
        let r = rows[i];
        p.text(c"state_name", r.name.as_bytes())?;
        if !admin {
            p.text(c"current_edict", r.edict.as_bytes())?;
            p.text(c"time", r.time.as_bytes())?;

            return p.local(c"pick_edict", Local::Select(Query::PickEdict(r.province.get())), TipSpec::Empty);
        }
        let state = r.prosperity.is_some();
        for (name, show) in [(c"is_state_status", state), (c"is_territory_status", !state && !r.company), (c"is_trade_company_status", r.company)] {
            p.image(IconNode::new(name, show.then_some(&r.status_tooltip)).show(Element(show)))?;
        }
        p.text(c"provinces", r.provinces_text.as_bytes())?;
        p.text(c"development", r.development_text.as_bytes())?;
        p.text(c"income", r.income_text.as_bytes())?;

        p.field(
            LabelNode::new(c"prosperity", r.prosperity_text.as_ref().map(GameText::as_bytes), TipSpec::Empty)
                .row()
                .show(RowScripted(r.prosperity_text.is_some())),
        )?;
        choice(p, c"make_state", r.choices.first().filter(|_| !state))?;
        choice(p, c"abandon_state", r.choices.first().filter(|_| state))?;
        choice(p, c"concentrate_development", r.choices.get(1).filter(|_| r.leviathan))?;
        choice(p, c"centralize_state", r.choices.get(2).filter(|_| r.leviathan))?;

        let intent = (!r.cores.is_empty()).then(|| match &r.core_all_confirm {
            Some(prompt) => Intent::PromptBatch(p.actor(), r.cores.clone(), Box::new(prompt.clone())),
            None => Intent::Batch(p.actor(), r.cores.clone()),
        });
        p.button(ButtonNode::new(c"core_all", click(intent), &r.core_all_tooltip))?;
        Ok(())
    })?;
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
