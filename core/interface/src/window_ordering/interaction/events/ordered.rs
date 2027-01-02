//! Mirror the local phases of the idler input pass. The manager owns the
//! queue until its batch observer returns. Never retain a node across it.
use super::super::SHOW_CONTEXT as HINTS;
use super::*;
use eu4_harmony_core_native::{objects::gui::window_gui, points::GameFunction};
use eu4_harmony_core_render::{
    drawing::{interaction, panels::SELECT_HINTS, CONSOLE_WINDOW},
    input::GameCursor,
};

const DISMISS_BEFORE_INPUT: GameFunction<2> = GameFunction::at(0x6e9370);
const DELIVER_TOUCH: GameFunction<2> = GameFunction::at(0x15a28c0);
const PAUSE_TIMELINE: GameFunction<0> = GameFunction::at(0x1430df0);
const CONSOLE_PREV: GameFunction<1> = GameFunction::at(0x166d450);
const CONSOLE_NEXT: GameFunction<1> = GameFunction::at(0x166d4d0);
const CONSOLE_COMPLETE: GameFunction<1> = GameFunction::at(0x166d5e0);
const IS_CONSOLE_KEY: GameFunction<1> = GameFunction::at(0x1560b60);

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(DISMISS_BEFORE_INPUT, "48 85 c9 0f 84 c5 00 00 00 56 48 83", "dismiss windows before GUI input"),
        Point::keep(DELIVER_TOUCH, "48 89 5c 24 20 57 48 83 ec 30 48 8b", "deliver touch input"),
        Point::keep(0x831066, "49 8b 9e b0 03 00 00", "touch controls"),
        Point::keep(0x831075, "48 8b 8b c0 00 00 00 e8 3f 18 d7 00 49 8b d7 48 8b 8b b8 00 00 00 e8 30 18 d7 00", "both touch controllers"),
        Point::keep(0x831090, "49 8b 4e 58 48 8b 01 4d 8b cf 4d 8b 46 68 49 8b 56 60 ff 90 d0 00 00 00", "manager input devices and event queue"),
        Point::keep(0x10b4f00, "40 53 48 83 ec 20 48 8b d9 e8 62 4b", "in-game GUI update"),
        Point::keep(0x8310ba, "48 83 b8 30 01 00 00 00", "GUI hover before province picking"),
        Point::keep(0x8310a8, "49 8b 86 30 03 00 00 48 8b 88 60 03 00 00", "graphical map for input"),
        Point::keep(0x10a88cc, "89 56 2c", "hovered province"),
        Point::keep(0x8310ce, "48 8b 15 b3 ef b0 01", "hint selection window").uses(&[HINTS]),
        Point::keep(0x8310fe, "80 ba 30 02 00 00 00 74 28 49", "hint selection active"),
        Point::keep(
            0x816c89,
            "ff 90 88 00 00 00 48 8b 47 70 66 c7 80 88 00 00 00 01 00 48 8b 4f 68 48 8b 01 ff 50 60 4c 8b 05 cb 91 b2 01 c6 47 7c 01 66 89 6b",
            "game console focus and visibility",
        ),
        Point::keep(CONSOLE_PREV, "40 53 48 83 ec 20 80 79 7c 00 48 8b", "previous game console entry"),
        Point::keep(CONSOLE_NEXT, "40 53 48 83 ec 40 48 8b d9 80 79 7c", "next game console entry"),
        Point::keep(CONSOLE_COMPLETE, "48 89 4c 24 08 55 53 56 57 41 54 41", "complete game console input"),
        Point::keep(IS_CONSOLE_KEY, "48 89 5c 24 08 57 48 83 ec 20 48 8b", "game console binding"),
        Point::keep(
            0x8170c9,
            "48 8b 89 58 06 00 00 48 85 c9 74 10 48 8b 01 48 8d 15 01 f2 54 01 ff 50 68 48 8b c8 48 85 c9 74 11 48 8b 01 45",
            "construction button lookup",
        ),
        Point::keep(0x816b88, "48 8b 8e e0 12 00 00 48 85 c9 74 31 80 b9 bb 00 00 00 00", "timeline playback active"),
        Point::keep(PAUSE_TIMELINE, "48 89 5c 24 08 57 48 83 ec 20", "pause timeline playback"),
    ]
}

pub(in super::super) fn dispatch(m: &Memory, idler: usize, progress: &mut Progress) -> Result<bool> {
    let alive = interaction::input_lifetime();
    panels::GuiInputs::retry(m, idler);
    alive()?;
    let Some(root) = panels::ordered_root() else { return Ok(false) };
    let queue = idler + InGameIdler::EVENTS;
    let manager = m.ptr(idler + 0x58)?;
    if manager == 0 {
        return Err("missing GUI manager".into());
    }
    let has_events = pending(m, idler)?;
    let focused = || m.ptr(manager + GuiManager::FOCUSED_LISTENER).map(|at| at != 0);
    let editing = focused()?;
    let captured = !buttons::available(m, manager)? || m.ptr(m.at(CAPTURED))? != 0;
    let last_hover = m.ptr(manager + 0x130)?;
    let active = editing || captured || m.ptr(manager + 0x140)? != 0 || last_hover != 0;
    if has_events || active {
        super::super::super::flush(m)?;
        alive()?;
        if let Some(cursor) = eu4_harmony_core_render::input::game_cursor(m) {
            super::super::super::prepare_scene_for_wheel(m, cursor)?;
        }
        alive()?;
        DISMISS_BEFORE_INPUT.call(m, [m.ptr(idler + DISMISS_ON_RELEASE)?, queue])?;
        alive()?;
        // The native ledger double-click walk follows unprojected row pointers.
        let touch = m.ptr(idler + 0x3b0)?;
        if touch != 0 && contains_touch(m, queue)? {
            for offset in [0xc0, 0xb8] {
                let device = m.ptr(touch + offset)?;
                if device != 0 {
                    DELIVER_TOUCH.call(m, [device, queue])?;
                    alive()?;
                }
            }
        }
        // These are device pointers. Edit boxes read their own performance counter.
        m.call(m.vslot(manager, 0xd0)?, &[manager, m.ptr(idler + 0x60)?, m.ptr(idler + 0x68)?, queue])?;
        alive()?;
        progress.button = has_events;
        progress.caret = editing || focused()?;
        progress.pointer = captured || m.ptr(manager + 0x130)? != last_hover;
    }
    drag::sync_ordered();
    buttons::sync_ordered();
    let hovered = m.ptr(manager + 0x130)? != 0;
    if hovered {
        interaction::hover_province(m, idler, None)?;
    }
    interaction::map_motion(m, idler)?;
    let mut hinted = false;
    let mut node = m.ptr(queue + list::HEAD)?;
    while node != 0 {
        let next = m.ptr(node + EVENT_NEXT)?;
        let device = m.u32(node + MouseInput::DEVICE)?;
        let handled = m.u16(node + HANDLED)?;
        let mut keep = false;
        if handled & 1 == 0 && m.u8(node + REMOVED)? == 0 && m.u8(node + CAPTURE)? == 0 {
            let focus = focused()?;
            match device {
                MouseInput::MOUSE => {
                    let button = m.u32(node + MouseInput::BUTTON)?;
                    let kind = m.u32(node + MouseInput::KIND)?;
                    if !hinted && button == MouseInput::RIGHT && handled == 0 {
                        let hints = m.ptr(m.at(HINTS))?;
                        if hints != 0 && m.u8(hints + 0x230)? != 0 {
                            SELECT_HINTS.call(m, [hints])?;
                            alive()?;
                            hinted = true;
                        }
                    }
                    if kind == 1 {
                        if !hovered {
                            let pos = GameCursor::from_raw([m.i32(node + 0x20)?, m.i32(node + 0x24)?]);
                            interaction::hover_province(m, idler, Some(pos))?;
                        }
                        keep = true;
                    } else if button == 4 {
                        keep = !interaction::wheel_blocked(m);
                    } else if button == 3 {
                        keep = true;
                    } else if handled == 0 && matches!(button, 1 | 2) && matches!(kind, 3..=5) {
                        map::edge(m, idler, node, None)?;
                    }
                }
                1 | 2 if handled == 0 => {
                    if key(m, idler, node, device, focus, root)? {
                        alive()?;
                        m.write(node + HANDLED, &u16::MAX.to_le_bytes())?;
                    } else {
                        keep = !focus && device == 1 && (0x4000004f..=0x40000052).contains(&m.u32(node)?);
                    }
                }
                _ => {}
            }
        }
        alive()?;
        if !keep {
            remove(m, queue, node)?;
        }
        node = next;
    }
    progress.remaining = if pending(m, idler)? { Remaining::Camera } else { Remaining::Empty };
    Ok(buttons::available(m, manager)? && m.ptr(m.at(CAPTURED))? == 0 && !drag::captured() && !buttons::held() && !interaction::map_held(1))
}

fn contains_touch(m: &Memory, queue: usize) -> Result<bool> {
    let mut node = m.ptr(queue + list::HEAD)?;
    while node != 0 {
        if m.u32(node + MouseInput::DEVICE)? == 3 {
            return Ok(true);
        }
        node = m.ptr(node + EVENT_NEXT)?;
    }
    Ok(false)
}

pub(super) fn key(m: &Memory, idler: usize, node: usize, device: u32, focused: bool, root: panels::PublicationRoot) -> Result<bool> {
    if !focused {
        if let Some(control) = time_key(m, node, device)? {
            if control == TimeControl::Toggle && eu4_harmony_core_render::drawing::displayed_map_mode(m, idler)? == 0x25 {
                let timeline = m.ptr(idler + 0x12e0)?;
                if timeline != 0 && m.u8(timeline + 0xbb)? != 0 {
                    PAUSE_TIMELINE.call(m, [])?;
                }
            } else {
                control.try_shortcut(m, IdlerId::from_addr(idler)).map_err(|_| "time input queue full")?;
            }
            return Ok(true);
        }
    }
    if device != 1 {
        return Ok(false);
    }
    let code = m.u32(node)?;
    let modifier = m.i32(node + buttons::MODIFIER)?;
    if console(m, node, code, modifier, focused)? {
        return Ok(true);
    }
    match (code, modifier) {
        (0x1b, 0) => map::escape(m, idler, root)?,
        _ if focused => return Ok(false),
        (8 | 0x4000004a, 0) => interaction::center_capital(m, idler)?,
        (0x62, 0) if root.viewer.acting_country().is_some() => builder(m, idler, node)?,
        (0x6c, 0) => ledger(m, idler, node)?,
        (0x30..=0x39, 0 | 1) => {
            interaction::map_group(m, idler, (code - 0x30) as usize, modifier == 1)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn ledger(m: &Memory, idler: usize, node: usize) -> Result<()> {
    if let Some(button) = panels::ledger_button_on_gui(m, idler)? {
        let button = button.addr();
        m.call(m.vslot(button, 0x48)?, &[button, node, 0])?;
        if m.u16(node + HANDLED)? != 0 {
            return Ok(());
        }
    }
    panels::toggle_ledger_on_gui(m, idler)?;
    Ok(())
}

fn builder(m: &Memory, idler: usize, node: usize) -> Result<()> {
    let top = m.ptr(idler + 0x12d8)?;
    if top != 0 {
        let window = m.ptr(top + 0x658)?;
        if window != 0 {
            let button = m.call(m.vslot(window, 0x68)?, &[window, c"open_build_interface_button".as_ptr() as usize])?;
            if button != 0 {
                m.call(m.vslot(button, 0x48)?, &[button, node, 0])?;
                if m.u16(node + HANDLED)? != 0 {
                    return Ok(());
                }
            }
        }
    }
    let owner = m.ptr(idler + 0x1100)?;
    if owner != 0 && !panels::close_builder_on_gui(m, idler, false)? {
        panels::open_builder_on_gui(m, owner, 0)?;
    }
    Ok(())
}

fn console(m: &Memory, node: usize, code: u32, modifier: i32, focused: bool) -> Result<bool> {
    let wnd = m.ptr(m.at(CONSOLE_WINDOW))?;
    if wnd == 0 || modifier == -1 {
        return Ok(false);
    }
    let open = m.u8(wnd + 0x7c)? != 0;
    if !open && focused {
        return Ok(false);
    }
    if open && modifier == 0 {
        let action = match code {
            0x40000052 => Some(CONSOLE_PREV),
            0x40000051 => Some(CONSOLE_NEXT),
            9 => Some(CONSOLE_COMPLETE),
            _ => None,
        };
        if let Some(action) = action {
            action.call(m, [wnd])?;
            return Ok(true);
        }
    }
    if IS_CONSOLE_KEY.call(m, [node])? as u8 == 0 {
        return Ok(false);
    }
    let window = m.ptr(wnd + 0x68)?;
    let gui = window + GuiWindow::GUI;
    m.call(m.vslot(gui, if open { window_gui::HIDE } else { window_gui::SHOW })?, &[gui])?;
    if !open {
        m.write(m.ptr(wnd + 0x70)? + 0x88, &1u16.to_le_bytes())?;
        m.call(m.vslot(window, 0x60)?, &[window])?;
    }
    m.write(wnd + 0x7c, &[u8::from(!open)])?;
    Ok(true)
}
