//! Both columns, the picker, and the national idea strip share the same
//! idea artwork, but only purchased groups expose individual buy buttons.
use super::*;
use eu4_harmony_core_domain::{
    development::{Group, Ideas, PowerKind},
    Tip,
};
use eu4_harmony_core_native::objects::GuiElement;
use Visibility::{Element, Scripted};

const PICKER: &[u8] = b"countryideaview_ideagroupunlock";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode<'a> {
    National(&'a Tip),
    Taken,
    Choice,
}

// The picker also occupies the space of the shared tabs. A tab switch
// can hide this whole page before it gets another projection.
fn shared_tabs(w: &WidgetPass, idler: usize, visible: bool) -> Result<()> {
    if idler != 0 {
        let common = w.m.ptr(idler + crate::COMMON)?;
        if common != 0 && w.m.u8(common + GuiWindow::DEAD)? == 0 {
            w.window(crate::tabs(w.m, common)?, visible)?;
        }
    }
    Ok(())
}

const BACKGROUNDS: [&CStr; 2] = [c"domesticpanel_bg", c"topGold"];

pub(super) fn hide_picker(w: &WidgetPass, idler: usize, root: usize) -> Result<()> {
    shared_tabs(w, idler, true)?;
    if root != 0 && w.m.u8(root + GuiWindow::DEAD)? == 0 {
        for name in BACKGROUNDS {
            if let Some(icon) = w.icon(root, name)? {
                w.scripted(icon.0, true)?;
            }
        }
        w.window(w.subwindow(root, PICKER)?, false)?;
    }
    Ok(())
}

impl View<'_, '_> {
    pub(super) fn ideas(&mut self, state: &mut State, ideas: &Ideas) -> Result<()> {
        if let Some(group) = &ideas.national {
            self.idea_group(group, Mode::National(&ideas.national_tip), &mut state.artwork)?;
            self.image(IconNode::new(c"idea_unique_progress", &ideas.progress_tip).frame(Some(ideas.progress)))?;
            self.image(IconNode::new(c"progress_frame_army", &ideas.progress_tip))?;
        }

        let slots = ideas.slots.len().max(ideas.groups.len());
        for (side, name) in [b"ideagroups_listbox_left".as_slice(), b"ideagroups_listbox_right"].into_iter().enumerate() {
            let rows = (side..slots).step_by(2).map(|n| match ideas.groups.get(n) {
                Some(group) => RowSpec::new(group.index as usize, b"countryideaview_ideagroupitem"),
                None => RowSpec::new(usize::MAX - n, b"countryideaview_ideagroupunlockitem"),
            });
            self.rows(ListSpec::list(name), rows, |row, i| {
                let n = side + i * 2;
                if let Some(group) = ideas.groups.get(n) {
                    row.idea_group(group, Mode::Taken, &mut state.artwork)?;
                } else {
                    let slot = &ideas.slots[n];
                    row.label_tip(c"txt", &slot.label, &slot.tooltip)?;
                    // The next empty slot also opens a preview before its technology.
                    row.open_menu(c"unlock", Menu::IdeaGroups, slot.available || n == ideas.groups.len(), &slot.tooltip)?;
                    row.image(IconNode::new(c"available_idea_glow", TipSpec::Empty).show(Element(slot.available)))?;
                }
                Ok(())
            })?;
        }
        self.picker(state, ideas)
    }

    fn picker(&mut self, state: &mut State, ideas: &Ideas) -> Result<()> {
        let next = ideas.slots.get(ideas.groups.len());
        if next.is_none() {
            state.menu.close();
        }
        let child = self.drawer(PICKER, state.menu.is_open(Menu::IdeaGroups))?;
        let open = child.is_some();
        if let Some(mut child) = child {
            if let Some(slot) = next {
                child.label(c"header", &slot.header)?;
            }
            for (kind, name) in [
                (PowerKind::Adm, b"adm_ideaunlockgroups_listbox"),
                (PowerKind::Dip, b"dip_ideaunlockgroups_listbox"),
                (PowerKind::Mil, b"mil_ideaunlockgroups_listbox"),
            ] {
                let choices = ideas.choices.iter().filter(|g| g.kind == kind).collect::<Vec<_>>();
                let keys = choices.iter().map(|g| g.index as usize);
                child.list(name, b"countryideaview_ideagroupunlocklistitem", keys, |row, i| row.idea_group(choices[i], Mode::Choice, &mut state.artwork))?;
            }
        }
        if state.picker_visible || open {
            state.picker_visible = true;
            shared_tabs(self.widgets(), self.idler().addr(), !open)?;
            for name in BACKGROUNDS {
                self.image(IconNode::new(name, TipSpec::Empty).show(Scripted(!open)))?;
            }
            state.picker_visible = open;
        }
        Ok(())
    }

    fn national_ideas(&mut self, g: &Group, tip: &Tip, artwork: &mut icons::Artwork) -> Result<()> {
        self.label(c"unique_ideas_idea_title", &g.name)?;
        let actor = self.actor();
        let shield = ButtonNode::local(c"unique_ideas_category", Action::NationalIdeas(actor), TipSpec::Empty).country_button(actor);
        self.paint_button(shield, |w, button| w.set(button.0, GuiElement::INDEX, &[button.0, actor.index() as usize]))?;

        let complete = g.unlocked >= g.ideas.len();
        let bonus = IconNode::new(c"unique_ideas_bonus_icon", complete.then_some(tip)).show(Scripted(complete));
        if complete {
            artwork.texture(self, bonus, &g.bonus_icon, None)?;
            self.label_tip(c"unique_ideas_bonus_desc", &g.bonus, tip)?;
        } else {
            self.label(c"unique_ideas_bonus_desc", &GameText::empty())?;
            self.image(bonus)?;
        }
        let mut lines = g.traditions.as_bytes().split(|b| *b == b'\n');
        for ((name, icon), path) in [(c"unique_ideas_start_desc_1", c"unique_ideas_start_icon_1"), (c"unique_ideas_start_desc_2", c"unique_ideas_start_icon_2")]
            .into_iter()
            .zip(&g.tradition_icons)
        {
            artwork.texture(self, IconNode::new(icon, tip), path, None)?;
            let line = GameText::from_bytes(lines.next().unwrap_or_default()).map_err(|_| "invalid tradition")?;
            self.label_tip(name, &line, tip)?;
        }
        Ok(())
    }

    fn category(&mut self, g: &Group, mode: Mode, artwork: &mut icons::Artwork) -> Result<()> {
        artwork.image(self, IconNode::new(c"ideas_category", &g.category_tip), &g.sprite)?;
        self.label_tip(c"ideas_idea_title", &g.name, &g.category_tip)?;
        artwork.image(self, IconNode::new(c"ideas_cost", &g.cost), &g.power_icon)?;
        self.label(c"unlocked_count", &g.count)?;
        let complete = g.unlocked >= g.ideas.len();
        self.image(IconNode::new(c"ideas_bonus_icon", &g.bonus_tip).frame(Some(1 + i32::from(complete))))?;
        if mode == Mode::Taken {
            self.image(IconNode::new(c"ideas_category_bg", &g.category_tip))?;
            self.button(ButtonNode::action(c"abandon_idea_button", g.action.as_ref()).show(Scripted(g.action.is_some())))?;
            self.image(IconNode::new(c"idea_progress", &g.progress_tip).show(Element(!complete)).frame(Some(g.progress)))?;
            self.image(IconNode::new(c"progress_frame_army", &g.progress_tip).show(Element(!complete)))?;
        } else if let Some(o) = &g.action {
            self.offer(c"ideagroup_background", o)?;
        }
        Ok(())
    }

    fn idea_group(&mut self, g: &Group, mode: Mode, artwork: &mut icons::Artwork) -> Result<()> {
        let template: &[u8] = match mode {
            Mode::National(tip) => {
                self.national_ideas(g, tip, artwork)?;
                b"countryideaview_uniqueideaitem"
            }
            Mode::Choice | Mode::Taken => {
                self.category(g, mode, artwork)?;
                if mode == Mode::Choice {
                    b"countryideaview_selectideaitem"
                } else {
                    b"countryideaview_ideaitem"
                }
            }
        };
        let name = if matches!(mode, Mode::National(_)) { c"unique_ideas" } else { c"ideas" };
        let rows = g.ideas.iter().map(|i| RowSpec::new(i.index as usize, template));
        self.artwork_group(name, rows, |entry, pos| {
            let idea = &g.ideas[pos];
            let tip = (&idea.tooltip, &idea.delayed);
            let unlocked = mode == Mode::Choice || pos < g.unlocked;
            artwork.texture(entry, IconNode::new(c"idea_icon", tip), &idea.texture, Some(unlocked))?;
            if mode == Mode::Taken {
                let available = idea.buy.as_ref().is_some_and(|o| o.enabled);
                entry.image(IconNode::new(c"idea_icon_can_unlock", TipSpec::Empty).show(Element(available)))?;
                entry.image(IconNode::new(c"idea_icon_cannot_unlock", TipSpec::Empty).show(Element(!unlocked && !available)))?;
                if let Some(o) = &idea.buy {
                    entry.offer(c"idea_button", o)?;
                } else {
                    entry.button(ButtonNode::new(c"idea_button", Click::Decorative { enabled: false }, tip))?;
                }
            }
            Ok(())
        })
    }
}
