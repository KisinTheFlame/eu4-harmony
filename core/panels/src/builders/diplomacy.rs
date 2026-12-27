use super::*;
#[cfg(test)]
use crate::host::PanelBus as _;

use eu4_harmony_core_native::objects::GuiButton;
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
pub(crate) struct RightPress {
    stamp: panels::PressStamp,
    actor: Tag,
    action: Secondary,
}

pub(crate) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    if let Some((slot, tutorial)) = super::custom_mapmode_slot(button) {
        let stamp = panels::panel_bus().capture_press(panels::actions::published(button)?.lifetime())?;
        return Some(RightPress { stamp, actor: Tag(0), action: Secondary::Mapmode { slot, tutorial } });
    }
    HOSTS.with_borrow(|hosts| {
        let display = hosts.get(&Kind::Builder)?;

        let host = &display.host;
        let (actor, action) = match display.canvas.intent(button)? {
            Intent::Diplomat(actor, orders) => (*actor, Secondary::Release(orders.first()?.clone())),
            Intent::Local(Local::Center(id)) => (Tag(0), Secondary::Center(*id)),
            Intent::Order(actor, _) if host.query.and_then(construction::tab) == Some(Tab::Buildings) => {
                let id = host.targets.iter().find_map(|(&id, &key)| (button == key).then_some(id))?;
                (*actor, Secondary::Center(panels::ProvinceId::new(id)?))
            }
            _ => return None,
        };
        let stamp = panels::panel_bus().capture_press(panels::actions::published(button)?.lifetime())?;
        Some(RightPress { stamp, actor, action })
    })
}

impl RightPress {
    pub(crate) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = right_press(button, true) else { return Ok(()) };
        if current.stamp == self.stamp && current.actor == self.actor && current.action == self.action {
            match self.action {
                // 0x1178e90 only ends automation. Left click also recalls a diplomat.
                Secondary::Release(command) => {
                    submit_orders(button, self.actor, &[command])?;
                }
                Secondary::Center(id) if idler != 0 => crate::host().center(m, idler, id)?,
                Secondary::Center(_) => {}
                Secondary::Mapmode { slot, tutorial } if idler != 0 => super::cycle_custom_mapmode(m, idler, slot, tutorial, true)?,
                Secondary::Mapmode { .. } => {}
            }
        }
        Ok(())
    }
}

pub(super) fn improve(p: &mut Pass, h: &Host, data: Option<&Snapshot>) -> Result<()> {
    let rules = match data {
        Some(Snapshot::Diplomacy(menu)) => menu.rules.as_ref(),
        _ => &[],
    };

    p.page_rows(b"rule_button_list", h.query, b"improve_relation_button_entry", rules.iter().map(|r| r.index), |p, i| {
        let rule = &rules[i];
        let choice = &rule.button;
        let tip = (&choice.tooltip, &choice.delayed);
        p.field(LabelNode::new(c"improve_rule_text", Some(choice.label.as_bytes()), tip).row())?;
        p.button(ButtonNode::new(c"improve_rule_button", click(choice.order.clone().map(|c| Intent::Order(p.actor(), c))), tip))?;
        let at = p.widgets().overlapping_box(p.window().addr(), c"diplomat_icon_list")?;
        p.group_at(at, rule.diplomats.iter().map(|d| RowSpec::new(d.id as usize, b"improve_relation_button_diplomat_entry")), |p, i| {
            let d = &rule.diplomats[i];
            let node = ButtonNode::new(c"diplomat_icon", Click::Bound(Intent::Diplomat(p.actor(), d.orders.clone())), (&d.tooltip, &d.delayed));
            p.paint_button(node, |w, b| w.set(b.0, GuiButton::SET_RIGHT_CLICK, &[b.0, 1])).map(drop)
        })
    })
}
pub(super) fn open(m: &Memory, idler: usize, target: Tag) -> Result<()> {
    panels::open_country_page(m, idler, panels::CountryPageIndex::try_from_usize(4).unwrap())?;
    panels::foreign::select_diplomacy_target(m, idler, target)
}

pub(super) fn project(p: &mut Pass, h: &Host, improve: bool, menu: Option<GuiWindow>, targets: Option<GuiWindow>, data: Option<&Snapshot>) -> Result<()> {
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

    if let Some(mut header) = p.subwindow(b"diplomacy_header", None)? {
        header.button(ButtonNode::local(c"relations_button", Local::ImproveRelations, header_tips.map(|t| &t[0])).frame(1 + i32::from(improve)))?;
        for (name, group, enabled, tip_index) in [
            (c"alliances_button", b"alliance".as_slice(), true, 1),
            (c"influence_button", b"influence", true, 2),
            (c"dynastic_button", b"dynasty", true, 3),
            (c"economic_button", b"economy", true, 4),
            (c"papal_button", b"papacy", can_papal, 5),
            (c"hre_button", b"emperor", can_hre, 6),
            (c"great_power_button", b"great_powers", can_great_power, 7),
        ] {
            let intent = enabled.then_some(Intent::Local(Local::HeaderGroup(group)));
            header.button(ButtonNode::new(name, click(intent), header_tips.map(|t| &t[tip_index])).frame(1 + i32::from(!improve && active_group == group)))?;
        }
    }
    let Some(menu) = menu else { return Ok(()) };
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

    p.at_window(menu).page_rows(b"action_type_list", h.query, b"macro_diplo_action_type_item", visible.iter().map(|v| v.0), |p, i| {
        let (_, group, o) = visible[i];
        p.text(c"num_accepting_label", b"")?;
        let (action, label) = if let Some(group) = group { (Local::Group(group), &o.category) } else { (Local::Select(Query::Diplomacy(o.id)), &o.name) };
        p.paint_button(ButtonNode::local(c"button", action, TipSpec::Empty), |w, b| caption(w, b, label.as_bytes()))?;
        if group.is_none() && h.query == Some(Query::Diplomacy(o.id)) {
            p.text(c"num_accepting_label", candidates.iter().filter(|c| c.score.is_some_and(|v| v > 0)).count().to_string())?;
        }
        Ok(())
    })?;
    let Some(targets) = targets else { return Ok(()) };
    p.at_window(targets).page_rows(b"action_list", h.query, b"macro_diplo_action_item", candidates.iter().map(|c| c.target.0 as usize), |p, i| {
        let c = &candidates[i];
        p.text(c"country", c.name.as_bytes())?;
        p.text(c"acceptance_label", b"")?;
        let mut flag = ButtonNode::new(c"flag", Click::Inactive, TipSpec::Empty);
        flag.shield = Some((c.target, true));
        flag.keep_receiver = true;
        p.button(flag)?;
        if p.image(IconNode::new(c"ai_accept", c.score.map(|_| &c.help)).show(Element(c.score.is_some())).frame(c.score.map(|n| if n > 0 { 1 } else { 2 })))? {
            if let Some(score) = c.score {
                p.text(c"acceptance_label", format!("{score:+}"))?;
            }
        }
        let intent = c.order.clone().map(|cmd| Intent::Order(p.actor(), cmd)).or_else(|| c.open.then_some(Intent::Local(Local::Diplomacy(c.target))));
        p.button(ButtonNode::new(c"button_diploaction", click(intent), &c.help))?;
        Ok(())
    })
}
