//! Follow typed GUI element groups without changing the native open state.
use super::super::{mounts_button_shortcut_method, widgets::WidgetPass, DisplayedObjectId};
use super::{Gate, Window, BACK, BUTTON, BUTTON_HIDDEN, ICON_HIDDEN};
use eu4_harmony_core_base::{called_by_game, Result};
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{gui::classes, GuiElement, GuiTextBox, GuiWindow, TextTexture},
    points::{GameFunction, Point},
};

use std::collections::HashMap;

pub(in crate::drawing::panels) const VISIT: GameFunction<2> = GameFunction::at(0x154e500);
const LABEL: usize = 0x188;
const TEXT_HIDDEN: usize = 0x19c;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(VISIT, "48 89 5c 24 18 55 56 57 48 83 ec 20 48 8b 99 18 0a 00 00 48", "visit a window's element groups"),
        Point::keep(0x1547e05, "48 8d 05 1c ae 84 00 48 8d 4b d0 48 89 44 24 40 48 8d 54 24 40 e8 e1 66 00 00", "window Show visits its elements"),
        Point::keep(0x15f5e60, "48 8b 02 48 8b ca 48 ff a0 88 00 00 00", "element Show visitor"),
        Point::keep(0x15aeb49, "48 8b 89 90 02 00 00 48 8b 01 ff 50 60 48 8b 8b 88 01 00 00", "button sprite and optional label").uses(&[BUTTON, LABEL]),
        Point::keep(0x152ac96, "80 b9 9c 01 00 00 00 48 8b d9 75 5a c6 81 c5 00 00 00 01 48 8b 89 18 01 00 00", "text box Show gate and renderer")
            .uses(&[TEXT_HIDDEN, GuiTextBox::RENDERER]),
    ]
}

#[repr(C)]
struct Visitor {
    table: *const extern "C" fn(&mut Visitor, usize),
    elements: Vec<usize>,
}

#[called_by_game]
extern "C" fn record(visitor: &mut Visitor, owner: usize) {
    visitor.elements.push(owner);
}

pub(super) fn elements(m: &Memory, root: usize) -> Result<Vec<usize>> {
    let table = record as extern "C" fn(&mut Visitor, usize);
    let mut visitor = Visitor { table: &table, elements: Vec::new() };
    VISIT.call(m, [root, std::ptr::addr_of_mut!(visitor) as usize])?;
    // The background is handled separately before the visitor.
    visitor.elements.push(m.ptr(root + GuiWindow::BACKGROUND)?);
    Ok(visitor.elements)
}

pub(in crate::drawing::panels) fn show_open_page_elements(pass: &WidgetPass<'_>, page_root: usize) -> Result<()> {
    fn show(pass: &WidgetPass<'_>, root: usize, depth: usize) -> Result<()> {
        if depth > 32 {
            return Err("nested country navigation windows".into());
        }
        let m = pass.m;
        let background = m.ptr(root + GuiWindow::BACKGROUND)?;
        for owner in elements(m, root)? {
            if owner == 0 || owner == background || m.u8(owner + GuiElement::DEAD)? != 0 {
                continue;
            }
            if m.ptr(owner)?.wrapping_sub(m.base) == classes::WINDOW_GUI {
                let child = owner - GuiWindow::GUI;
                if m.u8(child + GuiWindow::OPEN)? != 0 && m.u8(child + GuiWindow::DEAD)? == 0 && m.u8(child + super::super::PROHIBITED)? == 0 {
                    show(pass, child, depth + 1)?;
                }
            } else if m.vslot(owner, GuiElement::SHOW)? != 0 {
                pass.visible(owner, true)?;
            }
        }
        Ok(())
    }
    show(pass, page_root, 0)
}

#[derive(Default)]
pub(super) struct Children {
    nodes: HashMap<usize, Gate>,
    owners: HashMap<usize, usize>,
    captions: Vec<(usize, usize)>,
}

impl Children {
    /// A textSpriteType button can have only a background. The hidden
    /// node still needs its deferred composition before the GUI draw
    /// begins. Activate only the requested page. Its
    /// parent stays closed and the control's +0xc5 is unchanged. Native
    /// Hide, device loss and destruction own the resulting texture.
    pub(super) fn prepare_captions(&self, m: &Memory, page: usize, common: usize) -> Result<()> {
        let current = crate::drawing::interaction::input_lifetime();
        for &(node, root) in &self.captions {
            if root != page && root != common {
                continue;
            }
            if m.ptr(node)? == m.at(TextTexture::CLASS) && m.u8(node + TextTexture::ACTIVE)? == 0 && m.u8(node + TextTexture::RECOMPOSE)? != 0 {
                TextTexture::ACTIVATE.call(m, [node])?;
                current()?;
            }
        }
        Ok(())
    }

    pub(super) fn parent(&self, owner: usize) -> Option<usize> {
        self.owners.get(&owner).copied()
    }

    pub(super) fn gate(&self, node: usize) -> Option<Gate> {
        self.nodes.get(&node).copied()
    }

    // The shared navigation window receives recursive GUI Show at each
    // opening. The page controllers have already selected their own
    // subwindows, so keep those native traversal gates intact.
    pub(super) fn navigation(&mut self, m: &Memory, root: usize) -> Result<()> {
        self.capture(m, root, root, 0, true)
    }

    pub(super) fn page(&mut self, m: &Memory, root: usize) -> Result<()> {
        self.capture(m, root, root, 0, false)
    }

    fn capture(&mut self, m: &Memory, page: usize, root: usize, depth: usize, navigation: bool) -> Result<()> {
        if depth > 32 {
            return Err("nested country navigation windows".into());
        }
        for owner in elements(m, root)? {
            if owner == 0 || m.u8(owner + GuiElement::DEAD)? != 0 {
                continue;
            }
            let shown = Gate { shown: true, descend: false };
            let node = match m.ptr(owner)?.wrapping_sub(m.base) {
                classes::WINDOW_GUI => {
                    let child = owner - GuiWindow::GUI;
                    if (!navigation && m.u8(child + GuiWindow::OPEN)? == 0)
                        || m.u8(child + GuiWindow::DEAD)? != 0
                        || m.u8(child + super::super::PROHIBITED)? != 0
                    {
                        continue;
                    }
                    let window = Window::capture(m, child)?;
                    self.nodes.insert(window.node, Gate { shown: window.own, descend: true });
                    self.owners.insert(owner, page);
                    self.capture(m, page, child, depth + 1, navigation)?;
                    continue;
                }
                _ if mounts_button_shortcut_method(m, DisplayedObjectId::from_addr(owner))? && m.u8(owner + BUTTON_HIDDEN)? == 0 => {
                    let label = m.ptr(owner + LABEL)?;
                    if label != 0 {
                        self.nodes.insert(label, shown);
                        self.captions.push((label, page));
                    }
                    m.ptr(owner + BUTTON)?
                }
                classes::ICON if m.u8(owner + ICON_HIDDEN)? == 0 => m.ptr(owner + BACK)?,
                classes::BACKGROUND => m.ptr(owner + BACK)?,
                classes::TEXT_BOX if m.u8(owner + TEXT_HIDDEN)? == 0 => m.ptr(owner + GuiTextBox::RENDERER)?,
                _ => continue,
            };
            if node != 0 {
                self.nodes.insert(node, shown);
                self.captions.push((node, page));
                self.owners.insert(owner, page);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::{Image, Object};

    extern "C" fn visit(root: usize, visitor: &mut Visitor) {
        let apply = unsafe { *visitor.table };
        for i in 0..5 {
            apply(visitor, unsafe { *((root + 8 * i) as *const usize) });
        }
    }

    #[test]
    fn page_show_reaches_only_controls_in_open_windows_and_skips_the_background() {
        extern "C" fn show(owner: *mut u8) {
            unsafe { *owner.add(GuiElement::VISIBLE) += 1 };
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(VISIT.rva(), visit as *const ());
        let m = image.memory();
        let methods = Object::new(0x90).u64(GuiElement::SHOW, show as *const () as u64);
        let control = || Object::new(0x100).u64(0, methods.at() as u64);
        let direct = control();
        let nested = control();
        let hidden = control();
        let background = control();
        let dead = control().u8(GuiElement::DEAD, 1);
        let window = |element: &Object| Object::new(0x528).u64(0, element.at() as u64).u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64);
        let open = window(&nested).u8(GuiWindow::OPEN, 1);
        let closed = window(&hidden);
        let root = Object::new(0x528)
            .u64(0, direct.at() as u64)
            .u64(8, (open.at() + GuiWindow::GUI) as u64)
            .u64(16, (closed.at() + GuiWindow::GUI) as u64)
            .u64(24, dead.at() as u64)
            .u64(GuiWindow::BACKGROUND, background.at() as u64);

        show_open_page_elements(&WidgetPass::new(m, &|| true), root.at()).unwrap();
        for element in [&direct, &nested] {
            assert_eq!(m.u8(element.at() + GuiElement::VISIBLE), Ok(1));
        }
        for element in [&hidden, &background, &dead] {
            assert_eq!(m.u8(element.at() + GuiElement::VISIBLE), Ok(0));
        }
        assert_eq!(m.u8(open.at() + GuiWindow::OPEN), Ok(1));
        assert_eq!(m.u8(closed.at() + GuiWindow::OPEN), Ok(0));
    }

    #[test]
    fn a_background_only_caption_is_composed_once_before_the_first_projected_draw() {
        // Caption activation checks the shared input generation across native calls.
        let _guard = crate::drawing::panels::test_publication_lock();
        extern "C" fn activate(node: *mut u8) {
            unsafe {
                *node.add(TextTexture::ACTIVE) = 1;
                *node.add(TextTexture::TEXTURE) += 1;
            }
        }
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(TextTexture::ACTIVATE.rva(), activate as *const ());
        let m = image.memory();
        let node = Object::new(0x2e0).u64(0, m.at(TextTexture::CLASS) as u64).u8(TextTexture::RECOMPOSE, 1);
        let idle = Object::new(0x2e0).u64(0, m.at(TextTexture::CLASS) as u64);
        let mut children = Children::default();
        children.captions.push((node.at(), 1));
        children.captions.push((idle.at(), 2));
        children.nodes.insert(node.at(), Gate { shown: true, descend: false });
        children.nodes.insert(idle.at(), Gate { shown: true, descend: false });
        children.prepare_captions(m, 1, 2).unwrap();
        children.prepare_captions(m, 1, 2).unwrap();
        assert_eq!(m.ptr(node.at() + TextTexture::TEXTURE), Ok(1));
        assert_eq!(m.ptr(idle.at() + TextTexture::TEXTURE), Ok(0));
    }

    #[test]
    fn a_first_open_includes_direct_children_but_respects_each_show_gate() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(VISIT.rva(), visit as *const ());
        let m = image.memory();
        let owner = |class: usize| Object::new(0x300).u64(0, (m.base + class) as u64);
        let button = owner(classes::BUTTON).u64(BUTTON, 1).u64(LABEL, 2);
        let background = owner(classes::BACKGROUND).u64(BACK, 3);
        let icon = owner(classes::ICON).u64(BACK, 4);
        let text = owner(classes::TEXT_BOX).u64(GuiTextBox::RENDERER, 5);
        let custom = owner(0x1234).u64(BUTTON, 6);
        let selector = Object::new(0xa40).u64(GuiWindow::GUI, (m.base + classes::WINDOW_GUI) as u64);
        let root = Object::new(0x528)
            .u64(0, button.at() as u64)
            .u64(8, icon.at() as u64)
            .u64(16, text.at() as u64)
            .u64(24, custom.at() as u64)
            .u64(32, (selector.at() + GuiWindow::GUI) as u64)
            .u64(GuiWindow::BACKGROUND, background.at() as u64);
        let mut children = Children::default();
        children.page(m, root.at()).unwrap();
        assert_eq!(children.parent(button.at()), Some(root.at()));
        assert!((1..=5).all(|n| children.gate(n).unwrap().shown));
        assert!(children.gate(6).is_none());
        assert!(children.parent(selector.at()).is_none());

        button.set(BUTTON_HIDDEN, &[1]);
        icon.set(ICON_HIDDEN, &[1]);
        text.set(TEXT_HIDDEN, &[1]);
        let mut limited = Children::default();
        limited.page(m, root.at()).unwrap();
        assert!(limited.parent(button.at()).is_none());
        assert!(limited.gate(3).unwrap().shown);
        assert!([1, 2, 4, 5, 6].iter().all(|&node| limited.gate(node).is_none()));
    }

    #[test]
    fn nested_layout_follows_navigation_but_page_selectors_keep_their_own_visibility() {
        eu4_harmony_core_native::points::register_checked(&crate::drawing::tests::declared());
        let image = Image::new();
        image.function(VISIT.rva(), visit as *const ());
        let m = image.memory();
        let node = Object::new(0x180);
        let button = Object::new(0x300).u64(0, (m.base + classes::BUTTON) as u64).u64(BUTTON, 7);
        let child =
            Object::new(0xa40).u64(0, button.at() as u64).u64(GuiWindow::GUI, (m.base + classes::WINDOW_GUI) as u64).u64(super::super::NODE, node.at() as u64);
        let gui = child.at() + GuiWindow::GUI;
        node.set(super::super::OWNER, &gui.to_le_bytes());
        let root = Object::new(0x528).u64(0, gui as u64);
        let mut children = Children::default();
        children.page(m, root.at()).unwrap();
        assert!(children.gate(node.at()).is_none());
        assert!(children.gate(7).is_none());
        child.set(GuiWindow::OPEN, &[1]);
        children.page(m, root.at()).unwrap();
        assert!(children.gate(7).unwrap().shown);
        children.navigation(m, root.at()).unwrap();
        assert!(children.gate(node.at()).unwrap().descend);
        assert_eq!(children.parent(button.at()), Some(root.at()));
        child.set(super::super::super::PROHIBITED, &[1]);
        let mut hidden = Children::default();
        hidden.navigation(m, root.at()).unwrap();
        assert!(hidden.gate(node.at()).is_none());
    }
}
