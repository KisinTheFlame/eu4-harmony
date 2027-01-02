use super::*;
#[cfg(test)]
use crate::host::PanelBus as _;
use eu4_harmony_core_domain::{builders::DiplomacyGroup, foreign::Outgoing, input::GuiPos};
use eu4_harmony_core_native::objects::{gui::positions, GuiButton, GuiManager};

const ACTION_CAPTION: usize = 0x290;
const BUTTON_WITH_ANSWER: &[u8] = b"GFX_macro_diplomacy_country_button";
const BUTTON_NO_ANSWER: &[u8] = b"GFX_macro_diplomacy_country_button_2";
const DEFAULT_COUNTRY_POS: GuiPos = GuiPos::new(32, 6);
const ALT_COUNTRY_POS: GuiPos = GuiPos::new(73, 6);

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
    Diplomacy(Tag),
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
            Intent::Local(Local::Flag { target, .. }) => (Tag(0), Secondary::Diplomacy(*target)),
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
                Secondary::Diplomacy(target) if idler != 0 => {
                    HOSTS.with_borrow_mut(|hosts| {
                        if let Some(d) = hosts.get_mut(&Kind::Builder) {
                            d.hide(Kind::Builder);
                        }
                    });
                    close_builder_on_gui(m, idler, false)?;
                    open(m, idler, target)?;
                    invalidate();
                }
                Secondary::Diplomacy(_) => {}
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

pub(super) fn open_outgoing(m: &Memory, idler: IdlerId, context: PublicationRoot, target: Tag, outgoing: &Outgoing) -> Result<ApplyOutcome> {
    if idler.addr() == 0 {
        return Ok(ApplyOutcome::Handled);
    }
    HOSTS.with_borrow_mut(|hosts| {
        if let Some(d) = hosts.get_mut(&Kind::Builder) {
            d.hide(Kind::Builder);
        }
    });
    close_builder_on_gui(m, idler.addr(), false)?;
    open(m, idler.addr(), target)?;
    panels::dialogs::outgoing::open(m, idler, context, outgoing)
}

fn resolve_alt_country_pos(w: &WidgetPass) -> Result<GuiPos> {
    let Some(manager) = GuiManager::current(w.m)? else { return Ok(ALT_COUNTRY_POS) };
    let db = manager.definitions_addr();
    let def = game_string::with_string(w.m, b"diploaction_country_alt_pos", |s| w.call(db, positions::FIND, &[db, s]))?;
    if def == 0 {
        return Ok(ALT_COUNTRY_POS);
    }
    let val = w.m.u64(def + positions::VALUE)?;
    Ok(GuiPos::new(val as i32, (val >> 32) as i32))
}

fn target_row_visuals(needs_answer: bool, accepts: Option<bool>, orig_pos: GuiPos, alt_pos: GuiPos) -> (&'static [u8], GuiPos, Option<i32>) {
    if needs_answer {
        (BUTTON_WITH_ANSWER, orig_pos, accepts.map(|ok| 1 + i32::from(ok)))
    } else {
        (BUTTON_NO_ANSWER, alt_pos, None)
    }
}

pub(super) fn project(p: &mut Pass, h: &Host, improve: bool, menu: Option<GuiWindow>, targets: Option<GuiWindow>, data: Option<&Snapshot>) -> Result<()> {
    let (can_papal, can_hre, can_great_power, header_tips, action_type_label, target_list_label, offers, candidates) = match data {
        Some(Snapshot::Diplomacy(data)) => (
            data.can_papal,
            data.can_hre,
            data.can_great_power,
            Some(&data.header_tips),
            data.action_type_label.as_bytes(),
            data.target_list_label.as_bytes(),
            data.offers.as_ref(),
            data.candidates.as_ref(),
        ),
        _ => (true, true, true, None, b"".as_slice(), b"".as_slice(), [].as_slice(), [].as_slice()),
    };
    let active_group = match h.query {
        Some(Query::DiplomacyGroup(g) | Query::Diplomacy(g, _)) if !improve => Some(g),
        _ => None,
    };

    if let Some(mut header) = p.subwindow(b"diplomacy_header", None)? {
        header.button(ButtonNode::local(c"relations_button", Local::ImproveRelations, header_tips.map(|t| &t[0])).frame(1 + i32::from(improve)))?;
        for (name, group, enabled, tip_index) in [
            (c"alliances_button", DiplomacyGroup::Alliance, true, 1),
            (c"influence_button", DiplomacyGroup::Influence, true, 2),
            (c"dynastic_button", DiplomacyGroup::Dynasty, true, 3),
            (c"economic_button", DiplomacyGroup::Economy, true, 4),
            (c"papal_button", DiplomacyGroup::Papacy, can_papal, 5),
            (c"hre_button", DiplomacyGroup::Emperor, can_hre, 6),
            (c"great_power_button", DiplomacyGroup::GreatPowers, can_great_power, 7),
        ] {
            let intent = enabled.then_some(Intent::Local(Local::HeaderGroup(group)));
            header.button(ButtonNode::new(name, click(intent), header_tips.map(|t| &t[tip_index])).frame(1 + i32::from(active_group == Some(group))))?;
        }
    }
    let (Some(menu), Some(group)) = (menu, active_group) else { return Ok(()) };
    {
        let mut menu_pass = p.at_window(menu);
        menu_pass.text(c"action_type_label", action_type_label)?;
        menu_pass.page_rows(b"action_type_list", h.query, b"macro_diplo_action_type_item", 0..offers.len(), |p, i| {
            let o = &offers[i];
            p.field(LabelNode::new(c"num_accepting_label", Some(o.accepting_label.as_bytes()), &o.tooltip).row())?;
            p.paint_button(ButtonNode::local(c"button", Local::Select(Query::Diplomacy(group, o.id)), &o.tooltip), |w, b| caption(w, b, o.name.as_bytes()))?;
            Ok(())
        })?;
    }
    let Some(targets) = targets else { return Ok(()) };
    let alt_pos = resolve_alt_country_pos(p.widgets())?;
    let mut targets_pass = p.at_window(targets);
    targets_pass.text(c"label", target_list_label)?;
    targets_pass.page_rows(b"action_list", h.query, b"macro_diplo_action_item", candidates.iter().map(|c| c.target.0 as usize), |p, i| {
        let c = &candidates[i];
        let needs_answer = c.acceptance.is_some();
        let orig_pos = p
            .widgets()
            .row_label(p.window().addr(), c"country")?
            .and_then(|label| p.widgets().original_position(label).ok().flatten())
            .unwrap_or(DEFAULT_COUNTRY_POS);
        let (btn_sprite, country_pos, accept_frame) = target_row_visuals(needs_answer, c.acceptance.as_ref().map(|(ok, _)| *ok), orig_pos, alt_pos);
        let mut country_node = LabelNode::new(c"country", Some(c.name.as_bytes()), &c.help).row();
        country_node.position = Some(country_pos);
        p.field(country_node)?;

        let score_bytes = c.acceptance.as_ref().map_or(b"".as_slice(), |(_, label)| label.as_bytes());
        p.field(LabelNode::new(c"acceptance_label", Some(score_bytes), needs_answer.then_some(&c.help)).row().show(RowScripted(needs_answer)))?;
        p.image(IconNode::new(c"ai_accept", needs_answer.then_some(&c.help)).show(RowScripted(needs_answer)).frame(accept_frame))?;

        let mut flag = ButtonNode::local(c"flag", Local::Flag { target: c.target, capital: c.capital }, TipSpec::Empty);
        flag.shield = Some((c.target, true));
        flag.keep_receiver = true;
        p.paint_button(flag, |w, b| w.set(b.0, GuiButton::SET_RIGHT_CLICK, &[b.0, 1]))?;

        let intent = c.enabled.then(|| c.outgoing.as_ref().map(|out| Intent::Outgoing(c.target, Box::new(out.clone())))).flatten();
        p.button(ButtonNode::new(c"button_diploaction", click(intent), &c.help).sprite(btn_sprite))?;
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_rows_switch_sprite_position_and_accept_frame_by_answer_requirement() {
        let orig = GuiPos::new(32, 6);
        let alt = GuiPos::new(73, 6);
        assert_eq!(target_row_visuals(true, Some(false), orig, alt), (BUTTON_WITH_ANSWER, orig, Some(1)));
        assert_eq!(target_row_visuals(true, Some(true), orig, alt), (BUTTON_WITH_ANSWER, orig, Some(2)));
        assert_eq!(target_row_visuals(false, None, orig, alt), (BUTTON_NO_ANSWER, alt, None));
    }
}
