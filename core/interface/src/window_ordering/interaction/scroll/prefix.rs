//! Prove that a foreground candidate leaves a mouse wheel event untouched.
//! Even candidates without hover can intercept it. Never invoke a listener
//! to find out: an unrecognized path leaves the whole event for the game.
use super::super::{
    native::WAS_HIT,
    pointer::{DISABLED, STATE},
};
use crate::native_gui::BUTTON_INPUT;
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::functions::{NO, NO_OP, YES},
        list, GuiButton, GuiElement, GuiSignal,
    },
    points::Point,
};

pub(in super::super) const BASE_INPUT: usize = 0x1592bd0;
pub(in super::super) const BACKGROUND_INPUT: usize = 0x1571570;
pub(in super::super) const EDIT_INPUT: usize = 0x1534190;
pub(in super::super) const WINDOW_INPUT: usize = 0x1546a50;
const WINDOW_WHEEL: usize = 0x108;
const CAPTURE_METHOD: usize = 0x15529a0;
const CAPTURE_SLOT: usize = 0x18;
const CAPTURE: usize = 0x8c;
pub(in super::super) const STATE_METHOD: usize = 0x1148250;
pub(in super::super) const STATE_SLOT: usize = 0x258;
pub(in super::super) const DISABLED_CAPTURE: usize = 0x12c;
pub(in super::super) const INPUT_FILTER: usize = GuiButton::INPUT_FILTER;
pub(in super::super) const BUTTON_PARENT: usize = 0x228;
const WHEEL_WITH_SENDER: usize = 0x78;
const WHEEL: usize = 0x80;
const FORWARD_WITH_SENDER: usize = 0x836080;
const FORWARD: usize = 0x8360b0;
const TARGET_WITH_SENDER: usize = 0xc0;
const TARGET: usize = 0xb0;
const CALLBACK_WITH_SENDER: usize = 0x8364d0;
const CALLBACK: usize = 0x8364f0;
const FUNCTION_WITH_SENDER: usize = 0x68;
const FUNCTION: usize = 0x60;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(BASE_INPUT, "48 89 74 24 18 57 48 83 ec 40 80 b9 c5 00 00 00 00", "base button input"),
        Point::keep(BACKGROUND_INPUT, "48 89 5c 24 18 48 89 6c 24 20 41 56 48 83 ec 30 83 7a 50 00", "background mouse input"),
        Point::keep(EDIT_INPUT, "48 89 5c 24 10 57 48 83 ec 20 80 b9 61 02 00 00 00", "edit box mouse input"),
        Point::keep(0x1546a6cusize, "80 b9 08 01 00 00 00", "window wheel subscription").uses(&[WINDOW_WHEEL]),
        Point::keep(0x1592fcbusize, "ff 50 18", "button input capture check").uses(&[CAPTURE_SLOT]),
        Point::keep(CAPTURE_METHOD, "0f b6 81 8c 00 00 00 c3", "element input capture").uses(&[CAPTURE]),
        Point::keep(0x1592c2dusize, "ff 90 58 02 00 00", "button state check").uses(&[STATE_SLOT]),
        Point::keep(STATE_METHOD, "8b 81 24 01 00 00 c3", "button input state").uses(&[STATE]),
        Point::keep(0x1592c7dusize, "8b 87 2c 01 00 00", "disabled button input mask").uses(&[DISABLED_CAPTURE]),
        Point::keep(0x1592bfdusize, "48 8b 8f 40 01 00 00", "button input filter").uses(&[INPUT_FILTER]),
        Point::keep(0x15aefd5usize, "48 8b 89 28 02 00 00", "button input parent").uses(&[BUTTON_PARENT]),
        Point::keep(0x15717d2usize, "41 0f b6 86 aa 00 00 00", "background previous hover").uses(&[WAS_HIT]),
        Point::keep(0x159361fusize, "48 8b 49 20", "direct wheel listener").uses(&[GuiSignal::AFTER_LISTENERS]),
        Point::keep(0x15936c3usize, "48 ff 60 78", "wheel listener with sender").uses(&[WHEEL_WITH_SENDER]),
        Point::keep(0x1593635usize, "48 ff a0 80 00 00 00", "wheel listener").uses(&[WHEEL]),
        Point::keep(FORWARD_WITH_SENDER, "48 83 ec 28 4c 8b 89 c0 00 00 00 48 8b c1 4d 85 c9 74 15", "wheel delegate with sender").uses(&[TARGET_WITH_SENDER]),
        Point::keep(FORWARD, "48 83 ec 28 4c 8b 81 b0 00 00 00 48 8b c1 4d 85 c0 74 15", "wheel delegate").uses(&[TARGET]),
        Point::keep(
            CALLBACK_WITH_SENDER,
            "48 83 ec 28 48 8b 41 68 48 85 c0 74 0d 48 8b 49 08 ff d0 b0 01 48 83 c4 28 c3 48 83 c4 28 c3",
            "wheel callback with sender",
        )
        .uses(&[FUNCTION_WITH_SENDER]),
        Point::keep(CALLBACK, "48 83 ec 28 48 8b 41 60 48 85 c0 74 0d 48 8b 49 08 ff d0 b0 01 48 83 c4 28 c3 48 83 c4 28 c3", "wheel callback")
            .uses(&[FUNCTION]),
    ]
}

/// 0x1593610 and 0x1593690 each prefer a direct listener over the chain.
/// Both signals must be inert, irrespective of which the handler sends first.
fn inert(m: &Memory, listener: usize) -> Result<bool> {
    let plain = m.vslot(listener, WHEEL)?;
    let with_sender = m.vslot(listener, WHEEL_WITH_SENDER)?;
    // The two callback methods load the function into RAX before the
    // null check. An empty slot thus returns false in AL.
    let plain_idle =
        plain == m.at(NO) || (plain == m.at(FORWARD) && m.ptr(listener + TARGET)? == 0) || (plain == m.at(CALLBACK) && m.ptr(listener + FUNCTION)? == 0);
    Ok(plain_idle
        && (with_sender == m.at(NO)
            || (with_sender == m.at(FORWARD_WITH_SENDER) && m.ptr(listener + TARGET_WITH_SENDER)? == 0)
            || (with_sender == m.at(CALLBACK_WITH_SENDER) && m.ptr(listener + FUNCTION_WITH_SENDER)? == 0)))
}

fn silent_wheel(m: &Memory, owner: usize) -> Result<bool> {
    let signal = owner + GuiButton::SIGNAL;
    let direct = m.ptr(signal + GuiSignal::AFTER_LISTENERS)?;
    if direct != 0 {
        return inert(m, direct);
    }
    let mut node = m.ptr(signal + GuiSignal::LISTENERS + list::HEAD)?;
    // Reject long or cyclic chains without allocating during dispatch.
    for _ in 0..64 {
        if node == 0 {
            return Ok(true);
        }
        if !inert(m, m.ptr(node + list::ITEM)?)? {
            return Ok(false);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(node == 0)
}

pub(in super::super) fn uncaptured(m: &Memory, owner: usize) -> Result<bool> {
    Ok(m.vslot(owner, CAPTURE_SLOT)? == m.at(CAPTURE_METHOD) && m.u8(owner + CAPTURE)? == 0)
}

fn ordinary_parent(m: &Memory, owner: usize) -> Result<bool> {
    let parent = m.ptr(owner + BUTTON_PARENT)?;
    if parent == 0 {
        return Ok(true);
    }
    let gate = m.vslot(parent, 0x270)?;
    Ok(gate == m.at(YES) || gate == m.at(0x11483a0usize))
}

/// A motion node remains queued for the game, including any native mask
/// and map handling. Postpone it only for a settled hit with no callback.
pub(in super::super) fn quiet_motion(m: &Memory, owner: usize) -> Result<bool> {
    if m.vslot(owner, super::DISPATCH)? != m.at(super::ELEMENT_INPUT) {
        return Ok(false);
    }
    let input = m.vslot(owner, GuiElement::INPUT)?;
    if input == m.at(NO_OP) || input == m.at(super::LIST_WHEEL) || input == m.at(super::TEXT_WHEEL) {
        return Ok(true);
    }
    if input == m.at(WINDOW_INPUT) {
        return Ok(m.vslot(owner, CAPTURE_SLOT)? == m.at(CAPTURE_METHOD));
    }
    if input != m.at(BUTTON_INPUT) && input != m.at(BASE_INPUT) && input != m.at(BACKGROUND_INPUT) {
        return Ok(false);
    }
    if m.vslot(owner, STATE_SLOT)? != m.at(STATE_METHOD) || !matches!(m.i32(owner + STATE)?, 0 | 2) {
        return Ok(false);
    }
    if input == m.at(BACKGROUND_INPUT) {
        // The caller has compared the old and new hit bits.
        return Ok(true);
    }
    // The base button calls its input filter before checking event kind.
    Ok(m.ptr(owner + INPUT_FILTER)? == 0
        && m.vslot(owner, CAPTURE_SLOT)? == m.at(CAPTURE_METHOD)
        && (input != m.at(BUTTON_INPUT) || ordinary_parent(m, owner)?))
}

pub(super) fn passes(m: &Memory, owner: usize, hit: bool) -> Result<bool> {
    let input = m.vslot(owner, GuiElement::INPUT)?;
    if input == m.at(NO_OP) || input == m.at(EDIT_INPUT) || input == m.at(eu4_harmony_core_render::drawing::interaction::MINIMAP_INPUT) {
        // Edit boxes and the minimap only handle the left mouse button.
        return Ok(true);
    }
    if input == m.at(WINDOW_INPUT) {
        return Ok(m.u8(owner + WINDOW_WHEEL)? == 0 && uncaptured(m, owner)?);
    }
    if input == m.at(BUTTON_INPUT) {
        if !ordinary_parent(m, owner)? {
            return Ok(false);
        }
        if m.u8(owner + DISABLED)? != 0 {
            return Ok(true);
        }
    } else if input != m.at(BASE_INPUT) && input != m.at(BACKGROUND_INPUT) {
        return Ok(false);
    }
    if m.vslot(owner, STATE_SLOT)? != m.at(STATE_METHOD) {
        return Ok(false);
    }
    let state = m.i32(owner + STATE)?;
    if input == m.at(BACKGROUND_INPUT) {
        // Hover transitions can play sounds and call listeners, and an
        // active drag can end even when the cursor is outside the window.
        if state == 4 || hit != (m.u8(owner + WAS_HIT)? != 0) {
            return Ok(false);
        }
    } else {
        if m.ptr(owner + INPUT_FILTER)? != 0 || !uncaptured(m, owner)? {
            return Ok(false);
        }
        if state == 3 {
            return Ok(m.u32(owner + DISABLED_CAPTURE)? & 2 == 0);
        }
    }
    Ok(!hit || silent_wheel(m, owner)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eu4_harmony_core_native::test_image::Object;

    const M: Memory = Memory { base: 0x140000000 };

    fn candidate(input: usize) -> Object {
        let methods = Object::new(STATE_SLOT + 8)
            .u64(GuiElement::INPUT, M.at(input) as u64)
            .u64(CAPTURE_SLOT, M.at(CAPTURE_METHOD) as u64)
            .u64(STATE_SLOT, M.at(STATE_METHOD) as u64);
        Object::new(DISABLED + 1).points_to(0, methods)
    }

    fn delegate() -> Object {
        let methods = Object::new(WHEEL + 8).u64(WHEEL_WITH_SENDER, M.at(FORWARD_WITH_SENDER) as u64).u64(WHEEL, M.at(FORWARD) as u64);
        Object::new(TARGET_WITH_SENDER + 8).points_to(0, methods)
    }

    #[test]
    fn the_minimap_passes_the_wheel_even_at_a_qualified_hit() {
        let owner = candidate(eu4_harmony_core_render::drawing::interaction::MINIMAP_INPUT.rva());
        assert!(passes(&M, owner.at(), true).unwrap());
    }

    #[test]
    fn a_click_callback_is_transparent_only_with_both_wheel_functions_empty() {
        let methods = Object::new(WHEEL + 8).u64(WHEEL_WITH_SENDER, M.at(CALLBACK_WITH_SENDER) as u64).u64(WHEEL, M.at(CALLBACK) as u64);
        let listener = Object::new(FUNCTION_WITH_SENDER + 8).points_to(0, methods);
        let address = listener.at();
        let button = candidate(BUTTON_INPUT).points_to(GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS, listener);
        assert!(passes(&M, button.at(), true).unwrap());
        for field in [FUNCTION, FUNCTION_WITH_SENDER] {
            M.write(address + field, &1usize.to_le_bytes()).unwrap();
            assert!(!passes(&M, button.at(), true).unwrap());
            M.write(address + field, &0usize.to_le_bytes()).unwrap();
        }
    }

    #[test]
    fn a_row_button_passes_only_when_all_wheel_delegates_are_empty() {
        for target in [TARGET, TARGET_WITH_SENDER] {
            let last = delegate();
            let address = last.at();
            let row = candidate(BUTTON_INPUT)
                .points_to(BUTTON_PARENT, Object::new(8).points_to(0, Object::new(0x278).u64(0x270, M.at(0x11483a0usize) as u64)))
                .list(GuiButton::SIGNAL + GuiSignal::LISTENERS, vec![(delegate(), false), (last, false)]);
            assert!(passes(&M, row.at(), true).unwrap());
            M.write(address + target, &1usize.to_le_bytes()).unwrap();
            assert!(!passes(&M, row.at(), true).unwrap());
            assert!(passes(&M, row.at(), false).unwrap());
        }
    }

    #[test]
    fn a_direct_listener_replaces_the_chain_and_unknown_methods_block_dispatch() {
        let direct = delegate();
        let table = M.ptr(direct.at()).unwrap();
        let owner = candidate(BASE_INPUT)
            .list(GuiButton::SIGNAL + GuiSignal::LISTENERS, vec![(delegate().u64(TARGET, 1), false)])
            .points_to(GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS, direct);
        assert!(passes(&M, owner.at(), true).unwrap());
        M.write(table + WHEEL, &M.at(YES).to_le_bytes()).unwrap();
        assert!(!passes(&M, owner.at(), true).unwrap());
    }

    #[test]
    fn capture_and_mouse_filters_can_run_without_hover() {
        let button = candidate(BUTTON_INPUT);
        for field in [CAPTURE, INPUT_FILTER] {
            button.set(field, &[1]);
            assert!(!passes(&M, button.at(), false).unwrap());
            button.set(field, &[0]);
        }
        let disabled = button.i32(STATE, 3).u32(DISABLED_CAPTURE, 2);
        assert!(!passes(&M, disabled.at(), false).unwrap());
        let window = candidate(WINDOW_INPUT).u8(WINDOW_WHEEL, 1);
        assert!(!passes(&M, window.at(), false).unwrap());
    }

    #[test]
    fn a_background_hover_transition_or_active_drag_needs_native_dispatch() {
        let background = candidate(BACKGROUND_INPUT).u8(WAS_HIT, 1);
        assert!(passes(&M, background.at(), true).unwrap());
        assert!(!passes(&M, background.at(), false).unwrap());
        let dragging = background.i32(STATE, 4);
        assert!(!passes(&M, dragging.at(), true).unwrap());
    }
}
