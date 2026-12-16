//! The in-game idler's input list, owned by the main thread. Keep SDL's
//! original nodes until a native control has actually accepted an event.
use super::{super::native::HANDLED, Scene, Wheel};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_heap,
    memory::Memory,
    objects::{
        gui::{events::NEXT as EVENT_NEXT, mouse_input as mouse},
        list, InGameIdler,
    },
    points::Point,
    probes::wheel_deferred,
};
use eu4_harmony_core_render::drawing::interaction::{Progress, Remaining};

const DELTA: usize = 0x1c;
const CAPTURE: usize = 0x56;
const PREVIOUS: usize = 0x58;
const REMOVED: usize = 0x68;
const NODE_SIZE: usize = 0x70;
const MAX_EVENTS: i32 = 256;

pub(super) fn points() -> Vec<Point> {
    vec![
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
    Keep(Remaining),
}

/// Before dispatching *any* GUI event, 0x830fd0 scans the entire list for
/// releases, double clicks and touch input. Even a later event can close a
/// window first. Do not commit a wheel prefix across such a barrier.
fn inspect(m: &Memory, queue: usize) -> Result<Batch> {
    let count = m.i32(queue + list::COUNT)?;
    let mut node = m.ptr(queue + list::HEAD)?;
    let tail = m.ptr(queue + list::TAIL)?;
    if !(0..=MAX_EVENTS).contains(&count) || m.u8(queue + list::CHANGING)? != 0 {
        return Ok(Batch::Keep(Remaining::World));
    }
    let mut previous = 0;
    let mut wheels = 0;
    let mut moves = 0;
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
    } else if wheels != 0 {
        // The camera must not take a wheel whose focus change, listeners
        // or hit order we could not check without crossing an earlier event.
        wheel_deferred(if moves + wheels == count { "wheel with pointer motion" } else { "wheel with camera input" });
        Batch::Keep(Remaining::World)
    } else {
        Batch::Keep(Remaining::Camera)
    })
}

/// 0x14e9d50's head case. Merely setting the handled bit leaves the event
/// visible to the camera, which reads wheel deltas before testing that bit.
fn remove_head(m: &Memory, queue: usize, node: usize) -> Result<()> {
    let next = m.ptr(node + EVENT_NEXT)?;
    let count = m.i32(queue + list::COUNT)?;
    if m.ptr(queue + list::HEAD)? != node || m.u8(queue + list::CHANGING)? != 0 || count <= 0 {
        return Err("the input list changed while dispatching the wheel".into());
    }
    if next == 0 {
        m.write(queue + list::TAIL, &0usize.to_le_bytes())?;
    } else {
        m.write(next + PREVIOUS, &0usize.to_le_bytes())?;
    }
    m.write(queue + list::HEAD, &next.to_le_bytes())?;
    m.write(queue + list::COUNT, &(count - 1).to_le_bytes())?;
    game_heap::delete(m, node, NODE_SIZE)
}

pub(super) fn pending(m: &Memory, idler: usize) -> Result<bool> {
    Ok(m.ptr(idler + InGameIdler::EVENTS + list::HEAD)? != 0)
}

pub(super) fn process(m: &Memory, idler: usize, scene: &Scene, progress: &mut Progress) -> Result<()> {
    let mut batch = None;
    dispatch(m, idler + InGameIdler::EVENTS, progress, move |event| scene.scroll(m, &mut batch, event), || scene.rebuild(m))
}

/// The native manager qualifies hits once per input batch. Drop the
/// captured owners before rebuilding, even on an early handoff or error.
fn dispatch(m: &Memory, queue: usize, progress: &mut Progress, scroll: impl FnMut(usize) -> Result<Wheel>, rebuild: impl FnOnce() -> Result<()>) -> Result<()> {
    let result = consume(m, queue, progress, scroll);
    if progress.scrolled || (result.is_err() && progress.wheel != 0) {
        rebuild()?;
    }
    result
}

fn consume(m: &Memory, queue: usize, progress: &mut Progress, mut scroll: impl FnMut(usize) -> Result<Wheel>) -> Result<()> {
    progress.remaining = Remaining::World;
    let count = match inspect(m, queue)? {
        Batch::Wheels(count) => count,
        Batch::Keep(route) => {
            progress.remaining = route;
            return Ok(());
        }
    };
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
        remove_head(m, queue, event)?;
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
