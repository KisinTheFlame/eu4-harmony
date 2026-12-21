//! The in-game idler's input list, owned by the main thread. Keep SDL's
//! original nodes until a native control has actually accepted an event.
mod handoff;
mod map;
use super::{
    super::native::{self, HANDLED},
    buttons, drag, pointer, scroll, Scene, Wheel,
};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    game_heap,
    memory::Memory,
    objects::{
        gui::{events::NEXT as EVENT_NEXT, globals},
        list, GuiManager, GuiWindow, InGameIdler, MouseInput,
    },
    points::Point,
    probes::wheel_deferred,
};
const ALLOWS_WHEEL: usize = eu4_harmony_core_native::objects::gui::GuiElement::ALLOWS_WHEEL;
use eu4_harmony_core_render::drawing::interaction::{camera_accepts_input, minimap_pressed, press_minimap, Progress, Remaining, MAX_EVENTS};
pub(in super::super) use handoff::{batch_end, forget_input};
pub(super) use handoff::{native_edge, native_press, remember_press, reserved};
pub use handoff::{recheck_input, reserve_input};

use eu4_harmony_core_render::drawing::panels::{IdlerId, TimeControl, TimeShortcutRefusal};

fn time_key(m: &Memory, node: usize, source: u32) -> Result<Option<TimeControl>> {
    Ok(match source {
        1 if matches!(m.u32(node)?, 0x20 | 0x4000_0048) && m.i32(node + buttons::MODIFIER)? == 0 => Some(TimeControl::Toggle),
        2 => match m.u8(node + CHARACTER)? {
            b'+' => Some(TimeControl::Faster),
            b'-' => Some(TimeControl::Slower),
            _ => None,
        },
        _ => None,
    })
}

fn time_key_available(m: &Memory, manager: usize, node: usize) -> Result<bool> {
    Ok(manager != 0 && m.ptr(manager + GuiManager::FOCUSED_LISTENER)? == 0 && m.u16(node + HANDLED)? == 0 && m.u8(node + CAPTURE)? == 0)
}

fn native_time_key(m: &Memory, idler: IdlerId, node: usize, control: TimeControl) {
    match TimeControl::retry_deferred(m, idler).and_then(|()| control.try_shortcut(m, idler)) {
        Ok(_) => {
            let _ = m.write(node + HANDLED, &u16::MAX.to_le_bytes());
        }
        Err(TimeShortcutRefusal::Full) => control.defer_shortcut(),
    }
}

// Mixed batches and focused GUI handlers reach the idler after the GUI
// has had first refusal. Replace only the unconsumed time shortcuts.
// Both original branches overwrite flags before their first conditional.
eu4_harmony_core_native::mid_hook! {
    TIME_KEY(ctx) -> Key = 0x816b1c, Other = 0x816dc4, Done = 0x816e54 => {
        let m = eu4_harmony_core_native::hooked_memory();
        let node = ctx.rbx;
        let source = m.u32(node + MouseInput::DEVICE).unwrap_or_default();
        ctx.rax = source as usize;
        if let Ok(Some(control)) = time_key(&m, node, source) {
            if control.routes_input(&m, IdlerId::from_addr(ctx.rsi)) {
                if m.ptr(m.at(globals::MANAGER)).and_then(|manager| time_key_available(&m, manager, node)) == Ok(true) {
                    native_time_key(&m, IdlerId::from_addr(ctx.rsi), node, control);
                }
                return Exit::Done;
            }
        }
        if source == 1 { Exit::Key } else { Exit::Other }
    }
}

const DELTA: usize = 0x1c;
const CHARACTER: usize = 0x10;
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
    let mut points = map::points();
    points.extend([
        Point::mid_hook(0x816b10, "8b 43 50 83 f8 01", "route time shortcuts after GUI input", &TIME_KEY).uses(&[MouseInput::DEVICE]),
        Point::keep(0x816b1c, "8b 03 85 c0 74 66 8b 4b 08", "unmodified pause shortcut").uses(&[buttons::MODIFIER]),
        Point::keep(0x816dc4, "83 f8 02 0f 85 87 00 00 00 0f b6 43 10 84 c0 74 7f 3c 2b 75 39", "speed shortcuts use character events").uses(&[CHARACTER]),
        Point::keep(0x816e54, "41 80 b8 66 1e 00 00 07", "continue after the time shortcut"),
        Point::keep(0x831039, "49 8b 8e 28 05 00 00 e8 2b 83 eb ff", "dismiss this window before GUI dispatch").uses(&[DISMISS_ON_RELEASE]),
        Point::keep(0x831045, "49 8b 8e 78 16 00 00 48 85 c9 74 15 48 8b 41 38 80 b8 f5 00 00 00 00", "active list overlay receives input first").uses(&[
            InGameIdler::OVERLAY,
            OVERLAY_WINDOW,
            GuiWindow::OPEN,
        ]),
        Point::keep(0x14ea5d8, "41 83 7e 14 04 75 2f e8 5c 11 00 00 48 8b 0d c5 f0 e5 00", "release checks popup and captured listener").uses(&[CAPTURED]),
        Point::keep(0x14eb746, "48 8b 1d 5b df e5 00 48 85 db 74 72 80 bb 18 02 00 00 00", "popup active on release").uses(&[POPUP, POPUP_ACTIVE]),
        Point::keep(0x10a87fa, "83 7b 14 01", "map pointer motion event").uses(&[MouseInput::KIND]),
        Point::keep(0x109e7b0, "8b 43 1c", "camera wheel delta").uses(&[DELTA]),
        Point::keep(0x109e7d4, "83 7b 14 03 75 64 83 f8 03", "camera middle button press").uses(&[MouseInput::KIND]),
        Point::keep(0x109e82f, "3d 4f 00 00 40", "camera right arrow key"),
        Point::keep(0x14e9c12, "88 43 56", "input event capture flag").uses(&[CAPTURE]),
        Point::keep(0x14e9ca0, "48 8b 8e 10 02 00 00 48 85 c9 74 49 48 8b 01 48 8d 53 10", "focused character delivery")
            .uses(&[GuiManager::FOCUSED_LISTENER, CHARACTER]),
        Point::keep(0x14e9d44, "45 38 66 14 74 06 c6 43 68 01 eb 3c 48 8b 4b 58", "GUI input list removal during a walk").uses(&[
            list::CHANGING,
            REMOVED,
            PREVIOUS,
        ]),
        Point::keep(0x14e9d71, "49 3b 5e 08 75 04 49 89 4e 08 ba 70 00 00 00", "GUI input list tail and event size").uses(&[list::TAIL, NODE_SIZE]),
        Point::keep(0x14e9d88, "41 ff 4e 10", "GUI input list count").uses(&[list::COUNT]),
    ]);
    points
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
    left: bool,
    right: bool,
    shortcuts: bool,
    camera: bool,
}

impl Navigation {
    /// 0x6e9370 may close a window before dispatch. 0x14ea3d0 may
    /// end a capture or dismiss a popup. A pending map selection also
    /// needs 0x116d6c0 before the camera can move.
    fn available(&self, m: &Memory, idler: usize) -> Result<bool> {
        let overlay = m.ptr(idler + InGameIdler::OVERLAY)?;
        if overlay != 0 && m.u8(m.ptr(overlay + OVERLAY_WINDOW)? + GuiWindow::OPEN)? != 0 {
            return Ok(false);
        }
        let selection = m.ptr(idler + InGameIdler::SELECTION)?;
        if selection == 0 || m.u8(selection + InGameIdler::SELECTION_ACTIVE)? != 0 || self.prior_press && !minimap_pressed(idler) && !buttons::held() {
            return Ok(false);
        }
        if self.release {
            let window = m.ptr(idler + DISMISS_ON_RELEASE)?;
            let popup = m.ptr(m.at(POPUP))?;
            if window != 0 && m.u8(window + GuiWindow::OPEN)? != 0 || popup != 0 && m.u8(popup + POPUP_ACTIVE)? != 0 || m.ptr(m.at(CAPTURED))? != 0 {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The whole list has already passed inspect(). Retain motion for the
    /// map. Release each accepted node before applying its action, and
    /// obtain a fresh candidate list for the next click or shortcut.
    fn buttons(&self, m: &Memory, idler: usize, scene: &Scene, progress: &mut Progress) -> Result<bool> {
        buttons::retry(m, idler, scene)?;
        if TimeControl::retry_deferred(m, IdlerId::from_addr(idler)).is_err()
            || self.camera
            || self.wheel
            || !(self.left || self.shortcuts)
            || minimap_pressed(idler)
            || drag::captured()
            || !scene.allows_wheel(m)?
            || !buttons::available(m, scene.manager)?
            || !self.available(m, idler)?
            || (self.shortcuts && m.ptr(scene.manager + GuiManager::FOCUSED_LISTENER)? != 0)
        {
            return Ok(false);
        }
        let queue = idler + InGameIdler::EVENTS;
        let mut node = m.ptr(queue + list::HEAD)?;
        let mut motion = false;
        let mut typed = None;
        while node != 0 {
            let next = m.ptr(node + EVENT_NEXT)?;
            let source = m.u32(node + MouseInput::DEVICE)?;
            if let Some(control) = time_key(m, node, source)? {
                // Preserve timeline Space for the native world frame, including
                // when a GUI button also advertises the shortcut.
                if control == TimeControl::Toggle && !control.routes_input(m, IdlerId::from_addr(idler)) {
                    return Ok(false);
                }
                let matched = source == 2 && typed == Some(m.u8(node + CHARACTER)?);
                if !matched
                    && control.routes_input(m, IdlerId::from_addr(idler))
                    && time_key_available(m, scene.manager, node)?
                    && scene.allows_input(m)?
                    && m.ptr(scene.manager + super::FOCUS)? == 0
                    && (source == 2 || buttons::shortcut_targets(m, scene, node)?.is_empty())
                {
                    match control.try_shortcut(m, IdlerId::from_addr(idler)) {
                        Ok(true) => remove(m, queue, node)?,
                        Ok(false) | Err(TimeShortcutRefusal::Full) => return Ok(false),
                    }
                    typed = (source == 1 && control == TimeControl::Toggle).then_some(b' ');
                    progress.button = true;
                    node = next;
                    continue;
                }
            }
            let input = match source {
                MouseInput::MOUSE if m.u32(node + MouseInput::KIND)? == 1 => {
                    motion = true;
                    typed = None;
                    node = next;
                    continue;
                }
                MouseInput::MOUSE if m.u32(node + MouseInput::KIND)? == MouseInput::PRESSED => buttons::Input::Press,
                MouseInput::MOUSE => buttons::Input::Release,
                1 => buttons::Input::Key(node),
                2 if typed == Some(m.u8(node + CHARACTER)?.to_ascii_lowercase()) => {
                    // Only the matching key's immediate character, with no
                    // focused listener, has no remaining consumer.
                    remove(m, queue, node)?;
                    typed = None;
                    node = next;
                    continue;
                }
                _ => return Ok(false),
            };
            typed = if matches!(input, buttons::Input::Key(_)) {
                u8::try_from(m.u32(node)?).ok().filter(u8::is_ascii).map(|byte| byte.to_ascii_lowercase())
            } else {
                None
            };
            // Map routing left this Escape for the native keyboard walk.
            // A shortcut must not jump ahead of capture or a modal window.
            if matches!(input, buttons::Input::Key(_))
                && m.u32(node)? == 0x1b
                && m.i32(node + buttons::MODIFIER)? == 0
                && eu4_harmony_core_render::drawing::panels::uses_ordered_inputs()
            {
                return Ok(false);
            }
            if !buttons::dispatch(m, idler, scene, input, || remove(m, queue, node))? {
                return Ok(false);
            }
            progress.button = true;
            node = next;
        }
        progress.remaining = if motion { Remaining::Motion } else { Remaining::Empty };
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
            if m.u32(node + MouseInput::DEVICE)? == MouseInput::MOUSE
                && m.u32(node + MouseInput::KIND)? == MouseInput::PRESSED
                && m.u32(node + MouseInput::BUTTON)? == 1
            {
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
        if m.u32(event + MouseInput::DEVICE)? == MouseInput::MOUSE && m.u32(event + MouseInput::BUTTON)? == 4 {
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
        match m.u32(node + MouseInput::DEVICE)? {
            MouseInput::MOUSE => match (m.u32(node + MouseInput::KIND)?, m.u32(node + MouseInput::BUTTON)?) {
                (1, 0) => moves += 1,
                (MouseInput::PRESSED, 4) if matches!(m.i32(node + DELTA)?, -1 | 1) && m.u8(node + CAPTURE)? == 0 => wheels += 1,
                (MouseInput::PRESSED, 4) => {
                    wheel_deferred("wheel capture or delta");
                    return Ok(Batch::Keep(Remaining::World));
                }
                (kind @ (MouseInput::PRESSED | 4), 2) if m.u8(node + CAPTURE)? == 0 => {
                    navigation.right = true;
                    navigation.release |= kind == 4;
                }
                (MouseInput::PRESSED, 3) => navigation.camera = true,
                (MouseInput::PRESSED, 1) if m.u8(node + CAPTURE)? == 0 => {
                    navigation.first_press.get_or_insert(node);
                    navigation.left = true;
                }
                (4, button @ (1 | 3)) if m.u8(node + CAPTURE)? == 0 => {
                    navigation.release = true;
                    navigation.prior_press |= button == 1 && navigation.first_press.is_none();
                    navigation.camera |= button == 3;
                    navigation.left |= button == 1;
                }
                _ => return Ok(Batch::Keep(Remaining::World)),
            },
            1 if (0x4000_004f..=0x4000_0052).contains(&m.u32(node)?) => navigation.camera = true,
            1 if m.u8(node + CAPTURE)? == 0 => navigation.shortcuts = true,
            2 if m.u8(node + CAPTURE)? == 0 && (navigation.shortcuts || time_key(m, node, 2)?.is_some()) => navigation.shortcuts = true,
            _ => return Ok(Batch::Keep(Remaining::World)),
        }
        previous = node;
        node = m.ptr(node + EVENT_NEXT)?;
    }
    if node != 0 || previous != tail || (navigation.left && navigation.right) {
        return Ok(Batch::Keep(Remaining::World));
    }
    Ok(if count == 0 {
        Batch::Keep(Remaining::Empty)
    } else if moves == count {
        // The map still needs the original motion nodes at 0x10a87c0.
        Batch::Keep(Remaining::Motion)
    } else if wheels == count {
        Batch::Wheels(count)
    } else if navigation.right || navigation.first_press.is_some() || navigation.release || wheels != 0 || navigation.shortcuts {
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
    eu4_harmony_core_render::drawing::interaction::map_motion(m, idler)?;
    let mut inspected = inspect(m, queue)?;
    if let Batch::Navigation(turn) = &inspected {
        map::local(m, idler, scene, turn, progress)?;
        if progress.button {
            inspected = inspect(m, queue)?;
        }
    }
    match inspected {
        Batch::Navigation(turn) if turn.right => progress.remaining = Remaining::World,
        Batch::Navigation(turn) => {
            if !turn.buttons(m, idler, scene, progress)? {
                if turn.left || turn.shortcuts {
                    super::trace(format_args!("deferred input: left={} shortcut={} held={}", turn.left, turn.shortcuts, buttons::held()));
                }
                progress.remaining = if turn.shortcuts || progress.button || buttons::held() { Remaining::World } else { turn.route(m, idler, scene)? };
            }
        }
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
    if progress.remaining == Remaining::World {
        reserve_input(m, idler, false)?;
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

#[test]
fn a_focused_listener_blocks_time_keys_in_mixed_batches() {
    use eu4_harmony_core_native::test_image::Object;
    let m = Memory { base: 0 };
    let manager = Object::new(GuiManager::FOCUSED_LISTENER + 8);
    for (source, key) in [(1, 0x20), (1, 0x4000_0048), (2, 43), (2, 45)] {
        let node = Object::new(0x58).u32(0, key).u8(CHARACTER, key as u8);
        assert!(time_key(&m, node.at(), source).unwrap().is_some());
        manager.set(GuiManager::FOCUSED_LISTENER, &1usize.to_ne_bytes());
        assert!(!time_key_available(&m, manager.at(), node.at()).unwrap());
        manager.set(GuiManager::FOCUSED_LISTENER, &0usize.to_ne_bytes());
        assert!(time_key_available(&m, manager.at(), node.at()).unwrap());
    }
}

#[test]
fn time_shortcuts_distinguish_key_source_modifier_and_typed_character() {
    use eu4_harmony_core_native::test_image::Object;
    let m = Memory { base: 0 };
    for key in [0x20, 0x4000_0048] {
        let node = Object::new(0x58).u32(0, key);
        assert_eq!(time_key(&m, node.at(), 1), Ok(Some(TimeControl::Toggle)));
        node.set(buttons::MODIFIER, &1i32.to_ne_bytes());
        assert_eq!(time_key(&m, node.at(), 1), Ok(None));
    }
    for (byte, op) in [(b'+', Some(TimeControl::Faster)), (b'-', Some(TimeControl::Slower)), (b'=', None), (b'1', None)] {
        let node = Object::new(0x58).u32(0, u32::from(byte)).u8(CHARACTER, byte);
        assert_eq!(time_key(&m, node.at(), 1), Ok(None));
        assert_eq!(time_key(&m, node.at(), 2), Ok(op));
    }
}

#[test]
fn native_time_key_leaves_a_full_queue_event_unmarked_and_retries_before_the_next_key() {
    use eu4_harmony_core_native::{
        objects::campaign::Tag,
        test_image::{Image, Object},
    };
    use eu4_harmony_core_render::drawing::panels;
    let _guard = panels::test_publication_lock();
    let image = Image::new();
    let m = image.memory();
    let bus = panels::world_executor();
    let ctx = bus.install_world(true, panels::SessionId::FIRST, panels::Viewer::Player(Tag(0x0100_0001_0041_5246))).unwrap();
    bus.publish_initial(panels::Revision::new(1), |_| Ok(())).unwrap();
    for _ in 0..panels::MAX_ORDERED_INPUTS {
        bus.submit(panels::OrderedInput::new(
            panels::next_input_serial(),
            ctx.session,
            ctx.incarnation,
            ctx.viewer_serial,
            panels::InputPayload::Pause(panels::PauseInput::SetPlayerPaused(false)),
        ))
        .unwrap();
    }
    let storage = Object::new(0x2000);
    let idler = IdlerId::from_addr(storage.at());
    let first = Object::new(0x58);
    let next = Object::new(0x58);
    native_time_key(m, idler, first.at(), TimeControl::Toggle);
    assert_eq!(m.u16(first.at() + HANDLED).unwrap(), 0);
    let dispatch = bus.receive_simulation().unwrap();
    let panels::SimulationWork::OrderedInputs(batch) = dispatch.work else { panic!() };
    bus.complete_simulation(dispatch.token, panels::SimulationCompletion { build: batch.build, ..Default::default() });
    let before = bus.metrics().pending_ordered_inputs;
    native_time_key(m, idler, next.at(), TimeControl::Toggle);
    assert_eq!(m.u16(next.at() + HANDLED).unwrap(), u16::MAX);
    assert_eq!(bus.metrics().pending_ordered_inputs, before + 2);
}
