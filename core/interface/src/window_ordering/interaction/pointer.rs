//! Resolve the native hit stack without running the manager's input pass.
//! The active pass owns focus, signals, timers and sound. Only the picture on
//! an ordinary button can follow the pointer between two such passes.
use super::{super::native, scroll, Scene};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{
        campaign::functions::YES,
        gui::classes::{BUTTON, TEXT_RENDERER},
    },
    points::{GameFunction, Point},
};
const STATE_DISABLED: i32 = eu4_harmony_core_native::objects::gui::GuiButton::STATE_DISABLED;
const OWNER: usize = eu4_harmony_core_native::objects::gui::GuiTextRenderer::OWNER;
use native::{MOUSE_CANDIDATES, WAS_HIT};

const LIMIT: usize = 1000;
const ENTRY: usize = 0x10;
const QUALIFY: usize = 0x15528d0;
const RANK_LIMIT: usize = 0x60;
const MANAGER: usize = 0xb8;
const BUTTON_GATE: usize = 0x10b3b40;
const ICON_GATE: usize = 0xfaabd0;
const BACKGROUND_GATE: usize = 0x1570e60;

pub(super) const STATE: usize = eu4_harmony_core_native::objects::gui::GuiButton::STATE;
pub(super) use eu4_harmony_core_render::drawing::panels::BUTTON_DISABLED as DISABLED;
const ICON_BLOCKED: usize = 0x1e2;
const BACKGROUND_BLOCKED: usize = 0x1e8;

pub(super) struct Candidate {
    pub(super) owner: usize,
    pub(super) hit: bool,
    pub(super) takes_pointer: bool,
}

/// `0x14deaf0` collects live owners, front to back. `0x14defd0` visits
/// that array in reverse. If the same owner occurs twice the frontmost
/// rank wins for *both* dispatches. Retain both entries for the wheel.
pub(super) fn candidates(m: &Memory, scene: &Scene) -> Result<Option<Vec<Candidate>>> {
    qualify(m, scene.manager, &scene.hits(m)?)
}

fn qualify(m: &Memory, manager: usize, nodes: &[usize]) -> Result<Option<Vec<Candidate>>> {
    let mut candidates: Vec<Candidate> = Vec::with_capacity(nodes.len().min(LIMIT));
    for &node in nodes.iter().rev() {
        let owner = m.ptr(node + OWNER)?;
        if !native::visible_owner(m, owner)? {
            continue;
        }
        // Hit collection evaluated slot zero. If that gate has changed
        // since preparation its former hit byte may still be significant.
        if m.vslot(owner, 8)? != m.at(QUALIFY) || m.ptr(owner + MANAGER)? != manager || !eligible(m, owner)? {
            return Ok(None);
        }
        let limit = m.i32(owner + RANK_LIMIT)?;
        let hit = limit == -1 || candidates.len() as i32 <= limit || (limit >= 0 && candidates[..=limit as usize].iter().any(|c| c.owner == owner));
        candidates.push(Candidate { owner, hit, takes_pointer: limit >= -1 });
        if candidates.len() == LIMIT {
            break;
        }
    }
    Ok(Some(candidates))
}

fn eligible(m: &Memory, owner: usize) -> Result<bool> {
    let gate = m.vslot(owner, 0)?;
    let blocked = if gate == m.at(BUTTON_GATE) {
        DISABLED
    } else if gate == m.at(ICON_GATE) {
        ICON_BLOCKED
    } else if gate == m.at(BACKGROUND_GATE) {
        BACKGROUND_BLOCKED
    } else {
        return Ok(gate == m.at(YES));
    };
    Ok(m.u8(owner + blocked)? == 0)
}

// The manager's +0x130 receives the foremost owner with a threshold of
// at least -1, even when that owner did not pass its rank test.
fn hovered(candidates: &[Candidate]) -> Option<usize> {
    candidates.iter().find(|c| c.takes_pointer).filter(|c| c.hit).map(|c| c.owner)
}

/// The scene keeps the last native mouse candidate array. Compare only
/// its keys, including duplicates. Every dereference comes from the fresh
/// hit list. A different owner behind the same button can also need a
/// leave or enter notification.
pub(crate) fn established_hover(m: &Memory, target: usize) -> bool {
    // The map can still start a selection over a GUI owner while the
    // native left button is down, even with only motion left in the queue.
    if super::drag::left_down(m) != Ok(Some(false)) {
        return false;
    }
    let Ok(Some((manager, scene))) = native::scene(m) else { return false };
    matches_dispatch(m, manager.addr(), scene.addr(), target).unwrap_or(false)
}

/// Checks whether `target` has an established tooltip hit on the prepared
/// scene. Native tooltip hit-testing (`0x14debe0`) accepts disabled buttons
/// (`STATE == STATE_DISABLED` or `DISABLED != 0`) as well as text boxes and
/// icons even when mouse-click dispatch does not enter hover (`STATE == 2`).
pub(crate) fn established_tooltip_hit(m: &Memory, target: usize) -> bool {
    if target == 0 || super::drag::left_down(m) != Ok(Some(false)) {
        return false;
    }
    let Ok(Some((manager, scene))) = native::scene(m) else { return false };
    let Ok(class) = m.ptr(target) else { return false };
    if class == m.at(BUTTON) && m.u8(target + DISABLED) == Ok(0) && m.i32(target + STATE) != Ok(STATE_DISABLED) {
        return matches_dispatch(m, manager.addr(), scene.addr(), target).unwrap_or(false);
    }
    matches_non_mouse_tooltip_hit(m, manager.addr(), scene.addr(), target, class == m.at(BUTTON)).unwrap_or(false)
}

fn matches_non_mouse_tooltip_hit(m: &Memory, manager: usize, scene: usize, target: usize, is_button: bool) -> Result<bool> {
    if m.ptr(manager + super::FOCUS)? != 0
        || m.ptr(manager + super::INPUT_LISTENERS)? != m.ptr(manager + super::INPUT_LISTENERS + 8)?
        || m.u8(manager + COUNTRY_REFRESH)? != 0
    {
        return Ok(false);
    }
    if native::hit_list_top_owner(m)? != Some(target) {
        return Ok(false);
    }
    let _ = scene;
    if is_button {
        return Ok((m.u8(target + DISABLED)? != 0 || m.i32(target + STATE)? == STATE_DISABLED) && idle(m, target)? && label_settled(m, target)?);
    }
    native::visible_owner(m, target)
}

fn matches_dispatch(m: &Memory, manager: usize, scene: usize, target: usize) -> Result<bool> {
    if m.ptr(manager + native::CURRENT_HIT)? != target
        || m.ptr(manager + super::FOCUS)? != 0
        || m.ptr(manager + super::INPUT_LISTENERS)? != m.ptr(manager + super::INPUT_LISTENERS + 8)?
        || m.u8(manager + COUNTRY_REFRESH)? != 0
    {
        return Ok(false);
    }
    let nodes = containers::pointers(m, scene + native::HIT_LIST, 100_000)?;
    let Some(current) = qualify(m, manager, &nodes)? else { return Ok(false) };
    let dispatched = scene + MOUSE_CANDIDATES;
    let begin = m.ptr(dispatched)?;
    let count = containers::span(begin, m.ptr(dispatched + 8)?, ENTRY, LIMIT)?;
    if count != current.len() || count == LIMIT || hovered(&current) != Some(target) {
        return Ok(false);
    }
    for (index, candidate) in current.iter().enumerate() {
        if m.ptr(begin + index * ENTRY + 8)? != candidate.owner
            || (m.u8(candidate.owner + WAS_HIT)? != 0) != candidate.hit
            || !scroll::quiet_motion(m, candidate.owner)?
        {
            return Ok(false);
        }
    }
    Ok(m.ptr(target)? == m.at(BUTTON) && m.i32(target + STATE)? == 2 && m.i32(target + SIGNAL_STATE)? == 3 && idle(m, target)? && label_settled(m, target)?)
}

const DEFINITION_SLOT: usize = 0x278;
const GET_DEFINITION: usize = 0x98780;
const DEFINITION: usize = 0x28;
const KIND: usize = 8;
const STYLED: u32 = 0x36;
const HOVER_EFFECT: usize = 0x1c0;
const TEXT_EFFECT: usize = 0x27c;

/// Even with signal state 3, 0x15ae3d0 can copy the hover effect to
/// the label. Leave a pending change to the native update.
fn label_settled(m: &Memory, button: usize) -> Result<bool> {
    let label = m.ptr(button + native::BUTTON_EXTRA)?;
    if label == 0 {
        return Ok(true);
    }
    let node = m.ptr(button + native::BUTTON_NODE)?;
    if node == 0 || m.ptr(label)? != m.at(TEXT_RENDERER) || m.vslot(node, DEFINITION_SLOT)? != m.at(GET_DEFINITION) {
        return Ok(false);
    }
    let definition = m.ptr(node + DEFINITION)?;
    Ok(definition != 0 && (m.u32(definition + KIND)? != STYLED || m.u32(definition + HOVER_EFFECT)? == m.u32(label + TEXT_EFFECT)?))
}

const COUNTRY_REFRESH: usize = 0x518;
const HELD: usize = 0x101;
pub(super) const RELEASING: usize = 0x102;
const SELECTED: usize = 0x128;
const BUTTON_TIMER: usize = 0x158;
const TIMER_STOPPED: usize = 0x28;
const TIMER_RUNNING: usize = 0x15e4c70;
pub(super) const POPUP: usize = 0x198;
const SKIP_HOVER: usize = 0x268;
const SIGNAL_STATE: usize = 0x26c;

const SET_SPRITE: GameFunction<2> = GameFunction::at(0x15bd800);
const SET_ICON: GameFunction<2> = GameFunction::at(0x1558ce0);
const SET_TEXT: GameFunction<2> = GameFunction::at(0x1550b00);
const SET_IMAGE: usize = 0xa0;
const SPRITE_FRAME: usize = 0x1f0;
const IMAGE_FRAME: usize = 0x1bc;

/// Only a leaf setter from `0x15ae880`. Calling the button's transition
/// would overwrite its signal state and swallow the next native notification.
fn leaf(m: &Memory, node: usize) -> Result<Option<(GameFunction<2>, usize)>> {
    let setter = m.vslot(node, SET_IMAGE)?;
    if setter == m.at(SET_SPRITE) {
        Ok(Some((SET_SPRITE, SPRITE_FRAME)))
    } else if setter == m.at(SET_ICON) {
        Ok(Some((SET_ICON, IMAGE_FRAME)))
    } else if setter == m.at(SET_TEXT) {
        Ok(Some((SET_TEXT, IMAGE_FRAME)))
    } else {
        Ok(None)
    }
}

fn idle(m: &Memory, owner: usize) -> Result<bool> {
    if m.u8(owner + HELD)? != 0 || m.u8(owner + RELEASING)? != 0 || m.ptr(owner + POPUP)? != 0 {
        return Ok(false);
    }
    let timer = m.ptr(owner + BUTTON_TIMER)?;
    Ok(timer != 0 && m.vslot(timer, 0x30)? == m.at(TIMER_RUNNING) && m.u8(timer + TIMER_STOPPED)? != 0)
}

/// Keep the ordinary state byte in sync with the picture. If the next
/// release belongs to native input, 0x1593c80 must see the press. Avoid
/// calling 0x1593ba0 and 0x1593c80 here: both also broadcast to listeners.
pub(super) fn press(m: &Memory, owner: usize, down: bool, over: bool) -> Result<bool> {
    let state = m.i32(owner + STATE)?;
    if !(if down { matches!(state, 0 | 2) } else { state == 1 }) || !idle(m, owner)? {
        return Ok(false);
    }
    let node = m.ptr(owner + native::BUTTON_NODE)?;
    if node == 0 {
        return Ok(false);
    }
    let hover = over && m.u8(owner + SKIP_HOVER)? == 0;
    let state = if down {
        1i32
    } else if over {
        2
    } else {
        0
    };
    m.write(owner + STATE, &state.to_le_bytes())?;
    if let Some((setter, _)) = leaf(m, node)? {
        let normal = if m.u8(owner + SELECTED)? == 0 { 1 } else { 5 };
        let frame = normal
            + if down {
                1
            } else if hover {
                2
            } else {
                0
            };
        setter.call(m, [node, frame])?;
    }
    Ok(true)
}

fn transition(m: &Memory, owner: usize, current: u16, over: bool) -> Result<Option<usize>> {
    // A local picture change cannot update the secondary label.
    if !matches!(m.i32(owner + STATE)?, 0 | 2)
        || !matches!(m.i32(owner + SIGNAL_STATE)?, 1 | 3)
        || m.ptr(owner + native::BUTTON_EXTRA)? != 0
        || !idle(m, owner)?
    {
        return Ok(None);
    }
    let normal = if m.u8(owner + SELECTED)? != 0 { 5 } else { 1 };
    let hover = normal + 2;
    let wanted = if over && m.u8(owner + SKIP_HOVER)? == 0 { hover } else { normal };
    Ok(((current == normal || current == hover) && current != wanted).then_some(usize::from(wanted)))
}

pub(super) fn advance(m: &Memory, scene: &Scene) -> Result<bool> {
    if m.u8(scene.manager + COUNTRY_REFRESH)? != 0 {
        return Ok(false);
    }
    let candidates = candidates(m, scene)?;
    let target = candidates.as_deref().and_then(hovered);
    let button = m.at(BUTTON);
    let mut changed = false;
    // Reacquire from the current tree, including the button the mouse left.
    // Never keep a control pointer across deletion sweeps or world changes.
    for node in scene.owners(m)? {
        let owner = m.ptr(node + OWNER)?;
        if owner == 0 || m.ptr(owner)? != button {
            continue;
        }
        if m.ptr(owner + native::BUTTON_NODE)? != node {
            continue;
        }
        let Some((setter, offset)) = leaf(m, node)? else { continue };
        let current = m.u16(node + offset)?;
        // An unknown hit stack cannot predict a new hover. Undo any earlier
        // local transition using the last complete pass's signal state.
        let over = if candidates.is_none() { m.i32(owner + SIGNAL_STATE)? == 3 } else { Some(owner) == target };
        if (!over && !matches!(current, 3 | 7)) || !native::visible_owner(m, owner)? {
            continue;
        }
        if let Some(state) = transition(m, owner, current, over)? {
            setter.call(m, [node, state])?;
            changed = true;
        }
    }
    Ok(changed)
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x14deb7d, "48 89 42 08 48 83 43 08 10", "store the mouse candidate owner and advance the vector end").uses(&[8, ENTRY]),
        Point::keep(0x14deff0, "ba e8 03 00 00 e8 f6 fa ff ff", "maximum mouse candidates").uses(&[LIMIT]),
        Point::keep(0x14df020, "48 8b 06 8b d3 48 8b 4c 07 08 48 8b 01 ff 50 08 83 eb 01", "assign hit ranks back to front").uses(&[8]),
        Point::keep(QUALIFY, "48 89 5c 24 08 57 48 83 ec 20 48 8b 01 8b fa 48 8b d9 ff 10 84 c0 74 2f", "hit eligibility gate"),
        Point::keep(
            0x15528e8,
            "8b 4b 60 83 f9 ff 74 12 3b f9 0f 9e c0 88 83 8f 00 00 00 83 f9 fe 7e 17 eb 07 c6 83 8f 00 00 00 01 48 8b 83 b8 00 00 00 48 89 98 30 01 00 00",
            "hit rank and current pointer owner",
        )
        .uses(&[RANK_LIMIT, MANAGER]),
        Point::keep(BUTTON_GATE, "80 b9 89 02 00 00 00 0f 94 c0 c3", "button accepts hits").uses(&[DISABLED]),
        Point::keep(ICON_GATE, "80 b9 e2 01 00 00 00 0f 94 c0 c3", "icon accepts hits").uses(&[ICON_BLOCKED]),
        Point::keep(BACKGROUND_GATE, "80 b9 e8 01 00 00 00 0f 94 c0 c3", "background accepts hits").uses(&[BACKGROUND_BLOCKED]),
        Point::method(BUTTON, 0x40, 0x10b5720, "game button tick"),
        Point::keep(0x10b5737, "80 b8 18 05 00 00 00", "country refresh during button tick").uses(&[COUNTRY_REFRESH]),
        Point::keep(0x1593063, "40 38 b3 01 01 00 00 75 45 83 bb 24 01 00 00 02", "held and hovered button state").uses(&[HELD, STATE]),
        Point::keep(0x1593107, "40 38 b3 02 01 00 00", "button release transition").uses(&[RELEASING]),
        Point::keep(0x1593079, "48 8b 8b 58 01 00 00 48 8b 01 ff 50 30", "button timer query").uses(&[BUTTON_TIMER, 0x30]),
        Point::keep(TIMER_RUNNING, "80 79 28 00 0f 94 c0 c3", "timer running unless stopped").uses(&[TIMER_STOPPED]),
        Point::method(BUTTON, 0x310, 0xfaabb0, "button selection"),
        Point::keep(0xfaabb0, "0f b6 81 28 01 00 00 c3", "selected button flag").uses(&[SELECTED]),
        Point::keep(0x15ae4f9, "48 8b 8f 98 01 00 00", "button popup on hover").uses(&[POPUP]),
        Point::keep(GET_DEFINITION, "48 8b 41 28 c3", "drawing node definition").uses(&[DEFINITION]),
        Point::keep(
            0x15ae5ca,
            "48 83 bf 88 01 00 00 00 0f 28 74 24 30 74 39 48 8b 8f 90 02 00 00 48 8b 01 ff 90 78 02 00 00 83 78 08 36 75 23 48 8b 8f 90 02 00 00 48 8b 9f 88 01 00 00 48 8b 01 ff 90 78 02 00 00 8b 88 c0 01 00 00 89 8b 7c 02 00 00",
            "copy the hover effect to a button label",
        )
        .uses(&[native::BUTTON_EXTRA, native::BUTTON_NODE, DEFINITION_SLOT, KIND, STYLED as usize, HOVER_EFFECT, TEXT_EFFECT]),
        Point::keep(0x15ae88a, "80 b9 68 02 00 00 00", "button suppresses hover effect").uses(&[SKIP_HOVER]),
        Point::keep(0x15ae8a0, "89 99 6c 02 00 00", "button signal state").uses(&[SIGNAL_STATE]),
        Point::keep(0x15ae8fa, "48 8b 01 ff 90 10 03 00 00 bb 03 00 00 00 ba 07 00 00 00 84 c0 66 0f 45 da", "hovered button states"),
        Point::keep(0x15ae8d1, "48 ff a0 a0 00 00 00", "set the button image state").uses(&[SET_IMAGE]),
        Point::keep(0x1593c0f, "c7 87 24 01 00 00 01 00 00 00", "left button pressed").uses(&[STATE]),
        Point::keep(0x1593cf7, "c7 87 24 01 00 00 02 00 00 00", "left button released").uses(&[STATE]),
        Point::keep(0x15ae915, "48 8b 01 ff 90 10 03 00 00 bb 02 00 00 00 ba 06 00 00 00 84 c0 66 0f 45 da", "pressed button frames"),
        Point::keep(SET_SPRITE, "66 3b 91 f0 01 00 00 66 89 91 f0 01 00 00 74 07 c6 81 f2 01 00 00 01 c3", "change sprite state and restart animation")
            .uses(&[SPRITE_FRAME]),
        Point::keep(SET_ICON, "66 89 91 bc 01 00 00 c3", "change icon state").uses(&[IMAGE_FRAME]),
        Point::keep(SET_TEXT, "66 3b 91 bc 01 00 00 66 89 91 bc 01 00 00 74 07 c6 81 db 02 00 00 01 c3", "change label state and restart animation")
            .uses(&[IMAGE_FRAME]),
    ]
}

#[cfg(test)]
mod tests;
