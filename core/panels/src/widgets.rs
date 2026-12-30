//! Native handles are valid only inside their owner's projection. Check
//! both sides of a native call because the call may replace that owner.
pub(crate) const LABEL_POS: usize = 0x260;
pub(super) const ORIGINAL_POSITION: usize = 0x228;
pub(crate) const ICON_SIZE: usize = 0x2d0;
pub(super) const IMAGE_SIZE: usize = 0x220;
pub(super) const SPRITE: usize = 0x2b0;
use super::{
    find_button_direct, scripted,
    scripted::{CTRL_SCRIPT_CLEAR_HIDE_SLOT, CTRL_SCRIPT_HIDE_SLOT},
    Tag,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_domain::input::GuiPos;
use eu4_harmony_core_native::{
    game_string,
    memory::Memory,
    objects::{
        gui::{checkbox, classes, functions, window_gui, GuiTextBox},
        GuiButton, GuiCallback, GuiElement, GuiScene, GuiSignal, GuiWindow,
    },
};
use std::{cell::Cell, ffi::CStr};

#[derive(Clone, Copy)]
pub struct Button(pub usize);
#[derive(Clone, Copy)]
pub struct Label(pub usize);
#[derive(Clone, Copy)]
pub struct Icon(pub usize);

/// An icon's native signal can outlive its row's current binding. Share an
/// immutable receiver and resolve the sender against the current publication.
pub(super) struct IconClicks {
    clicked: extern "system" fn(usize, usize),
    receiver: std::sync::OnceLock<[usize; GuiCallback::SIZE / 8]>,
}
impl IconClicks {
    pub const fn new(clicked: extern "system" fn(usize, usize)) -> Self {
        Self { clicked, receiver: std::sync::OnceLock::new() }
    }

    pub fn receiver(&'static self, m: &Memory) -> usize {
        self.receiver
            .get_or_init(|| {
                let mut words = [0; GuiCallback::SIZE / 8];
                words[0] = m.at(classes::CALLBACK);
                words[GuiCallback::CLICKED / 8] = self.clicked as *const () as usize;
                words
            })
            .as_ptr() as usize
    }

    pub fn subscribe(&'static self, w: &WidgetPass, icon: Icon) -> Result<()> {
        let signal = icon.0 + GuiButton::SIGNAL;
        let vtable = w.m.ptr(signal)?;
        if vtable != w.m.at(classes::ICON_SIGNAL) && vtable != w.m.at(classes::SIGNAL) {
            return Err("missing country page icon click signal".into());
        }
        let receiver = self.receiver(w.m);
        if !eu4_harmony_core_native::containers::items(w.m, signal + GuiSignal::LISTENERS, 64)?.contains(&receiver) {
            w.set(signal, GuiSignal::SUBSCRIBE, &[signal, receiver])?;
        }
        Ok(())
    }
}

pub enum FrameTarget {
    Button(Button),
    Icon(Icon),
}

pub struct WidgetPass<'a> {
    pub m: &'a Memory,
    valid: &'a dyn Fn() -> bool,
    pub changed: Cell<bool>,
    pub missing_text: Cell<bool>,
}

impl<'a> WidgetPass<'a> {
    /// Read the effective layout's coordinates, independent of previous moves.
    pub(super) fn original_position(&self, label: Label) -> Result<Option<GuiPos>> {
        let renderer = self.m.ptr(label.0 + GuiTextBox::RENDERER)?;
        if renderer == 0 {
            return Ok(None);
        }
        let at = renderer + ORIGINAL_POSITION;
        Ok(Some(GuiPos::new(self.m.i32(at)?, self.m.i32(at + 4)?)))
    }

    pub fn new(m: &'a Memory, valid: &'a dyn Fn() -> bool) -> Self {
        Self { m, valid, changed: Cell::new(false), missing_text: Cell::new(false) }
    }

    pub fn check(&self) -> Result<()> {
        if (self.valid)() {
            Ok(())
        } else {
            Err("widget owner was replaced".into())
        }
    }

    pub fn call(&self, object: usize, slot: usize, args: &[usize]) -> Result<usize> {
        self.check()?;
        if object == 0 {
            return Ok(0);
        }
        let result = self.m.call(self.m.vslot(object, slot)?, args)?;
        self.check()?;
        Ok(result)
    }

    pub fn set(&self, object: usize, slot: usize, args: &[usize]) -> Result<()> {
        if object != 0 {
            self.call(object, slot, args)?;
            self.changed.set(true);
        }
        Ok(())
    }

    pub fn set_f32(&self, object: usize, slot: usize, value: f32) -> Result<()> {
        self.check()?;
        if object != 0 {
            self.m.call_ptr_f32(self.m.vslot(object, slot)?, object, value)?;
            self.changed.set(true);
        }
        self.check()
    }

    // The checked +0x78 method writes through an output pointer. The
    // separate +0x68 method used by the top bar returns a pointer directly.
    pub fn button(&self, window: usize, name: &CStr) -> Result<Option<Button>> {
        self.check()?;
        let at = find_button_direct(self.m, window, name)?;
        self.check()?;
        Ok((at != 0).then_some(Button(at)))
    }

    pub(super) fn button_or_checkbox(&self, window: usize, name: &CStr) -> Result<Option<Button>> {
        self.check()?;
        if window == 0 {
            return Ok(None);
        }
        let index = window + GuiWindow::TOGGLE_INDEX;
        if self.m.ptr(index)? == self.m.at(classes::WINDOW_TRIE) {
            let at = game_string::with_string(self.m, name.to_bytes(), |key| functions::TRIE_FIND.call(self.m, [index, key]))?;
            self.check()?;
            if at != 0 && self.m.ptr(at)? == self.m.at(classes::TOGGLE) {
                return Ok(Some(Button(at)));
            }
        }
        self.button(window, name)
    }

    pub(super) fn checkbox(&self, window: usize, name: &[u8], checked: bool) -> Result<Option<Button>> {
        self.checkbox_frame(window, name, checked, 1 + i32::from(checked))
    }

    pub(super) fn checkbox_frame(&self, window: usize, name: &[u8], checked: bool, frame: i32) -> Result<Option<Button>> {
        let at = game_string::with_string(self.m, name, |key| self.call(window, GuiWindow::FIND_CHECKBOX, &[window, key]))?;
        self.set_checkbox(at, checked, frame)
    }

    // Mods may define the same command as a two-frame button. Look up an
    // optional checkbox directly so an absent name never creates a fallback.
    pub(super) fn checkable(&self, window: usize, name: &CStr, checked: bool) -> Result<Option<Button>> {
        self.check()?;
        if window == 0 {
            return Ok(None);
        }
        let index = window + GuiWindow::TOGGLE_INDEX;
        if self.m.ptr(index)? == self.m.at(classes::WINDOW_TRIE) {
            let at = game_string::with_string(self.m, name.to_bytes(), |key| functions::TRIE_FIND.call(self.m, [index, key]))?;
            self.check()?;
            if at != 0 {
                return self.set_checkbox(at, checked, 1 + i32::from(checked));
            }
        }
        let button = self.button(window, name)?;
        if let Some(b) = button {
            self.button_frame(b, 1 + i32::from(checked))?;
        }
        Ok(button)
    }

    fn set_checkbox(&self, at: usize, checked: bool, frame: i32) -> Result<Option<Button>> {
        if at == 0 || self.m.ptr(at)? != self.m.at(classes::TOGGLE) {
            return Ok(None);
        }
        // The model uses 0/1 and the sprite uses one-based frames. The
        // native click setter also broadcasts to every attached receiver.
        self.m.write(at + checkbox::FRAME, &u32::from(checked).to_le_bytes())?;
        let button = Button(at);
        self.frame(FrameTarget::Button(button), frame)?;
        Ok(Some(button))
    }

    pub fn button_or_shield(&self, window: usize, name: &CStr) -> Result<Option<Button>> {
        if let Some(button) = self.button(window, name)? {
            return Ok(Some(button));
        }
        if window == 0 {
            return Ok(None);
        }
        if self.m.ptr(window)? == self.m.at(classes::DERIVED_WINDOW) {
            let head = self.m.ptr(window + GuiWindow::DERIVED_BUTTONS)?;
            if head != 0 {
                let mut cur = self.m.ptr(head)?;
                for _ in 0..1024 {
                    self.check()?;
                    if cur == 0 || cur == head {
                        break;
                    }
                    let elem = self.m.ptr(cur + GuiWindow::DERIVED_BUTTON_ELEMENT)?;
                    if elem != 0 && self.m.vslot(elem, GuiElement::NAME)? == self.m.at(functions::ELEMENT_NAME) {
                        let ptr = functions::ELEMENT_NAME.call(self.m, [elem])?;
                        self.check()?;
                        if ptr != 0 && game_string::read(self.m, ptr)? == name.to_bytes() {
                            let ok = crate::mounts_button_shortcut_method(self.m, super::DisplayedObjectId::from_addr(elem))?;
                            if ok {
                                return Ok(Some(Button(elem)));
                            }
                        }
                    }
                    cur = self.m.ptr(cur)?;
                }
            }
        }
        let gui = window + GuiWindow::GUI;
        let elem = game_string::with_string(self.m, name.to_bytes(), |at| self.call(gui, window_gui::FIND_ELEMENT, &[gui, at]))?;
        let ok = elem != 0 && crate::mounts_button_shortcut_method(self.m, super::DisplayedObjectId::from_addr(elem))?;
        Ok(ok.then_some(Button(elem)))
    }

    pub fn find(&self, window: usize, slot: usize, name: &CStr) -> Result<usize> {
        debug_assert!(matches!(slot, GuiWindow::FIND_TEXT | GuiWindow::FIND_ICON | GuiWindow::FIND_BUTTON));
        self.call(window, slot, &[window, name.as_ptr() as usize])
    }

    pub fn icon(&self, window: usize, name: &CStr) -> Result<Option<Icon>> {
        let at = self.find(window, GuiWindow::FIND_ICON, name)?;
        Ok((at != 0).then_some(Icon(at)))
    }

    pub fn subwindow(&self, window: usize, name: &[u8]) -> Result<usize> {
        self.check()?;
        if window == 0 {
            return Ok(0);
        }
        game_string::with_borrowed(name, |at| self.call(window, GuiWindow::FIND_WINDOW, &[window, at, 0]))
    }

    pub fn child_window(&self, window: usize, name: &[u8]) -> Result<usize> {
        let sub = self.subwindow(window, name)?;
        if sub != 0 || window == 0 {
            return Ok(sub);
        }
        let gui = window + GuiWindow::GUI;
        let elem = game_string::with_string(self.m, name, |at| self.call(gui, window_gui::FIND_ELEMENT, &[gui, at]))?;
        if elem >= GuiWindow::GUI && self.m.ptr(elem)? == self.m.at(classes::WINDOW_GUI) {
            let candidate = elem - GuiWindow::GUI;
            if self.m.ptr(candidate)? == self.m.at(classes::WINDOW) {
                return Ok(candidate);
            }
        }
        Ok(0)
    }

    pub fn grid(&self, window: usize, name: &[u8]) -> Result<usize> {
        self.check()?;
        game_string::with_string(self.m, name, |at| self.call(window, GuiWindow::FIND_GRID, &[window, at]))
    }
    pub fn overlapping_box(&self, window: usize, name: &CStr) -> Result<usize> {
        let at = self.call(window, GuiWindow::FIND_OVERLAPPING_BOX, &[window, name.as_ptr() as usize])?;
        Ok(if at != 0 && self.m.ptr(at)? == self.m.at(classes::OVERLAPPING_BOX) { at } else { 0 })
    }
    pub fn listbox(&self, window: usize, name: &[u8]) -> Result<usize> {
        self.check()?;
        game_string::with_string(self.m, name, |at| self.call(window, GuiWindow::FIND_LIST_BOX, &[window, at]))
    }

    pub fn scrollbar(&self, window: usize, name: &[u8]) -> Result<usize> {
        self.check()?;
        if window == 0 {
            return Ok(0);
        }
        let at = game_string::with_borrowed(name, |key| self.call(window, GuiWindow::FIND_SCROLLBAR, &[window, key]))?;
        Ok(if at != 0 && self.m.ptr(at)? == self.m.at(classes::SCROLLBAR) { at } else { 0 })
    }

    pub fn refresh_scripted_host(&self, root: usize, from: Tag, target: Tag) -> Result<()> {
        self.check()?;
        if root != 0 {
            scripted::UPDATE_SCRIPTED_WINDOW.call(self.m, [root, from.0 as usize, target.0 as usize, u32::MAX as usize])?;
        }
        self.check()
    }

    // SET_COUNTRY resolves colonial colors and custom patterns through the staged flags.
    pub fn country_shield(&self, idler: usize, button: Button, tag: Tag, detach_diplomacy: bool) -> Result<bool> {
        self.shield(idler, button.0, tag, detach_diplomacy, None)
    }
    pub fn row_country_shield(&self, idler: usize, row_window: usize, button: Button, tag: Tag, detach_diplomacy: bool) -> Result<bool> {
        self.shield(idler, button.0, tag, detach_diplomacy, Some(row_window))
    }
    pub fn icon_shield(&self, idler: usize, icon: Icon, tag: Tag) -> Result<bool> {
        self.shield(idler, icon.0, tag, false, None)
    }
    pub fn row_icon_shield(&self, idler: usize, row_window: usize, icon: Icon, tag: Tag) -> Result<bool> {
        self.shield(idler, icon.0, tag, false, Some(row_window))
    }
    fn shield(&self, idler: usize, at: usize, tag: Tag, detach_diplomacy: bool, row: Option<usize>) -> Result<bool> {
        self.check()?;
        if at == 0 || idler == 0 {
            return Ok(false);
        }
        let mut applied = Ok(());
        let current = crate::with_shield_flags(self.m, idler, || {
            applied = (|| {
                let argument = [tag.0, 1];
                self.set(at, GuiButton::SET_COUNTRY, &[at, argument.as_ptr() as usize])?;
                if detach_diplomacy {
                    self.detach_diplomacy(idler, at)?;
                }
                self.set(at, GuiElement::INDEX, &[at, tag.index() as i32 as usize])?;
                match row {
                    Some(window) => self.row_scripted(window, at, true),
                    None => self.scripted(at, true),
                }
            })();
        });
        applied?;
        self.check()?;
        Ok(current.is_some())
    }

    pub(super) fn detach_diplomacy(&self, idler: usize, shield: usize) -> Result<()> {
        self.check()?;
        let helper = self.m.ptr(idler + scripted::IDLER_SHIELD_HELPER)?;
        if helper == 0 {
            return Ok(());
        }
        let emitter = shield + scripted::BUTTON_SIGNAL_EMITTER;
        for offset in [scripted::SHIELD_OPEN_COUNTRY_RECEIVER, scripted::SHIELD_RIGHT_CLICK_RECEIVER] {
            self.check()?;
            let mut node = self.m.ptr(shield + scripted::BUTTON_SIGNAL_HEAD)?;
            for _ in 0..64 {
                if node == 0 {
                    break;
                }
                if self.m.ptr(node + scripted::SIGNAL_NODE_RECEIVER)? == helper + offset {
                    self.call(emitter, scripted::SIGNAL_UNSUBSCRIBE_SLOT, &[emitter, helper + offset])?;
                    if offset == scripted::SHIELD_RIGHT_CLICK_RECEIVER {
                        self.call(shield, scripted::CTRL_ALLOW_RIGHT_CLICK_SLOT, &[shield, 0])?;
                    }
                    break;
                }
                node = self.m.ptr(node + scripted::SIGNAL_NODE_NEXT)?;
            }
        }
        Ok(())
    }

    pub fn label(&self, window: usize, name: &CStr) -> Result<Option<Label>> {
        let at = self.find(window, GuiWindow::FIND_TEXT, name)?;
        self.text_box(at)
    }

    fn text_box(&self, at: usize) -> Result<Option<Label>> {
        // A failed lookup can return a shared stand-in.
        Ok((at != 0 && self.m.ptr(at)? == self.m.at(classes::TEXT_BOX)).then_some(Label(at)))
    }

    pub fn row_label(&self, window: usize, name: &CStr) -> Result<Option<Label>> {
        self.check()?;
        if window == 0 {
            return Ok(None);
        }
        let at = functions::FIND_TEXT.call(self.m, [window, name.as_ptr() as usize])?;
        self.check()?;
        self.text_box(at)
    }

    pub fn text(&self, field: Label, bytes: &[u8]) -> Result<()> {
        self.check()?;
        game_string::with_string(self.m, bytes, |at| {
            self.check()?;
            functions::TEXT_SET.call(self.m, [field.0, at, 0]).map(|_| ())
        })?;
        self.check()?;
        self.changed.set(true);
        Ok(())
    }

    pub fn update_text(&self, unchanged: bool, bytes: &[u8], lookup: impl FnOnce() -> Result<Option<Label>>, commit: impl FnOnce()) -> Result<()> {
        self.check()?;
        if unchanged {
            return Ok(());
        }
        if let Some(field) = lookup()? {
            self.text(field, bytes)?;
            commit();
        } else {
            self.missing_text.set(true);
        }
        Ok(())
    }

    pub fn visible(&self, object: usize, show: bool) -> Result<()> {
        self.check()?;
        if object == 0 {
            return Ok(());
        }
        if crate::scrollbars::is_scrollbar(self.m, object)? {
            if show {
                crate::scrollbars::set_hidden(object, false);
                if self.m.u8(object + GuiElement::VISIBLE)? == 0 {
                    self.set(object, GuiElement::SHOW, &[object])?;
                }
            } else {
                let newly_hidden = crate::scrollbars::set_hidden(object, true);
                if newly_hidden || self.m.u8(object + GuiElement::VISIBLE)? != 0 {
                    self.set(object, GuiElement::HIDE, &[object])?;
                }
            }
            return Ok(());
        }
        self.set(object, if show { GuiElement::SHOW } else { GuiElement::HIDE }, &[object])
    }

    /// Layout owns actual visibility outside the list viewport. Leave the
    /// clear flag for the next time the window scrolls into view.
    pub fn row_scripted(&self, window: usize, object: usize, show: bool) -> Result<()> {
        self.check()?;
        if object == 0 {
            return Ok(());
        }
        let open = self.m.u8(window + GuiWindow::OPEN)? != 0;
        let vt = self.m.ptr(object)?;
        if vt == self.m.at(classes::TEXT_BOX) {
            if !show {
                self.visible(object, false)?;
            }
            self.m.write(object + scripted::TEXTBOX_SCRIPT_HIDDEN, &[u8::from(!show)])?;
            self.changed.set(true);
            if show && open {
                self.visible(object, true)?;
            }
            return Ok(());
        }
        if vt == self.m.at(classes::TOGGLE) {
            if !show {
                self.visible(object, false)?;
            }
            self.m.write(object + checkbox::HIDDEN, &[u8::from(!show)])?;
            self.changed.set(true);
            if show && open {
                self.visible(object, true)?;
            }
            return Ok(());
        }
        if vt != self.m.at(classes::ICON)
            && vt != self.m.at(classes::BASE_ICON)
            && !super::mounts_button_shortcut_method(self.m, super::DisplayedObjectId::from_addr(object))?
        {
            if !show {
                return self.visible(object, false);
            }
            if show && open {
                return self.visible(object, true);
            }
            return Ok(());
        }
        let (method, reveal) = row_visibility(show, open);
        self.set(object, method, &[object])?;
        if reveal {
            self.visible(object, true)?;
        }
        Ok(())
    }

    pub fn scripted(&self, object: usize, show: bool) -> Result<()> {
        self.check()?;
        if object == 0 {
            return Ok(());
        }
        let vt = self.m.ptr(object)?;
        if vt == self.m.at(classes::TEXT_BOX) {
            // Text boxes have no script visibility methods. Both visibility
            // calls see a clear flag, as in the game's scripted window pass.
            if !show {
                self.visible(object, false)?;
            }
            self.m.write(object + scripted::TEXTBOX_SCRIPT_HIDDEN, &[u8::from(!show)])?;
            self.changed.set(true);
            if show {
                self.visible(object, true)?;
            }
            return Ok(());
        }
        if vt == self.m.at(classes::TOGGLE) {
            if !show {
                self.visible(object, false)?;
            }
            self.m.write(object + checkbox::HIDDEN, &[u8::from(!show)])?;
            self.changed.set(true);
            if show {
                self.visible(object, true)?;
            }
            return Ok(());
        }
        if vt != self.m.at(classes::ICON)
            && vt != self.m.at(classes::BASE_ICON)
            && !super::mounts_button_shortcut_method(self.m, super::DisplayedObjectId::from_addr(object))?
        {
            return self.visible(object, show);
        }
        if show {
            self.call(object, CTRL_SCRIPT_CLEAR_HIDE_SLOT, &[object])?;
            self.visible(object, true)
        } else {
            self.set(object, CTRL_SCRIPT_HIDE_SLOT, &[object])
        }
    }

    /// Freshly constructed `.gui` windows start with `GuiWindow::OPEN == 0` while
    /// their scene container still permits child traversal until hidden once.
    pub(crate) fn window_needs_hide(&self, window: usize) -> Result<bool> {
        if window == 0 {
            return Ok(false);
        }
        if self.m.u8(window + GuiWindow::OPEN)? != 0 {
            return Ok(true);
        }
        let Ok(vt) = self.m.ptr(window) else { return Ok(false) };
        if vt != self.m.at(classes::WINDOW) && vt != self.m.at(classes::DERIVED_WINDOW) {
            return Ok(false);
        }
        let Ok(node) = self.m.ptr(window + GuiWindow::NODE) else { return Ok(false) };
        Ok(node != 0 && (self.m.u8(node + GuiScene::NODE_DRAWN) != Ok(0) || self.m.u8(node + GuiScene::NODE_TRAVERSE_CHILDREN) != Ok(0)))
    }

    pub fn window(&self, window: usize, show: bool) -> Result<()> {
        self.check()?;
        if window == 0 {
            return Ok(());
        }
        let needs_call = if show { self.m.u8(window + GuiWindow::OPEN)? == 0 } else { self.window_needs_hide(window)? };
        if needs_call {
            let gui = window + GuiWindow::GUI;
            self.set(gui, if show { window_gui::SHOW } else { window_gui::HIDE }, &[gui])?;
        }
        Ok(())
    }

    pub fn is_sliding_open(&self, window: usize) -> Result<bool> {
        self.check()?;
        Ok(window != 0 && self.m.u8(window + GuiWindow::OPEN)? != 0 && self.m.i32(window + GuiWindow::SLIDE_STATE)? != GuiWindow::SLIDE_CLOSING)
    }

    pub fn show_root(&self, window: usize) -> Result<()> {
        self.check()?;
        if window != 0 && self.m.u8(window + GuiWindow::OPEN)? == 0 {
            self.set(window, GuiWindow::SHOW_ROOT, &[window])?;
        }
        Ok(())
    }

    pub fn hide_root(&self, window: usize) -> Result<()> {
        self.check()?;
        if self.window_needs_hide(window)? {
            self.set(window, GuiWindow::HIDE_ROOT, &[window])?;
        }
        Ok(())
    }

    pub fn slide_show(&self, window: usize) -> Result<()> {
        if window != 0 && !self.is_sliding_open(window)? {
            self.set(window, GuiWindow::SLIDE_SHOW, &[window])?;
        }
        Ok(())
    }

    pub fn slide_show_root(&self, window: usize) -> Result<()> {
        if window != 0 && !self.is_sliding_open(window)? {
            self.set(window, GuiWindow::SLIDE_SHOW_ROOT, &[window])?;
        }
        Ok(())
    }

    pub fn slide_hide(&self, window: usize) -> Result<()> {
        if window != 0 && self.is_sliding_open(window)? {
            self.set(window, GuiWindow::SLIDE_HIDE, &[window, 1])?;
        }
        Ok(())
    }

    pub fn slide_hide_root(&self, window: usize) -> Result<()> {
        if window != 0 && self.is_sliding_open(window)? {
            self.set(window, GuiWindow::SLIDE_HIDE_ROOT, &[window, 1])?;
        }
        Ok(())
    }

    pub fn enabled(&self, button: Button, enabled: bool) -> Result<()> {
        self.set(button.0, GuiElement::ENABLE, &[button.0, usize::from(enabled)])
    }

    pub fn frame(&self, target: FrameTarget, frame: i32) -> Result<()> {
        let object = match target {
            FrameTarget::Button(b) => b.0,
            FrameTarget::Icon(i) => i.0,
        };
        self.set(object, GuiElement::FRAME, &[object, frame as usize])
    }

    pub fn button_frame(&self, button: Button, frame: i32) -> Result<()> {
        self.check()?;
        let at = button.0 + GuiButton::FRAME;
        if self.m.i32(at)? != frame {
            if self.m.vslot(button.0, GuiElement::FRAME)? == 0 {
                self.m.write(at, &frame.to_le_bytes())?;
                self.changed.set(true);
            } else {
                self.frame(FrameTarget::Button(button), frame)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::{
        points::register_checked,
        test_image::{Image, Object},
    };

    #[test]
    fn a_checkbox_tab_updates_its_selection_and_sprite_without_broadcasting_a_click() {
        extern "C" fn lookup(index: usize, _key: usize) -> usize {
            Memory { base: 0 }.ptr(index + 8).unwrap()
        }
        extern "C" fn sprite(toggle: usize, frame: i32) {
            Memory { base: 0 }.write(toggle + 8, &frame.to_le_bytes()).unwrap();
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image.function(functions::TRIE_FIND.rva(), lookup as *const ()).u64(classes::TOGGLE + GuiElement::FRAME, sprite as *const () as u64);
        let toggle = Object::new(0x238).u64(0, m.at(classes::TOGGLE) as u64);
        let root = Object::new(0xa60).u64(GuiWindow::TOGGLE_INDEX, m.at(classes::WINDOW_TRIE) as u64).u64(GuiWindow::TOGGLE_INDEX + 8, toggle.at() as u64);
        let pass = WidgetPass::new(m, &|| true);
        for checked in [true, false] {
            assert_eq!(pass.checkable(root.at(), c"core_button", checked).unwrap().unwrap().0, toggle.at());
            assert_eq!(m.i32(toggle.at() + checkbox::FRAME).unwrap(), i32::from(checked));
            assert_eq!(m.i32(toggle.at() + 8).unwrap(), 1 + i32::from(checked));
        }
    }

    #[test]
    fn scripted_text_boxes_use_the_flag_and_both_lookups_reject_stand_ins() {
        extern "C" fn find(root: usize, _: usize) -> usize {
            unsafe { *((root + 8) as *const usize) }
        }
        extern "C" fn visibility(field: usize) {
            unsafe {
                let hidden = *((field + scripted::TEXTBOX_SCRIPT_HIDDEN) as *const u8);
                *((field + 8) as *mut u8) += 1 + hidden;
            }
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        // Leave both extended script slots unset.
        image
            .function(functions::FIND_TEXT.rva(), find as *const ())
            .u64(classes::TEXT_BOX + GuiElement::SHOW, visibility as *const () as u64)
            .u64(classes::TEXT_BOX + GuiElement::HIDE, visibility as *const () as u64);
        let window = Object::new(GuiWindow::OPEN + 8).points_to(0, Object::new(0x100).u64(GuiWindow::FIND_TEXT, find as *const () as u64));
        let field = Object::new(0x200);
        window.set(8, &field.at().to_ne_bytes());
        let pass = WidgetPass::new(m, &|| true);
        assert!(pass.label(window.at(), c"federation").unwrap().is_none());
        assert!(pass.row_label(window.at(), c"federation").unwrap().is_none());
        field.set(0, &m.at(classes::TEXT_BOX).to_ne_bytes());
        let label = pass.label(window.at(), c"federation").unwrap().unwrap();
        let row = pass.row_label(window.at(), c"federation").unwrap().unwrap();
        pass.scripted(label.0, false).unwrap();
        assert_eq!(m.u8(field.at() + scripted::TEXTBOX_SCRIPT_HIDDEN), Ok(1));
        assert!(pass.changed.replace(false));
        pass.scripted(row.0, true).unwrap();
        assert_eq!(m.u8(field.at() + scripted::TEXTBOX_SCRIPT_HIDDEN), Ok(0));
        assert!(pass.changed.replace(false));
        assert_eq!(m.u8(field.at() + 8), Ok(2));
        pass.row_scripted(window.at(), row.0, false).unwrap();
        assert_eq!(m.u8(field.at() + scripted::TEXTBOX_SCRIPT_HIDDEN), Ok(1));
        assert_eq!(m.u8(field.at() + 8), Ok(3));
        pass.row_scripted(window.at(), row.0, true).unwrap();
        assert_eq!(m.u8(field.at() + scripted::TEXTBOX_SCRIPT_HIDDEN), Ok(0));
        assert_eq!(m.u8(field.at() + 8), Ok(3));
        window.set(GuiWindow::OPEN, &[1]);
        pass.row_scripted(window.at(), row.0, true).unwrap();
        assert_eq!(m.u8(field.at() + 8), Ok(4));
    }

    #[test]
    fn closing_an_unopened_window_still_detaches_an_active_scene_container() {
        extern "C" fn hide_gui(gui: usize) {
            let m = Memory { base: 0 };
            let win = gui - GuiWindow::GUI;
            let node = m.ptr(win + GuiWindow::NODE).unwrap();
            m.write(win + GuiWindow::OPEN, &[0]).unwrap();
            m.write(node + GuiScene::NODE_DRAWN, &[0]).unwrap();
            m.write(node + GuiScene::NODE_TRAVERSE_CHILDREN, &[0]).unwrap();
            let count = m.u32(win + 8).unwrap() + 1;
            m.write(win + 8, &count.to_le_bytes()).unwrap();
        }
        extern "C" fn hide_root(win: usize) {
            hide_gui(win + GuiWindow::GUI);
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        image
            .u64(classes::WINDOW_GUI + window_gui::HIDE, hide_gui as *const () as u64)
            .u64(classes::WINDOW + GuiWindow::HIDE_ROOT, hide_root as *const () as u64);
        let node = Object::new(0x180).u8(GuiScene::NODE_TRAVERSE_CHILDREN, 1);
        let win = Object::new(0xa80)
            .u64(0, m.at(classes::WINDOW) as u64)
            .u64(GuiWindow::GUI, m.at(classes::WINDOW_GUI) as u64)
            .u64(GuiWindow::NODE, node.at() as u64);
        let pass = WidgetPass::new(m, &|| true);
        pass.window(win.at(), false).unwrap();
        assert_eq!(m.u32(win.at() + 8), Ok(1));
        pass.window(win.at(), false).unwrap();
        assert_eq!(m.u32(win.at() + 8), Ok(1));
        node.set(GuiScene::NODE_DRAWN, &[1]);
        pass.hide_root(win.at()).unwrap();
        assert_eq!(m.u32(win.at() + 8), Ok(2));
        pass.hide_root(win.at()).unwrap();
        assert_eq!(m.u32(win.at() + 8), Ok(2));
    }

    #[test]
    fn missing_failed_and_replaced_controls_never_confirm_a_write() {
        extern "C" fn find(root: usize, _: usize) -> usize {
            unsafe { *((root + 8) as *const usize) }
        }
        extern "C" fn write(field: *mut u32, _: usize, _: usize) {
            unsafe {
                *field.add(2) += 1;
            }
        }
        extern "C" fn replace(field: *mut u32, _: usize, _: usize) {
            unsafe {
                *field.add(2) = 99;
            }
        }
        register_checked(&crate::testing::declared());
        let image = Image::new();
        let m = image.memory();
        let window =
            Object::new(32).points_to(0, Object::new(0x100).u64(GuiWindow::FIND_TEXT, find as *const () as u64)).u64(16, m.at(classes::TEXT_BOX) as u64);
        let field = window.at() + 16;
        let cached = Cell::new(false);
        let valid = || m.u32(field + 8) != Ok(99);
        let project = || {
            let pass = WidgetPass::new(m, &valid);
            pass.update_text(cached.get(), b"12", || pass.label(window.at(), c"gold"), || cached.set(true))?;
            Ok::<_, String>(pass.changed.get())
        };
        assert_eq!(project(), Ok(false));
        window.set(8, &field.to_ne_bytes());
        // No setter installed in the test image yet.
        assert!(project().is_err());
        image.function(functions::TEXT_SET.rva(), replace as *const ());
        assert!(project().is_err());
        window.set(24, &0u32.to_ne_bytes());
        image.function(functions::TEXT_SET.rva(), write as *const ());
        assert_eq!(project(), Ok(true));
        assert_eq!(project(), Ok(false));
        assert_eq!(m.u32(field + 8), Ok(1));
    }
}

fn row_visibility(show: bool, open: bool) -> (usize, bool) {
    (if show { CTRL_SCRIPT_CLEAR_HIDE_SLOT } else { CTRL_SCRIPT_HIDE_SLOT }, show && open)
}
#[test]
fn row_children_wait_for_layout_to_open_their_window() {
    assert_eq!(row_visibility(true, false), (CTRL_SCRIPT_CLEAR_HIDE_SLOT, false));
    assert_eq!(row_visibility(true, true), (CTRL_SCRIPT_CLEAR_HIDE_SLOT, true));
    for open in [false, true] {
        assert_eq!(row_visibility(false, open), (CTRL_SCRIPT_HIDE_SLOT, false));
    }
}
