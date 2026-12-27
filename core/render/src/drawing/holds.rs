use super::*;
pub(super) static MAIN_SAVE: AtomicBool = AtomicBool::new(false);

pub(super) static MANUAL_SAVE_OWNS_WORLD: AtomicBool = AtomicBool::new(false);
thread_local! {
    static SAVE_SEQ: Cell<u64> = const { Cell::new(0) };
    pub(super) static SAVE_DEPTH: Cell<usize> = const { Cell::new(0) };
    static SAVE_HOLD: RefCell<Option<world::DeviceResetHold<'static>>> = const { RefCell::new(None) };
}

// QuiesceMode::SuspendDevice leaves dispatch suspension to its caller. Hold the
// drain across serialization without retiring the active scene or device.
pub fn begin_manual_save() {
    if !on_main() {
        return;
    }
    probes::thread_boundary_disarm_main();
    let depth = SAVE_DEPTH.get();
    SAVE_DEPTH.set(depth + 1);
    if depth == 0 && !sim_parked_in_main_handoff() && !panels::in_exclusive_normal_pass() && WORLD_EXECUTOR.active_context().is_some() {
        let hold = WORLD_EXECUTOR.suspend_dispatch();
        SAVE_SEQ.set(eu4_harmony_core_native::speed_up::world_state_seq());
        SAVE_HOLD.set(Some(hold));
        MANUAL_SAVE_OWNS_WORLD.store(true, Ordering::Release);
    }
}

pub fn end_manual_save() {
    if !on_main() {
        return;
    }
    let depth = SAVE_DEPTH.get().saturating_sub(1);
    SAVE_DEPTH.set(depth);
    if depth == 0 {
        if let Some(_hold) = SAVE_HOLD.take() {
            MANUAL_SAVE_OWNS_WORLD.store(false, Ordering::Release);
            if SAVE_SEQ.get() != eu4_harmony_core_native::speed_up::world_state_seq() {
                if let Some(ctx) = WORLD_EXECUTOR.active_context() {
                    WORLD_EXECUTOR.note_world_dirty(ctx.revision.next());
                    wake_sim_for_safe_point();
                }
            }
        }
    }
}

/// Quiesces simulation before a Direct3D 9 device reset on the OS main thread.
pub(crate) fn begin_device_reset() -> world::DeviceResetHold<'static> {
    probes::thread_boundary_disarm_main();
    let main = on_main();
    let hold = WORLD_EXECUTOR.begin_device_reset(main);
    quiesce_simulation(QuiesceMode::SuspendDevice);
    // The world remains current, but a paused viewer also needs new layer
    // bindings. Dispatch stays suspended until the reset hold is released.
    if let Some(root) = panels::ordered_root() {
        WORLD_EXECUTOR.note_world_dirty(root.revision);
    }
    hold
}
