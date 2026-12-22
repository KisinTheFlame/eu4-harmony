use super::*;
use panels::widgets::FrameTarget;
const ACTION_CAPTION: usize = 0x290;
pub(super) fn caption(w: &WidgetPass, b: Button, bytes: &[u8]) -> Result<()> {
    game_string::with_string(w.m, bytes, |s| w.set(b.0, ACTION_CAPTION, &[b.0, s, 0]))
}
pub(super) fn points() -> Vec<Point> {
    vec![Point::keep(0xef3490, "48 8b 00 4c 8b b8 90 02 00 00", "Diplomatic action button text").uses(&[ACTION_CAPTION])]
}
pub(super) fn open(m: &Memory, idler: usize, target: Tag) -> Result<()> {
    use eu4_harmony_core_native::objects::gui::diplomacy_page;
    let scene = panels::ACTIVE.with_borrow(|active| active.0.clone()).ok_or("missing country scene")?;
    let nav = &scene.navigation;
    let before = scene.scene.selection(nav.controls.selection());
    let owner = m.ptr(panels::pages(m, idler)? + 8 * 4)?;
    if !target.normal() || owner == 0 || !nav.ready[4] || nav.controls.roots.idler != idler || m.ptr(owner + panels::ROOT)? != nav.controls.roots.pages[4] {
        return Err("diplomacy page unavailable".into());
    }
    let navigate = |button| panels::resolve(idler, button).ok_or("country navigation unavailable")?.apply(m, idler, None);
    if !before.open {
        navigate(nav.controls.shield)?;
    }
    if before.last != 4 {
        navigate(nav.controls.roots.tabs[4])?;
    }
    m.write(owner + panels::scripted::DIPLOMACY_FROM_COUNTRY, &nav.player.0.to_ne_bytes())?;
    m.write(owner + diplomacy_page::TARGET, &target.0.to_ne_bytes())?;
    m.write(owner + diplomacy_page::TAB, &0i32.to_ne_bytes())?;
    Ok(())
}
pub(super) fn project(p: &mut Pass, idler: usize, h: &mut Host, menu: usize, targets: usize, data: Option<&Snapshot>) -> Result<()> {
    let w = p.w;
    let header = w.subwindow(h.root.addr(), b"diplomacy_header")?;
    for (button, group) in [
        (c"relations_button", b"relation".as_slice()),
        (c"alliances_button", b"alliance"),
        (c"influence_button", b"influence"),
        (c"dynastic_button", b"dynasty"),
        (c"economic_button", b"economy"),
        (c"papal_button", b"papacy"),
        (c"hre_button", b"emperor"),
        (c"great_power_button", b"great_powers"),
    ] {
        p.local(header, button, Local::Group(group))?;
    }
    if menu == 0 {
        return Ok(());
    }
    let (offers, candidates) = match data {
        Some(Snapshot::Diplomacy(data)) => (data.offers.as_ref(), data.candidates.as_ref()),
        _ => ([].as_slice(), [].as_slice()),
    };
    let groups =
        [b"relation".as_slice(), b"alliance", b"influence", b"dynasty", b"economy", b"papacy", b"emperor", b"great_powers", b"favors", b"covert", b"access"];
    let mut visible = Vec::new();
    for (i, group) in groups.into_iter().enumerate() {
        let Some(first) = offers.iter().find(|o| o.group.as_bytes() == group) else { continue };
        visible.push((offers.len() + i, Some(group), first));
        if group == h.group {
            visible.extend(offers.iter().enumerate().filter(|(_, o)| o.group.as_bytes() == group).map(|(i, o)| (i, None, o)));
        }
    }
    visible.extend(offers.iter().enumerate().filter(|(_, o)| !groups.contains(&o.group.as_bytes())).map(|(i, o)| (i, None, o)));
    let list = w.listbox(menu, b"action_type_list")?;
    let live = h.rows(w, list, b"macro_diplo_action_type_item", visible.iter().map(|(i, ..)| *i))?;
    for (at, (_, group, o)) in live.into_iter().zip(visible) {
        p.label(at, c"num_accepting_label", b"")?;
        if let Some(group) = group {
            if let Some(b) = p.local(at, c"button", Local::Group(group))? {
                caption(w, b, o.category.as_bytes())?;
            }
            continue;
        }
        if let Some(b) = p.local(at, c"button", Local::Select(Query::Diplomacy(o.id)))? {
            game_string::with_string(w.m, o.name.as_bytes(), |s| w.set(b.0, ACTION_CAPTION, &[b.0, s, 0]))?;
        }
        if h.query == Some(Query::Diplomacy(o.id)) {
            p.label(at, c"num_accepting_label", candidates.iter().filter(|c| c.score.is_some_and(|v| v > 0)).count().to_string())?;
        }
    }
    if targets == 0 {
        return Ok(());
    }
    let list = w.listbox(targets, b"action_list")?;
    let live = h.rows(w, list, b"macro_diplo_action_item", candidates.iter().map(|c| c.target.0 as usize))?;
    for (at, c) in live.into_iter().zip(candidates) {
        p.label(at, c"country", c.name.as_bytes())?;
        p.label(at, c"acceptance_label", b"")?;
        if let Some(b) = w.button(at, c"flag")? {
            w.country_shield(idler, b, c.target, true)?;
        }
        if let Some(icon) = w.icon(at, c"ai_accept")? {
            w.visible(icon.0, c.score.is_some())?;
            if let Some(score) = c.score {
                w.frame(FrameTarget::Icon(icon), if score > 0 { 1 } else { 2 })?;
                p.label(at, c"acceptance_label", format!("{score:+}"))?;
                p.tips.insert(DisplayedObjectId::from_addr(icon.0), HoverContent::new(c.help.clone(), GameText::empty()));
            }
        }
        if let Some(b) = w.button(at, c"button_diploaction")? {
            let key = DisplayedObjectId::from_addr(b.0);
            w.enabled(b, c.order.is_some() || c.open)?;
            if c.open {
                p.wanted.insert(key, Intent::Local(Local::Diplomacy(c.target)));
            }
            if let Some(cmd) = &c.order {
                p.wanted.insert(key, Intent::Order(p.actor, cmd.clone()));
            }
            if !c.help.is_empty() {
                p.tips.insert(key, HoverContent::new(c.help.clone(), GameText::empty()));
            }
        }
    }
    Ok(())
}
