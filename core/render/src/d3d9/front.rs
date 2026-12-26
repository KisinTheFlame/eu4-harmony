//! Only the renderer's borrowed device view records. Do not patch d3d9.dll,
//! the device object, or the vtable seen by third-party Present hooks. The
//! renderer owns one real device reference from construction to destruction.
//! GetDevice and QueryInterface (including 9Ex) still return real interfaces.
use super::{ops, stream};
use eu4_harmony_core_native::{hooks::Call, objects::Renderer, points::Point};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::LazyLock;
use windows::Win32::Graphics::Direct3D9::IDirect3DDevice9_Vtbl as Table;

mod forwarding;
pub(super) use forwarding::drain;

type Device = *mut c_void;

pub(super) const DEVICE_LOST: windows::core::HRESULT = windows::core::HRESULT(0x8876_0868_u32 as i32);

// The game has one renderer (0x24542e8). Publish the borrowed view only
// between its factory returning and the first release, never to the drawing
// thread. No resource returned by D3D contains a reference to this view.
#[repr(C)]
struct View {
    methods: &'static Table,
    device: AtomicPtr<c_void>,
    renderer: AtomicPtr<c_void>,
}

static METHODS: LazyLock<Table> = LazyLock::new(|| {
    let mut methods = forwarding::table();
    ops::install(&mut methods);
    methods
});
static VIEW: LazyLock<View> = LazyLock::new(|| View { methods: &METHODS, device: AtomicPtr::new(ptr::null_mut()), renderer: AtomicPtr::new(ptr::null_mut()) });

fn view() -> Device {
    ptr::from_ref(&*VIEW).cast_mut().cast()
}

/// Unwrap the renderer's borrowed device before retaining an interface or
/// passing it to a library, another thread, or any code outside the producer.
pub fn real(device: Device) -> Device {
    if device == view() {
        VIEW.device.load(Ordering::Acquire)
    } else {
        device
    }
}

/// A temporary producer borrow, for inspecting the current logical viewport
/// and projection after a resource's GetDevice returned its real interface.
pub fn producer(device: Device) -> Device {
    if !device.is_null() && device == VIEW.device.load(Ordering::Acquire) {
        view()
    } else {
        device
    }
}

pub(crate) fn renderer() -> *mut c_void {
    VIEW.renderer.load(Ordering::Acquire)
}

/// # Safety
/// The caller borrows the active device (real or recording view) for 'a.
pub(crate) unsafe fn original<'a>(device: Device) -> &'a Table {
    unsafe { &**real(device).cast::<*const Table>() }
}

fn created(call: &mut Call) {
    let Some(owner) = call.result().filter(|&p| p != 0) else { return };
    let m = call.memory();
    if m.u8(call.arg(1)).ok() != Some(1) {
        return;
    }
    if !renderer().is_null() {
        log!("drawing: second renderer created before release, keeping its device synchronous");
        return;
    }
    let slot = owner + Renderer::DEVICE;
    let Ok(device) = m.ptr(slot) else { return };
    // Both device creation paths pass D3DCREATE_MULTITHREADED. At this
    // point the factory has initialized the renderer and all its defaults.
    if device == 0 || !unsafe { stream::start(device as Device) } {
        return;
    }
    VIEW.device.store(device as Device, Ordering::Release);
    if let Err(e) = m.write(slot, &(view() as usize).to_ne_bytes()) {
        stream::stop();
        VIEW.device.store(ptr::null_mut(), Ordering::Release);
        log!("drawing: could not attach renderer: {e}");
        return;
    }
    VIEW.renderer.store(owner as *mut c_void, Ordering::Release);
}

fn stop() -> bool {
    if !stream::stop() {
        return false;
    }
    invalidate();
    super::clear_device();
    true
}

/// Listener-only changes can release and rebuild the native default
/// surfaces without entering Reset. Forget their bindings after draining.
pub(crate) fn invalidate() {
    ops::reset();
}

fn before_reset(call: &mut Call) {
    if call.arg(0) == renderer() as usize {
        // Reset and all the native setup calls that follow it run on the
        // creator thread. A failed Reset leaves the view in direct mode.
        if stop() {
            crate::screenshot::device_reset();
        }
    }
}

fn after_reset(call: &mut Call) {
    if call.arg(0) == renderer() as usize && call.result().is_some_and(|result| result as u8 != 0) {
        let device = VIEW.device.load(Ordering::Acquire);
        if !device.is_null() {
            unsafe { stream::start(device) };
        }
    }
}

fn releasing(call: &mut Call) {
    if call.arg(0) == renderer() as usize {
        shutdown();
        crate::screenshot::device_release();
    }
}

fn clear_view() {
    VIEW.renderer.store(ptr::null_mut(), Ordering::Release);
    VIEW.device.store(ptr::null_mut(), Ordering::Release);
}

fn released(call: &mut Call) {
    // If detaching failed, Release still ran through the view. The
    // destructor has now freed the renderer, so never inspect it again.
    if !call.faulted() && call.arg(0) == renderer() as usize {
        clear_view();
    }
}

/// Called after quiescing the simulation, also on the game's early-exit
/// path which can bypass the renderer's destructor altogether. The native
/// destructor alone releases the device, on the window thread.
pub(crate) fn shutdown() {
    let owner = renderer();
    if owner.is_null() {
        return;
    }
    // A wait for Present can deliver synchronous window messages.
    if !stop() || renderer() != owner {
        return;
    }
    let m = eu4_harmony_core_native::hooked_memory();
    let slot = owner as usize + Renderer::DEVICE;
    let attached = match m.ptr(slot) {
        Ok(value) => value == view() as usize,
        Err(e) => {
            log!("drawing: could not inspect renderer during detach: {e}");
            return;
        }
    };
    if attached {
        let device = VIEW.device.load(Ordering::Acquire);
        if let Err(e) = m.write(slot, &(device as usize).to_ne_bytes()) {
            // Release still forwards through the view. Never clear the
            // destination of a view that the renderer may still use.
            log!("drawing: could not detach renderer: {e}");
            return;
        }
    }
    clear_view();
}

pub(crate) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x16d911fusize, "c7 44 24 20 44 00 00 00", "multithreaded Device9Ex creation flags"),
        Point::keep(0x16d9177usize, "c7 44 24 20 44 00 00 00", "multithreaded Device9 creation flags"),
        Point::observe(0x16d8ed0usize, "48 89 5c 24 20 48 89 54 24 10 55 56 57 41 54 41 55", "attach the drawing device", 2, None, Some(created)),
        Point::observe(
            0x16d4a40usize,
            "48 89 5c 24 08 57 48 83 ec 20 48 8b d9 48 8b 49 08",
            "reset the drawing device",
            1,
            Some(before_reset),
            Some(after_reset),
        )
        .uses(&[Renderer::DEVICE]),
        Point::observe(0x16d96f0usize, "40 53 48 83 ec 20 48 8b d9 48 8b 49 08 48 85 c9", "detach the drawing device", 1, Some(releasing), Some(released))
            .uses(&[Renderer::DEVICE]),
    ]
}

#[cfg(test)]
mod tests;
