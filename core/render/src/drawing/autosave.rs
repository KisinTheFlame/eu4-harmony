use super::*;
pub(super) fn native_autosave() {
    let m = eu4_harmony_core_native::hooked_memory();
    let save: unsafe extern "C" fn() = unsafe { std::mem::transmute(m.at(DO_AUTOSAVE.rva())) };
    unsafe { save() };
}

/// Hook on `CInGameIdler::CheckAutoSave` (`0x826bc0`).
///
/// Ordered play prepares and writes local saves at a simulation safe point.
/// Other desktop sessions can hand off the write after the saving screen.
#[called_by_game]
pub(super) unsafe extern "C" fn autosave_check_hook(idler: usize) {
    if on_main() {
        if panels::uses_ordered_inputs() && can_sim_run_local_autosave(&eu4_harmony_core_native::hooked_memory(), idler) {
            wake_sim_for_safe_point();
            return;
        }
        let action = TURN.with(|t| {
            t.on_autosave_check(|| {
                let m = eu4_harmony_core_native::hooked_memory();
                if should_offload_local_autosave(&m, idler) {
                    let _ = m.write(idler + IDLER_AUTOSAVE_REQUESTED, &[0]);
                    let _ = m.write(idler + IDLER_AUTOSAVE_SHOWING, &[0]);
                    true
                } else {
                    false
                }
            })
        });
        if matches!(action, AutosaveCheckAction::Offloaded) {
            return;
        }
    }
    unsafe { ORIGINAL_AUTOSAVE_CHECK.get()(idler) };
}

pub(super) fn should_offload_local_autosave(m: &Memory, idler: usize) -> bool {
    game_paused(m, idler) == Some(false) && m.u8(idler + IDLER_AUTOSAVE_SHOWING).unwrap_or(0) != 0 && can_sim_run_local_autosave(m, idler)
}

pub(super) fn can_sim_run_local_autosave(m: &Memory, idler: usize) -> bool {
    if m.u8(idler + IDLER_AUTOSAVE_REQUESTED).unwrap_or(0) == 0 || single_player_session(m, idler).is_none() {
        return false;
    }
    let Ok(app) = m.ptr(idler + InGameIdler::APPLICATION) else {
        return false;
    };
    if app == 0 {
        return false;
    }
    let Ok(session) = m.ptr(app + APP_SESSION) else {
        return false;
    };
    if session == 0 {
        return false;
    }
    let active = m.u8(session + SESSION_ACTIVE_A).is_ok_and(|b| b != 0) || m.u8(session + SESSION_ACTIVE_B).is_ok_and(|b| b != 0);
    if !active {
        return false;
    }
    // Tablet mode (`OTHER_CAMERA != 0`) draws/presents inside `0x470980`.
    if m.u8(m.at(OTHER_CAMERA)).unwrap_or(1) != 0 {
        return false;
    }
    let Ok(world) = m.ptr(m.at(WORLD)) else {
        return false;
    };
    if world == 0 {
        return false;
    }
    let Ok(flag) = m.u8(world + World::IRONMAN) else { return false };
    let ironman = flag != 0;
    if ironman {
        m.u8(world + World::CLOUD_IRONMAN).is_ok_and(|b| b == 0)
    } else {
        m.ptr(m.at(SETTINGS)).and_then(|s| if s == 0 { Ok(1) } else { m.u8(s + SETTINGS_CLOUD_AUTOSAVE) }).is_ok_and(|b| b == 0)
    }
}
