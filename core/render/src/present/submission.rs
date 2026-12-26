//! Separate accepting a frame from learning whether its Present succeeded.
//! The device executes a complete back-buffer Present. Only the producer
//! knows where the two native status bytes live.
use super::{drawing, probes, stream, Origin, RENDERER_PRESENTED};
use crate::d3d9::front;
use crate::drawing::GRAPHICS_PRESENT_OK;
use crate::vsync::GRAPHICS_RENDERER;
use eu4_harmony_core_native::objects::gui::globals::SCALE as GRAPHICS;
use std::ffi::c_void;
use windows::core::{Interface, HRESULT};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D9::IDirect3DDevice9;

const OCCLUDED: HRESULT = HRESULT(0x08760878);

fn successful(result: HRESULT, unattended: bool) -> bool {
    result.is_ok() && (unattended || result != OCCLUDED)
}

fn present(device: &IDirect3DDevice9) -> HRESULT {
    // The windows projection converts every nonnegative HRESULT to Ok(()).
    // Keep S_PRESENT_OCCLUDED distinct for the game's visible window.
    unsafe { (device.vtable().Present)(device.as_raw(), std::ptr::null(), std::ptr::null(), HWND::default(), std::ptr::null()) }
}

/// The inline path runs with the live renderer's borrowed device.
pub(super) unsafe fn present_unattended(raw: *mut c_void) -> bool {
    let Some(device) = (unsafe { IDirect3DDevice9::from_raw_borrowed(&raw) }) else { return false };
    let result = present(device);
    if result.is_err() {
        log_once!("render: unattended IDirect3DDevice9::Present failed: {result:?}");
    }
    successful(result, true)
}

pub(super) fn publish(origin: Origin, _prepared: bool) -> bool {
    let unattended = eu4_harmony_core_base::unattended();
    let metadata = (origin != Origin::Loading).then(|| probes::seal_submission(_prepared && origin == Origin::Main));
    #[cfg(feature = "dev")]
    if _prepared
        && super::SIMULATE_OVERLAY.load(std::sync::atomic::Ordering::Acquire)
        && !stream::record(0, |device| {
            super::maybe_run_overlay_probe(true, Some(device.as_raw()));
            HRESULT(0)
        })
    {
        return false;
    }
    stream::publish(origin, move |device| {
        let submission = metadata.map(probes::begin_sealed_submission);
        let result = present(device);
        if let Some(token) = submission {
            probes::submission_ends(token, successful(result, unattended), false);
        }
        result
    }) != 0
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Status {
    renderer: Option<bool>,
    graphics: Option<bool>,
}

impl Status {
    fn complete(&mut self, origin: Origin, ok: bool) {
        self.renderer = Some(ok);
        // The conditional shadow pass restores its target and ignores AL.
        // Its result must never hide the preceding ordinary frame's result.
        if origin != Origin::Shadow {
            self.graphics = Some(ok);
        }
    }

    fn apply(self) {
        let Some(ok) = self.renderer else { return };
        let renderer = front::renderer() as usize;
        if renderer == 0 {
            return;
        }
        let Some(m) = eu4_harmony_core_native::memory() else { return };
        if let Err(error) = m.write(renderer + RENDERER_PRESENTED, &[u8::from(ok)]) {
            log_once!("render: cannot store the device presentation result: {error}");
        }
        // Six native callers already stored acceptance in +0x530. Correct a
        // rejected Present before the next frame reads this byte. Never undo a
        // later native failed cooperative-level check by writing a stale one.
        // The next successful native check restores the byte itself.
        if self.graphics == Some(false) {
            let Ok(graphics) = m.ptr(m.at(GRAPHICS)) else { return };
            if graphics != 0 && m.ptr(graphics + GRAPHICS_RENDERER).ok() == Some(renderer) {
                if let Err(error) = m.write(graphics + GRAPHICS_PRESENT_OK, &[0]) {
                    log_once!("render: cannot store a failed graphics presentation result: {error}");
                }
            }
        }
    }
}

/// Called before the application's status test or during a transition.
/// The stream drains before device replacement and drops the old receipt
/// queue on close. No renderer or graphics pointer survives a generation.
pub(super) fn receive() {
    let mut status = Status::default();
    let unattended = eu4_harmony_core_base::unattended();
    while let Some(receipt) = stream::take_receipt() {
        if receipt.origin != Origin::Loading {
            drawing::record_present_duration(receipt.elapsed);
            drawing::note_main_present(receipt.done_at);
        }
        if let Some(error) = receipt.failure {
            log_once!("render: a queued device command failed before presentation {}: {error:?}", receipt.sequence);
        }
        if receipt.present.is_err() {
            log_once!("render: IDirect3DDevice9::Present failed at presentation {}: {:?}", receipt.sequence, receipt.present);
        }
        status.complete(receipt.origin, successful(receipt.present, unattended));
    }
    status.apply();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occlusion_is_success_only_for_unattended_windows() {
        for unattended in [true, false] {
            assert!(successful(HRESULT(0), unattended));
            assert!(successful(HRESULT(1), unattended));
            assert_eq!(successful(OCCLUDED, unattended), unattended);
            assert!(!successful(HRESULT(-1), unattended));
        }
    }

    #[test]
    fn shadow_does_not_write_graphics_and_later_success_recovers() {
        let mut status = Status::default();
        status.complete(Origin::Shadow, false);
        assert_eq!(status, Status { renderer: Some(false), graphics: None });
        status.complete(Origin::Loading, false);
        status.complete(Origin::Shadow, true);
        assert_eq!(status, Status { renderer: Some(true), graphics: Some(false) });
        status.complete(Origin::Main, true);
        assert_eq!(status, Status { renderer: Some(true), graphics: Some(true) });
    }
}
