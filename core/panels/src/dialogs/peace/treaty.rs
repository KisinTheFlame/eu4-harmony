use super::*;
use eu4_harmony_core_domain::{dialogs::peace::Affected, Tip};
use eu4_harmony_core_native::{game_string, objects::GuiElement};

type View<'a, 'm> = Scope<'a, 'm, Edit>;

const ICONS: [&CStr; 7] = [
    c"peace_icon_cede",
    c"peace_icon_revokecores",
    c"peace_icon_returncores",
    c"peace_icon_cancelvassal",
    c"peace_icon_annultreaty",
    c"peace_icon_releasenation",
    c"peace_icon_treaties",
];
const GLOW: [&CStr; 7] = [
    c"peace_icon_cede_glow",
    c"peace_icon_revokecores_glow",
    c"peace_icon_returncores_glow",
    c"peace_icon_cancelvassal_glow",
    c"peace_icon_annultreaty_glow",
    c"peace_icon_releasenation_glow",
    c"peace_icon_treaties_glow",
];
const SORTS: [&CStr; 7] = [c"sort_receiver", c"sort_text", c"sort_cost", c"sort_prestige", c"sort_overex", c"sort_dip_cost", c"sort_giver"];

fn hover<'a>(r: &'a Evaluation, key: &CStr) -> Option<&'a Tip> {
    r.tips.iter().find(|(name, _)| *name == key).map(|(_, tip)| tip)
}

fn click(intent: Edit, enabled: bool) -> Click<Edit> {
    if enabled {
        Click::Action { enabled, intent }
    } else {
        Click::Decorative { enabled }
    }
}

// The native model is binary. Each tab and treaty direction has its own sprite frames.
fn check(view: &mut View, mut node: ButtonNode<Edit>, selected: bool, frame: i32) -> Result<()> {
    node.lookup = Lookup::Checkbox(selected);
    view.checkbox(CheckboxNode(node.frame(frame)))?;
    Ok(())
}

fn diplomacy<'a>(key: &'a CStr, tag: Option<Tag>, tip: impl Into<TipSpec<'a>>) -> ButtonNode<'a, Edit> {
    let action = match tag {
        Some(t) if t.normal() => Click::Bound(Edit::Diplomacy(t)),
        _ => Click::Inactive,
    };
    let node = ButtonNode::new(key, action, tip);
    if let Some(tag) = tag {
        node.country_button(tag)
    } else {
        node
    }
}

pub(super) fn draw(view: &mut View, selection: &Selection, result: Option<&Evaluation>, actor: Option<Tag>) -> Result<()> {
    let draft = selection.current();
    let empty = Evaluation::default();
    let ready = result.is_some();
    let r = result.unwrap_or(&empty);
    for (key, demand) in [(c"demand_tab", true), (c"offer_tab", false)] {
        let selected = demand == draft.demand;
        check(view, ButtonNode::local(key, Edit::Tab(demand), TipSpec::Empty), selected, if selected { 1 } else { 2 })?;
    }
    for (key, tag) in [(c"player_shield", actor), (c"opponent_shield", Some(draft.target()))] {
        if let Some(tag) = tag {
            view.paint_button(diplomacy(key, Some(tag), hover(r, key)), |w, b| w.set(b.0, GuiElement::INDEX, &[b.0, tag.index() as i32 as usize]))?;
        }
    }
    for (i, &key) in CATEGORIES.iter().enumerate() {
        let state = category(i as i32, selection.category, draft, &r.terms);
        for (name, frame) in [(key, state.frame), (ICONS[i], state.icon)] {
            view.button(ButtonNode::new(name, click(Edit::Category(i as i32), state.enabled), hover(r, key)).frame(frame))?;
        }
        view.image(IconNode::new(GLOW[i], TipSpec::Empty).show(Visibility::Scripted(state.glow)))?;
    }
    actions(view, draft, r, ready)?;
    summary(view, draft, r, ready)?;
    affected(view, r)?;
    let mut keys = r.terms.iter().enumerate().filter_map(|(i, row)| (row.category == selection.category).then_some(i)).collect::<Vec<_>>();
    keys.sort_by(|&a, &b| compare(selection.sort, &r.terms[a], &r.terms[b]));
    view.list(b"peace_list", b"peace_entry", keys.iter().copied(), |row, i| term(row, draft, &r.terms[keys[i]], actor))
}

fn actions(view: &mut View, draft: &Draft, r: &Evaluation, ready: bool) -> Result<()> {
    for (key, command, enabled) in [
        (c"reset_button", Edit::Clear, true),
        (c"cancel", Edit::Cancel, true),
        (c"inccash", Edit::Gold { increase: true, amounts: r.gold }, r.gold.can_add),
        (c"deccash", Edit::Gold { increase: false, amounts: r.gold }, ready && draft.cash > 0),
    ]
    .into_iter()
    .chain(SORTS.into_iter().enumerate().map(|(i, key)| (key, Edit::Sort(i), true)))
    {
        view.button(ButtonNode::new(key, click(command, enabled), hover(r, key)))?;
    }
    for (key, visible) in [(c"suggest_peace_button", draft.demand), (c"surrender_button", !draft.demand)] {
        let enabled = ready && (!visible || r.suggest);
        let button = ButtonNode::new(key, click(Edit::Suggest, enabled), hover(r, key));
        view.button(button.show(Visibility::Scripted(visible)).hidden(HiddenEnablement::Sync(enabled)))?;
    }
    let tip = if r.refusal.as_bytes().is_empty() { TipSpec::from(hover(r, c"send")) } else { TipSpec::Text(&r.refusal) };
    let send = ButtonNode::new(c"send", click(Edit::Send(draft.clone()), r.send), tip);
    view.paint_button(send, |w, b| {
        // The peace view lets the game select the font for each new caption.
        if ready {
            game_string::with_string(w.m, r.send_label.as_bytes(), |s| w.set(b.0, 0x290, &[b.0, s, 0]))?;
        }
        Ok(())
    })?;
    Ok(())
}

fn summary(view: &mut View, draft: &Draft, r: &Evaluation, ready: bool) -> Result<()> {
    for (name, show) in [
        (c"peace_view_demand_bg", draft.demand),
        (c"peace_view_offer_bg", !draft.demand),
        (c"player_shield_AL", r.actor_leader),
        (c"opponent_shield_AL", r.target_leader),
        (c"coalition_icon", r.coalition),
    ] {
        view.image(IconNode::new(name, hover(r, name)).show(Visibility::Scripted(show)))?;
    }
    view.image(IconNode::new(c"war_wargoal_icon", hover(r, c"war_wargoal_icon")))?;
    for (key, show) in [(c"terms_accepted", r.accepts() && !r.better), (c"terms_declined", ready && !r.accepts()), (c"better_offer_icon", r.better)] {
        let tip = if show { TipSpec::Text(&r.reasons) } else { TipSpec::from(hover(r, key)) };
        view.image(IconNode::new(key, tip).show(Visibility::Scripted(show)))?;
    }
    let cb = r.cb.as_bytes();
    if cb.is_empty() {
        view.image(IconNode::new(c"war_cb_icon", hover(r, c"war_cb_icon")))?;
    } else {
        view.image(IconNode::new(c"war_cb_icon", hover(r, c"war_cb_icon")).sprite(cb).show(Visibility::Scripted(true)))?;
    }
    for (name, key) in [
        (c"prestige_icon", c"prestige_value"),
        (c"dip_icon", c"dip_value"),
        (c"overex_icon", c"overex_value"),
        (c"adm_icon", c"adm_value"),
        (c"aggressiveexp_icon", c"aggressiveexp_value"),
        (c"icon_gold", c"cash"),
    ] {
        view.image(IconNode::new(name, hover(r, key)))?;
    }
    for (key, value) in &r.labels {
        view.field(LabelNode::new(key, Some(value.as_bytes()), hover(r, key)).row())?;
    }
    for (key, value) in [
        (c"war_name", r.war_name.as_bytes()),
        (c"cash", cash(draft.cash).as_bytes()),
        (c"warscore", format!("{}%", r.war_score).as_bytes()),
        (c"offer_score", r.cost.to_string().as_bytes()),
    ] {
        view.field(LabelNode::new(key, Some(value), hover(r, key)).row())?;
    }
    view.field(LabelNode::new(c"warscore_label", None, hover(r, c"warscore")).row())?;
    Ok(())
}

fn affected(view: &mut View, r: &Evaluation) -> Result<()> {
    for (name, template, enemy) in
        [(b"affected_allies".as_slice(), b"affected_allies_shield_item".as_slice(), false), (b"affected_enemies", b"affected_enemies_shield_item", true)]
    {
        let keys = r.affected.iter().enumerate().filter_map(|(i, a)| (a.enemy == enemy).then_some(i)).collect::<Vec<_>>();
        view.list(name, template, keys.iter().copied(), |row, i| affected_shield(row, &r.affected[keys[i]]))?;
    }
    // The evaluation publishes affected allies and enemies only. Clear
    // any belligerent entries left by the native view.
    view.list(b"belligerents_box", b"BelligerentShieldItem", [], |_, _| Ok(()))
}

fn affected_shield(row: &mut View, a: &Affected) -> Result<()> {
    let action = if a.separate { Click::Action { intent: Edit::Target(a.tag), enabled: a.enabled } } else { Click::Decorative { enabled: a.enabled } };
    let button = ButtonNode::new(c"ShieldButton", action, &a.shield).country_button(a.tag);
    row.paint_button(button, |w, b| w.set(b.0, GuiElement::INDEX, &[b.0, 0]))?;
    if a.enemy {
        row.image(IconNode::new(c"no_peace", &a.icon).show(Visibility::RowScripted(!a.separate)))?;
    } else {
        row.image(IconNode::new(c"Opinion_icon", &a.icon).frame(Some(a.opinion.unwrap_or(2))).show(Visibility::RowScripted(a.opinion.is_some())))?;
    }
    Ok(())
}

fn term(row: &mut View, draft: &Draft, entry: &OptionRow, actor: Option<Tag>) -> Result<()> {
    let selected = draft.selected(&entry.term);
    let frame = if !selected {
        1
    } else if draft.demand {
        2
    } else {
        5
    };
    let select = ButtonNode::new(c"select", click(Edit::Toggle(entry.term.clone(), entry.focus_province), entry.enabled || selected), &entry.tip);
    check(row, select, selected, frame)?;

    let w = row.widgets();
    if let Some(label) = w.row_label(row.window().addr(), c"text")? {
        row.field_at(label, LabelNode::new(c"text", Some(entry.name.as_bytes()), &entry.tip).row())?;
        if entry.first.is_some() || entry.second.is_some() {
            WIDTH.call(w.m, [label.0, 0x7a])?;
            w.check()?;
        }
    }
    let overex = format!("{}{}.{}%", if entry.overex < 0 { "-" } else { "" }, entry.overex.unsigned_abs() / 1000, entry.overex.unsigned_abs() / 100 % 10);
    for (key, value) in [
        (c"score", format!("{}%", entry.score).as_bytes()),
        (c"dip_cost", entry.dip.to_string().as_bytes()),
        (c"overex", overex.as_bytes()),
        (c"prestige", (entry.prestige / 1000).to_string().as_bytes()),
    ] {
        row.field(LabelNode::new(key, Some(value), &entry.tip).row())?;
    }
    for (key, tag, tooltip) in [(c"country_flag", entry.first, &entry.tip), (c"country_flag_2", entry.second, &entry.second_tip)] {
        let window = row.window().addr();
        row.paint_button(diplomacy(key, tag, tag.map(|_| tooltip)), |w, b| {
            if let Some(tag) = tag {
                w.set(b.0, GuiElement::INDEX, &[b.0, tag.index() as i32 as usize])?;
            }
            w.row_scripted(window, b.0, tag.is_some())
        })?;
    }
    for key in [c"core_button", c"perma_claim_button", c"claim_button"] {
        let show = entry.mark == Some(key);
        let mark = ButtonNode::new(key, Click::Inactive, actor.filter(|_| show).map(|_| &entry.mark_tip));
        let mark = if let Some(tag) = actor.filter(|_| show) { mark.country_button(tag) } else { mark };
        let window = row.window().addr();
        row.paint_button(mark, |w, b| w.row_scripted(window, b.0, show))?;
    }
    for (key, show, tooltip) in [
        (c"desire_icon", true, &entry.tip),
        (c"wargoal_icon", entry.mark == Some(c"wargoal_icon"), &entry.mark_tip),
        (c"unlawful_territory", entry.unlawful, &entry.unlawful_tip),
    ] {
        let frame = (key == c"desire_icon").then_some(entry.desire);
        row.image(IconNode::new(key, show.then_some(tooltip)).frame(frame).show(Visibility::RowScripted(show)))?;
    }
    Ok(())
}
