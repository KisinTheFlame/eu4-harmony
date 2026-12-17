//! The in-game idler's input list, owned by the main thread. Keep SDL's
//! original nodes until a native control has actually accepted an event.
use super::{
    super::native::{self, HANDLED},
    drag, pointer, scroll, Scene, Wheel,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_heap,
    memory::Memory,
    objects::{
        gui::{element::ALLOWS_WHEEL, events::NEXT as EVENT_NEXT, mouse_input as mouse, window},
        list, InGameIdler,
    },
    points::Point,
    probes::wheel_deferred,
};
use eu4_harmony_core_render::drawing::interaction::{camera_accepts_input, minimap_pressed, press_minimap, Progress, Remaining, MAX_EVENTS};

const DELTA: usize = 0x1c;
const CAPTURE: usize = 0x56;
const PREVIOUS: usize = 0x58;
const REMOVED: usize = 0x68;
const NODE_SIZE: usize = 0x70;
const DISMISS_ON_RELEASE: usize = 0x528;
const OVERLAY_WINDOW: usize = 0x38;
const CAPTURED: usize = 0x23496b0;
const POPUP: usize = 0x23496a8;
const POPUP_ACTIVE: usize = 0x218;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x831039, "49 8b 8e 28 05 00 00 e8 2b 83 eb ff", "dismiss this window before GUI dispatch").uses(&[DISMISS_ON_RELEASE]),
        Point::keep(0x831045, "49 8b 8e 78 16 00 00 48 85 c9 74 15 48 8b 41 38 80 b8 f5 00 00 00 00", "active list overlay receives input first").uses(&[
            InGameIdler::OVERLAY,
            OVERLAY_WINDOW,
            window::OPEN,
        ]),
        Point::keep(0x14ea5d8, "41 83 7e 14 04 75 2f e8 5c 11 00 00 48 8b 0d c5 f0 e5 00", "release checks popup and captured listener").uses(&[CAPTURED]),
        Point::keep(0x14eb746, "48 8b 1d 5b df e5 00 48 85 db 74 72 80 bb 18 02 00 00 00", "popup active on release").uses(&[POPUP, POPUP_ACTIVE]),
        Point::keep(0x10a87fa, "83 7b 14 01", "map pointer motion event").uses(&[mouse::KIND]),
        Point::keep(0x109e7b0, "8b 43 1c", "camera wheel delta").uses(&[DELTA]),
        Point::keep(0x109e7d4, "83 7b 14 03 75 64 83 f8 03", "camera middle button press").uses(&[mouse::KIND]),
        Point::keep(0x109e82f, "3d 4f 00 00 40", "camera right arrow key"),
        Point::keep(0x14e9c12, "88 43 56", "input event capture flag").uses(&[CAPTURE]),
        Point::keep(0x14e9d44, "45 38 66 14 74 06 c6 43 68 01 eb 3c 48 8b 4b 58", "GUI input list removal during a walk").uses(&[
            list::CHANGING,
            REMOVED,
            PREVIOUS,
        ]),
        Point::keep(0x14e9d71, "49 3b 5e 08 75 04 49 89 4e 08 ba 70 00 00 00", "GUI input list tail and event size").uses(&[list::TAIL, NODE_SIZE]),
        Point::keep(0x14e9d88, "41 ff 4e 10", "GUI input list count").uses(&[list::COUNT]),
    ]
}

enum Batch {
    Wheels(i32),
    Navigation(Navigation),
    Keep(Remaining),
}

#[derive(Default)]
struct Navigation {
    first_press: Option<usize>,
    wheel: bool,
    release: bool,
    prior_press: bool,
}

impl Navigation {
    /// 0x6e9370 may close a window before dispatch. 0x14ea3d0 may
    /// end a capture or dismiss a popup. A pending map selection also
    /// needs 0x116d6c0 before the camera can move.
    fn available(&self, m: &Memory, idler: usize) -> Result<bool> {
        let overlay = m.ptr(idler + InGameIdler::OVERLAY)?;
        if overlay != 0 && m.u8(m.ptr(overlay + OVERLAY_WINDOW)? + window::OPEN)? != 0 {
            return Ok(false);
        }
        let selection = m.ptr(idler + InGameIdler::SELECTION)?;
        if selection == 0 || m.u8(selection + InGameIdler::SELECTION_ACTIVE)? != 0 || self.prior_press && !minimap_pressed(idler) {
            return Ok(false);
        }
        if self.release {
            let window = m.ptr(idler + DISMISS_ON_RELEASE)?;
            let popup = m.ptr(m.at(POPUP))?;
            if window != 0 && m.u8(window + window::OPEN)? != 0 || popup != 0 && m.u8(popup + POPUP_ACTIVE)? != 0 || m.ptr(m.at(CAPTURED))? != 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn route(&self, m: &Memory, idler: usize, scene: &Scene) -> Result<Remaining> {
        if drag::captured() || !scene.allows_wheel(m)? || !self.available(m, idler)? {
            return Ok(Remaining::World);
        }
        // The camera polls the current middle button state. Release
        // nodes still belong to the ordinary GUI and map dispatchers.
        if self.first_press.is_none() && !self.wheel {
            return Ok(Remaining::Camera);
        }
        native::move_cursor(m, scene.scene, scene.gui_cursor)?;
        let Some(owners) = pointer::candidates(m, scene)? else { return Ok(Remaining::World) };
        // Do not run a list's callbacks across a motion or release.
        // Map icons can cover the cursor and still pass the wheel.
        if self.wheel && !scroll::passes_wheel(m, &owners)? {
            return Ok(Remaining::World);
        }
        if self.first_press.is_some() {
            let Some(owner) = owners.first().filter(|c| c.hit) else { return Ok(Remaining::World) };
            let route = self.press(m, idler + InGameIdler::EVENTS, |event| press_minimap(m, idler, owner.owner, event))?;
            if route == Remaining::World {
                return Ok(route);
            }
        }
        if self.wheel {
            apply_camera_guard(m, idler, &owners)?;
        }
        Ok(Remaining::Camera)
    }

    /// All hits in one batch use the same pointer. The widget itself
    /// tests the individual event coordinates. Never remove a miss or
    /// anything after it, including a subsequent click in the same batch.
    fn press(&self, m: &Memory, queue: usize, mut accept: impl FnMut(usize) -> Result<bool>) -> Result<Remaining> {
        let mut node = self.first_press.unwrap_or(0);
        while node != 0 {
            let next = m.ptr(node + EVENT_NEXT)?;
            if m.u32(node + mouse::DEVICE)? == mouse::MOUSE && m.u32(node + mouse::KIND)? == mouse::PRESSED && m.u32(node + mouse::BUTTON)? == 1 {
                if !accept(node)? {
                    return Ok(Remaining::World);
                }
                remove(m, queue, node)?;
            }
            node = next;
        }
        Ok(Remaining::Camera)
    }
}

/// 0x109e750 consumes each unhandled wheel, then a blocking hover
/// zeroes the combined delta. Resolve that case before the next move
/// can retarget it. Only enter after every candidate passed the wheel.
fn apply_camera_guard(m: &Memory, idler: usize, owners: &[pointer::Candidate]) -> Result<()> {
    let Some(hover) = owners.iter().find(|c| c.takes_pointer) else { return Ok(()) };
    if m.u8(hover.owner + ALLOWS_WHEEL)? == 0 && camera_accepts_input(m, idler)? {
        remove_blocked_wheels(m, idler + InGameIdler::EVENTS)?;
    }
    Ok(())
}

fn remove_blocked_wheels(m: &Memory, queue: usize) -> Result<()> {
    let mut event = m.ptr(queue + list::HEAD)?;
    while event != 0 {
        let next = m.ptr(event + EVENT_NEXT)?;
        if m.u32(event + mouse::DEVICE)? == mouse::MOUSE && m.u32(event + mouse::BUTTON)? == 4 {
            remove(m, queue, event)?;
        }
        event = next;
    }
    Ok(())
}

/// Before dispatching *any* GUI event, 0x830fd0 scans the entire list for
/// releases, double clicks and touch input. Even a later event can close a
/// window first. Do not commit a wheel prefix across such a barrier.
fn inspect(m: &Memory, queue: usize) -> Result<Batch> {
    let count = m.i32(queue + list::COUNT)?;
    let mut node = m.ptr(queue + list::HEAD)?;
    let tail = m.ptr(queue + list::TAIL)?;
    if !(0..=MAX_EVENTS as i32).contains(&count) || m.u8(queue + list::CHANGING)? != 0 {
        return Ok(Batch::Keep(Remaining::World));
    }
    let mut previous = 0;
    let mut wheels = 0;
    let mut moves = 0;
    let mut navigation = Navigation::default();
    for _ in 0..count {
        if node == 0 || m.ptr(node + PREVIOUS)? != previous || m.u8(node + REMOVED)? != 0 || m.u16(node + HANDLED)? != 0 {
            return Ok(Batch::Keep(Remaining::World));
        }
        match m.u32(node + mouse::DEVICE)? {
            mouse::MOUSE => match (m.u32(node + mouse::KIND)?, m.u32(node + mouse::BUTTON)?) {
                (1, 0) => moves += 1,
                (mouse::PRESSED, 4) if matches!(m.i32(node + DELTA)?, -1 | 1) && m.u8(node + CAPTURE)? == 0 => wheels += 1,
                (mouse::PRESSED, 4) => {
                    wheel_deferred("wheel capture or delta");
                    return Ok(Batch::Keep(Remaining::World));
                }
                (mouse::PRESSED, 3) => {}
                (mouse::PRESSED, 1) if m.u8(node + CAPTURE)? == 0 => {
                    navigation.first_press.get_or_insert(node);
                }
                (4, button @ (1 | 3)) if m.u8(node + CAPTURE)? == 0 => {
                    navigation.release = true;
                    navigation.prior_press |= button == 1 && navigation.first_press.is_none();
                }
                _ => return Ok(Batch::Keep(Remaining::World)),
            },
            1 if (0x4000_004f..=0x4000_0052).contains(&m.u32(node)?) => {}
            _ => return Ok(Batch::Keep(Remaining::World)),
        }
        previous = node;
        node = m.ptr(node + EVENT_NEXT)?;
    }
    if node != 0 || previous != tail {
        return Ok(Batch::Keep(Remaining::World));
    }
    Ok(if count == 0 {
        Batch::Keep(Remaining::Empty)
    } else if moves == count {
        // The map still needs the original motion nodes at 0x10a87c0.
        Batch::Keep(Remaining::Motion)
    } else if wheels == count {
        Batch::Wheels(count)
    } else if navigation.first_press.is_some() || navigation.release || wheels != 0 {
        navigation.wheel = wheels != 0;
        Batch::Navigation(navigation)
    } else {
        Batch::Keep(Remaining::Camera)
    })
}

/// 0x14e9d50. Merely setting the handled bit leaves the event
/// visible to the camera, which reads wheel deltas before testing that bit.
fn remove(m: &Memory, queue: usize, node: usize) -> Result<()> {
    let previous = m.ptr(node + PREVIOUS)?;
    let next = m.ptr(node + EVENT_NEXT)?;
    let count = m.i32(queue + list::COUNT)?;
    let incoming = if previous == 0 { queue + list::HEAD } else { previous + EVENT_NEXT };
    let outgoing = if next == 0 { queue + list::TAIL } else { next + PREVIOUS };
    if m.ptr(incoming)? != node || m.ptr(outgoing)? != node || m.u8(queue + list::CHANGING)? != 0 || count <= 0 {
        return Err("the input list changed during dispatch".into());
    }
    m.write(outgoing, &previous.to_le_bytes())?;
    m.write(incoming, &next.to_le_bytes())?;
    m.write(queue + list::COUNT, &(count - 1).to_le_bytes())?;
    game_heap::delete(m, node, NODE_SIZE)
}

pub(super) fn pending(m: &Memory, idler: usize) -> Result<bool> {
    Ok(m.ptr(idler + InGameIdler::EVENTS + list::HEAD)? != 0)
}

pub(super) fn process(m: &Memory, idler: usize, scene: &Scene, progress: &mut Progress) -> Result<()> {
    let mut batch = None;
    let queue = idler + InGameIdler::EVENTS;
    match inspect(m, queue)? {
        Batch::Navigation(turn) => progress.remaining = turn.route(m, idler, scene)?,
        Batch::Keep(route) => progress.remaining = route,
        Batch::Wheels(count) => {
            dispatch(m, queue, count, progress, move |event| scene.scroll(m, &mut batch, event), || scene.rebuild(m))?;
            if progress.remaining == Remaining::Camera {
                let Some(owners) = pointer::candidates(m, scene)? else {
                    progress.remaining = Remaining::World;
                    return Ok(());
                };
                apply_camera_guard(m, idler, &owners)?;
            }
        }
    }
    Ok(())
}

/// The native manager qualifies hits once per input batch. Drop the
/// captured owners before rebuilding, even on an early handoff or error.
fn dispatch(
    m: &Memory,
    queue: usize,
    count: i32,
    progress: &mut Progress,
    scroll: impl FnMut(usize) -> Result<Wheel>,
    rebuild: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let result = consume(m, queue, count, progress, scroll);
    if progress.scrolled || (result.is_err() && progress.wheel != 0) {
        rebuild()?;
    }
    result
}

fn consume(m: &Memory, queue: usize, count: i32, progress: &mut Progress, mut scroll: impl FnMut(usize) -> Result<Wheel>) -> Result<()> {
    progress.remaining = Remaining::World;
    for _ in 0..count {
        let event = m.ptr(queue + list::HEAD)?;
        let outcome = scroll(event);
        if m.u16(event + HANDLED)? & 1 == 0 {
            match outcome? {
                Wheel::Pass if progress.wheel == 0 => progress.remaining = Remaining::Camera,
                Wheel::World | Wheel::Pass => {}
                Wheel::Handled | Wheel::Scrolled => return Err("wheel dispatch did not mark the event for removal".into()),
            }
            return Ok(());
        }
        // Native acceptance is final even if reading the new scrollbar
        // position failed. Do not leave a second delivery for the camera.
        remove(m, queue, event)?;
        progress.wheel += 1;
        progress.scrolled |= outcome? == Wheel::Scrolled;
    }
    if m.ptr(queue + list::HEAD)? == 0 {
        progress.remaining = Remaining::Empty;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
