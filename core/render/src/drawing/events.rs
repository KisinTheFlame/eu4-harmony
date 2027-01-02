use super::*;
pub(super) const EVENT_LIST_TAIL: usize = 0x08;
pub(super) const EVENT_LIST_COUNT: usize = 0x10;
pub(super) const EVENT_LIST_ITERATING: usize = 0x14;
pub(super) const EVENT_ACTION: usize = eu4_harmony_core_native::objects::gui::MouseInput::KIND;
pub(super) const EVENT_XREL: usize = 0x28;
pub(super) const EVENT_YREL: usize = 0x2c;
pub(super) const EVENT_HANDLED: usize = 0x54;
pub(super) const EVENT_PREV: usize = 0x58;
pub(super) const EVENT_PENDING_DELETE: usize = 0x68;
pub(super) const EVENT_NODE_SIZE: usize = 0x70;
pub(super) const GUI_HOVERED: usize = 0x130;

/// An empty event list handed to `CAMERA_UPDATE` when a GUI element or focused
/// edit box needs the pending wheel/arrow event instead of the GUI map camera.
pub(super) static NO_EVENTS: [usize; 2] = [0, 0];

pub(super) fn is_unhandled_mouse_motion(m: &Memory, node: usize) -> bool {
    m.i32(node + EVENT_KIND).is_ok_and(|k| k == 0)
        && m.i32(node + EVENT_ACTION).is_ok_and(|a| a == 1)
        && m.i32(node + EVENT_SUBTYPE).is_ok_and(|s| s == 0)
        && m.u16(node + EVENT_HANDLED).is_ok_and(|h| h == 0)
        && m.u8(node + EVENT_PENDING_DELETE).is_ok_and(|d| d == 0)
}

/// Collapses contiguous runs of unhandled `SDL_MOUSEMOTION` nodes in the
/// in-game idler's pending event list (`idler + 0x1208`) down to the latest
/// node in each run, summing `xrel`/`yrel` into the kept tail node and freeing
/// dropped predecessors via `free_node`.
///
/// Preserves all non-motion events (clicks, button presses/releases, wheel,
/// keyboard, touch) and already-handled motion nodes in exact relative order,
/// and refuses to mutate the list while its re-entrancy `iterating` flag
/// (`+0x14`) is non-zero or any list invariant is violated.
pub(super) fn coalesce_mouse_motion_events_with(m: &Memory, events_addr: usize, mut free_node: impl FnMut(usize)) -> usize {
    const MAX_VISITED: usize = 65_536;
    if m.u8(events_addr + EVENT_LIST_ITERATING).unwrap_or(1) != 0 {
        return 0;
    }
    let Ok(mut node) = m.ptr(events_addr) else {
        return 0;
    };
    let mut dropped = 0usize;
    let mut visited = 0usize;
    while node != 0 && visited < MAX_VISITED {
        visited += 1;
        let Ok(next) = m.ptr(node + EVENT_NEXT) else {
            break;
        };
        if next == 0 || !is_unhandled_mouse_motion(m, node) || !is_unhandled_mouse_motion(m, next) {
            node = next;
            continue;
        }
        let Ok(prev) = m.ptr(node + EVENT_PREV) else {
            break;
        };
        let Ok(node_xrel) = m.i32(node + EVENT_XREL) else {
            break;
        };
        let Ok(node_yrel) = m.i32(node + EVENT_YREL) else {
            break;
        };
        let Ok(next_xrel) = m.i32(next + EVENT_XREL) else {
            break;
        };
        let Ok(next_yrel) = m.i32(next + EVENT_YREL) else {
            break;
        };
        let Ok(head) = m.ptr(events_addr) else {
            break;
        };
        let Ok(tail) = m.ptr(events_addr + EVENT_LIST_TAIL) else {
            break;
        };
        let Ok(count) = m.i32(events_addr + EVENT_LIST_COUNT) else {
            break;
        };
        if next == node
            || prev == node
            || tail == node
            || count < 2
            || (prev == 0) != (head == node)
            || m.ptr(next + EVENT_PREV).unwrap_or(0) != node
            || (prev != 0 && m.ptr(prev + EVENT_NEXT).unwrap_or(0) != node)
        {
            break;
        }

        // Unlink `node` completely and check every write before committing
        // accumulated deltas or freeing `node` (restoring links on error).
        if prev != 0 {
            if m.write(prev + EVENT_NEXT, &(next as u64).to_le_bytes()).is_err() {
                break;
            }
            if m.write(next + EVENT_PREV, &(prev as u64).to_le_bytes()).is_err() {
                let _ = m.write(prev + EVENT_NEXT, &(node as u64).to_le_bytes());
                break;
            }
        } else {
            if m.write(next + EVENT_PREV, &0u64.to_le_bytes()).is_err() {
                break;
            }
            if m.write(events_addr, &(next as u64).to_le_bytes()).is_err() {
                let _ = m.write(next + EVENT_PREV, &(node as u64).to_le_bytes());
                break;
            }
        }
        let _ = m.write(events_addr + EVENT_LIST_COUNT, &(count - 1).to_le_bytes());
        let sum_x = next_xrel.saturating_add(node_xrel);
        let sum_y = next_yrel.saturating_add(node_yrel);
        let _ = m.write(next + EVENT_XREL, &sum_x.to_le_bytes());
        let _ = m.write(next + EVENT_YREL, &sum_y.to_le_bytes());
        free_node(node);
        dropped += 1;
        node = next;
    }
    dropped
}

/// Coalesces redundant queued `SDL_MOUSEMOTION` nodes before GUI scans or
/// `CInGameIdler::Update` (`0x8137c0`) so high-polling-rate mice do not run
/// `0x10a87c0`'s full 3D picking raycast once per raw mouse sample.
pub(super) fn coalesce_mouse_motion_events(m: &Memory, events_addr: usize) {
    let _ = coalesce_mouse_motion_events_with(m, events_addr, |node| {
        if let Err(e) = eu4_harmony_core_native::game_heap::delete(m, node, EVENT_NODE_SIZE) {
            log!("drawing: failed to free coalesced mouse-motion event {node:#x}: {e}");
        }
    });
}

/// Checks whether the in-game idler's pending event list (`idler + 0x1208`)
/// contains a mouse-wheel event (`kind == 0`, `subtype == 4`).
pub(super) fn event_list_has_wheel(m: &Memory, events_addr: usize) -> bool {
    let Ok(mut node) = m.ptr(events_addr) else {
        return false;
    };
    let mut visited = 0usize;
    while node != 0 && visited < interaction::MAX_EVENTS {
        let kind = m.i32(node + EVENT_KIND).unwrap_or(-1);
        let subtype = m.i32(node + EVENT_SUBTYPE).unwrap_or(-1);
        if kind == 0 && subtype == 4 {
            return true;
        }
        node = m.ptr(node + EVENT_NEXT).unwrap_or(0);
        visited += 1;
    }
    false
}

/// Checks whether the in-game idler's pending event list (`idler + 0x1208`)
/// contains an arrow-key event (`kind == 1`, `SDLK_RIGHT..=SDLK_UP` at `+0`).
pub(super) fn event_list_has_arrow(m: &Memory, events_addr: usize) -> bool {
    const SDLK_RIGHT: u32 = 0x4000_004f;
    const SDLK_UP: u32 = 0x4000_0052;
    let Ok(mut node) = m.ptr(events_addr) else {
        return false;
    };
    let mut visited = 0usize;
    while node != 0 && visited < interaction::MAX_EVENTS {
        let kind = m.i32(node + EVENT_KIND).unwrap_or(-1);
        if kind == 1 {
            let key = m.u32(node).unwrap_or(0);
            if (SDLK_RIGHT..=SDLK_UP).contains(&key) {
                return true;
            }
        }
        node = m.ptr(node + EVENT_NEXT).unwrap_or(0);
        visited += 1;
    }
    false
}

/// An inline session update at 0x813fae can change the page or put a
/// popup in front of it. Recheck at 0x815028, before the dispatcher
/// copies the queue. Occluded frames may never reach this call.
pub(super) fn recheck_input(call: &mut Call) {
    if on_main() {
        panels::dialogs::input::begin_native_input(call);
    }
    if !on_main() || TURN.with(Scheduler::cancelled) {
        return;
    }
    if let Some(hooks) = HOOKS.get() {
        let m = eu4_harmony_core_native::hooked_memory();
        if let Err(error) = (hooks.recheck_input)(&m, call.arg(0)) {
            log!("drawing: could not verify projected input: {error}");
        }
    }
}

/// A display pass can change which roots participate in all three
/// prepared lists without moving the cursor or opening a live page.
/// Restore live ordering before a native callback can inspect the lists.
pub(super) fn restore_panel_lists(m: &Memory) {
    if panels::take_rebuild() {
        gui::release_projection(m);
        if TURN.with(Scheduler::cancelled) {
            return;
        }
        if let Some(hooks) = HOOKS.get() {
            if let Err(error) = (hooks.prepare_scene)(m) {
                log!("drawing: GUI panel lists could not be restored: {error}");
            }
        }
    }
}

/// Refreshes the native GUI scene's `HIT_LIST` before `CInGameIdler::Update`
/// dispatches a pending wheel event when the cursor moved while GUI frames were
/// reusing GUI draw lists.
pub(super) fn refresh_gui_hits_for_wheel(m: &Memory, idler: usize) {
    if !staged::is_active() || !event_list_has_wheel(m, idler + InGameIdler::EVENTS) {
        return;
    }
    let Some(cursor) = crate::input::game_cursor(m) else {
        return;
    };
    let Some(h) = HOOKS.get() else {
        return;
    };
    if let Err(e) = (h.prepare_scene_for_wheel)(m, cursor) {
        log!("drawing: GUI wheel hits could not be refreshed: {e}");
    }
}

/// Use the refreshed hit list. The native hover can still name a panel
/// the mouse left between world updates.
pub(super) fn gui_blocks_wheel(m: &Memory) -> bool {
    match HOOKS.get().and_then(|h| (h.hit_list_top_owner)(m).ok()) {
        Some(owner) => owner.is_some_and(|elem| gui_element_blocks_wheel(m, elem)),
        None => true,
    }
}

pub(super) fn gui_element_blocks_wheel(m: &Memory, elem: usize) -> bool {
    m.u8(elem + ALLOWS_WHEEL).is_ok_and(|v| v == 0)
}

/// Checks whether any visible, live GUI element at the current game cursor
/// intercepts mouse-wheel scrolling, using a zero-mutation hit-test against
/// the prepared `DRAW_LIST` (mirroring `0x14ea3d0`'s multi-candidate walk).
/// Conservatively returns `true` if the live cursor or hit-test is unavailable
/// so panel scrolling never leaks to map zoom.
pub(super) fn gui_blocks_wheel_at_live_cursor(m: &Memory) -> bool {
    let Some(cursor) = crate::input::game_cursor(m) else {
        return true;
    };
    let Some(h) = HOOKS.get() else {
        return true;
    };
    match (h.hit_list_any_owner_at)(m, cursor, gui_element_blocks_wheel) {
        Ok(blocks) => blocks,
        Err(e) => {
            log_once!("drawing: live GUI wheel hit-test failed: {e}");
            true
        }
    }
}

/// Whether a GUI edit box currently holds keyboard focus (`[GUI_MANAGER + 0x210]`).
pub(super) fn gui_edit_box_focused(m: &Memory) -> bool {
    let focused = || -> eu4_harmony_core_base::Result<bool> {
        let Some(gui) = GuiManager::current(m)? else {
            return Ok(false);
        };
        let listener = gui.focused_listener(m)?;
        if listener == 0 || m.ptr(listener)? != m.at(EDIT_BOX_LISTENER) {
            return Ok(false);
        }
        let Some(edit_box) = listener.checked_sub(GuiEditBox::LISTENER).and_then(GuiEditBox::from_addr) else {
            return Ok(false);
        };
        edit_box.focused(m)
    };
    focused().unwrap_or(false)
}
