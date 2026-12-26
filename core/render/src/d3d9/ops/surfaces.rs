//! The producer needs two answers before replay: the current color surface
//! for a copy (0x16d8820), and the logical viewport for text and overlays.
//! The game's target switch (0x16d8ca0) always binds slot zero, and a new
//! target resets the viewport even without a subsequent SetViewport.

use super::{front, stream, INVALID_CALL};
use eu4_harmony_core_base::called_by_game;
use std::ffi::c_void;
use std::mem::offset_of;
use std::sync::Mutex;
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::{RECT, S_OK};
use windows::Win32::Graphics::Direct3D9::*;

type Surface = stream::Resource<IDirect3DSurface9>;

pub(super) fn install(table: &mut IDirect3DDevice9_Vtbl) {
    table.SetRenderTarget = set_target;
    table.GetRenderTarget = get_target;
    table.SetDepthStencilSurface = set_depth;
    table.SetViewport = set_viewport;
    table.GetViewport = get_viewport;
    table.StretchRect = stretch;
    table.ColorFill = fill;
}

struct Target<T> {
    surface: Option<T>,
    bounds: Option<D3DSURFACE_DESC>,
    viewport: Option<D3DVIEWPORT9>,
}

impl<T> Target<T> {
    const EMPTY: Self = Self { surface: None, bounds: None, viewport: None };

    fn bind(&mut self, surface: T, desc: D3DSURFACE_DESC) {
        self.surface = Some(surface);
        self.bounds = Some(desc);
        self.viewport = Some(D3DVIEWPORT9 { Width: desc.Width, Height: desc.Height, MaxZ: 1.0, ..Default::default() });
    }

    fn try_viewport(&mut self, viewport: D3DVIEWPORT9) -> bool {
        let Some(bounds) = self.bounds else { return false };
        if viewport.Width == 0
            || viewport.Height == 0
            || viewport.X.checked_add(viewport.Width).is_none_or(|end| end > bounds.Width)
            || viewport.Y.checked_add(viewport.Height).is_none_or(|end| end > bounds.Height)
        {
            return false;
        }
        self.viewport = Some(viewport);
        true
    }
}

unsafe fn describe(surface: &Surface) -> Option<D3DSURFACE_DESC> {
    let mut desc = D3DSURFACE_DESC::default();
    surface.get().GetDesc(&mut desc).ok()?;
    Some(desc)
}

static TARGET: Mutex<Target<Surface>> = Mutex::new(Target::EMPTY);

pub(super) fn reset() {
    *TARGET.lock().unwrap_or_else(|e| e.into_inner()) = Target::EMPTY;
}

#[called_by_game]
unsafe extern "system" fn set_target(this: *mut c_void, index: u32, raw: *mut c_void) -> HRESULT {
    if !stream::active() || index != 0 {
        if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, SetRenderTarget)) {
            return front::DEVICE_LOST;
        }
        return (front::original(this).SetRenderTarget)(front::real(this), index, raw);
    }
    let Some(surface) = Surface::retain(raw) else {
        return INVALID_CALL;
    };
    let Some(desc) = describe(&surface).filter(|desc| desc.Usage & D3DUSAGE_RENDERTARGET as u32 != 0) else {
        if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, SetRenderTarget)) {
            return front::DEVICE_LOST;
        }
        let result = (front::original(this).SetRenderTarget)(front::real(this), index, raw);
        if result.is_ok() {
            reset();
        }
        return result;
    };
    TARGET.lock().unwrap_or_else(|e| e.into_inner()).bind(surface.clone(), desc);
    super::record(0, move |device| (device.vtable().SetRenderTarget)(device.as_raw(), 0, surface.get().as_raw()))
}

#[called_by_game]
unsafe extern "system" fn get_target(this: *mut c_void, index: u32, out: *mut *mut c_void) -> HRESULT {
    let cache = stream::active() && index == 0 && !out.is_null();
    if cache {
        if let Some(surface) = &TARGET.lock().unwrap_or_else(|e| e.into_inner()).surface {
            // GetRenderTarget transfers a new COM reference to the caller.
            out.write(surface.get().clone().into_raw());
            return S_OK;
        }
    }
    if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, GetRenderTarget)) {
        return front::DEVICE_LOST;
    }
    let result = (front::original(this).GetRenderTarget)(front::real(this), index, out);
    if cache && result.is_ok() {
        // The device's initial bindings predate installation of the view.
        // Learning them by query must not invalidate an explicit viewport.
        if let Some(surface) = Surface::retain(out.read()) {
            let bounds = describe(&surface);
            let mut target = TARGET.lock().unwrap_or_else(|e| e.into_inner());
            target.surface = Some(surface);
            target.bounds = bounds;
        }
    }
    result
}

#[called_by_game]
unsafe extern "system" fn set_depth(this: *mut c_void, raw: *mut c_void) -> HRESULT {
    if !stream::active() {
        return (front::original(this).SetDepthStencilSurface)(front::real(this), raw);
    }
    let depth = Surface::retain(raw);
    super::record(0, move |device| {
        let raw = depth.as_ref().map_or(std::ptr::null_mut(), |surface| surface.get().as_raw());
        (device.vtable().SetDepthStencilSurface)(device.as_raw(), raw)
    })
}

#[called_by_game]
unsafe extern "system" fn set_viewport(this: *mut c_void, raw: *const D3DVIEWPORT9) -> HRESULT {
    if !stream::active() {
        return (front::original(this).SetViewport)(front::real(this), raw);
    }
    let Some(&viewport) = raw.as_ref() else {
        return INVALID_CALL;
    };
    // The initial surface may have been set by the device factory. Only
    // this first miss needs a query. A new binding supplies its own bounds.
    if TARGET.lock().unwrap_or_else(|e| e.into_inner()).surface.is_none() {
        let mut initial = std::ptr::null_mut();
        let result = get_target(this, 0, &mut initial);
        if result == front::DEVICE_LOST {
            return result;
        }
        if result.is_ok() && !initial.is_null() {
            drop(IDirect3DSurface9::from_raw(initial));
        }
    }
    if !TARGET.lock().unwrap_or_else(|e| e.into_inner()).try_viewport(viewport) {
        // Never publish a viewport the driver might reject. A rejected
        // call leaves the previous logical viewport intact.
        if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, SetViewport)) {
            return front::DEVICE_LOST;
        }
        let result = (front::original(this).SetViewport)(front::real(this), raw);
        if result.is_ok() {
            TARGET.lock().unwrap_or_else(|e| e.into_inner()).viewport = Some(viewport);
        }
        return result;
    }
    super::record(0, move |device| (device.vtable().SetViewport)(device.as_raw(), &viewport))
}

#[called_by_game]
unsafe extern "system" fn get_viewport(this: *mut c_void, out: *mut D3DVIEWPORT9) -> HRESULT {
    let cache = stream::active() && !out.is_null();
    if cache {
        let viewport = TARGET.lock().unwrap_or_else(|e| e.into_inner()).viewport;
        if let Some(viewport) = viewport {
            out.write(viewport);
            return S_OK;
        }
    }
    if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, GetViewport)) {
        return front::DEVICE_LOST;
    }
    let result = (front::original(this).GetViewport)(front::real(this), out);
    if cache && result.is_ok() {
        TARGET.lock().unwrap_or_else(|e| e.into_inner()).viewport = Some(out.read());
    }
    result
}

#[called_by_game]
unsafe extern "system" fn stretch(
    this: *mut c_void,
    source: *mut c_void,
    from: *const RECT,
    dest: *mut c_void,
    to: *const RECT,
    filter: D3DTEXTUREFILTERTYPE,
) -> HRESULT {
    if !stream::active() {
        return (front::original(this).StretchRect)(front::real(this), source, from, dest, to, filter);
    }
    let (Some(source), Some(dest)) = (Surface::retain(source), Surface::retain(dest)) else {
        return INVALID_CALL;
    };
    let from = from.as_ref().copied();
    let to = to.as_ref().copied();
    super::record(0, move |device| {
        let from = from.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        let to = to.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        (device.vtable().StretchRect)(device.as_raw(), source.get().as_raw(), from, dest.get().as_raw(), to, filter)
    })
}

#[called_by_game]
unsafe extern "system" fn fill(this: *mut c_void, surface: *mut c_void, rect: *const RECT, color: u32) -> HRESULT {
    if !stream::active() {
        return (front::original(this).ColorFill)(front::real(this), surface, rect, color);
    }
    let Some(surface) = Surface::retain(surface) else {
        return INVALID_CALL;
    };
    let rect = rect.as_ref().copied();
    super::record(0, move |device| {
        let rect = rect.as_ref().map_or(std::ptr::null(), std::ptr::from_ref);
        (device.vtable().ColorFill)(device.as_raw(), surface.get().as_raw(), rect, color)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_switch_invalidates_only_the_old_viewport() {
        let mut target = Target::<u32>::EMPTY;
        assert_eq!(target.viewport, None);
        let explicit = D3DVIEWPORT9 { X: 4, Y: 2, Width: 400, Height: 300, MinZ: 0.2, MaxZ: 0.8 };
        assert!(!target.try_viewport(explicit));
        target.bind(1, D3DSURFACE_DESC { Width: 512, Height: 512, ..Default::default() });
        assert!(target.try_viewport(explicit));
        assert_eq!(target.viewport, Some(explicit));
        let desc = D3DSURFACE_DESC { Width: 1920, Height: 1080, ..Default::default() };
        target.bind(2, desc);
        let expected = D3DVIEWPORT9 { Width: 1920, Height: 1080, MaxZ: 1.0, ..Default::default() };
        assert_eq!(target.viewport, Some(expected));
        assert!(target.try_viewport(explicit));
        target.bind(2, desc);
        assert_eq!(target.viewport, Some(expected));
    }

    #[test]
    fn out_of_bounds_viewport_cannot_replace_the_last_valid_one() {
        let mut target = Target::<u32>::EMPTY;
        target.bind(1, D3DSURFACE_DESC { Width: 256, Height: 256, ..Default::default() });
        let valid = D3DVIEWPORT9 { X: 56, Y: 128, Width: 200, Height: 128, MaxZ: 1.0, ..Default::default() };
        assert!(target.try_viewport(valid));
        assert!(!target.try_viewport(D3DVIEWPORT9 { X: 57, ..valid }));
        assert!(!target.try_viewport(D3DVIEWPORT9 { Y: u32::MAX, ..valid }));
        assert_eq!(target.viewport, Some(valid));
    }
}
