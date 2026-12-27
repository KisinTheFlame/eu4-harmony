//! A slot's frame and add button share an intent. Only a candidate can request confirmation.
use super::*;
use eu4_harmony_core_world::domain::internal::ancestors::{Ancestors, Candidate};

impl RowKey for Candidate {
    fn key(&self) -> u64 {
        self.id
    }
}

impl Pass<'_> {
    pub(super) fn ancestors(&mut self, root: usize, data: Option<&Ancestors>) -> Result<()> {
        let window = self.window(root, b"totemism_ancestor_window", data.is_some())?;
        let selected = self.state.selection.popup == Some(Local::Rite(Rite::Ancestor));
        let mut picker = None;
        if let Some(data) = data.filter(|_| window != 0) {
            let cells = self.rite_cells(window, b"ancestor_entry")?;
            for (index, &cell) in cells.iter().enumerate() {
                self.ancestor_cell(cell, index, data)?;
            }
            if selected && !data.candidates.is_empty() {
                picker = cells.get(data.chosen.len()).map(|&anchor| (anchor, data));
            }
        }
        let Some((anchor, data)) = picker else {
            if selected {
                self.state.selection.apply(Local::Back);
            }
            return self.widgets.window(self.state.ancestor_picker, false);
        };
        grid::show_picker(&self.widgets, &mut self.state.ancestor_picker, anchor, b"potential_ancestors_list")?;
        let popup = self.state.ancestor_picker;
        self.local(popup, c"close_button", Local::Back)?;
        self.list(popup, b"list", b"potential_ancestor_entry", &data.candidates, Self::ancestor_candidate)
    }

    fn ancestor_candidate(&mut self, row: usize, item: &Candidate) -> Result<()> {
        for (name, text) in [(c"name", &item.name), (c"effect", &item.effect)] {
            if let Some(label) = self.widgets.label(row, name)? {
                self.widgets.text(label, text.as_bytes())?;
                self.tips.tip(label.0, &item.tip);
            }
        }
        if let Some(button) = self.widgets.button(row, c"button")? {
            self.tips.tip(button.0, &item.tip);
            let enabled = item.pick.command.is_some();
            self.widgets.enabled(button, enabled)?;
            if enabled {
                self.bind(button, Action::PickAncestor(Box::new(item.pick.clone())));
            }
        }
        Ok(())
    }

    fn ancestor_cell(&mut self, cell: usize, index: usize, data: &Ancestors) -> Result<()> {
        let chosen = data.chosen.get(index);
        let add = index == data.chosen.len();
        let enabled = add && !data.candidates.is_empty();
        if let Some(icon) = self.widgets.icon(cell, c"ancestor")? {
            self.widgets.scripted(icon.0, chosen.is_some())?;
            if let Some(ancestor) = chosen {
                self.sprite(icon.0, ancestor.sprite.as_bytes())?;
                self.tips.tip(icon.0, &ancestor.tip);
            }
        }
        for name in [c"frame_button", c"add_button"] {
            let Some(button) = self.widgets.button(cell, name)? else { continue };
            if name == c"add_button" {
                self.widgets.scripted(button.0, add)?;
                if !add {
                    continue;
                }
            }
            self.widgets.enabled(button, enabled)?;
            if add {
                self.tips.tip(button.0, &data.add_tip);
            } else if let Some(ancestor) = chosen {
                self.tips.tip(button.0, &ancestor.tip);
            }
            if enabled {
                self.bind(button, Action::Local(Local::Rite(Rite::Ancestor)));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::publication::{world_executor, SessionId, Viewer};
    use eu4_harmony_core_native::{
        objects::GuiElement,
        points::register_checked,
        test_image::{Image, Object},
    };
    use eu4_harmony_core_world::domain::internal::ancestors::Ancestor;

    #[test]
    fn reopening_the_picker_uses_the_new_slots_position() {
        use eu4_harmony_core_native::objects::gui::{globals, window_gui};

        extern "C" fn create(manager: usize, _: usize) -> usize {
            unsafe {
                *((manager + 16) as *mut u8) += 1;
                *((manager + 8) as *const usize)
            }
        }
        extern "C" fn location(anchor: usize, out: *mut u64) -> usize {
            unsafe { *out = *((anchor + 8) as *const u64) };
            out as usize
        }
        extern "C" fn place(window: usize, position: u64) -> usize {
            unsafe { *((window + 8) as *mut u64) = position };
            0
        }
        extern "C" fn raise(window: usize) -> usize {
            unsafe { *((window + 16) as *mut u8) += 1 };
            0
        }
        extern "C" fn show(gui: usize) -> usize {
            unsafe { *((gui - GuiWindow::GUI + GuiWindow::OPEN) as *mut u8) = 1 };
            0
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        let anchor = Object::new(16).points_to(0, Object::new(0x170).u64(0x168, location as *const () as u64)).u64(8, 0x1234_0000_5678);
        let window = Object::new(GuiWindow::OPEN + 1)
            .points_to(0, Object::new(0x68).u64(GuiWindow::SET_POSITION, place as *const () as u64).u64(GuiWindow::RAISE_NODE, raise as *const () as u64))
            .points_to(GuiWindow::GUI, Object::new(window_gui::SHOW + 8).u64(window_gui::SHOW, show as *const () as u64))
            .u8(GuiWindow::OPEN, 1);
        let manager = Object::new(24)
            .points_to(0, Object::new(GuiManager::CREATE_WINDOW + 8).u64(GuiManager::CREATE_WINDOW, create as *const () as u64))
            .u64(8, window.at() as u64);
        image.u64(globals::MANAGER, manager.at() as u64);
        let w = WidgetPass::new(m, &|| true);
        let mut popup = 0;
        grid::show_picker(&w, &mut popup, anchor.at(), b"picker").unwrap();
        assert_eq!(m.u64(popup + 8).unwrap(), 0x1234_0000_5678);
        grid::show_picker(&w, &mut popup, anchor.at(), b"picker").unwrap();
        assert_eq!(m.u8(popup + 16).unwrap(), 1);
        window.set(GuiWindow::OPEN, &[0]);
        anchor.set(8, &0x5678_0000_1234u64.to_ne_bytes());
        grid::show_picker(&w, &mut popup, anchor.at(), b"picker").unwrap();
        assert_eq!(m.u8(manager.at() + 16).unwrap(), 1);
        assert_eq!(m.u8(popup + GuiWindow::OPEN).unwrap(), 1);
        assert_eq!(m.u8(popup + 16).unwrap(), 2);
        assert_eq!(m.u64(popup + 8).unwrap(), 0x5678_0000_1234);
    }

    #[test]
    fn reused_ancestor_cell_moves_the_picker_to_the_first_free_slot() {
        extern "C" fn button(cell: usize, name: *const std::ffi::c_char, out: *mut usize) -> usize {
            unsafe {
                let offset = if CStr::from_ptr(name) == c"frame_button" { 8 } else { 16 };
                *out = *((cell + offset) as *const usize);
            }
            0
        }
        extern "C" fn icon(cell: usize, _: usize) -> usize {
            unsafe { *((cell + 24) as *const usize) }
        }
        extern "C" fn no_label(_: usize, _: usize) -> usize {
            0
        }
        extern "C" fn enable(control: usize, enabled: usize) -> usize {
            unsafe { *((control + 8) as *mut u8) = enabled as u8 };
            0
        }
        extern "C" fn show(control: usize) -> usize {
            unsafe { *((control + 9) as *mut u8) = 1 };
            0
        }
        extern "C" fn hide(control: usize) -> usize {
            unsafe { *((control + 9) as *mut u8) = 0 };
            0
        }
        extern "C" fn sprite(control: usize, name: usize) -> usize {
            unsafe { *((control + 10) as *mut u8) = *(name as *const u8) };
            0
        }
        let _guard = panels::test_publication_lock();
        register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        let m = image.memory();
        for class in [classes::BUTTON, classes::ICON] {
            image
                .u64(class + GuiElement::ENABLE, enable as *const () as u64)
                .u64(class + GuiElement::SHOW, show as *const () as u64)
                .u64(class + scripted::CTRL_SCRIPT_HIDE_SLOT, hide as *const () as u64)
                .u64(class + scripted::CTRL_SCRIPT_CLEAR_HIDE_SLOT, show as *const () as u64);
        }
        image.function(panels::BUTTON.rva(), button as *const ()).u64(classes::ICON + 0x2b0, sprite as *const () as u64);
        let frame = Object::new(16).u64(0, m.at(classes::BUTTON) as u64);
        let add = Object::new(16).u64(0, m.at(classes::BUTTON) as u64);
        let portrait = Object::new(16).u64(0, m.at(classes::ICON) as u64);
        let window = Object::new(GuiWindow::FIND_ICON + 8)
            .u64(0x78, m.at(panels::BUTTON) as u64)
            .u64(GuiWindow::FIND_TEXT, no_label as *const () as u64)
            .u64(GuiWindow::FIND_ICON, icon as *const () as u64);
        let cell = Object::new(32).points_to(0, window).u64(8, frame.at() as u64).u64(16, add.at() as u64).u64(24, portrait.at() as u64);
        let viewer = Tag(0x0100_0001_0041_5246);
        let context = world_executor().install_world(true, SessionId::FIRST, Viewer::Player(viewer)).unwrap().root();
        let mut state = State::new(*m, context, HostWindowId::from_addr(cell.at()));
        let tip = Tip::new(GameText::from_bytes(b"add").unwrap(), GameText::empty());
        let mut data = Ancestors { chosen: Box::default(), add_tip: tip, candidates: Box::default() };
        let mut pass = Pass { widgets: WidgetPass::new(m, &|| true), idler: 0, viewer, state: &mut state, bindings: BTreeMap::new(), tips: BTreeMap::new() };
        pass.ancestor_cell(cell.at(), 0, &data).unwrap();
        assert_eq!(m.u8(add.at() + 9).unwrap(), 1);
        assert_eq!(m.u8(frame.at() + 8).unwrap(), 0);
        assert!(pass.bindings.is_empty());
        assert_eq!(pass.tips.len(), 2);

        // A candidate without enough diplomatic power can still be inspected.
        data.candidates = Box::new([Candidate { id: 7, name: GameText::empty(), effect: GameText::empty(), tip: Tip::default(), pick: Choice::default() }]);
        pass.ancestor_cell(cell.at(), 0, &data).unwrap();
        for control in [&frame, &add] {
            assert_eq!(m.u8(control.at() + 8).unwrap(), 1);
            assert!(matches!(pass.bindings.get(&DisplayedObjectId::from_addr(control.at())), Some(Action::Local(Local::Rite(Rite::Ancestor)))));
        }
        pass.bindings.clear();
        pass.tips.clear();
        data.chosen = Box::new([Ancestor { sprite: GameText::from_bytes(b"GFX_test").unwrap(), tip: data.add_tip.clone() }]);
        pass.ancestor_cell(cell.at(), 0, &data).unwrap();
        assert_eq!(m.u8(add.at() + 9).unwrap(), 0);
        assert_eq!(m.u8(frame.at() + 8).unwrap(), 0);
        assert_eq!(m.u8(portrait.at() + 9).unwrap(), 1);
        assert_eq!(m.u8(portrait.at() + 10).unwrap(), b'G');
        assert!(pass.bindings.is_empty());
        assert!(pass.tips.contains_key(&DisplayedObjectId::from_addr(portrait.at())));
        pass.tips.clear();
        pass.ancestor_cell(cell.at(), 2, &data).unwrap();
        assert_eq!(m.u8(portrait.at() + 9).unwrap(), 0);
        assert!(pass.tips.is_empty() && pass.bindings.is_empty());

        pass.ancestor_cell(cell.at(), 1, &data).unwrap();
        assert_eq!(pass.bindings.len(), 2);
        pass.bindings.clear();
        pass.tips.clear();
        let candidate = &mut data.candidates[0];
        candidate.tip = Tip::from(GameText::from_bytes(b"cost").unwrap());
        pass.ancestor_candidate(cell.at(), candidate).unwrap();
        assert!(pass.bindings.is_empty());
        assert_eq!(m.u8(add.at() + 8).unwrap(), 0);
        let id = DisplayedObjectId::from_addr(add.at());
        assert_eq!(pass.tips[&id].main, candidate.tip.main);
        candidate.pick.command = Some(Command::Written(GameText::from_bytes(b"order").unwrap()));
        pass.ancestor_candidate(cell.at(), candidate).unwrap();
        assert_eq!(m.u8(add.at() + 8).unwrap(), 1);
        assert!(matches!(pass.bindings.get(&id), Some(Action::PickAncestor(choice)) if **choice == candidate.pick));
    }
}
