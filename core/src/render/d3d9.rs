//! Direct3D 9 device primitives owned by the `render` node: viewport query,
//! explicit `Present`, and the last presented device handle for still notices.
use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, AtomicU8, Ordering};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D9::{IDirect3DDevice9, D3DPRESENT_INTERVAL_IMMEDIATE, D3DPRESENT_PARAMETERS, D3DVIEWPORT9};

/// The device the game presented its last frame with, for still notices.
static DEVICE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
/// Cached VSync state of the active swap chain: `0` unknown, `1` off, `2` on.
static VSYNC_STATE: AtomicU8 = AtomicU8::new(0);

/// Records the live `IDirect3DDevice9*` observed during a frame present and
/// caches its swap-chain presentation interval once per device lifetime.
pub(crate) fn record_device(device: *mut c_void) {
    if !device.is_null() {
        let prev = DEVICE.swap(device, Ordering::Relaxed);
        if prev != device || VSYNC_STATE.load(Ordering::Relaxed) == 0 {
            let state = unsafe { query_vsync_state(device) };
            VSYNC_STATE.store(state, Ordering::Release);
        }
    }
}

/// Clears the cached device pointer and VSync state before a device reset.
pub(crate) fn clear_device() {
    DEVICE.store(std::ptr::null_mut(), Ordering::Relaxed);
    VSYNC_STATE.store(0, Ordering::Release);
}

/// Whether the active Direct3D 9 swap chain is configured to synchronize
/// `Present` with vertical blank (`PresentationInterval != IMMEDIATE`).
pub(crate) fn vsync_enabled() -> bool {
    VSYNC_STATE.load(Ordering::Acquire) == 2
}

unsafe fn query_vsync_state(device: *mut c_void) -> u8 {
    let Some(device) = (unsafe { IDirect3DDevice9::from_raw_borrowed(&device) }) else {
        return 0;
    };
    let Ok(swap_chain) = (unsafe { device.GetSwapChain(0) }) else {
        return 0;
    };
    let mut pp = D3DPRESENT_PARAMETERS::default();
    if unsafe { swap_chain.GetPresentParameters(&mut pp) }.is_err() {
        return 0;
    }
    let enabled = pp.PresentationInterval != D3DPRESENT_INTERVAL_IMMEDIATE as u32;
    log!("drawing: swap chain presentation interval {:#x} (vsync {})", pp.PresentationInterval, if enabled { "on" } else { "off" });
    if enabled {
        2
    } else {
        1
    }
}

/// The last device the game presented with, or null before the first frame or
/// after a device reset.
pub(crate) fn last_device() -> *mut c_void {
    DEVICE.load(Ordering::Relaxed)
}

/// The device's viewport size in pixels.
///
/// # Safety
/// `device` is null or a live `IDirect3DDevice9*`.
pub(crate) unsafe fn screen(device: *mut c_void) -> (f32, f32) {
    let Some(device) = IDirect3DDevice9::from_raw_borrowed(&device) else { return (0.0, 0.0) };
    let mut viewport = D3DVIEWPORT9::default();
    if let Err(e) = device.GetViewport(&mut viewport) {
        log_once!("render: IDirect3DDevice9::GetViewport failed: {e}");
        return (0.0, 0.0);
    }
    (viewport.Width as f32, viewport.Height as f32)
}

/// Presents what was drawn, as the game's Present wrapper does, outside
/// the game's frame (for still notices and hidden-start occlusion handling).
///
/// # Safety
/// `device` is null or the game's live `IDirect3DDevice9*`.
pub(crate) unsafe fn present(device: *mut c_void) -> windows::core::Result<()> {
    let Some(device) = IDirect3DDevice9::from_raw_borrowed(&device) else { return Ok(()) };
    device.Present(std::ptr::null(), std::ptr::null(), windows::Win32::Foundation::HWND::default(), std::ptr::null())
}
