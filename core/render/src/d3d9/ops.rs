//! Device operations emitted by the game's graphics back end. Only the
//! producer sees the proxy or the caller's arguments. Replay uses the real
//! device, in the same order as uploads, offscreen passes and the overlay.
mod state;
mod surfaces;

use super::{front, stream};
use eu4_harmony_core_base::called_by_game;
use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::S_OK;
use windows::Win32::Graphics::Direct3D9::{IDirect3DDevice9, IDirect3DDevice9_Vtbl, D3DPRIMITIVETYPE, D3DRECT};

fn record(bytes: usize, op: impl FnOnce(&IDirect3DDevice9) -> HRESULT + Send + 'static) -> HRESULT {
    if stream::record(bytes, op) {
        S_OK
    } else {
        front::DEVICE_LOST
    }
}

const INVALID_CALL: HRESULT = HRESULT(0x8876_086c_u32 as i32);

pub(super) fn install(table: &mut IDirect3DDevice9_Vtbl) {
    state::install(table);
    surfaces::install(table);
    table.BeginScene = begin;
    table.EndScene = end;
    table.Clear = clear;
    table.DrawPrimitive = draw;
    table.DrawIndexedPrimitive = draw_indexed;
}

/// The device owner calls this after draining and before releasing the old
/// default-pool surfaces. No producer can be in the middle of a scene here.
pub(super) fn reset() {
    IN_SCENE.store(false, Ordering::Relaxed);
    surfaces::reset();
    state::reset();
}

// BeginScene's result controls whether native callers render and cache
// offscreen text. Reject an unmatched transition on the producer immediately,
// without disturbing the outer scene. Actual device errors travel with the
// submission. The renderer serializes producers, including simulation draws.
static IN_SCENE: AtomicBool = AtomicBool::new(false);

fn transition(in_scene: &AtomicBool, entering: bool) -> bool {
    in_scene.swap(entering, Ordering::Relaxed) != entering
}

#[called_by_game]
unsafe extern "system" fn begin(this: *mut c_void) -> HRESULT {
    if !stream::active() {
        return (front::original(this).BeginScene)(front::real(this));
    }
    if !transition(&IN_SCENE, true) {
        return INVALID_CALL;
    }
    record(0, |device| unsafe { (device.vtable().BeginScene)(device.as_raw()) })
}

#[called_by_game]
unsafe extern "system" fn end(this: *mut c_void) -> HRESULT {
    if !stream::active() {
        return (front::original(this).EndScene)(front::real(this));
    }
    if !transition(&IN_SCENE, false) {
        return INVALID_CALL;
    }
    record(0, |device| unsafe { (device.vtable().EndScene)(device.as_raw()) })
}

#[called_by_game]
unsafe extern "system" fn clear(this: *mut c_void, count: u32, rects: *const D3DRECT, flags: u32, color: u32, z: f32, stencil: u32) -> HRESULT {
    // Both native clears at 0x16d4c80 cover the full viewport. Leave
    // arbitrary caller-supplied lists to the driver after earlier writes.
    if !stream::active() || count != 0 || !rects.is_null() {
        if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, Clear)) {
            return front::DEVICE_LOST;
        }
        return (front::original(this).Clear)(front::real(this), count, rects, flags, color, z, stencil);
    }
    record(0, move |device| (device.vtable().Clear)(device.as_raw(), 0, std::ptr::null(), flags, color, z, stencil))
}

#[called_by_game]
unsafe extern "system" fn draw(this: *mut c_void, kind: D3DPRIMITIVETYPE, start: u32, count: u32) -> HRESULT {
    if !stream::active() {
        return (front::original(this).DrawPrimitive)(front::real(this), kind, start, count);
    }
    record(0, move |device| unsafe { (device.vtable().DrawPrimitive)(device.as_raw(), kind, start, count) })
}

#[called_by_game]
unsafe extern "system" fn draw_indexed(this: *mut c_void, kind: D3DPRIMITIVETYPE, base: i32, min: u32, vertices: u32, start: u32, count: u32) -> HRESULT {
    if !stream::active() {
        return (front::original(this).DrawIndexedPrimitive)(front::real(this), kind, base, min, vertices, start, count);
    }
    record(0, move |device| unsafe { (device.vtable().DrawIndexedPrimitive)(device.as_raw(), kind, base, min, vertices, start, count) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_begin_leaves_the_outer_scene_active() {
        let active = AtomicBool::new(false);
        assert!(!transition(&active, false));
        assert!(transition(&active, true));
        assert!(!transition(&active, true));
        assert!(transition(&active, false));
        assert!(!transition(&active, false));
        assert!(transition(&active, true));
    }
}
