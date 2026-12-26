use super::*;
use eu4_harmony_core_native::{game_string, objects::gui::window_gui};
use eu4_harmony_core_world::domain::CheckedCall;

const SCRIPTED_RECEIVER: usize = 0x110;
static BIND: CheckedCall<2> = CheckedCall::direct(0x12caef0, "e8 0b 20 b2 ff", "Bind papal scripted buttons");

pub(in super::super) fn points() -> Vec<Point> {
    vec![
        BIND.point(),
        Point::keep(0x12caee6, "48 8d 96 10 01 00 00 48 8b 0e", "Papal scripted button receiver").uses(&[SCRIPTED_RECEIVER]),
        Point::keep(0x12c9d41, "4c 8b 40 48", "Build the papal window from its definition").uses(&[GuiManager::CREATE_WINDOW]),
        Point::keep(0x12c9d87, "48 89 06", "Papal owner retains the GUI root").uses(&[PAPACY.root]),
    ]
}

/// A non-Catholic initial viewer can leave the papacy owner without a root.
/// CreateWindow registers a screen-relative window with the GUI manager and
/// applies its definition's position and orientation. The owner kills it at
/// teardown. The native full builder also evaluates world triggers for bulls,
/// so only the GUI constructor and scripted subscription run here.
pub(in super::super) fn ensure_root(w: &WidgetPass, owner: usize) -> Result<()> {
    w.check()?;
    let m = w.m;
    if owner == 0 {
        return Ok(());
    }
    let slot = owner + PAPACY.root;
    let mut root = m.ptr(slot)?;
    if root == 0 {
        let Some(manager) = GuiManager::current(m)? else { return Ok(()) };
        let at = manager.addr();
        root = game_string::with_string(m, b"papacy_window", |key| {
            w.check()?;
            let window = m.call(m.vslot(at, GuiManager::CREATE_WINDOW)?, &[at, key])?;
            if window == 0 {
                return Err("missing papacy window definition".into());
            }
            let attach = w.check().and_then(|()| {
                if m.ptr(slot)? != 0 || m.ptr(window)? != m.at(classes::WINDOW) {
                    return Err("papacy window replaced during construction".into());
                }
                m.write(slot, &window.to_ne_bytes())
            });
            if let Err(error) = attach {
                // The GUI manager sweeps killed windows. Only an unattached
                // root needs explicit retirement here.
                m.call(m.vslot(window, GuiWindow::KILL)?, &[window])?;
                return Err(error);
            }
            Ok(window)
        })?;
        w.check()?;
        BIND.target().call(m, [root, owner + SCRIPTED_RECEIVER])?;
        w.check()?;
    }
    if m.ptr(slot)? != root {
        return Ok(());
    }
    w.set(root, GuiWindow::RAISE_NODE, &[root])?;
    let gui = root + GuiWindow::GUI;
    game_string::with_string(m, b"papacy_window", |name| w.set(gui, window_gui::SET_TOOLTIP_GROUP, &[gui, name]))
}

impl Pass<'_> {
    pub(super) fn papal(&mut self, root: usize, p: &Page, h: &mut Host) -> Result<()> {
        let empty = GameText::empty();
        let tip = |name| field(&p.tips, name);
        let ruler = p.ruler.or_else(|| {
            let title = tip(Field::Ruler);
            (!title.main.is_empty() || !title.delayed.is_empty()).then_some(Tag(eu4_harmony_core_native::objects::RouteOptions::NO_TAG))
        });
        let emperor = p.papacy.emperor;
        let pope = p.papacy.papal_state;
        for (name, shown) in [
            (c"papacy_top_bg", !emperor),
            (c"papacy_top_emperor_bg", emperor),
            (c"papacy_bottom_bg", p.council == Council::Absent),
            (c"papacy_bottom_emperor_bg", p.council == Council::Active),
            (c"papacy_bottom_emperor_finished_bg", p.council == Council::Finished),
        ] {
            if let Some(icon) = self.w.icon(root, name)? {
                self.w.scripted(icon.0, shown)?;
            }
        }
        for (name, shown) in [
            (c"buy_indulgence_button", emperor && !pope),
            (c"appoint_cardinal_button", emperor && pope),
            (c"ecumenical_council_button", emperor && pope),
            (c"invest_button", !pope),
        ] {
            if let Some(b) = self.w.button(root, name)? {
                self.w.scripted(b.0, shown)?;
            }
        }
        if let Some(button) = self.w.button(root, c"appoint_cardinal_button")? {
            self.w.enabled(button, p.papacy.can_appoint)?;
        }
        for (name, field) in [
            (c"sort_loyalty", Field::Name),
            (c"sort_amount", Field::Count),
            (c"sort_influence", Field::Influence),
            (c"sort_invested", Field::Invested),
            (c"sort_chance", Field::Chance),
        ] {
            if let Some(button) = self.w.button(root, name)? {
                self.tip(button.0, tip(field));
            }
        }
        if let Some(icon) = self.w.icon(root, c"tithe_state")? {
            self.w.scripted(icon.0, emperor)?;
            if emperor {
                self.w.frame(FrameTarget::Icon(icon), p.papacy.tithe_frame)?;
            }
        }
        for name in [c"curia_treasury_value", c"golden_bulls_label", c"picked_bull_label"] {
            if let Some(label) = self.w.label(root, name)? {
                self.w.scripted(label.0, emperor)?;
            }
        }
        self.shield(root, c"controller_shield", ruler, tip(Field::Ruler))?;
        self.shield(root, c"crusade_target_shield", p.papacy.crusade, &empty)?;
        self.label(root, c"influence_value", &p.value, &empty)?;
        self.label(root, c"chance_value", &p.description, &empty)?;
        self.label(root, c"curia_treasury_value", &p.secondary, &empty)?;
        self.label(root, c"reform_desire_value", &p.growth, &empty)?;
        for (state, list) in [
            (Council::Absent, b"active_cardinal_list".as_slice()),
            (Council::Active, b"active_cardinal_list_with_council"),
            (Council::Finished, b"active_cardinal_list_with_finished_council"),
        ] {
            let at = self.w.listbox(root, list)?;
            if at != 0 && self.w.m.ptr(at)? == self.w.m.at(classes::LIST_BOX) {
                // A list's first vtable manages rows. Visibility belongs to
                // its embedded GUI element, not the row manager.
                self.w.visible(at + GuiListBox::ELEMENT, p.council == state)?;
                if p.council == state {
                    self.list(h, root, p, Group::Cardinals, list, b"cardinal_window")?
                } else if let Some(mut inactive) = h.lists.remove(&at) {
                    inactive.retire(self.w.m)?;
                    self.w.check()?;
                }
            }
        }
        let council = self.w.subwindow(root, b"council_of_trent_window")?;
        self.w.window(council, p.council == Council::Active)?;
        let finished = self.w.subwindow(root, b"council_of_trent_finished_window")?;
        self.w.window(finished, p.council == Council::Finished)?;
        if finished != 0 && p.council == Council::Finished {
            self.list(h, finished, p, Group::Concessions, b"picked_concessions", b"council_concession_picked")?;
        }
        let active = p.rows.iter().find(|r| r.group == Group::Bulls && r.selected);
        self.label(root, c"picked_bull_label", active.map_or(&p.breakdown, |r| &r.name), &empty)?;
        if let Some(icon) = self.w.icon(root, c"picked_golden_bull_icon")? {
            self.w.scripted(icon.0, emperor && active.is_some())?;
            if let Some(row) = active {
                sprite(self.w, icon.0, &row.sprite)?;
                self.tip(icon.0, &row.choice);
            }
        }
        self.child(h, root, p, Group::Bulls)?;
        if let Some(b) = self.w.button(root, c"pick_golden_bull_button")? {
            self.w.scripted(b.0, emperor && active.is_none())?;
            if active.is_none() {
                self.tip(b.0, tip(Field::PickBull));
            } else {
                self.w.enabled(b, true)?;
            }
        }
        self.grid(h, root, b"action_gridbox", b"papacy_action", p.rows.iter().filter(|r| r.group == Group::Actions))?;

        Ok(())
    }
    pub(super) fn papal_row(&mut self, root: usize, row: &Row) -> Result<()> {
        let help = &row.choice;
        let tip = |name| field(&row.tips, name);
        match row.group {
            Group::Actions => {
                if let Some(button) = self.w.button(root, c"action_button")? {
                    self.w.button_frame(button, (row.key as i32).wrapping_add(1))?;
                }
                self.choice(root, c"action_button", &row.choice)?;
            }
            Group::Concessions => {
                if let Some(button) = self.w.button(root, c"action_button")? {
                    sprite(self.w, button.0, &row.sprite)?;
                    self.w.row_scripted(root, button.0, false)?;
                    self.w.enabled(button, false)?;
                }
                if let Some(icon) = self.w.icon(root, c"selected_icon")? {
                    sprite(self.w, icon.0, &row.sprite)?;
                    self.w.row_scripted(root, icon.0, true)?;
                }
            }
            Group::Cardinals => {
                self.row_shield(root, c"cardinal_vote_shield", row.country, help)?;
                self.label(root, c"number_of_cardinals", &row.rank, tip(Field::Count))?;
                self.label(root, c"influence", &row.value, tip(Field::Influence))?;
                self.label(root, c"invested", &row.detail, tip(Field::Invested))?;
                self.label(root, c"chance_of_pope", &row.tech, tip(Field::Chance))?;
            }
            Group::Bulls => {
                self.label(root, c"bull_name", &row.name, help)?;
                self.choice(root, c"bull_button", &row.choice)?;
            }

            _ => unreachable!(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        objects::gui::globals,
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn a_lazy_papal_root_belongs_to_the_owner_and_is_bound_only_once() {
        extern "C" fn create(manager: usize, _: usize) -> usize {
            unsafe {
                *((manager + 16) as *mut u8) += 1;
                *((manager + 8) as *const usize)
            }
        }
        extern "C" fn bind(window: usize, receiver: usize) -> usize {
            unsafe { *((window + 8) as *mut usize) = receiver };
            0
        }
        extern "C" fn raise(window: usize) -> usize {
            unsafe { *((window + 16) as *mut u8) += 1 };
            0
        }
        extern "C" fn group(_: usize, _: usize) -> usize {
            0
        }
        let _lock = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let gui = Object::new(window_gui::SET_TOOLTIP_GROUP + 8).u64(window_gui::SET_TOOLTIP_GROUP, group as *const () as u64);
        let window = Object::new(0x120).u64(0, m.at(classes::WINDOW) as u64).u64(GuiWindow::GUI, gui.at() as u64);
        let manager = Object::new(24)
            .points_to(0, Object::new(GuiManager::CREATE_WINDOW + 8).u64(GuiManager::CREATE_WINDOW, create as *const () as u64))
            .u64(8, window.at() as u64);
        image
            .u64(globals::MANAGER, manager.at() as u64)
            .u64(classes::WINDOW + GuiWindow::RAISE_NODE, raise as *const () as u64)
            .function(BIND.target().rva(), bind as *const ());
        let owner = Object::new(SCRIPTED_RECEIVER + 8);
        let pass = WidgetPass::new(m, &|| true);
        for _ in 0..2 {
            ensure_root(&pass, owner.at()).unwrap();
        }
        assert_eq!(m.ptr(owner.at() + PAPACY.root).unwrap(), window.at());
        assert_eq!(m.ptr(window.at() + 8).unwrap(), owner.at() + SCRIPTED_RECEIVER);
        assert_eq!(m.u8(manager.at() + 16).unwrap(), 1);
        assert_eq!(m.u8(window.at() + 16).unwrap(), 2);
        assert_eq!(m.u8(window.at() + GuiWindow::OPEN).unwrap(), 0);
    }
}
