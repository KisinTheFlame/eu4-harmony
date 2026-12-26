use super::{capture, copy_source, record, stream::Resource, Ticket};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::mid_hook::MidContext;
use eu4_harmony_core_native::points::Point;
use std::ffi::c_void;
use std::ptr;
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D9::{IDirect3DTexture9, D3DFMT_A8R8G8B8, D3DFORMAT};

const LOAD_SURFACE: usize = 0x1b670d8;
const TEXEL_BYTES: u32 = 4;

type LoadSurface =
    unsafe extern "system" fn(*mut c_void, *const c_void, *const RECT, *const c_void, D3DFORMAT, u32, *const c_void, *const RECT, u32, u32) -> HRESULT;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(0x16d7e70, "48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60", "record updates of an existing texture", &UPDATE),
        Point::keep(
            0x16d7e9d,
            "48 8b 01 4c 8d 84 24 98 00 00 00 33 d2 ff 90 90 00 00 00 33 c9 89 5c 24 58 0f af 9c 24 90 00 00 00",
            "texture level zero and source pitch",
        ),
        Point::keep(
            0x16d7ecc,
            "c7 44 24 40 ff ff ff ff 4c 8b ce 48 89 44 24 38 33 d2 48 89 4c 24 30 48 89 4c 24 50 48 8b 8c 24 98 00 00 00 89 5c 24 28 c7 44 24 20 15 00 00 00",
            "first rectangle, default filter and ARGB source format",
        ),
        Point::import(LOAD_SURFACE, "d3dx9_43.dll", "D3DXLoadSurfaceFromMemory", "load the surface from owned ARGB pixels"),
    ]
}

replace_hook! {
    UPDATE(ctx) => { capture(ctx, native) }
}

struct Image {
    area: RECT,
    pitch: u32,
    data: Vec<u8>,
}

fn size(width: u32, height: u32, stride: u32) -> Result<usize> {
    // The back end hardcodes A8R8G8B8 even when the caller describes
    // another format. Never infer a four-byte source for that case.
    if stride != TEXEL_BYTES {
        return Err("unexpected texture pitch".into());
    }
    width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(stride))
        .filter(|&n| n != 0 && n <= i32::MAX as u32)
        .map(|n| n as usize)
        .ok_or_else(|| "invalid texture update dimensions".into())
}

impl Image {
    fn new(width: u32, height: u32, data: Vec<u8>) -> Self {
        Self { area: RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 }, pitch: width * TEXEL_BYTES, data }
    }

    fn queue(self, m: &Memory, texture: usize, ticket: Option<&mut Ticket>) -> Result<()> {
        // Both checked map targets and the native upload pass a live
        // IDirect3DTexture9. No wrapper or surface crosses the handoff.
        let texture = unsafe { Resource::<IDirect3DTexture9>::retain(texture as *mut c_void) }.ok_or("missing texture")?;
        let import = m.ptr(m.at(LOAD_SURFACE))?;
        if import == 0 {
            return Err("missing D3DX surface loader".into());
        }
        // The checked IAT entry names D3DXLoadSurfaceFromMemory. Resolve
        // it here so the command never needs to read the game's image.
        let load: LoadSurface = unsafe { std::mem::transmute(import) };
        record(self.data.len(), ticket, move || {
            let surface = match unsafe { texture.get().GetSurfaceLevel(0) } {
                Ok(surface) => surface,
                Err(e) => return e.code(),
            };
            unsafe {
                load(surface.as_raw(), ptr::null(), &self.area, self.data.as_ptr().cast(), D3DFMT_A8R8G8B8, self.pitch, ptr::null(), &self.area, u32::MAX, 0)
            }
        });
        Ok(())
    }
}

fn native(m: &Memory, ctx: &MidContext) -> Result<()> {
    let wrapper = m.ptr(ctx.stack_addr(0x30))?;
    if wrapper == 0 {
        return Ok(());
    }
    let texture = m.ptr(wrapper)?;
    if texture == 0 {
        return Ok(());
    }
    let width = ctx.r8 as u32;
    let height = ctx.r9d();
    let bytes = size(width, height, m.u32(ctx.stack_addr(0x28))?)?;
    Image::new(width, height, copy_source(m, ctx.rdx, bytes)?).queue(m, texture, None)
}

pub(crate) fn upload(m: &Memory, texture: usize, width: u32, height: u32, pixels: &[u8]) -> Result<Ticket> {
    if size(width, height, TEXEL_BYTES)? != pixels.len() {
        return Err("inconsistent map texture size".into());
    }
    let mut ticket = Ticket::default();
    Image::new(width, height, pixels.to_vec()).queue(m, texture, Some(&mut ticket))?;
    Ok(ticket)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_capture_known_pixel_extents() {
        assert_eq!(size(2, 3, 4), Ok(24));
        assert!(size(2, 3, 1).is_err());
        assert!(size(0, 2, 4).is_err());
        assert!(size(1 << 30, 2, 4).is_err());
    }
}
