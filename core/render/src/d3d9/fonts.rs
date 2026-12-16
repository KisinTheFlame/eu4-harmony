//! Route text's device reads to the producer and its published page writes
//! to the same queue as the draws. Text retains only the real device.
use super::{front, stream};
use eu4_harmony_core_text::unicode::font_device::{self, Drawing};
use stream::Resource;
use windows::core::{Interface, HRESULT};
use windows::Win32::Graphics::Direct3D9::{IDirect3DDevice9, IDirect3DTexture9};

/// This is only called for pages created on the recording device, after
/// the text module checked D3DCREATE_MULTITHREADED.
fn texture(value: &IDirect3DTexture9) -> Resource<IDirect3DTexture9> {
    unsafe { Resource::retain(value.as_raw()) }.expect("live font texture")
}

/// A device switch can cancel a command before execute gets a chance
/// to report its own failure. Keep the same glyph available for retry.
struct Queued(Option<font_device::Upload>);

impl Drop for Queued {
    fn drop(&mut self) {
        if let Some(upload) = self.0.take() {
            upload.failed();
        }
    }
}

pub(super) fn install() {
    font_device::install(Drawing {
        real: |device| {
            let raw = front::real(device.as_raw());
            unsafe { IDirect3DDevice9::from_raw_borrowed(&raw) }.expect("live font device").clone()
        },
        projection: |device, matrix| {
            // The recording interface is borrowed only during this read,
            // never cached across a device reset.
            let raw = front::producer(device.as_raw());
            let current = unsafe { IDirect3DDevice9::from_raw_borrowed(&raw) }.expect("live text projection device");
            font_device::read_projection(current, matrix)
        },
        recording: |device| stream::recording(device.as_raw()),
        upload: |page, staging, upload| {
            let (page, staging) = (texture(page), texture(staging));
            // Both textures are retained exactly as supplied and every
            // command using this staging texture runs in stream order.
            let bytes = upload.bytes();
            let mut queued = Queued(Some(upload));
            stream::record(bytes, move |device| {
                let upload = queued.0.take().expect("a glyph command executes once");
                unsafe { upload.execute(device, page.get(), staging.get()) }.into()
            });
        },
        mips: |page| {
            let page = texture(page);
            stream::record(0, move |_| {
                unsafe { page.get().GenerateMipSubLevels() };
                HRESULT(0)
            });
        },
        drain: stream::drain,
    });
}
