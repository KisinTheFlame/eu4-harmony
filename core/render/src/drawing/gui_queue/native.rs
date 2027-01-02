//! Route questions, messages and save results at their native entry points.
use super::{events, messages, pinned::*, post_save, save_error};
use crate::drawing::{map_dirty::IDLER_IS_IN_GAME_SLOT, on_sim_work};
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::{
    memory::Memory,
    objects::{
        campaign::{
            functions::{SCOPE_COPY, SHOW_EVENT},
            globals::WORLD,
        },
        Camera, InGameIdler, World,
    },
    points::{Function, Point},
};

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace(
            SAVE_ERROR_POPUP,
            "48 89 5c 24 08 55 48 8b ec 48 83 ec 60 33 db 48",
            "save error window",
            save_error_popup as SaveErrorPopup,
            &ORIGINAL_SAVE_ERROR_POPUP,
        ),
        Point::mid_hook(SAVE_POST_UI, "48 8b 0d 1c 3e d7 01", "post-save window hide and camera unlock", &SAVE_POST_UI_HOOK).uses(&[WORLD]),
        Point::keep(SAVE_POST_GOES_ON, "48 8b b9 00 1e 00 00 48 8b 17 48 8b cf ff 92 88 03 00 00 84 c0 74 22", "post-save interface load and in-game check")
            .uses(&[World::MAP_MANAGER, IDLER_IS_IN_GAME_SLOT]),
        Point::keep(
            0x5cc073,
            "48 8b 8f f0 12 00 00 48 83 c1 30 48 8b 11 ff 92 90 00 00 00 48 8b 87 00 12 00 00 c6 80 58 07 00 00 00",
            "post-save window hide and camera unlock body",
        )
        .uses(&[
            InGameIdler::MENU,
            SAVE_DIALOG_GUI,
            SAVE_DIALOG_HIDE,
            InGameIdler::CAMERA,
            Camera::LOCKED,
        ]),
        Point::keep(SAVE_POST_SKIP, "48 8d 4d d8 e8 c2 8d ac ff", "post-save cleanup resume"),
        Point::replace(
            MESSAGE_DISPATCH,
            "48 89 5c 24 08 4c 89 44 24 18 48 89 54 24 10",
            "a message dispatched to the interface",
            message_dispatch as MessageDispatch,
            &ORIGINAL_MESSAGE_DISPATCH,
        ),
        Point::keep(
            0x8c07ee,
            "48 8b 1d 83 f6 a7 01 80 bb 66 1e 00 00 07 0f 84 01 0a 00 00 48 39 b3 00 1e 00 00 0f 84 f4 09 00 00 40 38 71 48 0f 84 ea 09 00 00 40 38 b3 e0 74 00 00 0f 84 dd 09 00 00 e8 35 15 00 00 4c 8b f8 48 85 c0 0f 84 cc 09 00 00 4c 8b a3 00 1e 00 00 4c 89 65 c8 40 38 70 12 75 0a 40 38 70 13 0f 84 a0 01 00 00",
            "message dispatch early guards and popup flags",
        )
        .uses(&[
            WORLD,
            WORLD_OBSERVER_STATE,
            World::MAP_MANAGER,
            MESSAGE_HANDLER_ENABLED,
            WORLD_MESSAGES_ACTIVE,
            MESSAGE_SETTINGS_POPUP,
            MESSAGE_SETTINGS_PAUSE,
        ]),
        Point::keep(0x8c09f2, "80 78 14 00 0f 84 97 00 00 00", "message dispatch icon flag").uses(&[MESSAGE_SETTINGS_ICON]),
        Point::keep(0x8c0a93, "41 80 7f 10 00 0f 84 db 02 00 00", "message dispatch map text flag").uses(&[MESSAGE_SETTINGS_MAP]),
        Point::keep(0x8c0d8d, "83 3d 9c ee a7 01 00 0f 84 8a 00 00 00", "message dispatch log file flag").uses(&[MESSAGE_LOG_FILE_ENABLED]),
        Point::keep(0x8c0e24, "41 80 7f 11 00 0f 84 9d 01 00 00", "message dispatch message log flag").uses(&[MESSAGE_SETTINGS_LOG]),
        Point::keep(0x8c1203, "49 8d 4d 60 e8 54 44 7d ff 49 8d 4d 10 e8 fb e4 8e ff", "message dispatch parameter teardown")
            .uses(&[MESSAGE_STRING_OFFSET, MESSAGE_LIST_OFFSET]),
        Point::keep(MESSAGE_SETTINGS_LOOKUP, "48 83 ec 28 48 8b 05 0d e1 a7 01 4c 8b d2", "message settings lookup"),
        Point::keep(MESSAGE_ACTION_CLONE, "48 89 4c 24 08 53 48 83 ec 20 48 8b d9 48 c7 41 38 00 00 00 00", "message action clone"),
        Point::keep(MESSAGE_ACTION_DESTROY, "40 53 48 83 ec 20 48 8b d9 48 8b 49 38 48 85 c9 74 14", "message action destructor"),
        Point::keep(MESSAGE_LIST_DESTROY, "48 89 5c 24 10 56 48 83 ec 20 48 8b 19 48 8b f1", "message parameter list destructor"),
        Point::replace(
            SHOW_EVENT,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 40",
            "an event's window shown to the player",
            show_event as ShowEvent,
            &ORIGINAL_SHOW_EVENT,
        ),
        Point::keep(0x828c20, "48 8b 05 51 72 b1 01 80 b8 e0 74 00 00 00 74 30", "show event world active guard").uses(&[WORLD, WORLD_MESSAGES_ACTIVE]),
        Point::keep(0x10b9ef2, "40 38 b7 84 74 00 00 0f 84 fe 00 00 00", "event window open guard")
            .uses(&[WORLD_EVENT_WINDOW_OPEN]),
    ]
}

pub(super) fn guarded_rvas() -> [u32; 3] {
    [SAVE_ERROR_POPUP as u32, MESSAGE_DISPATCH as u32, SHOW_EVENT as u32]
}

pub(super) fn guarded_ranges() -> &'static [(u32, u32)] {
    &[(SAVE_POST_UI as u32, SAVE_POST_SKIP as u32)]
}

const SAVE_ERROR_POPUP: usize = 0x5cb110;
type SaveErrorPopup = unsafe extern "C" fn(u32);
static ORIGINAL_SAVE_ERROR_POPUP: Function<SaveErrorPopup> = Function::new();
/// Post-save UI cleanup in `0x5cbee0` (`0x5cc055..0x5cc095`): hides the
/// in-game save window (`[idler + MENU] + 0x30`, vtable `+0x90`) and clears
/// `camera + LOCKED`. The GUI handles this when `0x5cbee0` runs on the simulation thread.
const SAVE_POST_UI: usize = 0x5cc055;
const SAVE_POST_GOES_ON: usize = 0x5cc05c;
const SAVE_POST_SKIP: usize = 0x5cc095;
const SAVE_DIALOG_GUI: usize = 0x30;
const SAVE_DIALOG_HIDE: usize = 0x90;

const MESSAGE_DISPATCH: usize = 0x8c07b0;
type MessageDispatch = unsafe extern "C" fn(usize, usize, usize);
pub(super) static ORIGINAL_MESSAGE_DISPATCH: Function<MessageDispatch> = Function::new();
const MESSAGE_SETTINGS_LOOKUP: usize = 0x8c1d60;
pub(super) const MESSAGE_ACTION_CLONE: usize = 0x8d2e20;
const MESSAGE_LOG_FILE_ENABLED: usize = 0x233fc30;
const WORLD_OBSERVER_STATE: usize = 0x1e66;
const WORLD_MESSAGES_ACTIVE: usize = 0x74e0;
const MESSAGE_HANDLER_ENABLED: usize = 0x48;
pub(super) const MESSAGE_SETTINGS_MAP: usize = 0x10;
pub(super) const MESSAGE_SETTINGS_LOG: usize = 0x11;
pub(super) const MESSAGE_SETTINGS_POPUP: usize = 0x12;
pub(super) const MESSAGE_SETTINGS_PAUSE: usize = 0x13;
pub(super) const MESSAGE_SETTINGS_ICON: usize = 0x14;
/// `CInGameIdler::ShowEvent(idler, event, scope, pending_id)` (`0x828c00`):
/// constructs a `CEventWindow` and adds it to the idler's popup list.
type ShowEvent = unsafe extern "C" fn(usize, usize, usize, u32);
static ORIGINAL_SHOW_EVENT: Function<ShowEvent> = Function::new();
/// World flag checked by `CEventWindow`'s constructor (`0x10b9eeb`) before
/// opening the window (`+0x124 = 1`), building its GUI, and auto-pausing.
pub(in crate::drawing) const WORLD_EVENT_WINDOW_OPEN: usize = 0x7484;

#[called_by_game]
unsafe extern "C" fn save_error_popup(code: u32) {
    if on_sim_work() {
        save_error(code);
    } else {
        unsafe { ORIGINAL_SAVE_ERROR_POPUP.get()(code) };
    }
}

#[called_by_game]
unsafe extern "C" fn message_dispatch(handler: usize, msg_ptr: usize, action_ptr: usize) {
    if on_sim_work() && handler != 0 && msg_ptr != 0 && action_ptr != 0 {
        messages::dispatch(handler, msg_ptr, action_ptr);
    } else {
        unsafe { ORIGINAL_MESSAGE_DISPATCH.get()(handler, msg_ptr, action_ptr) };
    }
}

pub(in crate::drawing) fn try_queue_event(idler: usize, event: usize, scope: usize, pending_id: u32) -> bool {
    if idler == 0 || event == 0 || scope == 0 {
        return false;
    }
    if !on_sim_work() {
        if pending_id != 0 {
            let m = eu4_harmony_core_native::hooked_memory();
            if let Some(world) = World::current(&m).ok().flatten() {
                if world.read_at::<u8>(&m, WORLD_MESSAGES_ACTIVE).unwrap_or(1) != 0 && events::defer_until_bootstrap(&m, world.addr()) {
                    return true;
                }
            }
        }
        return false;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    if let Some(world) = World::current(&m).ok().flatten() {
        if world.read_at::<u8>(&m, WORLD_MESSAGES_ACTIVE).unwrap_or(1) == 0 {
            // Matches `0x828c20`: `ShowEvent` returns without building a
            // window when `world + 0x74e0 == 0`.
            return true;
        }
        if pending_id != 0 && events::defer_until_bootstrap(&m, world.addr()) {
            return true;
        }
        let opens_window = world.read_at::<u8>(&m, WORLD_EVENT_WINDOW_OPEN).unwrap_or(1) != 0;
        let copy_scope: unsafe extern "C" fn(usize, usize) -> usize = unsafe { std::mem::transmute(m.at(SCOPE_COPY.rva())) };
        let owned_scope = unsafe {
            PinnedEventScope::new_pinned(
                |dst| {
                    copy_scope(dst, scope);
                },
                destroy_game_scope,
            )
        };
        if let Err(error) = events::queue(&m, event, owned_scope, pending_id, opens_window) {
            log_once!("drawing: event window unavailable: {error}");
        }
        return true;
    }
    false
}

/// Copy the event scope into pinned storage so the GUI can show the
/// question after the simulation has returned from ShowEvent.
#[called_by_game]
unsafe extern "C" fn show_event(idler: usize, event: usize, scope: usize, pending_id: u32) {
    if try_queue_event(idler, event, scope, pending_id) {
        return;
    }
    unsafe { ORIGINAL_SHOW_EVENT.get()(idler, event, scope, pending_id) };
}

fn save_post_ui() -> usize {
    let m = eu4_harmony_core_native::hooked_memory();
    let world = World::current(&m).ok().flatten();
    if on_sim_work() {
        let interface = world.and_then(|w| w.map_manager(&m).ok().flatten()).map_or(0, |i| i.addr());
        post_save(interface);
        return 0;
    }
    world.map_or(0, |w| w.addr())
}

mid_hook! {
    SAVE_POST_UI_HOOK(ctx) -> GoesOn = SAVE_POST_GOES_ON, Skip = SAVE_POST_SKIP => {
        let world = save_post_ui();
        ctx.rcx = world;
        if world == 0 {
            Exit::Skip
        } else {
            Exit::GoesOn
        }
    }
}

/// Either virtual call can return to a revoked batch. Check the generation
/// before using the saved interface again, even if its address is unchanged.
pub(super) fn finish_save(m: &Memory, interface: usize, current: impl Fn() -> bool) -> bool {
    let Ok(is_in_game) = m.vslot(interface, IDLER_IS_IN_GAME_SLOT) else { return false };
    if !m.call(is_in_game, &[interface]).is_ok_and(|r| r as u8 != 0) || !current() {
        return false;
    }
    let mut hidden = false;
    if let Some(dialog) = m.ptr(interface + InGameIdler::MENU).ok().filter(|&p| p != 0) {
        let elem = dialog + SAVE_DIALOG_GUI;
        if let Ok(hide) = m.vslot(elem, SAVE_DIALOG_HIDE) {
            hidden = m.call(hide, &[elem]).is_ok();
            if !current() {
                return false;
            }
        }
    }
    if let Some(camera) = m.ptr(interface + InGameIdler::CAMERA).ok().filter(|&p| p != 0) {
        return m.write(camera + Camera::LOCKED, &[0]).is_ok() && hidden;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    #[test]
    fn post_save_cleanup_stops_after_each_call_that_switches_worlds() {
        use eu4_harmony_core_native::test_image::Object;
        static CURRENT: AtomicBool = AtomicBool::new(true);
        static CALLS: AtomicU32 = AtomicU32::new(0);
        extern "C" fn stay(_: usize) -> usize {
            CALLS.fetch_add(1, Ordering::Relaxed);
            1
        }
        extern "C" fn switch(_: usize) -> usize {
            CALLS.fetch_add(1, Ordering::Relaxed);
            CURRENT.store(false, Ordering::Relaxed);
            1
        }
        let m = Memory { base: 0 };
        let camera = Object::new(Camera::LOCKED + 1);
        let idler_class = Object::new(IDLER_IS_IN_GAME_SLOT + 8);
        let dialog_class = Object::new(SAVE_DIALOG_HIDE + 8);
        let dialog = Object::new(SAVE_DIALOG_GUI + 8).u64(SAVE_DIALOG_GUI, dialog_class.at() as u64);
        let interface = Object::new(InGameIdler::MENU + 8)
            .u64(0, idler_class.at() as u64)
            .u64(InGameIdler::MENU, dialog.at() as u64)
            .u64(InGameIdler::CAMERA, camera.at() as u64);
        // Keep the same addresses across all three checks.
        let stay = stay as *const () as usize;
        let switch = switch as *const () as usize;
        for (check, hide, calls, locked) in [(switch, stay, 1, 1), (stay, switch, 2, 1), (stay, stay, 2, 0)] {
            idler_class.set(IDLER_IS_IN_GAME_SLOT, &check.to_le_bytes());
            dialog_class.set(SAVE_DIALOG_HIDE, &hide.to_le_bytes());
            camera.set(Camera::LOCKED, &[1]);
            CURRENT.store(true, Ordering::Relaxed);
            assert_eq!(finish_save(&m, interface.at(), || CURRENT.load(Ordering::Relaxed)), locked == 0);
            assert_eq!(CALLS.swap(0, Ordering::Relaxed), calls);
            assert_eq!(m.u8(camera.at() + Camera::LOCKED), Ok(locked));
        }
    }
}
