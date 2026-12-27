use super::*;
use eu4_harmony_core_native::objects::{gui::overlapping, GuiButton};
use panels::tooltips::TipSet;
use panels::widgets::FrameTarget;
const ACTION_CAPTION: usize = 0x290;
pub(super) fn caption(w: &WidgetPass, b: Button, bytes: &[u8]) -> Result<()> {
    game_string::with_string(w.m, bytes, |s| w.set(b.0, ACTION_CAPTION, &[b.0, s, 0]))
}
pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0xef3490, "48 8b 00 4c 8b b8 90 02 00 00", "Diplomatic action button text").uses(&[ACTION_CAPTION]),
        Point::keep(0x117877a, "b2 01 ff 90 70 01 00 00", "Report right clicks on assigned diplomats").uses(&[GuiButton::SET_RIGHT_CLICK]),
    ]
}

#[derive(PartialEq, Eq)]
enum Secondary {
    Release(Command),
    Center(panels::ProvinceId),
    Mapmode { slot: usize, tutorial: bool },
}
pub(in crate::drawing::panels) struct RightPress {
    stamp: panels::PressStamp,
    actor: Tag,
    action: Secondary,
}

pub(in crate::drawing::panels) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    if let Some((slot, tutorial)) = super::custom_mapmode_slot(button) {
        let stamp = panels::world_executor().capture_press(panels::actions::published(button)?.lifetime())?;
        return Some(RightPress { stamp, actor: Tag(0), action: Secondary::Mapmode { slot, tutorial } });
    }
    HOSTS.with_borrow(|hosts| {
        let host = hosts.get(&Kind::Builder)?;
        let (actor, action) = match host.bindings.intent(button)? {
            Intent::Diplomat(actor, orders) => (*actor, Secondary::Release(orders.first()?.clone())),
            Intent::Local(Local::Center(id)) => (Tag(0), Secondary::Center(*id)),
            Intent::Order(actor, _) if host.query.and_then(construction::tab) == Some(Tab::Buildings) => {
                let id = host.targets.iter().find_map(|(&id, &key)| (button == key).then_some(id))?;
                (*actor, Secondary::Center(panels::ProvinceId::new(id)?))
            }
            _ => return None,
        };
        let stamp = panels::world_executor().capture_press(panels::actions::published(button)?.lifetime())?;
        Some(RightPress { stamp, actor, action })
    })
}

impl RightPress {
    pub(in crate::drawing::panels) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = right_press(button, true) else { return Ok(()) };
        if current.stamp == self.stamp && current.actor == self.actor && current.action == self.action {
            match self.action {
                // 0x1178e90 only ends automation. Left click also recalls a diplomat.
                Secondary::Release(command) => {
                    submit_orders(button, self.actor, &[command])?;
                }
                Secondary::Center(id) if idler != 0 => crate::drawing::meshes::picking::center(m, idler, id)?,
                Secondary::Center(_) => {}
                Secondary::Mapmode { slot, tutorial } if idler != 0 => super::cycle_custom_mapmode(m, idler, slot, tutorial, true)?,
                Secondary::Mapmode { .. } => {}
            }
        }
        Ok(())
    }
}

pub(super) fn improve(p: &mut Pass, h: &mut Host, root: usize, data: Option<&Snapshot>) -> Result<()> {
    let w = p.w;
    let rules = match data {
        Some(Snapshot::Diplomacy(menu)) => menu.rules.as_ref(),
        _ => &[],
    };
    let list = w.listbox(root, b"rule_button_list")?;
    let rows = h.rows(w, list, b"improve_relation_button_entry", rules.iter().map(|r| r.index))?;
    h.diplomat_lists.retain(|row, _| rows.contains(row));
    for (row, rule) in rows.into_iter().zip(rules) {
        let choice = &rule.button;
        if let Some(label) = w.row_label(row, c"improve_rule_text")? {
            w.text(label, choice.label.as_bytes())?;
            p.tips.pair(label.0, &choice.tooltip, &choice.delayed);
        }
        if let Some(button) = w.button(row, c"improve_rule_button")? {
            w.enabled(button, choice.order.is_some())?;
            p.tips.pair(button.0, &choice.tooltip, &choice.delayed);
            if let Some(order) = &choice.order {
                p.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Order(p.actor, order.clone()));
            }
        }
        let at = w.overlapping_box(row, c"diplomat_icon_list")?;
        if at == 0 {
            continue;
        }
        let group = h.diplomat_lists.entry(row).or_default();
        let ids = rule.diplomats.iter().map(|d| d.id as u64).collect();
        let icons = group.update(w, at, b"improve_relation_button_diplomat_entry", ids)?;
        for (item, diplomat) in icons.into_iter().zip(&rule.diplomats) {
            if let Some(button) = w.button(item, c"diplomat_icon")? {
                w.set(button.0, GuiButton::SET_RIGHT_CLICK, &[button.0, 1])?;
                p.tips.pair(button.0, &diplomat.tooltip, &diplomat.delayed);
                p.wanted.insert(DisplayedObjectId::from_addr(button.0), Intent::Diplomat(p.actor, diplomat.orders.clone()));
            }
        }
        w.set(at, overlapping::FORMAT, &[at])?;
    }
    Ok(())
}
pub(super) fn open(m: &Memory, idler: usize, target: Tag) -> Result<()> {
    panels::open_country_page(m, idler, panels::CountryPageIndex::try_from_usize(4).unwrap())?;
    panels::foreign::select_diplomacy_target(m, idler, target)
}
pub(super) fn project(p: &mut Pass, idler: usize, h: &mut Host, improve: bool, menu: usize, targets: usize, data: Option<&Snapshot>) -> Result<()> {
    let w = p.w;
    let (can_papal, can_hre, can_great_power, header_tips, offers, candidates) = match data {
        Some(Snapshot::Diplomacy(data)) => {
            (data.can_papal, data.can_hre, data.can_great_power, Some(&data.header_tips), data.offers.as_ref(), data.candidates.as_ref())
        }
        _ => (true, true, true, None, [].as_slice(), [].as_slice()),
    };
    let active_group = if improve {
        b"".as_slice()
    } else if let Some(Query::Diplomacy(id)) = h.query {
        offers.iter().find(|o| o.id == id).map_or(h.group, |o| o.group.as_bytes())
    } else {
        h.group
    };
    let header = w.subwindow(h.root.addr(), b"diplomacy_header")?;
    if header != 0 {
        if let Some(b) = p.local(header, c"relations_button", Local::ImproveRelations)? {
            w.button_frame(b, 1 + i32::from(improve))?;
            if let Some(tips) = header_tips {
                p.tips.tip(b.0, &tips[0]);
            }
        }
        for (name, group, enabled, tip_index) in [
            (c"alliances_button", b"alliance".as_slice(), true, 1),
            (c"influence_button", b"influence", true, 2),
            (c"dynastic_button", b"dynasty", true, 3),
            (c"economic_button", b"economy", true, 4),
            (c"papal_button", b"papacy", can_papal, 5),
            (c"hre_button", b"emperor", can_hre, 6),
            (c"great_power_button", b"great_powers", can_great_power, 7),
        ] {
            if let Some(b) = w.button(header, name)? {
                w.enabled(b, enabled)?;
                w.button_frame(b, 1 + i32::from(!improve && active_group == group))?;
                if enabled {
                    p.wanted.insert(DisplayedObjectId::from_addr(b.0), Intent::Local(Local::HeaderGroup(group)));
                }
                if let Some(tips) = header_tips {
                    p.tips.tip(b.0, &tips[tip_index]);
                }
            }
        }
    }
    if menu == 0 {
        return Ok(());
    }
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
