//! Continue an established background drag without dispatching another press,
//! changing focus, or running a button's release and hover listeners.
use super::{native, pointer::STATE, scroll, Scene};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    hooks::Call,
    memory::Memory,
    objects::{
        gui::{classes, functions, globals},
        list, GuiButton, GuiElement, GuiSignal, GuiWindow, MouseInput,
    },
    points::{GameFunction, Point},
};

use eu4_harmony_core_render::drawing::{
    self,
    interaction::Drag,
    resources::sprite::{self, Operation},
};
use std::cell::Cell;

const ELEMENTS: usize = 0x110;
const LEFT_BUTTON: usize = 0x88;
const LEFT_STATE: usize = 0x10c;
const LEFT_DOWN: usize = 0x162e340;
const PREVIOUS: usize = 0x1d8;
const HAS_PREVIOUS: usize = 0x1e0;
const SKIP_UPDATE: usize = 0x1e8;
const WINDOW_BACKGROUND: usize = 0x198;
const HOST: usize = 0x1a0;
const MOVEABLE: usize = 0x5b0;
const WINDOW_SCENE: usize = 0x170;
const WINDOW_SIZE: usize = 0x158;
const GET_SIZE: usize = 0x154a490;
const MOVE: GameFunction<4> = GameFunction::at(0x1547170);
const MOVE_THUMB: GameFunction<4> = GameFunction::at(0x15553c0);
const THUMB_POSITION: usize = 0x178;

const LISTENER_METHOD: usize = 0x20;
const DISPATCH: usize = 0x8361d0;
const CONTEXT: usize = 8;
const TARGET: usize = 0x40;
const ADJUSTMENT: usize = 0x48;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(0x1572640usize, "48 89 5c 24 10 57 48 83 ec 30", "begin a background drag", 2, None, Some(pressed)),
        Point::keep(0x14e9e16usize, "48 8b be 10 01 00 00 48 8b 86 18 01 00 00", "registered GUI elements").uses(&[ELEMENTS, ELEMENTS + 8]),
        Point::keep(0x157179eusize, "48 8b 05 43 7d dd 00 48 8b 48 08 48 8b 01 ff 90 88 00 00 00", "background mouse capture").uses(&[
            globals::INPUT,
            MouseInput::MOUSE_OBJECT,
            LEFT_BUTTON,
        ]),
        Point::keep(LEFT_DOWN, "0f b6 81 0c 01 00 00 c3", "mouse left button state").uses(&[LEFT_STATE]),
        Point::keep(0x1571878usize, "80 b9 e8 01 00 00 00", "background update exclusion").uses(&[SKIP_UPDATE]),
        Point::keep(0x157192eusize, "80 bf e0 01 00 00 00", "background drag initialized").uses(&[HAS_PREVIOUS]),
        Point::keep(0x1571b22usize, "48 89 87 d8 01 00 00", "last background cursor").uses(&[PREVIOUS]),
        Point::keep(0x1545f53usize, "c6 80 98 01 00 00 01 4c 89 b0 a0 01 00 00", "background window binding").uses(&[WINDOW_BACKGROUND, HOST]),
        Point::keep(0x15719d9usize, "48 8b 8f e8 00 00 00", "single drag listener").uses(&[GuiButton::SIGNAL + GuiSignal::AFTER_LISTENERS]),
        Point::keep(0x15719fcusize, "48 8b 9f d0 00 00 00", "background drag listeners").uses(&[GuiButton::SIGNAL + GuiSignal::LISTENERS]),
        Point::keep(0x1571a29usize, "ff 50 20", "background movement callback").uses(&[LISTENER_METHOD]),
        Point::keep(DISPATCH, "4c 8b 51 40 48 8b c1 4d 85 d2 74 0b 48 63 49 48 48 03 48 08 49 ff e2", "window movement delegate")
            .uses(&[TARGET, ADJUSTMENT, CONTEXT]),
        Point::keep(MOVE, "40 57 48 83 ec 20 80 b9 b0 05 00 00 00 48 8b f9", "drag and clamp a movable window").uses(&[MOVEABLE]),
        Point::keep(MOVE_THUMB, "49 8b d0 c6 81 04 01 00 00 01 e9 01 fe ff ff", "drag a scrollbar thumb"),
        Point::keep(0x1571cf4, "48 89 91 78 01 00 00", "thumb position in the scrollbar").uses(&[THUMB_POSITION]),
        Point::keep(0x15471f5usize, "4c 8b 80 58 01 00 00 48 8b 87 70 01 00 00", "window size and scene for drag").uses(&[WINDOW_SIZE, WINDOW_SCENE]),
        Point::method(classes::WINDOW, WINDOW_SIZE, GET_SIZE, "window drag size"),
        Point::method(classes::BACKGROUND, 0x2d0, 0x1571540, "window background dimensions"),
        Point::method(classes::CONTAINER, 0x180, 0x1148120, "window container dimensions"),
        Point::keep(0x1571540usize, "40 53 48 83 ec 20 48 8b 89 68 01 00 00 48 8b da 48 8b 01 ff 90 80 01 00 00", "background node dimensions")
            .uses(&[native::ATTACHED_NODE, 0x180]),
        Point::method(classes::CONTAINER, 0x168, 0x15ba180, "move the window container"),
    ]
}

// An array index is only a search hint. Never carry a control address, a drag
// delta or even the previous cursor across a sweep, load or window replacement.
thread_local! {
    static PRESSED: Cell<Option<usize>> = const { Cell::new(None) };
}

pub(super) fn captured() -> bool {
    PRESSED.get().is_some()
}

fn registered(m: &Memory, manager: usize) -> Result<std::ops::Range<usize>> {
    let begin = m.ptr(manager + ELEMENTS)?;
    let end = m.ptr(manager + ELEMENTS + 8)?;
    containers::span(begin, end, 8, containers::MOST)?;
    Ok(begin..end)
}

fn find(m: &Memory, manager: usize, background: usize) -> Result<Option<usize>> {
    let elements = registered(m, manager)?;
    // Probe in bounded blocks once at press time. Subsequent display turns
    // check one slot, including when the cursor leaves the window.
    let mut block = [0; 1024];
    for at in (elements.start..elements.end).step_by(block.len()) {
        let len = block.len().min(elements.end - at);
        m.read_into(at, &mut block[..len])?;
        if let Some(slot) = block[..len].chunks_exact(8).position(|bytes| bytes == background.to_le_bytes()) {
            return Ok(Some((at - elements.start) / 8 + slot));
        }
    }
    Ok(None)
}

fn pressed(call: &mut Call) {
    PRESSED.set(None);
    if call.faulted() || !eu4_harmony_core_base::is_main_thread() || !drawing::main_holds() {
        return;
    }
    let m = call.memory();
    let Ok(manager) = m.ptr(m.at(globals::MANAGER)) else { return };
    if manager != 0 {
        PRESSED.set(find(&m, manager, call.arg(0)).ok().flatten());
    }
}

pub(super) fn left_down(m: &Memory) -> Result<Option<bool>> {
    let input = m.ptr(m.at(globals::INPUT))?;
    if input == 0 {
        return Ok(None);
    }
    let mouse = m.ptr(input + MouseInput::MOUSE_OBJECT)?;
    if mouse == 0 || m.vslot(mouse, LEFT_BUTTON)? != m.at(LEFT_DOWN) {
        return Ok(None);
    }
    Ok(Some(m.u8(mouse + LEFT_STATE)? != 0))
}

struct Receiver {
    listener: usize,
    object: usize,
}

/// 0x1571870 dispatches either the single listener or every element in the
/// chain. All delegates except the one native move must be empty for this signal.
fn only_move(m: &Memory, background: usize, expected: GameFunction<4>) -> Result<Option<Receiver>> {
    let signal = background + GuiButton::SIGNAL;
    let single = m.ptr(signal + GuiSignal::AFTER_LISTENERS)?;
    let mut node = if single == 0 { m.ptr(signal + GuiSignal::LISTENERS)? } else { 0 };
    let mut receiver = None;
    for _ in 0..32 {
        let listener = if single != 0 {
            single
        } else if node != 0 {
            m.ptr(node + list::ITEM)?
        } else {
            return Ok(receiver);
        };
        if listener == 0 || m.vslot(listener, LISTENER_METHOD)? != m.at(DISPATCH) {
            return Ok(None);
        }
        let target = m.ptr(listener + TARGET)?;
        if target != 0 {
            if receiver.is_some() || target != m.at(expected) || m.i32(listener + ADJUSTMENT)? != 0 {
                return Ok(None);
            }
            receiver = Some(Receiver { listener, object: m.ptr(listener + CONTEXT)? });
        }
        if single != 0 {
            return Ok(receiver);
        }
        node = m.ptr(node + list::NEXT)?;
    }
    Ok(None)
}

pub(super) fn advance(m: &Memory, scene: &Scene) -> Result<Drag> {
    let Some(index) = PRESSED.get() else { return Ok(Drag::None) };
    let elements = registered(m, scene.manager)?;
    if index >= elements.len() / 8 || left_down(m)? != Some(true) {
        PRESSED.set(None);
        return Ok(Drag::None);
    }
    let bg = m.ptr(elements.start + 8 * index)?;
    if bg == 0
        || m.ptr(bg)? != m.at(classes::BACKGROUND)
        || m.u8(bg + GuiElement::DEAD)? != 0
        || m.u8(bg + GuiElement::VISIBLE)? == 0
        || m.u8(bg + SKIP_UPDATE)? != 0
    {
        PRESSED.set(None);
        return Ok(Drag::None);
    }
    // 0x1572640 can queue the state change while an animation is active.
    // Wait for the native tick to establish the drag and initialize its cursor.
    if m.u8(bg + HAS_PREVIOUS)? == 0 || m.u32(bg + STATE)? != 4 {
        return Ok(Drag::None);
    }
    let now = scene.gui_cursor.xy();
    let packed = u64::from(now[0] as u32) | (u64::from(now[1] as u32) << 32);
    if m.u64(bg + PREVIOUS)? == packed {
        return Ok(Drag::None);
    }
    // Non-window backgrounds have no initialized HOST. Resolve the scrollbar
    // through its own registered movement delegate instead.
    let window = m.u8(bg + WINDOW_BACKGROUND)? != 0;
    let method = if window { MOVE } else { MOVE_THUMB };
    let Some(Receiver { listener, object }) = only_move(m, bg, method)? else { return Ok(Drag::None) };
    let change = if window {
        if !movable_window(m, scene.scene, bg, object)? {
            return Ok(Drag::None);
        }
        let before = m.u64(object + GuiWindow::POSITION)?;
        MOVE.call(m, [object, bg, now.as_ptr() as usize, bg + PREVIOUS])?;
        if m.u64(object + GuiWindow::POSITION)? != before {
            Drag::Window
        } else {
            Drag::Clamped
        }
    } else {
        if !scroll::list_thumb(m, object, listener, bg)? {
            return Ok(Drag::None);
        }
        let value = m.u32(object + scroll::BAR_VALUE)?;
        let position = m.u64(bg + THUMB_POSITION)?;
        MOVE_THUMB.call(m, [object, bg, now.as_ptr() as usize, bg + PREVIOUS])?;
        if m.u32(object + scroll::BAR_VALUE)? != value || m.u64(bg + THUMB_POSITION)? != position {
            Drag::Scrollbar
        } else {
            Drag::Clamped
        }
    };
    // Even at an edge the native tick must not repeat the delta.
    m.write(bg + PREVIOUS, &packed.to_le_bytes())?;
    Ok(change)
}

fn movable_window(m: &Memory, scene: usize, bg: usize, root: usize) -> Result<bool> {
    Ok(root != 0
        && m.ptr(bg + HOST)? == root
        && m.ptr(root + GuiWindow::BACKGROUND)? == bg
        && m.u8(root + GuiWindow::DEAD)? == 0
        && m.u8(root + GuiWindow::OPEN)? != 0
        && m.u8(root + MOVEABLE)? != 0
        && m.ptr(root + WINDOW_SCENE)? == scene
        && m.ptr(root + GuiWindow::GUI)? == m.at(classes::WINDOW_GUI)
        && m.vslot(root, WINDOW_SIZE)? == m.at(GET_SIZE)
        && m.vslot(root, GuiWindow::SET_POSITION)? == m.at(functions::SET_POSITION)
        && sprite::check(m, m.ptr(bg + native::ATTACHED_NODE)?, Operation::Measure)?.ready()
        && m.ptr(native::window_node(m, GuiWindow::from_addr(root).ok_or("null window")?)?)? == m.at(classes::CONTAINER))
}

#[cfg(test)]
mod tests;
