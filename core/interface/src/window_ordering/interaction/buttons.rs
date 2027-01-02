//! Resolve a click against the live GUI, lock in the displayed object's full
//! identity, host, binding lifetime, scope, and intended change on press, and
//! re-verify identity, visibility, and eligibility on release (including
//! keyboard shortcuts and deferred native dispatch).
//!
//! Even if a native control remains at the exact same memory address, any
//! intervening rebind, visibility loss, or disablement cancels the press
//! immediately; once admitted, execution never redirects through a panel's
//! current selection.

use super::{
    super::ELEMENT_INPUT,
    native, pointer,
    scroll::{self, prefix},
    Scene,
};
use crate::native_gui::BUTTON_INPUT;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::functions::{NO_OP, YES},
        gui::{classes, globals},
        GuiButton, GuiEditBox, GuiElement, GuiManager, MouseInput,
    },
    points::Point,
};
const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
use eu4_harmony_core_render::drawing::{
    interaction::{input_lifetime, Action, ApplyOutcome},
    panels::{self, DisplayedObjectId, GuiPassGuard, PressCredential},
};
use panels::{Admission, GuiInputs, SubmitRefusal};
use std::cell::RefCell;

const MASK: usize = 0xa8;
pub(super) const LEFT: usize = GuiButton::LEFT_CLICK;
const KEYBOARD: usize = 0x8d;
pub(super) const ENABLE_SHORTCUTS: usize = 0x18;
const OTHER_KEY: usize = 0x114;
const TOGGLE_INPUT: usize = 0x152cf00;
const TOGGLE_HIT: usize = 0x8f;
const TOGGLE_OTHER_KEY: usize = 0x1bc;
const MESSAGE_FILTER_TOGGLE: usize = 0x8241a0;
const TOGGLE_CHANGED: usize = 0x210;
const TOGGLE_ACTIVE: usize = 0x211;
const CAPTURE: usize = 0x230;
const CAPTURE_TARGET: usize = 0x248;
const SECONDARY_INPUT: usize = 0x233ff4e;
const SECONDARY_STATE: usize = 0x23494f8;
const RELEASED: usize = 0xb9;
const SCAN: usize = 4;
pub(super) const MODIFIER: usize = 8;
const BUTTON_PROHIBIT_SHOW: usize = panels::scripted::BUTTON_PROHIBIT_SHOW;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(TOGGLE_INPUT, "48 89 5c 24 08 57 48 83 ec 20 80 b9 12 02 00 00 00", "toggle input", &TOGGLE_DISPATCH)
            .uses(&[eu4_harmony_core_native::objects::gui::checkbox::ENABLED]),
        Point::keep(0x152cf1d, "80 b9 11 02 00 00 00", "Toggle accepts pointer and shortcut input").uses(&[TOGGLE_ACTIVE]),
        Point::replace_hook(BUTTON_INPUT, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 20 48 8b d9 49 8b f8 48 8b 89", "button input", &DISPATCH),
        Point::keep(0x14ea4bb, "44 38 25 8c 5a e5 00 74 44 48 8b 05 2d f0 e5 00", "secondary input state on mouse release")
            .uses(&[SECONDARY_INPUT, SECONDARY_STATE]),
        Point::keep(0x14ea4ef, "c6 80 b9 00 00 00 01", "secondary input release notification").uses(&[RELEASED]),
        Point::keep(0x14ea198, "80 be 30 02 00 00 00 74 2a 48 83 be 48 02 00 00 00", "keyboard capture ahead of shortcuts").uses(&[CAPTURE, CAPTURE_TARGET]),
        Point::keep(0x14ea1cb, "80 3d 7c 5d e5 00 00", "secondary Escape and release handling").uses(&[SECONDARY_INPUT]),
        Point::keep(0x14ea2c5, "80 b8 8d 00 00 00 00", "GUI keyboard eligibility").uses(&[KEYBOARD]),
        Point::keep(0x14ea18d, "83 7f 08 00", "shortcut modifier on the input event").uses(&[MODIFIER]),
        Point::keep(0x1560ba3, "83 7b 04 35", "excluded keyboard scan code").uses(&[SCAN]),
        Point::keep(0x1592ccb, "0f b6 8f 60 01 00 00", "button accepts left clicks").uses(&[LEFT]),
        Point::keep(0x1592f09, "80 78 18 00", "manager enables shortcuts").uses(&[ENABLE_SHORTCUTS]),
        Point::keep(0x1592f3f, "8b 97 04 01 00 00 85 d2 74 16 44 8b 87 0c 01 00 00", "first shortcut")
            .uses(&[GuiButton::KEY, GuiButton::KEY + GuiButton::MODIFIER]),
        Point::keep(0x1592f5f, "44 8b 87 14 01 00 00 45 85 c0 74 51 8b 97 1c 01 00 00", "second shortcut").uses(&[OTHER_KEY, OTHER_KEY + GuiButton::MODIFIER]),
        Point::keep(0x1592fb1, "0f b7 87 a8 00 00 00", "button event mask").uses(&[MASK]),
        Point::keep(MESSAGE_FILTER_TOGGLE, "48 89 5c 24 10 48 89 74 24 18 48 89 7c 24 20 55", "toggle message icon filter"),
    ]
}

/// Checks live visibility and eligibility of a button object before admitting
/// a press, release, shortcut, or deferred native dispatch.
fn button_visible_and_eligible(m: &Memory, owner: usize, check_visible: bool, require_left: bool) -> Result<bool> {
    if !panels::mounts_button_shortcut_method(m, DisplayedObjectId::from_addr(owner))? {
        return Ok(false);
    }
    if check_visible && !native::visible_owner(m, owner)? {
        return Ok(false);
    }
    if m.u8(owner + GuiElement::DEAD)? != 0
        || m.u8(owner + BUTTON_PROHIBIT_SHOW)? != 0
        || m.u8(owner + pointer::DISABLED)? != 0
        || m.i32(owner + GuiButton::STATE)? == GuiButton::STATE_DISABLED
    {
        return Ok(false);
    }
    if require_left && m.u8(owner + LEFT)? == 0 {
        return Ok(false);
    }
    if panels::uses_ordered_inputs() {
        if let Some(bound) = panels::bound_scripted_control(DisplayedObjectId::from_addr(owner)) {
            if !bound.visible || !bound.eligible {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The key is for equality only. Never read an earlier turn's control
/// through it without first matching the fresh scene. Even an identical
/// address must still match its original [`PressCredential`] and button
/// fingerprint.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Press {
    pub(super) key: usize,
    action: Action,
    credential: PressCredential,
}

impl Press {
    pub(super) fn capture(m: &Memory, key: usize, action: Action) -> Result<Self> {
        let credential = action.credential(m, DisplayedObjectId::from_addr(key))?;
        Ok(Self { key, action, credential })
    }

    pub(super) fn resolve(m: &Memory, idler: usize, key: usize) -> Option<Self> {
        if !button_visible_and_eligible(m, key, true, false).ok()? {
            return None;
        }
        let action = Action::resolve(idler, key)?;
        Self::capture(m, key, action).ok()
    }

    /// Re-verifies full object identity, host, binding lifetime, scope,
    /// intended change, in-place button fingerprint, visibility, and
    /// eligibility for deferred native dispatch and release.
    pub(super) fn still_bound(&self, m: &Memory) -> Result<bool> {
        let obj = DisplayedObjectId::from_addr(self.key);
        if self.credential.object != obj {
            return Ok(false);
        }
        if !button_visible_and_eligible(m, self.key, true, false)? {
            return Ok(false);
        }
        self.action.still_bound(m, self.key, &self.credential)
    }

    pub(super) fn trace(&self, edge: &str, result: &str) {
        self.action.trace(self.key, edge, result);
    }
}

thread_local! {
    static PANEL_PRESS: RefCell<Option<panels::PanelPress>> = const { RefCell::new(None) };
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
}

pub(in super::super) fn reset() {
    PANEL_PRESS.take();
    PRESS.take();
    super::drag::reset();
}

pub(super) fn sync_ordered() {
    PANEL_PRESS.take();
    PRESS.take();
}

fn apply(m: &Memory, idler: usize, scene: &Scene, press: &Press) -> Result<ApplyOutcome> {
    if !press.still_bound(m)? {
        return Ok(ApplyOutcome::Handled);
    }
    if press.action.receiver_order().is_none() || press.action.is_local_gui() {
        // Local changes can require a fresh candidate walk immediately.
        let outcome = press.action.apply(m, idler, press.credential.press_stamp)?;
        if outcome == ApplyOutcome::Rebuild {
            scene.rebuild(m)?;
        }
        return Ok(outcome);
    }
    let Some(root) = panels::world_executor().active_context().map(|c| c.root()) else { return Ok(ApplyOutcome::Handled) };
    let serial = panels::next_input_serial();
    let retained = press.clone();
    let attempt = |m: &Memory, idler, press: &Press, serial| match press.action.apply_serial(m, idler, press.credential.press_stamp, serial) {
        Ok(ApplyOutcome::Full) => Err(SubmitRefusal::Full),
        Ok(_) => Ok(()),
        Err(error) => {
            log!("ui: button submission failed: {error}");
            Err(SubmitRefusal::Expired)
        }
    };
    let admission = GuiInputs::submit(
        root,
        serial,
        || attempt(m, idler, press, serial),
        move |m, live, serial| {
            if !retained.credential.valid_stamp() {
                return Err(SubmitRefusal::Expired);
            }
            if live == 0 && idler != 0 {
                return Err(SubmitRefusal::Full);
            }
            if live != idler {
                return Err(SubmitRefusal::Expired);
            }
            let Some((manager, layout)) = native::scene(m).map_err(|_| SubmitRefusal::Expired)? else { return Err(SubmitRefusal::Full) };
            let scene = Scene { manager: manager.addr(), scene: layout.addr(), gui_cursor: eu4_harmony_core_render::input::GuiPos::new(0, 0) };
            if !scene.owners(m).is_ok_and(|nodes| nodes.into_iter().any(|node| m.ptr(node + OWNER) == Ok(retained.key))) || retained.still_bound(m) != Ok(true)
            {
                return Err(SubmitRefusal::Expired);
            }
            attempt(m, live, &retained, serial)
        },
    );
    Ok(match admission {
        Err(SubmitRefusal::Full) => ApplyOutcome::Full,
        Ok(Admission::Accepted(()) | Admission::Deferred) | Err(_) => ApplyOutcome::Handled,
    })
}

pub(super) fn held() -> bool {
    PRESS.with_borrow(Option::is_some)
}

fn release(m: &Memory, scene: &Scene, pressed: &Press, over: bool) -> Result<bool> {
    for node in scene.owners(m)? {
        let owner = m.ptr(node + OWNER)?;
        if owner == pressed.key && m.ptr(owner)? == m.at(classes::BUTTON) {
            // Always clear the visual pressed latch (`STATE == 1`), even when
            // canceling a button that became hidden or disabled after press.
            let visible = native::visible_owner(m, owner)?;
            return pointer::press(m, owner, false, over && visible);
        }
    }
    Ok(false)
}

pub(super) fn cancel(m: &Memory, scene: Option<&Scene>, native: &[Press], right: bool) -> Result<()> {
    PANEL_PRESS.take();
    let local = if right { None } else { PRESS.take() };
    if let Some(scene) = scene {
        for pressed in local.iter().chain(native) {
            if right {
                for node in scene.owners(m)? {
                    let owner = m.ptr(node + OWNER)?;
                    if owner == pressed.key && m.ptr(owner)? == m.at(classes::BUTTON) {
                        m.write(owner + pointer::RELEASING, &[0])?;
                        break;
                    }
                }
            }
            release(m, scene, pressed, false)?;
        }
    }
    Ok(())
}

// Both 0x14ea150 (keyboard) and 0x1552800 (mouse) reach this void
// method. Keep the framework's rapid right-click conversion, then
// check the actual receiver immediately before its native handler.
eu4_harmony_core_native::replace_hook! {
    DISPATCH(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        crate::native_gui::button_input(&m, ctx.rcx, ctx.rdx);
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let _pass = GuiPassGuard::enter(&m, None);

        // Keep the admitted order alive while the original receiver runs.
        // Replace::Original would tail-jump after this scope has ended.
        let original = || {
            let call = unsafe { DISPATCH.original::<unsafe extern "C" fn(usize, usize, usize)>() };
            unsafe { call(ctx.rcx, ctx.rdx, ctx.r8) };
        };
        match native_handler(&m, ctx.rcx, ctx.rdx) {
            Ok(Dispatch::Pass) => Replace::Original,
            Ok(Dispatch::ClaimedPress) => {
                original();
                if let Err(error) = claim_press_event(&m, ctx.rdx) {
                    log!("ui: button press capture failed: {error}");
                }
                Replace::Return
            }
            Ok(Dispatch::Reject) => Replace::Return,
            Ok(Dispatch::Receiver(press)) => {
                if let Some(order) = press.action.receiver_order().filter(|_| !press.action.is_local_gui()) {
                    panels::with_admitted_receiver(order.clone(), press.credential, original);
                } else if let Err(error) = apply_local(&m, ctx.rdx, &press) {
                    log!("ui: local button failed: {error}");
                }
                Replace::Return
            }
            Err(error) => {
                log!("ui: button dispatch verification failed: {error}");
                Replace::Return
            }
        }
    }
}

fn claim_press_event(m: &Memory, event: usize) -> Result<()> {
    m.write(event + native::HANDLED, &u16::MAX.to_le_bytes())?;
    eu4_harmony_core_render::drawing::interaction::cancel_map_marquee(m, panels::gui_idler_addr())
}

fn apply_local(m: &Memory, event: usize, press: &Press) -> Result<()> {
    // Navigation may destroy the owner. Release the latch before applying it.
    claim_press_event(m, event)?;
    m.write(press.key + pointer::RELEASING, &[0])?;
    if m.i32(press.key + pointer::STATE)? == 1 {
        m.write(press.key + pointer::STATE, &0i32.to_le_bytes())?;
    }
    press.action.apply(m, panels::gui_idler_addr(), press.credential.press_stamp)?;
    panels::scene_changed();
    Ok(())
}

eu4_harmony_core_native::replace_hook! {
    TOGGLE_DISPATCH(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        if !panels::uses_ordered_inputs() {
            return Replace::Original;
        }
        let _pass = GuiPassGuard::enter(&m, None);
        match toggle_handler(&m, ctx.rcx, ctx.rdx) {
            Ok(ToggleDispatch::Pass) => Replace::Original,
            Ok(ToggleDispatch::Handled) => Replace::Return,
            Err(error) => {
                log!("ui: toggle dispatch verification failed: {error}");
                Replace::Return
            }
        }
    }
}

enum ToggleDispatch {
    Pass,
    Handled,
}

fn or_toggle_mask(m: &Memory, owner: usize, event: usize) -> Result<()> {
    let mask = m.u16(owner + MASK)?;
    let handled = m.u16(event + native::HANDLED)?;
    m.write(event + native::HANDLED, &(handled | mask).to_le_bytes())
}

fn toggle_matches_shortcut(m: &Memory, owner: usize, event: usize) -> Result<bool> {
    let Some(key) = Shortcut::enabled(m, m.ptr(m.at(globals::MANAGER))?, event)? else {
        return Ok(false);
    };
    for offset in [eu4_harmony_core_native::objects::gui::checkbox::KEY, TOGGLE_OTHER_KEY] {
        if m.u32(owner + offset)? == key.key && m.i32(owner + offset + GuiButton::MODIFIER)? == key.modifier {
            return Ok(true);
        }
    }
    Ok(false)
}

fn unwrap_toggle_vslot(m: &Memory, cb: usize, vslot_addr: usize) -> Result<usize> {
    let Some(rva) = vslot_addr.checked_sub(m.base).and_then(|r| u32::try_from(r).ok()) else {
        return Ok(vslot_addr);
    };
    match rva {
        0 | 0x955a0 | 0xe9660 => Ok(0),
        0x474180 | 0x8361f0 | 0x836430 => m.ptr(cb + 0x10),
        0x836410 => m.ptr(cb + 0x18),
        0x474160 | 0x8363f0 => m.ptr(cb + 0x20),
        0x8363d0 => m.ptr(cb + 0x28),
        0x474140 | 0x8363b0 => m.ptr(cb + 0x30),
        0x836390 | 0x8365b0 => m.ptr(cb + 0x38),
        0x474120 | 0x8361d0 | 0x836570 => m.ptr(cb + 0x40),
        0x836530 => m.ptr(cb + 0x48),
        0x474100 | 0x8361b0 | 0x836590 => m.ptr(cb + 0x50),
        0x836510 => m.ptr(cb + 0x58),
        0x4740e0 | 0x836190 => m.ptr(cb + 0x60),
        0x836140 | 0x836550 => m.ptr(cb + 0x70),
        0x836100 | 0x836230 => m.ptr(cb + 0x80),
        0x836160 | 0x836210 => m.ptr(cb + 0x90),
        0x8360e0 => m.ptr(cb + 0xa0),
        0x836120 => m.ptr(cb + 0xd0),
        _ => Ok(vslot_addr),
    }
}

fn toggle_allows_native_passthrough(m: &Memory, owner: usize, idler: usize) -> Result<bool> {
    use eu4_harmony_core_native::{
        layout::NativeObject,
        objects::{gui::classes, InGameIdler},
    };
    if idler != 0 {
        let menu = m.ptr(idler + InGameIdler::MENU)?;
        if menu != 0 && m.u8(menu + eu4_harmony_core_native::objects::GuiWindow::OPEN)? != 0 {
            return Ok(true);
        }
    }
    let Some(button) = GuiButton::from_addr(owner) else { return Ok(false) };
    let list = button.signal().listeners();
    let callbacks = list.read(m, 64)?;
    if callbacks.is_empty() || usize::try_from(list.count(m)?).ok() != Some(callbacks.len()) {
        return Ok(false);
    }
    let mut saw_target = false;
    for callback in callbacks {
        let cb = callback.addr();
        if callback.is_class(m, classes::CALLBACK)? {
            for offset in [0x70, 0x40, 0x10, 0x28, 0x18] {
                let target = m.ptr(cb + offset)?;
                if target != 0 {
                    if target != m.at(MESSAGE_FILTER_TOGGLE) {
                        return Ok(false);
                    }
                    saw_target = true;
                }
            }
        } else {
            for slot in [0x08, 0x10, 0x18, 0x20, 0x30] {
                let target = unwrap_toggle_vslot(m, cb, callback.vslot(m, slot)?)?;
                if target != 0 {
                    if target != m.at(MESSAGE_FILTER_TOGGLE) {
                        return Ok(false);
                    }
                    saw_target = true;
                }
            }
        }
    }
    Ok(saw_target)
}

fn activate_toggle(m: &Memory, owner: usize, event: usize) -> Result<ToggleDispatch> {
    let id = DisplayedObjectId::from_addr(owner);
    let idler = panels::gui_idler_addr();
    if let Some(held) = panels::PanelPress::capture_toggle(id) {
        eu4_harmony_core_render::drawing::interaction::cancel_map_marquee(m, idler)?;
        held.release(m, panels::IdlerId::from_addr(idler))?;
        m.write(owner + TOGGLE_CHANGED, &[1])?;
        m.write(event + native::HANDLED, &u16::MAX.to_le_bytes())?;
        panels::scene_changed();
        return Ok(ToggleDispatch::Handled);
    }
    if let Some(action) = Action::resolve(idler, owner) {
        eu4_harmony_core_render::drawing::interaction::cancel_map_marquee(m, idler)?;
        let press = Press::capture(m, owner, action)?;
        if let Some((manager, layout)) = native::scene(m)? {
            let scene = Scene { manager: manager.addr(), scene: layout.addr(), gui_cursor: eu4_harmony_core_render::input::GuiPos::new(0, 0) };
            let _ = apply(m, idler, &scene, &press)?;
        } else if press.action.receiver_order().is_none() || press.action.is_local_gui() {
            press.action.apply(m, idler, press.credential.press_stamp)?;
        }
        m.write(owner + TOGGLE_CHANGED, &[1])?;
        m.write(event + native::HANDLED, &u16::MAX.to_le_bytes())?;
        panels::scene_changed();
        return Ok(ToggleDispatch::Handled);
    }
    if toggle_allows_native_passthrough(m, owner, idler)? {
        return Ok(ToggleDispatch::Pass);
    }
    eu4_harmony_core_native::probes::thread_boundary_unbound(|| {
        if !panels::uses_ordered_inputs() {
            return None;
        }
        crate::native_gui::element_name(m, GuiButton::from_addr(owner)?).ok()
    });
    m.write(owner + TOGGLE_CHANGED, &[1])?;
    or_toggle_mask(m, owner, event)?;
    Ok(ToggleDispatch::Handled)
}

fn toggle_handler(m: &Memory, owner: usize, event: usize) -> Result<ToggleDispatch> {
    if m.u8(owner + eu4_harmony_core_native::objects::gui::checkbox::ENABLED)? == 0 || m.u8(owner + TOGGLE_ACTIVE)? == 0 {
        return Ok(ToggleDispatch::Handled);
    }
    let device = m.u32(event + MouseInput::DEVICE)?;
    if device != MouseInput::MOUSE {
        if device == 3 {
            or_toggle_mask(m, owner, event)?;
            return Ok(ToggleDispatch::Handled);
        }
        if device != 1 || !toggle_matches_shortcut(m, owner, event)? {
            return Ok(ToggleDispatch::Handled);
        }
        return activate_toggle(m, owner, event);
    }
    if m.u8(owner + TOGGLE_HIT)? == 0 {
        return Ok(ToggleDispatch::Handled);
    }
    let kind = m.u32(event + MouseInput::KIND)?;
    let button = m.u32(event + MouseInput::BUTTON)?;
    if kind == MouseInput::PRESSED {
        if button == 1 {
            return activate_toggle(m, owner, event);
        }
        if button == MouseInput::RIGHT {
            let id = DisplayedObjectId::from_addr(owner);
            let idler = panels::gui_idler_addr();
            if panels::PanelPress::capture_toggle(id).is_none() && Action::resolve(idler, owner).is_none() && toggle_allows_native_passthrough(m, owner, idler)?
            {
                return Ok(ToggleDispatch::Pass);
            }
            m.write(owner + TOGGLE_CHANGED, &[1])?;
            or_toggle_mask(m, owner, event)?;
            return Ok(ToggleDispatch::Handled);
        }
    }
    if button != 4 {
        or_toggle_mask(m, owner, event)?;
    }
    Ok(ToggleDispatch::Handled)
}

enum Dispatch {
    Pass,
    ClaimedPress,
    Reject,
    Receiver(Box<Press>),
}

#[cfg(test)]
pub(super) fn native_allowed(m: &Memory, owner: usize, event: usize) -> Result<bool> {
    Ok(!matches!(native_handler(m, owner, event)?, Dispatch::Reject))
}

fn native_handler(m: &Memory, owner: usize, event: usize) -> Result<Dispatch> {
    let device = m.u32(event + MouseInput::DEVICE)?;
    // The reverse scene walk visits every button, even for unrelated keys.
    if device == 1 && !Shortcut::activates(m, owner, event)? {
        return Ok(Dispatch::Pass);
    }
    let reserved = super::events::reserved(owner, event);
    let kind = if device == MouseInput::MOUSE { m.u32(event + MouseInput::KIND)? } else { 0 };
    let release_edge = kind == 4;
    let secondary = release_edge && m.u32(event + MouseInput::BUTTON)? == MouseInput::RIGHT;
    let primary = (release_edge || kind == MouseInput::DOUBLE)
        && m.u32(event + MouseInput::BUTTON)? == 1
        && (release_edge || m.u8(owner + GuiButton::DOUBLE_CLICK)? != 0);
    let activates = device == 1 || primary;
    let held = if secondary {
        super::events::native_press(owner, true)
    } else if primary {
        PRESS.with_borrow(|p| p.as_ref().filter(|p| p.key == owner).cloned()).or_else(|| super::events::native_press(owner, false))
    } else {
        None
    };
    let down = kind == MouseInput::PRESSED && matches!(m.u32(event + MouseInput::BUTTON)?, 1 | 2);
    if !down && !activates && held.is_none() && reserved.is_none() {
        return Ok(Dispatch::Pass);
    }
    let object = DisplayedObjectId::from_addr(owner);
    let missing = panels::scripted::missing_scripted_button_snapshot(object);
    if missing && !activates {
        return Ok(Dispatch::Pass);
    }
    // Native input can restore the old binding after the release has
    // already been reserved for a different row. Require both edges.
    let direct = if !missing && held.is_none() && reserved.is_none() && (down || activates) {
        let action = Action::resolve(panels::gui_idler_addr(), owner);
        action.map(|action| Press::capture(m, owner, action)).transpose()?
    } else {
        None
    };
    let pressed = held.as_ref().or(reserved.as_ref()).or(direct.as_ref());
    if activates && pressed.is_none() && !panels::owns_passthrough_button(object) && !crate::native_gui::has_active_subscription(owner) {
        eu4_harmony_core_native::probes::thread_boundary_unbound(|| {
            if !panels::uses_ordered_inputs() {
                return None;
            }
            crate::native_gui::element_name(m, GuiButton::from_addr(owner)?).ok()
        });
    }
    let valid = if missing || (release_edge && direct.is_some()) {
        Ok(false)
    } else if let Some(press) = pressed {
        let check = input_lifetime();
        let valid = if reserved.as_ref().is_some_and(|release| release != press) { Ok(false) } else { press.still_bound(m) };
        check()?;
        press.trace(if release_edge { "release" } else { "dispatch" }, if matches!(valid, Ok(true)) { "checked" } else { "rebound" });
        valid
    } else {
        return Ok(Dispatch::Pass);
    };
    if matches!(valid, Ok(true)) {
        if let Some(press) = pressed.filter(|_| activates) {
            return Ok(Dispatch::Receiver(Box::new(press.clone())));
        }
        if let Some(press) = direct.filter(|_| down) {
            super::events::remember_press(event, press);
        }
        return Ok(if down { Dispatch::ClaimedPress } else { Dispatch::Pass });
    }
    // 0x1593c80 uses state 1 for the left release. The right
    // release tests its separate latch at 0x1592e44.
    if release_edge && m.ptr(owner)? == m.at(classes::BUTTON) {
        if secondary {
            m.write(owner + pointer::RELEASING, &[0])?;
        }
        if m.i32(owner + pointer::STATE)? == 1 {
            m.write(owner + pointer::STATE, &0i32.to_le_bytes())?;
        }
    }
    m.write(event + native::HANDLED, &u16::MAX.to_le_bytes())?;
    valid.map(|_| Dispatch::Reject)
}

pub(in super::super) fn native_end(m: &Memory, event: usize) -> Result<()> {
    if m.u32(event + MouseInput::DEVICE)? == MouseInput::MOUSE {
        let button = m.u32(event + MouseInput::BUTTON)?;
        let kind = m.u32(event + MouseInput::KIND)?;
        if matches!(kind, 3..=5) && matches!(button, 1 | 2) {
            if button == 1 {
                PRESS.take();
            }
            super::events::native_edge(event, kind, button == MouseInput::RIGHT);
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Shortcut {
    key: u32,
    modifier: i32,
}

impl Shortcut {
    fn enabled(m: &Memory, manager: usize, event: usize) -> Result<Option<Self>> {
        let key = m.u32(event)?;
        let modifier = m.i32(event + MODIFIER)?;
        if key == 0 || modifier == -1 || manager == 0 || m.u8(manager + ENABLE_SHORTCUTS)? == 0 {
            return Ok(None);
        }
        Ok(Some(Self { key, modifier }))
    }

    fn read(m: &Memory, manager: usize, event: usize) -> Result<Option<Self>> {
        // 0x1560b60 excludes the console binding before shortcut matching.
        let Some(key) = Self::enabled(m, manager, event)? else { return Ok(None) };
        Ok((!(key.modifier == 3 && key.key == 0x63) && m.u32(event + SCAN)? != 0x35).then_some(key))
    }

    fn activates(m: &Memory, owner: usize, event: usize) -> Result<bool> {
        let Some(key) = Self::enabled(m, m.ptr(m.at(globals::MANAGER))?, event)? else { return Ok(false) };
        if !key.matches(m, owner)?
            || m.u8(owner + pointer::DISABLED)? != 0
            || m.i32(owner + pointer::STATE)? == 3
            || (m.u8(owner + LEFT)? == 0 && m.u8(owner + GuiButton::RIGHT_CLICK)? == 0)
        {
            return Ok(false);
        }
        let parent = m.ptr(owner + prefix::BUTTON_PARENT)?;
        Ok(parent == 0 || m.call(m.vslot(parent, 0x270)?, &[parent])? as u8 != 0)
    }

    fn matches(self, m: &Memory, owner: usize) -> Result<bool> {
        for offset in [GuiButton::KEY, OTHER_KEY] {
            if m.u32(owner + offset)? == self.key && m.i32(owner + offset + GuiButton::MODIFIER)? == self.modifier {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

pub(super) fn available(m: &Memory, manager: usize) -> Result<bool> {
    Ok(m.u8(manager + CAPTURE)? == 0 || m.ptr(manager + CAPTURE_TARGET)? == 0)
}

#[derive(PartialEq, Eq, Debug)]
enum Route {
    Pass,
    Native,
    Button,
}

fn route(m: &Memory, owner: usize, hit: bool, shortcut: Option<Shortcut>) -> Result<Route> {
    if shortcut.is_none() && m.vslot(owner, scroll::DISPATCH)? != m.at(ELEMENT_INPUT) {
        return Ok(Route::Native);
    }
    let handler = m.vslot(owner, GuiElement::INPUT)?;
    if handler == m.at(NO_OP) || handler == m.at(scroll::LIST_WHEEL) || handler == m.at(scroll::TEXT_WHEEL) {
        return Ok(Route::Pass);
    }
    if handler == m.at(prefix::WINDOW_INPUT) {
        return Ok(if prefix::uncaptured(m, owner)? { Route::Pass } else { Route::Native });
    }
    if handler == m.at(prefix::EDIT_INPUT) && shortcut.is_some() && m.u8(owner + GuiEditBox::FOCUSED)? == 0 {
        return Ok(Route::Pass);
    }
    if handler == m.at(prefix::BACKGROUND_INPUT) && shortcut.is_some() && m.i32(owner + pointer::STATE)? != 4 {
        return Ok(Route::Pass);
    }
    if handler == m.at(BUTTON_INPUT) {
        let parent = m.ptr(owner + prefix::BUTTON_PARENT)?;
        if parent != 0 {
            let gate = m.vslot(parent, 0x270)?;
            if gate == m.at(0x11483a0usize) {
                if !panels::visible(m.ptr(parent + OWNER)?).unwrap_or(m.u8(parent + native::CHILDREN_SHOWN)? != 0) {
                    return Ok(Route::Pass);
                }
            } else if gate != m.at(YES) {
                return Ok(Route::Native);
            }
        }
        if m.u8(owner + pointer::DISABLED)? != 0 || m.u8(owner + BUTTON_PROHIBIT_SHOW)? != 0 {
            return Ok(Route::Pass);
        }
    } else if handler != m.at(prefix::BASE_INPUT) {
        return Ok(Route::Native);
    }
    if m.ptr(owner + prefix::INPUT_FILTER)? != 0 || m.vslot(owner, prefix::STATE_SLOT)? != m.at(prefix::STATE_METHOD) {
        return Ok(Route::Native);
    }
    let mask = m.u16(owner + MASK)?;
    if m.i32(owner + pointer::STATE)? == 3 {
        if shortcut.is_none() || m.u32(owner + prefix::DISABLED_CAPTURE)? & 1 != 0 {
            return Ok(Route::Native);
        }
    } else if hit {
        let left = m.u8(owner + LEFT)? != 0;
        if !left && m.u8(owner + GuiButton::RIGHT_CLICK)? == 0 {
            return Ok(Route::Pass);
        }
        if match shortcut {
            Some(key) => key.matches(m, owner)?,
            None => left,
        } {
            return Ok(if mask & 1 != 0 && panels::mounts_button_shortcut_method(m, DisplayedObjectId::from_addr(owner))? {
                Route::Button
            } else {
                Route::Native
            });
        }
    }
    Ok(if mask == 0 || prefix::uncaptured(m, owner)? { Route::Pass } else { Route::Native })
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Target {
    pub(super) node: usize,
    pub(super) owner: usize,
}

// A native filter may consume a shortcut or let it reach a later button.
// Local dispatch stops at that uncertainty. Handoff keeps the ordered
// candidate chain so neither a filter nor its successor can change identity.
fn shortcuts(m: &Memory, scene: &Scene, key: Shortcut, mut visit: impl FnMut(Target, Route) -> bool) -> Result<()> {
    for node in scene.owners(m)?.into_iter().rev() {
        let owner = m.ptr(node + OWNER)?;
        if owner == 0 || !native::visible_owner(m, owner)? || m.u8(owner + KEYBOARD)? == 0 {
            continue;
        }
        let target = Target { node, owner };
        let route = route(m, owner, true, Some(key))?;
        if route != Route::Pass && !visit(target, route) {
            break;
        }
    }
    Ok(())
}

fn target(m: &Memory, scene: &Scene, shortcut: Option<Shortcut>) -> Result<Option<usize>> {
    if let Some(key) = shortcut {
        let mut first = None;
        shortcuts(m, scene, key, |target, route| {
            first = (route == Route::Button).then_some(target.owner);
            false
        })?;
        return Ok(first);
    }
    native::move_cursor(m, scene.scene, scene.gui_cursor)?;
    let Some(candidates) = pointer::candidates(m, scene)? else { return Ok(None) };
    for candidate in candidates {
        match route(m, candidate.owner, candidate.hit, None)? {
            Route::Pass => {}
            Route::Native => return Ok(None),
            Route::Button => return Ok(Some(candidate.owner)),
        }
    }
    Ok(None)
}

pub(super) enum Input {
    Press,
    Release,
    Key(usize),
}

/// Resolve the actual hit on each edge. Never dereference the old button
/// address on release. A moved or rebound row still consumes that edge.
pub(super) fn panel_edge(m: &Memory, idler: usize, owners: &[pointer::Candidate], press: bool, right: bool) -> Result<bool> {
    let mut target = None;
    let mut toggle = false;
    for candidate in owners {
        if !candidate.hit || !candidate.takes_pointer {
            continue;
        }
        let owner = candidate.owner;
        if !right {
            if let Some(row) = panels::PanelPress::missionary_row(DisplayedObjectId::from_addr(owner)) {
                target = Some(row.addr());
                break;
            }
        }
        if !right && m.ptr(owner)? == m.at(classes::TOGGLE) {
            if m.u8(owner + eu4_harmony_core_native::objects::gui::checkbox::ENABLED)? != 0 && m.u8(owner + TOGGLE_ACTIVE)? != 0 {
                target = Some(owner);
                toggle = true;
            }
            break;
        }
        if m.ptr(owner)? == m.at(classes::BUTTON) {
            if button_visible_and_eligible(m, owner, true, !right)? && (!right || m.u8(owner + GuiButton::RIGHT_CLICK)? != 0) {
                target = Some(owner);
            }
            break;
        }
        if route(m, owner, true, None)? != Route::Pass {
            break;
        }
    }
    if press {
        let held = target.map(DisplayedObjectId::from_addr).and_then(|button| {
            if toggle {
                panels::PanelPress::capture_toggle(button)
            } else {
                panels::PanelPress::capture(button, right)
            }
        });
        let captured = held.is_some();
        PANEL_PRESS.set(held);
        return Ok(captured);
    }
    let Some(held) = PANEL_PRESS.take() else { return Ok(false) };
    if target.is_some_and(|button| held.matches(DisplayedObjectId::from_addr(button), right)) {
        held.release(m, panels::IdlerId::from_addr(idler))?;
    }
    Ok(true)
}

pub(super) fn native_escape(m: &Memory, scene: &Scene, event: usize) -> Result<bool> {
    let focus = m.ptr(scene.manager + super::FOCUS)?;
    Ok(!available(m, scene.manager)?
        || (focus != 0 && m.u8(focus + GuiElement::VISIBLE)? != 0)
        || m.ptr(scene.manager + GuiManager::FOCUSED_LISTENER)? != 0
        || !shortcut_targets(m, scene, event)?.is_empty())
}

pub(super) fn shortcut_targets(m: &Memory, scene: &Scene, event: usize) -> Result<Vec<Target>> {
    let mut targets = Vec::new();
    if !scene.allows_input(m)? || !available(m, scene.manager)? {
        return Ok(targets);
    }
    let Some(shortcut) = Shortcut::read(m, scene.manager, event)? else { return Ok(targets) };
    let focus = m.ptr(scene.manager + super::FOCUS)?;
    if focus != 0 && m.u8(focus + GuiElement::VISIBLE)? != 0 {
        targets.push(Target { owner: focus, node: 0 });
    }
    // A receiver can clear the click's taken flag. Keep all later
    // matches for native handoff, preserving traversal order.
    shortcuts(m, scene, shortcut, |candidate, _| {
        targets.push(candidate);
        true
    })?;
    Ok(targets)
}

pub(super) fn hover(m: &Memory, idler: usize, scene: &Scene) -> Result<bool> {
    let Some(owner) = target(m, scene, None)? else { return Ok(false) };
    Ok(Action::resolve(idler, owner).as_ref().is_some_and(Action::local))
}

pub(super) fn dispatch(m: &Memory, idler: usize, scene: &Scene, input: Input, consume: impl FnOnce() -> Result<()>) -> Result<bool> {
    // 0x205ef4 enables this notification at startup. 0x14ea3d0 and
    // 0x14ea150 set the same flag without consuming the input. Leave a
    // missing singleton to its native constructor on the ordinary pass.
    let notify = match input {
        Input::Press => false,
        Input::Release => true,
        Input::Key(event) => m.u32(event)? == 0x1b && m.i32(event + MODIFIER)? == 0,
    };
    let mut state = 0;
    if notify && m.u8(m.at(SECONDARY_INPUT))? != 0 {
        state = m.ptr(m.at(SECONDARY_STATE))?;
        if state == 0 {
            return Ok(false);
        }
    }
    dispatch_with(
        m,
        scene,
        input,
        |owner| Ok(Action::resolve(idler, owner).filter(Action::local)),
        || {
            if state != 0 {
                m.write(state + RELEASED, &[1])?;
            }
            consume()
        },
        |press| apply(m, idler, scene, press),
    )
}

fn dispatch_with(
    m: &Memory,
    scene: &Scene,
    input: Input,
    resolve: impl FnOnce(usize) -> Result<Option<Action>>,
    consume: impl FnOnce() -> Result<()>,
    apply: impl FnOnce(&Press) -> Result<ApplyOutcome>,
) -> Result<bool> {
    let shortcut = match input {
        _ if held() != matches!(input, Input::Release) => return Ok(false),
        Input::Key(event) => {
            let Some(key) = Shortcut::read(m, scene.manager, event)? else { return Ok(false) };
            Some(key)
        }
        _ => None,
    };
    let target = target(m, scene, shortcut)?;
    let binding = match target {
        Some(key) => match resolve(key)? {
            Some(action) => Some(Press::capture(m, key, action)?),
            None => None,
        },
        None => None,
    };
    if binding.is_none() {
        super::trace(format_args!("no independent binding for target {target:x?}"));
    }
    let action = match input {
        Input::Press => {
            let Some(press) = binding else { return Ok(false) };
            if !press.credential.valid_stamp() || !button_visible_and_eligible(m, press.key, true, true)? {
                return Ok(false);
            }
            if !pointer::press(m, press.key, true, true)? {
                return Ok(false);
            }
            press.trace("press", "local");
            PRESS.replace(Some(press));
            None
        }
        Input::Release => {
            let Some(press) = PRESS.with_borrow(Clone::clone) else { return Ok(false) };
            // The press address may already have been freed. Only read it
            // after the fresh hit and its credential confirm the binding.
            let same_credential = binding.as_ref() == Some(&press) && press.credential.valid_stamp() && button_visible_and_eligible(m, press.key, true, true)?;
            if same_credential && press.action.receiver_order().is_some() && !press.action.is_local_gui() {
                let can_release = scene.owners(m)?.into_iter().any(|node| m.ptr(node + OWNER) == Ok(press.key))
                    && m.ptr(press.key)? == m.at(classes::BUTTON)
                    && m.i32(press.key + pointer::STATE)? == 1;
                if can_release && apply(&press)? == ApplyOutcome::Full {
                    return Ok(false);
                }
                PRESS.take();
                let released_picture = release(m, scene, &press, can_release)?;
                press.trace("release", if released_picture { "local" } else { "cancelled" });
                consume()?;
                return Ok(true);
            }
            PRESS.take();
            let released_picture = release(m, scene, &press, same_credential)?;
            let send = released_picture && same_credential;
            press.trace("release", if send { "local" } else { "cancelled" });
            send.then_some(press)
        }
        Input::Key(_) => {
            let Some(binding) = binding else { return Ok(false) };
            if !binding.credential.valid_stamp() || !button_visible_and_eligible(m, binding.key, true, false)? || m.u8(binding.key + KEYBOARD)? == 0 {
                return Ok(false);
            }
            binding.trace("shortcut", "local");
            // A shortcut has no pressed picture to release. Only remove the
            // event node once the actual submission has had its turn.
            if apply(&binding)? == ApplyOutcome::Full {
                return Ok(false);
            }
            consume()?;
            return Ok(true);
        }
    };
    consume()?;
    if let Some(press) = action {
        if press.credential.valid_stamp() && apply(&press)? == ApplyOutcome::Full {
            eu4_harmony_core_base::log_once!("ui: GUI input queue full");
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
