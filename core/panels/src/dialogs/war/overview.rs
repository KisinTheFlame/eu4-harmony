use super::*;
use eu4_harmony_core_domain::Tip;
use std::ffi::CString;

type View<'a, 'm> = Scope<'a, 'm, Choice>;

fn hover<'a>(tips: &'a [(&CStr, Tip)], key: &CStr) -> Option<&'a Tip> {
    tips.iter().find(|(name, _)| *name == key).map(|(_, tip)| tip)
}

pub(super) fn draw(view: &mut View, owner: usize, overview: &Overview, sorts: [Sort; 3], actor: Option<Tag>) -> Result<()> {
    let leader = overview.them[0].tag;
    let battles = GuiWindow::from_addr(view.memory().ptr(owner + HISTORY_WINDOW)?);
    let losses = GuiWindow::from_addr(view.memory().ptr(owner + LOSSES)?);
    if let Some(window) = losses {
        view.widgets().window(window.addr(), overview.losses)?;
    }
    for (key, enabled, choice) in [
        (c"goto_peace_view", overview.can_offer, Choice::Peace(leader)),
        (c"goto_unconditional_surrender", overview.surrender, Choice::Surrender(actor.unwrap_or_default(), leader, overview.date)),
        (c"assume_leadership_button", overview.leadership, Choice::Lead(leader)),
    ] {
        let click = if enabled { Click::Action { enabled, intent: choice } } else { Click::Decorative { enabled } };
        view.button(ButtonNode::new(key, click, hover(&overview.tips, key)))?;
    }
    for (column, &key) in US.iter().enumerate() {
        for (table, name) in [(0, key), (1, THEM[column])] {
            view.button(ButtonNode::new(name, Click::Bound(Choice::Sort { table, column }), hover(&overview.tips, key)))?;
        }
    }
    summary(view, overview)?;
    counts(view, overview, false)?;
    if let Some(window) = losses {
        counts(&mut view.at_window(window), overview, true)?;
    }
    for (i, (name, side)) in [(b"us".as_slice(), &overview.us), (b"them".as_slice(), &overview.them)].into_iter().enumerate() {
        let mut ordered = side.iter().collect::<Vec<_>>();
        ordered.sort_by(|a, b| participant(sorts[i], a, b));
        view.list(name, b"waroverview_countryItem", ordered.iter().map(|p| p.tag.0 as usize), |row, index| {
            country(row, ordered[index], i == 1 && actor.is_some())
        })?;
    }
    if let Some(window) = battles {
        history(&mut view.at_window(window), overview, sorts[2])?;
    }
    Ok(())
}

fn summary(view: &mut View, overview: &Overview) -> Result<()> {
    let tip = |key: &CStr| hover(&overview.tips, key);
    for (key, text) in [(c"nameofwar", &overview.name), (c"war_goal", &overview.goal)] {
        view.field(LabelNode::new(key, Some(text.as_bytes()), tip(key)).row())?;
    }
    view.field(LabelNode::new(c"startofwar", Some(overview.started.as_bytes()), TipSpec::Empty).row())?;
    view.field(LabelNode::new(c"war_goal_title", None, tip(c"war_goal")).row())?;
    let cb = overview.cb.as_bytes();
    if cb.is_empty() {
        view.image(IconNode::new(c"war_cb_icon", tip(c"war_cb_icon")).show(Visibility::Scripted(false)))?;
    } else {
        view.image(IconNode::new(c"war_cb_icon", tip(c"war_cb_icon")).sprite(cb).show(Visibility::Scripted(true)))?;
    }
    view.image(IconNode::new(c"ticking_war_score", tip(c"ticking_war_score")).frame(Some(overview.tick_frame)))?;
    view.image(IconNode::new(c"ticking_war_score_icon", tip(c"ticking_war_score")))?;
    view.image(IconNode::new(c"war_goal_progress", tip(c"war_goal")).show(Visibility::Scripted(overview.progress.is_some())).frame(overview.progress))?;
    view.image(IconNode::new(c"war_goal_progress_frame", tip(c"war_goal")))?;

    let w = view.widgets();
    let db = GuiManager::current(w.m)?.ok_or("missing GUI manager")?.definitions_addr();
    let position = |key: &[u8], fallback: GuiPos| -> Result<GuiPos> {
        let at = game_string::with_string(w.m, key, |s| w.call(db, positions::FIND, &[db, s]))?;
        let anchor = if at == 0 {
            fallback
        } else {
            let n = w.m.u64(at + positions::VALUE)?;
            GuiPos::new(n as i32, (n >> 32) as i32)
        };
        Ok(score_place(anchor, overview.score, overview.max_score))
    };
    let score = format!("{}%", overview.score);
    view.field(LabelNode::new(c"waroverview_value", Some(score.as_bytes()), tip(c"waroverview_value")).row())?;
    let root = view.window().addr();
    if let Some(icon) = w.icon(root, c"waroverview_icon")? {
        let mut node = IconNode::new(c"waroverview_icon", tip(c"waroverview_value"));
        node.position = Some(position(b"waroverview_icon_offset", GuiPos::new(112, 49))?);
        view.image_at(icon, node, |_, _| Ok(()))?;
    }
    if let Some(label) = w.row_label(root, c"waroverview_value")? {
        let mut node = LabelNode::new(c"waroverview_value", None, TipSpec::Empty).row();
        node.position = Some(position(b"waroverview_value_offset", GuiPos::new(123, 54))?);
        view.field_at(label, node)?;
    }
    Ok(())
}

fn counts(view: &mut View, overview: &Overview, losses: bool) -> Result<()> {
    for (name, count, tip) in &overview.counts {
        if name.to_bytes().contains(&b'_') != losses {
            continue;
        }
        view.field(LabelNode::new(name, Some(count.as_bytes()), tip).row())?;
        let icon = CString::new([name.to_bytes(), b"_icon"].concat()).unwrap();
        view.image(IconNode::new(&icon, tip))?;
    }
    Ok(())
}

fn country(row: &mut View, p: &Participant, enemy: bool) -> Result<()> {
    let name = [b" ".as_slice(), p.name.as_bytes()].concat();
    for (key, value) in [
        (c"CountryName", name.as_slice()),
        (c"warCapacityValue", p.rating.as_bytes()),
        (c"warExhaustionValue", p.exhaustion_text.as_bytes()),
        (c"StabilityValue", p.stability_text.as_bytes()),
        (c"economyValue", p.balance_text.as_bytes()),
        (c"participationValue", p.participation_text.as_bytes()),
    ] {
        row.field(LabelNode::new(key, Some(value), hover(&p.tips, key)).row())?;
    }
    let choice = if enemy && !p.no_peace { Choice::Peace(p.tag) } else { Choice::Diplomacy(p.tag) };
    row.paint_button(ButtonNode::new(c"shield", Click::Bound(choice), hover(&p.tips, c"shield")).country_button(p.tag), |w, b| {
        w.set(b.0, eu4_harmony_core_native::objects::GuiElement::INDEX, &[b.0, p.tag.index() as i32 as usize])
    })?;
    for (key, show) in [(c"leader", p.leader), (c"no_demand", false), (c"no_full_ally", p.no_full_ally), (c"no_peace", p.no_peace)] {
        row.image(IconNode::new(key, hover(&p.tips, key)).show(Visibility::RowScripted(show)))?;
    }
    Ok(())
}

fn history(view: &mut View, overview: &Overview, sort: Sort) -> Result<()> {
    for (j, name) in HISTORY.iter().enumerate() {
        view.button(ButtonNode::new(name, Click::Bound(Choice::Sort { table: 2, column: j + 1 }), TipSpec::Empty))?;
    }
    view.button(ButtonNode::new(c"close", Click::Bound(Choice::Close), hover(&overview.tips, c"close")))?;
    view.field(LabelNode::new(c"BattlesHeader", None, hover(&overview.tips, c"BattlesHeader")).row())?;
    let mut ordered = overview.battles.iter().collect::<Vec<_>>();
    ordered.sort_by(|a, b| battle(sort, a, b));
    view.list(b"battles", b"waroverview_battleItem", ordered.iter().map(|b| b.index), |row, index| {
        let b = ordered[index];
        for (key, value) in [
            (c"BattleName", b.name.as_bytes()),
            (c"Numbers", b.numbers.as_bytes()),
            (c"battlescore", battle_score(b.score).as_bytes()),
            (c"WinOrLoose", b.outcome.as_bytes()),
        ] {
            row.field(LabelNode::new(key, Some(value), hover(&b.tips, key)).row())?;
        }
        for (key, show) in [(c"land_battle", b.land), (c"naval_battle", !b.land)] {
            row.image(IconNode::new(key, hover(&b.tips, key)).show(Visibility::RowScripted(show)))?;
        }
        Ok(())
    })
}
