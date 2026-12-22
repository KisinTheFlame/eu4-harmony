use super::*;
use crate::drawing::publication::{InputPayload, OrderedCommand, OrderedInput};
use eu4_harmony_core_native::{containers, game_heap, objects::gui::grid};
use eu4_harmony_core_world::domain::{
    builders::{Area, Choice},
    governance,
};
use panels::widgets::FrameTarget;

pub(super) fn core_all(button: DisplayedObjectId, actor: Tag, orders: &[Command]) -> Result<ApplyOutcome> {
    let Some(root) = panels::ordered_root().filter(|r| r.viewer.acting_country() == Some(actor)) else { return Ok(ApplyOutcome::Handled) };
    let Some(binding) = panels::actions::published(button).map(|b| b.lifetime()) else { return Ok(ApplyOutcome::Handled) };
    let Some(stamp) = panels::world_executor().capture_press(binding) else { return Ok(ApplyOutcome::Handled) };
    let inputs = orders
        .iter()
        .map(|cmd| {
            let command = OrderedCommand::Domain { actor: Some(actor), command: DomainCommand::Builders(cmd.clone()) };
            OrderedInput::new(panels::next_input_serial(), stamp.session, stamp.incarnation, stamp.viewer_serial, InputPayload::Command { binding, command })
                .with_press(stamp)
        })
        .collect();
    panels::GuiInputs::batch(root, inputs).map_err(|e| format!("area cores {e:?}"))?;
    Ok(ApplyOutcome::Rebuild)
}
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
    let mut entries = containers::pointers(w.m, at + grid::ENTRIES, 16)?;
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
    let tabs =
        [(w.m.ptr(states + ADMIN)?, Query::Tab(Tab::States)), (w.m.ptr(states + EDICTS)?, Query::Edicts), (w.m.ptr(states + INVESTMENTS)?, Query::Investments)];
    let count = tabs.iter().filter(|(at, _)| *at != 0).count();
    if entries.len() == count {
        let Some(manager) = GuiManager::current(w.m)? else { return Ok(()) };
        game_string::with_string(w.m, b"tab_entry", |name| {
            w.check()?;
            let entry = game_heap::new(w.m, grid::SIZE)?;
            if entry == 0 {
                return Err("cannot allocate estates tab".into());
            }
            if let Err(e) = grid::CREATE.call(w.m, [entry, manager.addr(), name]) {
                game_heap::delete(w.m, entry, grid::SIZE)?;
                return Err(e);
            }
            let result = w.check().and_then(|()| grid::ADD.call(w.m, [at, entry, 1]));
            if !matches!(result,Ok(n) if n as u8!=0) {
                grid::DELETE.call(w.m, [entry, 1])?;
                result?;
            } else {
                entries.push(entry);
            }
            Ok(())
        })?;
    }
    for entry in entries {
        let root = w.m.ptr(entry + grid::ROOT)?;
        let Some(button) = w.button(root, c"button")? else { continue };
        let q = tabs.iter().find(|(at, _)| *at == button.0).map_or(Query::Estates, |(_, q)| *q);
        if let Some(b) = p.local(root, c"button", Local::Select(q))? {
            if q == Query::Estates {
                let title = game_string::localized(w.m, c"ESTATES".as_ptr() as usize)?;
                diplomacy::caption(w, b, &title)?;
                if let Ok(title) = GameText::from_bytes(&title) {
                    p.tips.insert(DisplayedObjectId::from_addr(b.0), HoverContent::new(title, GameText::empty()));
                }
            }
        }
    }
    Ok(())
}
fn bind(p: &mut Pass, b: Button, cmd: Option<Command>, tip: GameText) -> Result<()> {
    let key = DisplayedObjectId::from_addr(b.0);
    p.w.enabled(b, cmd.is_some())?;
    if !tip.is_empty() {
        p.tips.insert(key, HoverContent::new(tip, GameText::empty()));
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
            bind(p, b, c.order.clone(), c.tooltip.clone())?;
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
            bind(p, b, Command::estate(p.actor, a), a.tooltip.clone())?;
        }
    }
    Ok(())
}
fn clear(p: &Pass, h: &mut Host, list: usize) -> Result<()> {
    if let Some(rows) = h.lists.get_mut(&list) {
        rows.retire(p.w.m)?
    }
    Ok(())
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
        p.w.visible(list + GuiListBox::ELEMENT, true)?;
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
    let list = p.w.listbox(window, b"listbox")?;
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
    for (name, col) in [
        (c"name_button", 0),
        (c"status_button", 1),
        (c"provinces_button", 2),
        (c"development_button_top", 3),
        (c"income_button", 4),
        (c"prosperity_button", 5),
        (c"edict_button", 6),
        (c"time_button", 7),
    ] {
        p.local(window, name, Local::Sort(col))?;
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
            }
        }
        p.label(root, c"provinces", r.count.to_string())?;
        p.label(root, c"development", (r.development / 1000).to_string())?;
        p.label(root, c"income", construction::amount(r.income))?;
        p.label(root, c"prosperity", r.prosperity.map(|n| format!("{}%", construction::amount(n))).unwrap_or_default())?;
        choice(p, root, c"make_state", r.choices.first().filter(|_| !state))?;
        choice(p, root, c"abandon_state", r.choices.first().filter(|_| state))?;
        choice(p, root, c"concentrate_development", r.choices.get(1))?;
        choice(p, root, c"centralize_state", r.choices.get(2))?;
        if let Some(b) = p.w.button(root, c"core_all")? {
            p.w.enabled(b, !r.cores.is_empty())?;
            if !r.cores.is_empty() {
                p.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Cores(p.actor, r.cores.clone()));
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
