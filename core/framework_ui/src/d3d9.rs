//! Only the submitting thread owns the state block and dynamic texture.
//! Replay uses its actual device and never borrows a widget or locks the UI.
mod geometry;

use super::text::{UiFont, PAGE};
use super::widgets::Command;
use eu4_harmony_core_render::d3d9::{real, stream};
use geometry::{Overlay, Vertex};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::Arc;
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::{RECT, S_OK};
use windows::Win32::Graphics::Direct3D9::*;

const FVF: u32 = D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1;

// Query the producer's logical device before the frame is published.
// The native clip calculation depends on the origin as well as the size.
pub(super) unsafe fn prepare(device: *mut c_void, font: &UiFont, commands: &[Command], scale: f32) -> windows::core::Result<Overlay> {
    let device = IDirect3DDevice9::from_raw_borrowed(&device).expect("frame checked for a live device");
    let mut viewport = D3DVIEWPORT9::default();
    device.GetViewport(&mut viewport)?;
    let bounds = RECT {
        left: viewport.X as i32,
        top: viewport.Y as i32,
        right: (viewport.X.saturating_add(viewport.Width)).min(i32::MAX as u32) as i32,
        bottom: (viewport.Y.saturating_add(viewport.Height)).min(i32::MAX as u32) as i32,
    };

    Ok(Overlay::prepare(font, commands, scale, bounds))
}

pub(super) unsafe fn submit(device: *mut c_void, overlay: Overlay) {
    if overlay.batches.is_empty() {
        return;
    }
    let raw = real(device);
    if stream::recording(raw) {
        stream::record(overlay.bytes(), move |device| draw(device, &overlay));
    } else if let Some(device) = IDirect3DDevice9::from_raw_borrowed(&raw) {
        let _ = draw(device, &overlay);
    }
}

thread_local! {
    static BACKEND: RefCell<Option<Backend>> = const { RefCell::new(None) };
}

fn clear() {
    BACKEND.with_borrow_mut(|slot| {
        // Keep the empty slot initialized: its on_exit callback remains
        // registered if this is a listener notification without a Reset.
        if let Some(backend) = slot {
            *backend = Backend::default();
        }
    });
}

pub(super) fn release() {
    clear();
    if stream::active() {
        stream::record(0, |_| {
            clear();
            S_OK
        });
    }
}

fn draw(device: &IDirect3DDevice9, overlay: &Overlay) -> HRESULT {
    BACKEND.with_borrow_mut(|slot| {
        let backend = slot.get_or_insert_with(|| {
            if stream::on_worker() {
                // Release before the thread exits, outside the Windows loader lock.
                stream::on_exit(clear);
            }
            Backend::default()
        });
        let result = unsafe { backend.draw(device, overlay) };
        backend.finish(result)
    })
}

#[derive(Default)]
struct Backend {
    texture: Option<IDirect3DTexture9>,
    uploaded: Option<Arc<[u8]>>,
    state: Option<IDirect3DStateBlock9>,
}

impl Backend {
    fn finish(&mut self, result: windows::core::Result<()>) -> HRESULT {
        if let Err(e) = result {
            // Report the failure to the frame while forcing a fresh upload
            // on the next draw, even if it uses the same glyph page.
            log!("framework UI draw failed: {e}");
            *self = Self::default();
            return e.code();
        }
        S_OK
    }

    unsafe fn texture(&mut self, device: &IDirect3DDevice9, alpha: &Arc<[u8]>) -> windows::core::Result<IDirect3DTexture9> {
        if self.texture.is_none() {
            let mut texture = None;
            device.CreateTexture(PAGE, PAGE, 1, D3DUSAGE_DYNAMIC as u32, D3DFMT_A8R8G8B8, D3DPOOL_DEFAULT, &mut texture, std::ptr::null_mut())?;
            self.texture = texture;
        }
        let texture = self.texture.clone().expect("texture just made");
        if !self.uploaded.as_ref().is_some_and(|page| Arc::ptr_eq(page, alpha)) {
            let mut locked = D3DLOCKED_RECT::default();
            texture.LockRect(0, &mut locked, std::ptr::null(), D3DLOCK_DISCARD as u32)?;
            for row in 0..PAGE as usize {
                let line = (locked.pBits as *mut u8).add(row * locked.Pitch as usize);
                for col in 0..PAGE as usize {
                    (line.add(col * 4) as *mut u32).write_unaligned((alpha[row * PAGE as usize + col] as u32) << 24 | 0x00ff_ffff);
                }
            }

            texture.UnlockRect(0)?;
            self.uploaded = Some(alpha.clone());
        }
        Ok(texture)
    }

    unsafe fn set_states(device: &IDirect3DDevice9) -> windows::core::Result<()> {
        device.SetVertexShader(None)?;
        device.SetPixelShader(None)?;
        device.SetFVF(FVF)?;
        for (state, value) in [
            (D3DRS_ZENABLE, 0),
            (D3DRS_ZWRITEENABLE, 0),
            (D3DRS_ALPHATESTENABLE, 0),
            (D3DRS_CULLMODE, D3DCULL_NONE.0 as u32),
            (D3DRS_LIGHTING, 0),
            (D3DRS_FOGENABLE, 0),
            (D3DRS_STENCILENABLE, 0),
            (D3DRS_SCISSORTESTENABLE, 0),
            (D3DRS_ALPHABLENDENABLE, 1),
            (D3DRS_SRCBLEND, D3DBLEND_SRCALPHA.0 as u32),
            (D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA.0 as u32),
            (D3DRS_BLENDOP, D3DBLENDOP_ADD.0 as u32),
            (D3DRS_COLORWRITEENABLE, 0xf),
            (D3DRS_SRGBWRITEENABLE, 0),
        ] {
            device.SetRenderState(state, value)?;
        }
        for (state, value) in [
            (D3DTSS_COLOROP, D3DTOP_MODULATE.0 as u32),
            (D3DTSS_COLORARG1, D3DTA_TEXTURE),
            (D3DTSS_COLORARG2, D3DTA_DIFFUSE),
            (D3DTSS_ALPHAOP, D3DTOP_MODULATE.0 as u32),
            (D3DTSS_ALPHAARG1, D3DTA_TEXTURE),
            (D3DTSS_ALPHAARG2, D3DTA_DIFFUSE),
        ] {
            device.SetTextureStageState(0, state, value)?;
        }
        device.SetTextureStageState(1, D3DTSS_COLOROP, D3DTOP_DISABLE.0 as u32)?;
        for (state, value) in [
            (D3DSAMP_MINFILTER, D3DTEXF_POINT.0 as u32),
            (D3DSAMP_MAGFILTER, D3DTEXF_POINT.0 as u32),
            (D3DSAMP_MIPFILTER, D3DTEXF_NONE.0 as u32),
            (D3DSAMP_SRGBTEXTURE, 0),
        ] {
            device.SetSamplerState(0, state, value)?;
        }
        Ok(())
    }

    unsafe fn flush(device: &IDirect3DDevice9, vertices: &[Vertex], texture: Option<&IDirect3DTexture9>) -> windows::core::Result<()> {
        match texture {
            Some(t) => device.SetTexture(0, t)?,
            None => {
                device.SetTexture(0, None::<&IDirect3DBaseTexture9>)?;
                device.SetTextureStageState(0, D3DTSS_COLOROP, D3DTOP_SELECTARG2.0 as u32)?;
                device.SetTextureStageState(0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG2.0 as u32)?;
            }
        }
        device.DrawPrimitiveUP(D3DPT_TRIANGLELIST, (vertices.len() / 3) as u32, vertices.as_ptr() as *const c_void, std::mem::size_of::<Vertex>() as u32)?;
        if texture.is_none() {
            device.SetTextureStageState(0, D3DTSS_COLOROP, D3DTOP_MODULATE.0 as u32)?;
            device.SetTextureStageState(0, D3DTSS_ALPHAOP, D3DTOP_MODULATE.0 as u32)?;
        }
        Ok(())
    }

    unsafe fn draw(&mut self, device: &IDirect3DDevice9, overlay: &Overlay) -> windows::core::Result<()> {
        device.BeginScene()?;
        let drawn = self.draw_scene(device, overlay);
        device.EndScene()?;
        drawn
    }

    unsafe fn draw_scene(&mut self, device: &IDirect3DDevice9, overlay: &Overlay) -> windows::core::Result<()> {
        let texture = self.texture(device, &overlay.coverage)?;
        if self.state.is_none() {
            self.state = Some(device.CreateStateBlock(D3DSBT_ALL)?);
        }
        let state = self.state.clone().expect("state block just made");
        state.Capture()?;

        let drawn = (|| {
            Self::set_states(device)?;
            let mut clip = None;
            for batch in &overlay.batches {
                if clip != batch.clip {
                    clip = batch.clip;
                    if let Some(scissor) = clip {
                        device.SetScissorRect(&scissor)?;
                    }
                    device.SetRenderState(D3DRS_SCISSORTESTENABLE, u32::from(clip.is_some()))?;
                }
                Self::flush(device, &overlay.vertices[batch.vertices.clone()], batch.textured.then_some(&texture))?;
            }
            Ok(())
        })();
        state.Apply()?;
        drawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::E_OUTOFMEMORY;

    #[test]
    fn failed_draw_reports_the_device_error_and_invalidates_the_upload() {
        let page = Arc::<[u8]>::from([1, 2]);
        let mut backend = Backend { uploaded: Some(page.clone()), ..Backend::default() };
        assert_eq!(backend.finish(Err(E_OUTOFMEMORY.into())), E_OUTOFMEMORY);
        assert!(backend.uploaded.is_none());
        backend.uploaded = Some(page.clone());
        assert_eq!(backend.finish(Ok(())), S_OK);
        assert!(Arc::ptr_eq(backend.uploaded.as_ref().unwrap(), &page));
    }
}
