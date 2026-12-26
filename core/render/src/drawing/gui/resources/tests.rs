use super::*;
use eu4_harmony_core_native::test_image::Object;
use std::{cell::Cell, ffi::c_void};
use windows::core::{GUID, HRESULT};

// The only interface used by the tests is the common IUnknown prefix.
// Keep the counters readable even after the last release.
#[repr(C)]
pub(in super::super) struct TestResource {
    table: &'static IUnknown_Vtbl,
    added: Cell<u32>,
    released: Cell<u32>,
}

impl TestResource {
    pub(in super::super) fn new() -> Box<Self> {
        static TABLE: IUnknown_Vtbl = IUnknown_Vtbl { QueryInterface: query, AddRef: add_ref, Release: release };
        Box::new(Self { table: &TABLE, added: Cell::new(0), released: Cell::new(0) })
    }

    pub(in super::super) fn at(&self) -> usize {
        std::ptr::from_ref(self) as usize
    }

    pub(in super::super) fn references(&self) -> usize {
        (1 + self.added.get() - self.released.get()) as usize
    }
}

unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if *iid == IUnknown::IID {
        add_ref(this);
        *out = this;
        HRESULT(0)
    } else {
        *out = std::ptr::null_mut();
        windows::Win32::Foundation::E_NOINTERFACE
    }
}

unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
    let object = unsafe { &*this.cast::<TestResource>() };
    object.added.set(object.added.get() + 1);
    object.references() as u32
}

unsafe extern "system" fn release(this: *mut c_void) -> u32 {
    let object = unsafe { &*this.cast::<TestResource>() };
    object.released.set(object.released.get() + 1);
    object.references() as u32
}

#[test]
fn texture_survives_wrapper_reuse_and_release_of_the_original_reference() {
    let m = Memory { base: 0 };
    let first = TestResource::new();
    let next = TestResource::new();
    let wrapper = Object::new(9).u64(0, first.at() as u64).u8(8, 0xff);
    let original = unsafe { Texture::retain(&m, wrapper.at()) }.unwrap();
    assert_eq!(first.references(), 2);
    unsafe { release(first.at() as *mut c_void) };
    wrapper.set(0, &next.at().to_le_bytes());
    wrapper.set(8, &[0]);
    let replacement = unsafe { Texture::retain(&m, wrapper.at()) }.unwrap();
    drop(wrapper);
    assert_eq!(original.resource.as_raw() as usize, first.at());
    assert_eq!(original.srgb, 0xff);
    assert_eq!(replacement.resource.as_raw() as usize, next.at());
    assert_eq!(replacement.srgb, 0);
    drop(original);
    assert_eq!(first.references(), 0);
    assert_eq!(next.references(), 2);
    drop(replacement);
    assert_eq!(next.references(), 1);
}

#[test]
fn buffer_fields_and_references_last_until_the_command_drops() {
    let m = Memory { base: 0 };
    let vb = TestResource::new();
    let ib = TestResource::new();
    let vertices = Object::new(16).u64(0, vb.at() as u64).u32(8, 20).u32(12, 4);
    let indices = Object::new(12).u32(8, 6);
    let capture = || unsafe { Some((VertexBuffer::retain(&m, vertices.at())?, IndexBuffer::retain(&m, indices.at())?)) };
    assert!(capture().is_none());
    assert_eq!((vb.added.get(), vb.released.get()), (1, 1));
    indices.set(0, &ib.at().to_le_bytes());
    let (v, i) = capture().unwrap();
    drop(vertices);
    drop(indices);
    assert_eq!((v.resource.as_raw() as usize, v.stride, v.count), (vb.at(), 20, 4));
    assert_eq!((i.resource.as_raw() as usize, i.count), (ib.at(), 6));
    assert_eq!((vb.references(), ib.references()), (2, 2));
    drop((v, i));
    assert_eq!((vb.added.get(), vb.released.get()), (2, 2));
    assert_eq!((ib.added.get(), ib.released.get()), (1, 1));
}

#[test]
fn missing_resources_and_invalid_buffer_sizes_fall_back_to_native_drawing() {
    let m = Memory { base: 0 };
    let broken = Object::new(9).points_to(0, Object::new(8).points_to(0, Object::new(24)));
    let empty = Object::new(9);
    for at in [0, usize::MAX, broken.at(), empty.at()] {
        assert!(unsafe { Texture::retain(&m, at) }.is_none());
    }
    let resource = TestResource::new();
    let wrapper = Object::new(16).u64(0, resource.at() as u64);
    assert!(unsafe { IndexBuffer::retain(&m, wrapper.at()) }.is_none());
    for (stride, count) in [(0u32, 4u32), (20, 0), (20, u32::MAX)] {
        wrapper.set(8, &stride.to_le_bytes());
        wrapper.set(12, &count.to_le_bytes());
        assert!(unsafe { VertexBuffer::retain(&m, wrapper.at()) }.is_none());
    }
    assert_eq!(resource.references(), 1);
}
