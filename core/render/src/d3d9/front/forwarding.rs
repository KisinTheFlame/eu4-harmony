//! Full IDirect3DDevice9 forwarding table. The methods installed by ops
//! replace these entries. Of the remainder only resource construction,
//! device information and cursor operations may bypass queued draws.
use super::{original, real, stream, Device, Table};
use eu4_harmony_core_base::called_by_game;
use std::mem::offset_of;
use windows::core::{IUnknown_Vtbl, BOOL, HRESULT};

// A nested window message can retire the device during an ordered call.
// The scalar queries and void methods have no HRESULT channel.
trait Retired {
    const LOST: Self;
}

impl Retired for HRESULT {
    const LOST: Self = super::DEVICE_LOST;
}
impl Retired for () {
    const LOST: Self = ();
}
impl Retired for u32 {
    const LOST: Self = 0;
}
impl Retired for BOOL {
    const LOST: Self = BOOL(0);
}
impl Retired for f32 {
    const LOST: Self = 0.0;
}

// Infer each ABI (including floating point arguments and return values)
// directly from the Windows binding. The table initializer below pairs each
// field with that same field's offset; it cannot omit a device method.
trait Forward {
    fn through<const OFFSET: usize, const ORDERED: bool>() -> Self;
}

macro_rules! forward {
    ($($arg:ident: $ty:ident),*) => {
        impl<R: Retired, $($ty,)*> Forward for unsafe extern "system" fn(Device, $($ty),*) -> R {
            fn through<const OFFSET: usize, const ORDERED: bool>() -> Self {
                #[called_by_game]
                unsafe extern "system" fn invoke<const OFFSET: usize, const ORDERED: bool, R: Retired, $($ty,)*>(
                    this: Device, $($arg: $ty),*
                ) -> R {
                    if ORDERED && !drain(OFFSET) {
                        return R::LOST;
                    }
                    let device = real(this);
                    if device.is_null() {
                        return R::LOST;
                    }
                    // SAFETY: the field type determines this exact signature.
                    // Only the receiver changes. QueryInterface and every
                    // newly created object therefore see the real device.
                    unsafe {
                        let table = std::ptr::from_ref(original(device));
                        let entry = table.byte_add(OFFSET).cast::<unsafe extern "system" fn(Device, $($ty),*) -> R>();
                        (*entry)(device, $($arg),*)
                    }
                }
                invoke::<OFFSET, ORDERED, R, $($ty,)*>
            }
        }
    };
}

forward!();
forward!(a: A);
forward!(a: A, b: B);
forward!(a: A, b: B, c: C);
forward!(a: A, b: B, c: C, d: D);
forward!(a: A, b: B, c: C, d: D, e: E);
forward!(a: A, b: B, c: C, d: D, e: E, f: F);
forward!(a: A, b: B, c: C, d: D, e: E, f: F, g: G);
forward!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H);
forward!(a: A, b: B, c: C, d: D, e: E, f: F, g: G, h: H, i: I);

macro_rules! methods {
    (direct [$($direct:ident),*] ordered [$($ordered:ident),*]) => {
        pub(super) fn table() -> Table {
            Table {
                base__: IUnknown_Vtbl {
                    QueryInterface: Forward::through::<{offset_of!(Table, base__.QueryInterface)}, false>(),
                    AddRef: Forward::through::<{offset_of!(Table, base__.AddRef)}, false>(),
                    Release: Forward::through::<{offset_of!(Table, base__.Release)}, false>(),
                },
                $($direct: Forward::through::<{offset_of!(Table, $direct)}, false>(),)*
                $($ordered: Forward::through::<{offset_of!(Table, $ordered)}, true>(),)*
            }
        }

        #[cfg(feature = "dev")]
        fn note_drain(offset: usize) {
            use std::sync::atomic::{AtomicU64, Ordering};
            const SLOTS: usize = size_of::<Table>() / size_of::<usize>();
            static HITS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
            let count = HITS[offset / size_of::<usize>()].fetch_add(1, Ordering::Relaxed) + 1;
            if count.is_power_of_two() {
                let name = match offset {
                    $(n if n == offset_of!(Table, $direct) => stringify!($direct),)*
                    $(n if n == offset_of!(Table, $ordered) => stringify!($ordered),)*
                    _ => unreachable!(),
                };
                log!("drawing: synchronous device method {name} reached {count} times");
            }
        }
    };
}

/// Forwards waiting on an earlier device operation, including a getter
/// that missed its producer-side copy. Offset is a byte offset in Table.
#[must_use]
pub(in crate::d3d9) fn drain(_offset: usize) -> bool {
    #[cfg(feature = "dev")]
    if stream::active() {
        note_drain(_offset);
    }
    stream::drain()
}

methods! {
    direct [
        TestCooperativeLevel, GetAvailableTextureMem, GetDirect3D, GetDeviceCaps, GetDisplayMode,
        GetCreationParameters, SetCursorProperties, SetCursorPosition, ShowCursor, GetSwapChain,
        GetNumberOfSwapChains, GetBackBuffer, GetRasterStatus, CreateTexture, CreateVolumeTexture,
        CreateCubeTexture, CreateVertexBuffer, CreateIndexBuffer, CreateRenderTarget,
        CreateDepthStencilSurface, CreateOffscreenPlainSurface, CreateVertexDeclaration,
        CreateVertexShader, CreatePixelShader, CreateQuery
    ]
    ordered [
        EvictManagedResources, CreateAdditionalSwapChain, Reset, Present, SetDialogBoxMode,
        SetGammaRamp, GetGammaRamp, UpdateSurface, UpdateTexture, GetRenderTargetData, GetFrontBufferData,
        StretchRect, ColorFill, SetRenderTarget, GetRenderTarget, SetDepthStencilSurface, GetDepthStencilSurface,
        BeginScene, EndScene, Clear, SetTransform, GetTransform, MultiplyTransform, SetViewport, GetViewport,
        SetMaterial, GetMaterial, SetLight, GetLight, LightEnable, GetLightEnable, SetClipPlane, GetClipPlane,
        SetRenderState, GetRenderState, CreateStateBlock, BeginStateBlock, EndStateBlock, SetClipStatus,
        GetClipStatus, GetTexture, SetTexture, GetTextureStageState, SetTextureStageState, GetSamplerState,
        SetSamplerState, ValidateDevice, SetPaletteEntries, GetPaletteEntries, SetCurrentTexturePalette,
        GetCurrentTexturePalette, SetScissorRect, GetScissorRect, SetSoftwareVertexProcessing,
        GetSoftwareVertexProcessing, SetNPatchMode, GetNPatchMode, DrawPrimitive, DrawIndexedPrimitive,
        DrawPrimitiveUP, DrawIndexedPrimitiveUP, ProcessVertices, SetVertexDeclaration, GetVertexDeclaration,
        SetFVF, GetFVF, SetVertexShader, GetVertexShader, SetVertexShaderConstantF, GetVertexShaderConstantF,
        SetVertexShaderConstantI, GetVertexShaderConstantI, SetVertexShaderConstantB, GetVertexShaderConstantB,
        SetStreamSource, GetStreamSource, SetStreamSourceFreq, GetStreamSourceFreq, SetIndices, GetIndices,
        SetPixelShader, GetPixelShader, SetPixelShaderConstantF, GetPixelShaderConstantF,
        SetPixelShaderConstantI, GetPixelShaderConstantI, SetPixelShaderConstantB, GetPixelShaderConstantB,
        DrawRectPatch, DrawTriPatch, DeletePatch
    ]
}
