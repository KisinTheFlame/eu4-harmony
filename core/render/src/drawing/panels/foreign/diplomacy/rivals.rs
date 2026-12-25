use super::super::{close_rivals, panels, Binding, Command, DisplayedObjectId, DomainCommand, Local, Page, Paint, Row, Sort, Tag, DISPLAYS};
use crate::drawing::panels::tooltips::TipSet;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_world::domain::{foreign::Diplomacy, ConfirmPrompt};

// A filled slot offers replacement on left click and removal on right click.
// The removal must still refer to the same shield and published receiver.
pub(in crate::drawing::panels) struct RightPress {
    context: panels::PublicationRoot,
    viewer: Tag,
    tag: Tag,
    lifetime: u64,
    prompt: ConfirmPrompt,
}

pub(in crate::drawing::panels) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    DISPLAYS.with_borrow(|map| {
        let display = map.get(&Page::Diplomacy)?;
        let Binding::Local(Local::ReplaceRival(tag, Some(prompt))) = display.buttons.intent(button)? else { return None };
        Some(RightPress {
            context: display.context?,
            viewer: display.viewer,
            tag: *tag,
            lifetime: panels::actions::published(button)?.lifetime().get(),
            prompt: prompt.clone(),
        })
    })
}

impl RightPress {
    pub(in crate::drawing::panels) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
        let Some(current) = right_press(button, true) else { return Ok(()) };
        let Some(root) = panels::ordered_root().filter(|root| root.same_context(&self.context)) else { return Ok(()) };
        if current.context.same_context(&root) && current.lifetime == self.lifetime && current.tag == self.tag && current.viewer == self.viewer {
            panels::map_prompts::confirm_domain(
                m,
                idler,
                root,
                self.viewer,
                DomainCommand::Foreign(Command::remove_rival(self.viewer, self.tag)),
                self.prompt,
                Some(close_rivals),
            )?;
        }
        Ok(())
    }
}

impl Paint<'_> {
    pub(super) fn rivals(&mut self, root: usize, s: &Diplomacy) -> Result<()> {
        let own = s.target == self.display.viewer;
        let r = &s.rivals;
        for (name, tip) in [(c"label_rivals", &r.rival_tip), (c"label_enemies", &r.enemy_tip)] {
            if let Some(label) = self.widgets.label(root, name)? {
                self.widgets.scripted(label.0, !r.unavailable)?;
                self.tips.tip(label.0, tip);
            }
        }
        if let Some(label) = self.widgets.label(root, c"label_rivals_not_possible")? {
            self.widgets.scripted(label.0, r.unavailable)?;
        }
        for (name, template, shields, edit) in [
            (c"enemies_box", b"countrydiplomacyview_shielditem".as_slice(), &r.enemies, false),
            (c"rivals_box", b"countrydiplomacyview_shielditem_rival", &r.rivals, own),
        ] {
            let group = self.widgets.overlapping_box(root, name)?;
            if group == 0 {
                continue;
            }
            self.widgets.visible(group, !r.excluded)?;
            let keys = shields.iter().enumerate().map(|(i, row)| Row::RivalSlot(i, row.tag));
            let windows = self.overlap(root, name.to_bytes(), template, keys)?;
            for (window, slot) in windows.into_iter().zip(shields.iter()) {
                let Some(button) = self.widgets.button(window, c"shield")? else { continue };
                self.widgets.row_country_shield(self.idler, window, button, slot.tag, true)?;
                self.tips.tip(button.0, &slot.tip);
                self.widgets.set(button.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[button.0, usize::from(slot.remove.is_some())])?;
                if !slot.enabled {
                    self.widgets.enabled(button, false)?;
                } else if !edit {
                    self.bind(button, Binding::Local(Local::Select(slot.tag)))?;
                } else if !r.at_war {
                    let action = if slot.tag.valid() { Local::ReplaceRival(slot.tag, slot.remove.clone()) } else { Local::Rivals(true) };
                    self.bind(button, Binding::Local(action))?;
                }
            }
        }
        let window = self.widgets.subwindow(root, b"select_rivals_window")?;
        if window == 0 {
            return Ok(());
        }
        let open = own && self.display.state.rivals;
        self.widgets.window(window, open)?;
        if !open {
            return Ok(());
        }
        self.button(window, c"back", Local::Rivals(false))?;
        for (name, sort) in [
            (c"rival_name_button", Sort::Name),
            (c"rival_relations_button", Sort::Opinion),
            (c"rival_army_button", Sort::Army),
            (c"rival_navy_button", Sort::Navy),
            (c"rival_rivals_button", Sort::Rival),
        ] {
            self.button(window, name, Local::RivalSort(sort))?;
        }
        let state = &self.display.state;
        let mut rows = r.candidates.iter().collect::<Vec<_>>();
        rows.sort_by(|a, b| {
            let order = match state.rival_sort {
                Sort::Opinion => b.opinion.score.cmp(&a.opinion.score),
                Sort::Army => b.army.value.cmp(&a.army.value),
                Sort::Navy => b.navy.value.cmp(&a.navy.value),
                Sort::Rival => b.hostile.cmp(&a.hostile),
                _ => a.name.as_bytes().cmp(b.name.as_bytes()),
            };
            let order = if state.rival_reverse { order.reverse() } else { order };
            order.then_with(|| a.name.as_bytes().cmp(b.name.as_bytes()))
        });
        let windows = self.rows(window, b"list", b"possible_rival_entry", rows.iter().map(|c| Row::Country(c.tag)))?;
        for (w, row) in windows.into_iter().zip(rows) {
            self.label(w, c"name", row.name.as_bytes())?;
            for (key, label, tip) in
                [(c"opinion", &row.opinion.label, &row.opinion.tooltip), (c"army", &row.army.label, &row.army.tip), (c"navy", &row.navy.label, &row.navy.tip)]
            {
                let at = self.label(w, key, label.as_bytes())?;
                self.tips.tip(at, tip);
            }
            if let Some(icon) = self.widgets.icon(w, c"is_our_rival")? {
                self.widgets.row_scripted(w, icon.0, row.hostile)?;
                self.tips.tip(icon.0, &r.hostile_tip);
            }
            for name in [c"flag", c"button_action"] {
                let Some(button) = self.widgets.button(w, name)? else { continue };
                if name == c"flag" {
                    self.widgets.row_country_shield(self.idler, w, button, row.tag, true)?;
                }
                self.tips.tip(button.0, &row.tip);
                if let Some((command, prompt)) = &row.confirm {
                    self.bind(button, Binding::Rival(command.clone(), prompt.clone()))?;
                } else {
                    self.widgets.enabled(button, false)?;
                }
            }
        }
        Ok(())
    }
}
