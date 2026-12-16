//! Inputs to the three synchronous GUI bind slots. The renderer keeps the
//! sampler and two counts, never a pointer to any of these arguments.
//! Each command owns a COM reference on the presenting thread. The run
//! must still end before anything can overwrite the resource in place.
use eu4_harmony_core_native::{memory::Memory, points::Point};
use std::mem::offset_of;
use windows::core::{IUnknown, IUnknown_Vtbl, Interface};

#[repr(C)]
pub(super) struct Texture {
    resource: IUnknown,
    srgb: u8,
}

#[repr(C)]
pub(super) struct VertexBuffer {
    resource: IUnknown,
    stride: u32,
    count: u32,
}

#[repr(C)]
pub(super) struct IndexBuffer {
    resource: IUnknown,
    count: u32,
}

const SRGB: usize = offset_of!(Texture, srgb);
const STRIDE: usize = offset_of!(VertexBuffer, stride);
const VERTICES: usize = offset_of!(VertexBuffer, count);
const INDICES: usize = offset_of!(IndexBuffer, count);

const _: () = {
    assert!(SRGB == 8 && STRIDE == 8 && VERTICES == 12 && INDICES == 8);
    assert!(align_of::<Texture>() == 8 && align_of::<VertexBuffer>() == 8 && align_of::<IndexBuffer>() == 8);
};

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x16d8385, "41 38 68 08 49 8b 08 40 0f 95 c5 48 8b 03 4c 8b c1 48 8b cb ff 90 08 02 00 00", "GUI texture and sRGB with a new sampler")
            .uses(&[SRGB]),
        Point::keep(0x16d863a, "38 58 08 4c 8b 00 0f 95 c3 48 8b 07 8b d6 48 8b cf ff 90 08 02 00 00", "GUI texture and sRGB with an unchanged sampler")
            .uses(&[SRGB]),
        Point::keep(0x16d68fd, "4c 8b 03 4d 85 c0 74 3b 48 8b 01 4d 85 db 8b d5 4c 8b 90 20 03 00 00 48 8d 43 08 48 0f 45 c7 8b 00 89 44 24 20 41 ff d2 4c 8b 9c 24 88 00 00 00 48 8b 4c 24 60 85 ed 75 0a 8b 43 0c 41 89 85 00 01 00 00", "bind the GUI vertex buffer with its stride and save its count")
            .uses(&[STRIDE, VERTICES]),
        Point::keep(0x16d70e2, "48 8b 19 48 8b 12 48 8b 4b 08 48 8b 01 ff 90 40 03 00 00 8b 47 08 89 83 04 01 00 00", "bind the GUI index buffer and save its count")
            .uses(&[INDICES]),
    ]
}

// Borrow the IUnknown prefix of the exact D3D interface in the wrapper.
// QueryInterface could return a different pointer, unusable for binding.
// The presentation lock keeps the game's reference live through Clone.
unsafe fn retain(m: &Memory, wrapper: usize) -> Option<IUnknown> {
    let resource = m.ptr(wrapper).ok()?;
    let table = m.ptr(resource).ok()?;
    if table == 0 || !resource.is_multiple_of(align_of::<usize>()) || !table.is_multiple_of(align_of::<IUnknown_Vtbl>()) {
        return None;
    }
    for slot in [offset_of!(IUnknown_Vtbl, QueryInterface), offset_of!(IUnknown_Vtbl, AddRef), offset_of!(IUnknown_Vtbl, Release)] {
        if m.ptr(table.checked_add(slot)?).ok()? == 0 {
            return None;
        }
    }
    IUnknown::from_raw_borrowed(&(resource as *mut _)).cloned()
}

impl Texture {
    /// The wrapper must hold a live base texture while capturing.
    pub(super) unsafe fn retain(m: &Memory, wrapper: usize) -> Option<Self> {
        let resource = retain(m, wrapper)?;
        Some(Self { resource, srgb: m.u8(wrapper.checked_add(SRGB)?).ok()? })
    }
}

impl VertexBuffer {
    /// The wrapper must hold a live vertex buffer while capturing.
    pub(super) unsafe fn retain(m: &Memory, wrapper: usize) -> Option<Self> {
        let resource = retain(m, wrapper)?;
        let stride = m.u32(wrapper.checked_add(STRIDE)?).ok()?;
        let count = m.u32(wrapper.checked_add(VERTICES)?).ok()?;
        if stride.checked_mul(count)? == 0 {
            return None;
        }
        Some(Self { resource, stride, count })
    }
}

impl IndexBuffer {
    /// The wrapper must hold a live index buffer while capturing.
    pub(super) unsafe fn retain(m: &Memory, wrapper: usize) -> Option<Self> {
        let resource = retain(m, wrapper)?;
        let count = m.u32(wrapper.checked_add(INDICES)?).ok()?;
        if count == 0 {
            return None;
        }
        Some(Self { resource, count })
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(super) use tests::TestResource;
