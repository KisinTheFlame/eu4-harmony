//! Bindings and shader constants as issued by the D3D9 renderer. Its own
//! state cache still decides which calls to make. In particular a repeated
//! shader or texture bind can be intentional, even a bind through null.
use super::{front, stream};
use eu4_harmony_core_base::called_by_game;
use std::ffi::c_void;
use std::mem::{offset_of, MaybeUninit};
use std::sync::Mutex;
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::{RECT, S_OK};
use windows::Win32::Graphics::Direct3D9::*;

pub(super) fn install(table: &mut IDirect3DDevice9_Vtbl) {
    // Keep the ABI of each slot checked by its assignment. These setters
    // have no out parameters, pointers or device-dependent return data.
    macro_rules! values {
        ($slot:ident($($arg:ident: $ty:ty),+)) => {{
            #[called_by_game]
            unsafe extern "system" fn set(this: *mut c_void, $($arg: $ty),+) -> HRESULT {
                if !stream::active() {
                    return (front::original(this).$slot)(front::real(this), $($arg),+);
                }
                super::record(0, move |device| (device.vtable().$slot)(device.as_raw(), $($arg),+))
            }
            table.$slot = set;
        }};
    }
    values!(SetRenderState(state: D3DRENDERSTATETYPE, value: u32));
    values!(SetTextureStageState(stage: u32, state: D3DTEXTURESTAGESTATETYPE, value: u32));
    values!(SetSamplerState(stage: u32, state: D3DSAMPLERSTATETYPE, value: u32));
    values!(SetStreamSourceFreq(index: u32, frequency: u32));
    values!(SetFVF(format: u32));

    // The wrapper can be recycled before submission. Retain only the COM
    // interface actually passed to this multithreaded device. The scalar
    // arguments on either side of the resource are all DWORDs.
    macro_rules! bind {
        ($slot:ident($($before:ident,)* [$interface:ty] $(, $after:ident)*)) => {{
            #[called_by_game]
            unsafe extern "system" fn set(this: *mut c_void, $($before: u32,)* raw: *mut c_void $(, $after: u32)*) -> HRESULT {
                if !stream::active() {
                    return (front::original(this).$slot)(front::real(this), $($before,)* raw $(, $after)*);
                }
                let resource = stream::Resource::<$interface>::retain(raw);
                super::record(0, move |device| {
                    let raw = resource.as_ref().map_or(std::ptr::null_mut(), |r| r.get().as_raw());
                    (device.vtable().$slot)(device.as_raw(), $($before,)* raw $(, $after)*)
                })
            }
            table.$slot = set;
        }};
    }
    bind!(SetVertexDeclaration([IDirect3DVertexDeclaration9]));
    bind!(SetVertexShader([IDirect3DVertexShader9]));
    bind!(SetPixelShader([IDirect3DPixelShader9]));
    bind!(SetTexture(stage, [IDirect3DBaseTexture9]));
    bind!(SetStreamSource(index, [IDirect3DVertexBuffer9], offset, stride));
    bind!(SetIndices([IDirect3DIndexBuffer9]));

    table.SetScissorRect = set_scissor;
    table.SetVertexShaderConstantF = set_vertex_constants;
    table.GetVertexShaderConstantF = get_vertex_constants;
    table.SetPixelShaderConstantF = set_pixel_constants;
}

#[called_by_game]
unsafe extern "system" fn set_scissor(this: *mut c_void, rect: *const RECT) -> HRESULT {
    if stream::active() {
        if let Some(&rect) = rect.as_ref() {
            return super::record(0, move |device| (device.vtable().SetScissorRect)(device.as_raw(), &rect));
        }
        if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, SetScissorRect)) {
            return front::DEVICE_LOST;
        }
    }
    (front::original(this).SetScissorRect)(front::real(this), rect)
}

// Allocation (0x16d7110) and upload (0x16d71b0) round the scalar count up
// to whole float4 registers. The fill (0x16d22e0) can leave the last row
// partially uninitialized. Copy those bytes without interpreting them.
type Register = MaybeUninit<[f32; 4]>;

// Only the text pixel alignment path reads vertex constants back, and it
// needs c0..c3. The producer can bind a different projection several times
// before the device sees any of them, including partial register writes.
#[derive(Clone, Copy)]
struct Projection {
    rows: [Register; 4],
    known: [bool; 4],
}

impl Projection {
    const EMPTY: Self = Self { rows: [Register::uninit(); 4], known: [false; 4] };

    fn write(&mut self, start: usize, data: &[Register]) {
        if start >= self.rows.len() {
            return;
        }
        let n = (self.rows.len() - start).min(data.len());
        self.rows[start..start + n].copy_from_slice(&data[..n]);
        self.known[start..start + n].fill(true);
    }

    fn read(&self, start: usize, count: usize) -> Option<&[Register]> {
        let range = start..start.checked_add(count)?;
        self.known.get(range.clone())?.iter().all(|v| *v).then(|| &self.rows[range])
    }
}

static PROJECTION: Mutex<Projection> = Mutex::new(Projection::EMPTY);

pub(super) fn reset() {
    *PROJECTION.lock().unwrap_or_else(|e| e.into_inner()) = Projection::EMPTY;
}

#[called_by_game]
unsafe extern "system" fn get_vertex_constants(this: *mut c_void, start: u32, out: *mut f32, count: u32) -> HRESULT {
    if !stream::active() {
        return (front::original(this).GetVertexShaderConstantF)(front::real(this), start, out, count);
    }
    let projection_range = !out.is_null() && count != 0 && start.checked_add(count).is_some_and(|end| end <= 4);
    if projection_range {
        let projection = PROJECTION.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(data) = projection.read(start as usize, count as usize) {
            out.cast::<Register>().copy_from_nonoverlapping(data.as_ptr(), data.len());
            return S_OK;
        }
    }
    // Only the device after all preceding commands can answer an unknown
    // query. Seed any missing projection rows once, even if the game only
    // ever updates a subset of them.
    if !front::drain(offset_of!(IDirect3DDevice9_Vtbl, GetVertexShaderConstantF)) {
        return front::DEVICE_LOST;
    }
    let result = (front::original(this).GetVertexShaderConstantF)(front::real(this), start, out, count);
    if result.is_ok() && projection_range {
        let data = std::slice::from_raw_parts(out.cast::<Register>(), count as usize);
        PROJECTION.lock().unwrap_or_else(|e| e.into_inner()).write(start as usize, data);
    }
    result
}

#[called_by_game]
unsafe extern "system" fn set_vertex_constants(this: *mut c_void, start: u32, src: *const f32, count: u32) -> HRESULT {
    set_constants(this, Shader::Vertex, start, src, count)
}

#[called_by_game]
unsafe extern "system" fn set_pixel_constants(this: *mut c_void, start: u32, src: *const f32, count: u32) -> HRESULT {
    set_constants(this, Shader::Pixel, start, src, count)
}

#[derive(Clone, Copy)]
enum Shader {
    Vertex,
    Pixel,
}

type SetConstants = unsafe extern "system" fn(*mut c_void, u32, *const f32, u32) -> HRESULT;

impl Shader {
    fn setter(self, table: &IDirect3DDevice9_Vtbl) -> SetConstants {
        match self {
            Self::Vertex => table.SetVertexShaderConstantF,
            Self::Pixel => table.SetPixelShaderConstantF,
        }
    }
}

unsafe fn set_constants(this: *mut c_void, shader: Shader, start: u32, src: *const f32, count: u32) -> HRESULT {
    if stream::active() {
        // Leave atypical or invalid ranges to the driver instead of
        // constructing an unbounded slice from the caller's pointer.
        if !src.is_null() && count != 0 && start.checked_add(count).is_some_and(|end| end <= 256) {
            let data = std::slice::from_raw_parts(src.cast::<Register>(), count as usize);
            if matches!(shader, Shader::Vertex) && start < 4 {
                PROJECTION.lock().unwrap_or_else(|e| e.into_inner()).write(start as usize, data);
            }
            // Store a projection or smaller value in the command itself.
            // Larger constant buffers own a copy of just the written span.
            return if data.len() <= 4 {
                let mut rows = [Register::uninit(); 4];
                rows[..data.len()].copy_from_slice(data);
                super::record(0, move |device| shader.setter(device.vtable())(device.as_raw(), start, rows.as_ptr().cast(), count))
            } else {
                let rows = Box::<[Register]>::from(data);
                super::record(size_of_val(data), move |device| shader.setter(device.vtable())(device.as_raw(), start, rows.as_ptr().cast(), count))
            };
        }
        if !front::drain(match shader {
            Shader::Vertex => offset_of!(IDirect3DDevice9_Vtbl, SetVertexShaderConstantF),
            Shader::Pixel => offset_of!(IDirect3DDevice9_Vtbl, SetPixelShaderConstantF),
        }) {
            return front::DEVICE_LOST;
        }
        if matches!(shader, Shader::Vertex) && start < 4 {
            reset();
        }
    }
    shader.setter(front::original(this))(front::real(this), start, src, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_waits_for_all_requested_rows_and_owns_their_values() {
        let mut projection = Projection::EMPTY;
        assert!(projection.read(0, 4).is_none());
        let mut source = [Register::new([1.; 4]); 3];
        projection.write(0, &source);
        source.fill(Register::new([2.; 4]));
        assert!(projection.read(0, 4).is_none());
        assert!(projection.read(0, 3).is_some());
        projection.write(2, &source);
        projection.write(5, &source);
        let matrix = projection.read(0, 4).unwrap();
        // Every source row was fully initialized.
        let values: Vec<_> = matrix.iter().map(|row| unsafe { row.assume_init() }).collect();
        assert_eq!(values, [[1.; 4], [1.; 4], [2.; 4], [2.; 4]]);
        assert!(projection.read(1, 4).is_none());
    }
}
