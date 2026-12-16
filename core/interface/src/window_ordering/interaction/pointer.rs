//! Resolve the native hit stack without running the manager's input pass.
//! The active pass owns focus, signals, timers and sound. Only the picture on
//! an ordinary button can follow the pointer between two such passes.
use super::{super::native, Scene};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::functions::YES,
        gui::{
            classes::BUTTON,
            element::{DEAD, VISIBLE},
            text_renderer::OWNER,
        },
    },
    points::{GameFunction, Point},
};

const LIMIT: usize = 1000;
const QUALIFY: usize = 0x15528d0;
const RANK_LIMIT: usize = 0x60;
const MANAGER: usize = 0xb8;
const BUTTON_GATE: usize = 0x10b3b40;
const ICON_GATE: usize = 0xfaabd0;
const BACKGROUND_GATE: usize = 0x1570e60;
pub(super) const DISABLED: usize = 0x289;
const ICON_BLOCKED: usize = 0x1e2;
const BACKGROUND_BLOCKED: usize = 0x1e8;

pub(super) struct Candidate {
    pub(super) owner: usize,
    pub(super) hit: bool,
    takes_pointer: bool,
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
        if owner == 0 || m.u8(owner + VISIBLE)? == 0 || m.u8(owner + DEAD)? != 0 {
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

const COUNTRY_REFRESH: usize = 0x518;
const HELD: usize = 0x101;
const RELEASING: usize = 0x102;
pub(super) const STATE: usize = 0x124;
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

fn transition(m: &Memory, owner: usize, current: u16, over: bool) -> Result<Option<usize>> {
    if !matches!(m.i32(owner + STATE)?, 0 | 2)
        || !matches!(m.i32(owner + SIGNAL_STATE)?, 1 | 3)
        || m.u8(owner + HELD)? != 0
        || m.u8(owner + RELEASING)? != 0
        || m.ptr(owner + native::BUTTON_EXTRA)? != 0
        || m.ptr(owner + POPUP)? != 0
    {
        return Ok(None);
    }
    let timer = m.ptr(owner + BUTTON_TIMER)?;
    if timer == 0 || m.vslot(timer, 0x30)? != m.at(TIMER_RUNNING) || m.u8(timer + TIMER_STOPPED)? == 0 {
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
        if (!over && !matches!(current, 3 | 7)) || m.u8(owner + VISIBLE)? == 0 || m.u8(owner + DEAD)? != 0 {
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
        Point::keep(0x15ae88a, "80 b9 68 02 00 00 00", "button suppresses hover effect").uses(&[SKIP_HOVER]),
        Point::keep(0x15ae8a0, "89 99 6c 02 00 00", "button signal state").uses(&[SIGNAL_STATE]),
        Point::keep(0x15ae8fa, "48 8b 01 ff 90 10 03 00 00 bb 03 00 00 00 ba 07 00 00 00 84 c0 66 0f 45 da", "hovered button states"),
        Point::keep(0x15ae8d1, "48 ff a0 a0 00 00 00", "set the button image state").uses(&[SET_IMAGE]),
        Point::keep(SET_SPRITE, "66 3b 91 f0 01 00 00 66 89 91 f0 01 00 00 74 07 c6 81 f2 01 00 00 01 c3", "change sprite state and restart animation")
            .uses(&[SPRITE_FRAME]),
        Point::keep(SET_ICON, "66 89 91 bc 01 00 00 c3", "change icon state").uses(&[IMAGE_FRAME]),
        Point::keep(SET_TEXT, "66 3b 91 bc 01 00 00 66 89 91 bc 01 00 00 74 07 c6 81 db 02 00 00 01 c3", "change label state and restart animation")
            .uses(&[IMAGE_FRAME]),
    ]
}

#[cfg(test)]
mod tests;
