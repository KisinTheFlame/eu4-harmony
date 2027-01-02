use super::*;
use eu4_harmony_core_domain::ConfirmPrompt;

// A filled slot offers replacement on left click and removal on right click.
// The removal must still refer to the same shield and published receiver.
pub(crate) struct RightPress {
    context: panels::PublicationRoot,
    viewer: Tag,
    tag: Tag,
    lifetime: u64,
    prompt: ConfirmPrompt,
}

pub(crate) fn right_press(button: DisplayedObjectId, right: bool) -> Option<RightPress> {
    if !right {
        return None;
    }
    DISPLAYS.with_borrow(|map| {
        let display = map.get(&Page::Diplomacy)?;
        let Binding::Local(Local::ReplaceRival(tag, Some(prompt))) = display.canvas.intent(button)? else { return None };
        Some(RightPress {
            context: display.canvas.owner()?.1,
            viewer: display.canvas.owner()?.1.viewer.seen_as(),
            tag: *tag,
            lifetime: panels::actions::published(button)?.lifetime().get(),
            prompt: prompt.clone(),
        })
    })
}

impl RightPress {
    pub(crate) fn release(self, m: &Memory, idler: usize, button: DisplayedObjectId) -> Result<()> {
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

impl View<'_, '_> {
    pub(super) fn rivals(&mut self, s: &Diplomacy, state: &State) -> Result<()> {
        let own = s.target == self.actor();
        let r = &s.rivals;
        for (name, tip) in [(c"label_rivals", &r.rival_tip), (c"label_enemies", &r.enemy_tip)] {
            self.field(LabelNode::new(name, None, tip).show(Scripted(!r.unavailable)))?;
        }
        self.field(LabelNode::new(c"label_rivals_not_possible", None, TipSpec::Empty).show(Scripted(r.unavailable)))?;
        for (name, template, shields, edit) in [
            (c"enemies_box", b"countrydiplomacyview_shielditem".as_slice(), &r.enemies, false),
            (c"rivals_box", b"countrydiplomacyview_shielditem_rival", &r.rivals, own),
        ] {
            let group = self.widgets().overlapping_box(self.window().addr(), name)?;
            if group == 0 {
                continue;
            }
            self.widgets().visible(group, !r.excluded)?;
            let specs = shields.iter().enumerate().map(|(i, s)| RowSpec::new(i, template).slot(s.tag.0));
            self.group_at(group, specs, |row, i| {
                let slot = &shields[i];
                let click = if !slot.enabled {
                    available(None)
                } else if !edit {
                    available(Some(Local::Select(slot.tag).into()))
                } else if !r.at_war {
                    let action = if slot.tag.valid() { Local::ReplaceRival(slot.tag, slot.remove.clone()) } else { Local::Rivals(true) };
                    available(Some(action.into()))
                } else {
                    Click::Inactive
                };
                row.paint_button(shield(c"shield", slot.tag, click, &slot.tip), |w, b| {
                    w.set(b.0, panels::scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[b.0, usize::from(slot.remove.is_some())])
                })
                .map(drop)
            })?;
        }
        let Some(mut picker) = self.subwindow(b"select_rivals_window", Some(own && state.menu.is_open(Menu::Rivals)))? else { return Ok(()) };
        picker.local(c"back", Local::Rivals(false), TipSpec::Empty)?;
        for (name, sort) in [
            (c"rival_name_button", Sort::Name),
            (c"rival_relations_button", Sort::Opinion),
            (c"rival_army_button", Sort::Army),
            (c"rival_navy_button", Sort::Navy),
            (c"rival_rivals_button", Sort::Rival),
        ] {
            picker.local(name, Local::RivalSort(sort), TipSpec::Empty)?;
        }
        let rows = state.rival_sort.sorted(
            &r.candidates,
            |column, a, b| match column {
                Sort::Opinion => b.opinion.score.cmp(&a.opinion.score),
                Sort::Army => b.army.value.cmp(&a.army.value),
                Sort::Navy => b.navy.value.cmp(&a.navy.value),
                Sort::Rival => b.hostile.cmp(&a.hostile),
                _ => a.name.as_bytes().cmp(b.name.as_bytes()),
            },
            |a, b| a.name.as_bytes().cmp(b.name.as_bytes()),
        );
        picker.list(b"list", b"possible_rival_entry", rows.iter().map(|c| c.tag.0 as usize), |view, i| {
            let row = rows[i];
            view.label(c"name", &row.name)?;
            for (key, label, tip) in
                [(c"opinion", &row.opinion.label, &row.opinion.tooltip), (c"army", &row.army.label, &row.army.tip), (c"navy", &row.navy.label, &row.navy.tip)]
            {
                view.label_tip(key, label, tip)?;
            }
            view.image(IconNode::new(c"is_our_rival", &r.hostile_tip).show(RowScripted(row.hostile)))?;
            let click = || available(row.confirm.as_ref().map(|(command, prompt)| Binding::Rival(command.clone(), prompt.clone())));
            view.button(shield(c"flag", row.tag, click(), &row.tip))?;
            view.button(ButtonNode::new(c"button_action", click(), &row.tip))?;
            Ok(())
        })
    }
}
