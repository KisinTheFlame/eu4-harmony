//! Resolve a click against the live GUI, then use the checked binding in
//! place of the signal. No native callbacks run inside the candidate walk.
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
        gui::{button, classes, edit_box, element, mouse_input as mouse, text_renderer::OWNER},
    },
    points::Point,
};
use eu4_harmony_core_render::drawing::{
    interaction::{input_lifetime, Action},
    panels,
};
use std::cell::RefCell;

const MASK: usize = 0xa8;
const LEFT: usize = 0x160;
const KEYBOARD: usize = 0x8d;
const ENABLE_SHORTCUTS: usize = 0x18;
const OTHER_KEY: usize = 0x114;
const CAPTURE: usize = 0x230;
const CAPTURE_TARGET: usize = 0x248;
const SECONDARY_INPUT: usize = 0x233ff4e;
const SECONDARY_STATE: usize = 0x23494f8;
const RELEASED: usize = 0xb9;
const SCAN: usize = 4;
const MODIFIER: usize = 8;

pub(super) fn points() -> Vec<Point> {
    vec![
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
        Point::keep(0x1592f3f, "8b 97 04 01 00 00 85 d2 74 16 44 8b 87 0c 01 00 00", "first shortcut").uses(&[button::KEY, button::KEY + button::MODIFIER]),
        Point::keep(0x1592f5f, "44 8b 87 14 01 00 00 45 85 c0 74 51 8b 97 1c 01 00 00", "second shortcut").uses(&[OTHER_KEY, OTHER_KEY + button::MODIFIER]),
        Point::keep(0x1592fb1, "0f b7 87 a8 00 00 00", "button event mask").uses(&[MASK]),
    ]
}

/// The key is for equality only. Never read an earlier turn's control
/// through it. Even a reused address must match its original binding.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Press {
    pub(super) key: usize,
    action: Action,
}

impl Press {
    #[cfg(test)]
    pub(super) fn order(key: usize, order: eu4_harmony_core_render::drawing::interaction::BoundAction) -> Self {
        Self { key, action: Action::from(order) }
    }

    pub(super) fn resolve(idler: usize, key: usize) -> Option<Self> {
        Action::resolve(idler, key).map(|action| Self { key, action })
    }

    pub(super) fn still_bound(&self, m: &Memory) -> Result<bool> {
        self.action.still_bound(m, self.key)
    }

    pub(super) fn trace(&self, edge: &str, result: &str) {
        self.action.trace(self.key, edge, result);
    }
}

thread_local! {
    static PRESS: RefCell<Option<Press>> = const { RefCell::new(None) };
}

pub(in super::super) fn reset() {
    PRESS.take();
}

pub(super) fn held() -> bool {
    PRESS.with_borrow(Option::is_some)
}

fn release(m: &Memory, scene: &Scene, pressed: &Press, over: bool) -> Result<bool> {
    for node in scene.owners(m)? {
        let owner = m.ptr(node + OWNER)?;
        if owner == pressed.key && native::visible_owner(m, owner)? && m.ptr(owner)? == m.at(classes::BUTTON) {
            return pointer::press(m, owner, false, over);
        }
    }
    Ok(false)
}

pub(super) fn cancel(m: &Memory, scene: Option<&Scene>, native: &[Press], right: bool) -> Result<()> {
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
        match native_handler(&m, ctx.rcx, ctx.rdx) {
            Ok(true) => Replace::Original,
            Ok(false) => Replace::Return,
            Err(error) => {
                log!("ui: button dispatch verification failed: {error}");
                Replace::Return
            }
        }
    }
}

pub(super) fn native_handler(m: &Memory, owner: usize, event: usize) -> Result<bool> {
    let reserved = super::events::reserved(owner, event);
    let left = PRESS.with_borrow(|p| p.as_ref().filter(|p| p.key == owner).cloned()).or_else(|| super::events::native_press(owner, false));
    let right = super::events::native_press(owner, true);
    if reserved.is_none() && left.is_none() && right.is_none() {
        return Ok(true);
    }
    let release = m.u32(event + mouse::DEVICE)? == mouse::MOUSE && m.u32(event + mouse::KIND)? == 4;
    let secondary = release && m.u32(event + mouse::BUTTON)? == mouse::RIGHT;
    let held = if secondary {
        right
    } else if release && m.u32(event + mouse::BUTTON)? == 1 {
        left
    } else {
        None
    };
    // A callback can restore the old binding after the release has
    // already been reserved for a different row. Require both edges.
    let Some(press) = held.as_ref().or(reserved.as_ref()) else { return Ok(true) };
    let check = input_lifetime();
    let valid = if reserved.as_ref().is_some_and(|release| release != press) { Ok(false) } else { press.still_bound(m) };
    check()?;
    let accepted = matches!(valid, Ok(true));
    press.trace(if release { "release" } else { "dispatch" }, if accepted { "checked" } else { "rebound" });
    if !accepted {
        // 0x1593c80 uses state 1 for the left release. The right
        // release tests its separate latch at 0x1592e44.
        if release && m.ptr(owner)? == m.at(classes::BUTTON) {
            if secondary {
                m.write(owner + pointer::RELEASING, &[0])?;
            }
            if m.i32(owner + pointer::STATE)? == 1 {
                m.write(owner + pointer::STATE, &0i32.to_le_bytes())?;
            }
        }
        m.write(event + native::HANDLED, &u16::MAX.to_le_bytes())?;
    }
    valid
}

pub(in super::super) fn native_end(m: &Memory, event: usize) -> Result<()> {
    if m.u32(event + mouse::DEVICE)? == mouse::MOUSE {
        let button = m.u32(event + mouse::BUTTON)?;
        let kind = m.u32(event + mouse::KIND)?;
        if matches!(kind, 3..=5) && matches!(button, 1 | 2) {
            if button == 1 {
                reset();
            }
            super::events::native_edge(event, kind, button == mouse::RIGHT);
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
    fn read(m: &Memory, manager: usize, event: usize) -> Result<Option<Self>> {
        let key = m.u32(event)?;
        let modifier = m.i32(event + MODIFIER)?;
        // 0x1560b60 excludes the console binding before shortcut matching.
        if key == 0 || modifier == -1 || (modifier == 3 && key == 0x63) || m.u32(event + SCAN)? == 0x35 || m.u8(manager + ENABLE_SHORTCUTS)? == 0 {
            return Ok(None);
        }
        Ok(Some(Self { key, modifier }))
    }

    fn matches(self, m: &Memory, owner: usize) -> Result<bool> {
        for offset in [button::KEY, OTHER_KEY] {
            if m.u32(owner + offset)? == self.key && m.i32(owner + offset + button::MODIFIER)? == self.modifier {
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
    let handler = m.vslot(owner, element::INPUT)?;
    if handler == m.at(NO_OP) || handler == m.at(scroll::LIST_WHEEL) || handler == m.at(scroll::TEXT_WHEEL) {
        return Ok(Route::Pass);
    }
    if handler == m.at(prefix::WINDOW_INPUT) {
        return Ok(if prefix::uncaptured(m, owner)? { Route::Pass } else { Route::Native });
    }
    if handler == m.at(prefix::EDIT_INPUT) && shortcut.is_some() && m.u8(owner + edit_box::FOCUSED)? == 0 {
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
        if m.u8(owner + pointer::DISABLED)? != 0 {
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
        if !left && m.u8(owner + button::RIGHT_CLICK)? == 0 {
            return Ok(Route::Pass);
        }
        if match shortcut {
            Some(key) => key.matches(m, owner)?,
            None => left,
        } {
            return Ok(if mask & 1 != 0 && m.ptr(owner)? == m.at(classes::BUTTON) { Route::Button } else { Route::Native });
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

pub(super) fn shortcut_targets(m: &Memory, scene: &Scene, event: usize) -> Result<Vec<Target>> {
    let mut targets = Vec::new();
    if !scene.allows_input(m)? || !available(m, scene.manager)? {
        return Ok(targets);
    }
    let Some(shortcut) = Shortcut::read(m, scene.manager, event)? else { return Ok(targets) };
    let focus = m.ptr(scene.manager + super::FOCUS)?;
    if focus != 0 && m.u8(focus + element::VISIBLE)? != 0 {
        targets.push(Target { owner: focus, node: 0 });
    }
    // A listener can clear the click's taken flag. Keep all later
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
        |action| {
            if action.apply(m, idler)? {
                scene.rebuild(m)?;
            }
            Ok(())
        },
    )
}

fn dispatch_with(
    m: &Memory,
    scene: &Scene,
    input: Input,
    resolve: impl FnOnce(usize) -> Result<Option<Action>>,
    consume: impl FnOnce() -> Result<()>,
    apply: impl FnOnce(Action) -> Result<()>,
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
        Some(key) => resolve(key)?.map(|action| Press { key, action }),
        None => None,
    };
    if binding.is_none() {
        super::trace(format_args!("no independent binding for target {target:x?}"));
    }
    let action = match input {
        Input::Press => {
            let Some(press) = binding else { return Ok(false) };
            if !pointer::press(m, press.key, true, true)? {
                return Ok(false);
            }
            press.trace("press", "local");
            PRESS.replace(Some(press));
            None
        }
        Input::Release => {
            let Some(press) = PRESS.take() else { return Ok(false) };
            let over = binding.as_ref() == Some(&press);
            let send = release(m, scene, &press, over)? && over;
            press.trace("release", if send { "local" } else { "cancelled" });
            send.then_some(press.action)
        }
        Input::Key(_) => {
            let Some(binding) = binding else { return Ok(false) };
            binding.trace("shortcut", "local");
            Some(binding.action)
        }
    };
    consume()?;
    if let Some(action) = action {
        apply(action)?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
