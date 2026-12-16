//! Exercise the installed view, the real command queue and the drawing
//! thread together. Only the driver is replaced.
use super::*;
use std::sync::{atomic::AtomicU32, Mutex};
use windows::core::HRESULT;
use windows::Win32::Foundation::{E_FAIL, S_OK};
use windows::Win32::Graphics::Direct3D9::{D3DPRIMITIVETYPE, D3DPT_TRIANGLELIST};

#[derive(Debug, PartialEq)]
enum Event {
    Begin,
    Constants([f32; 4]),
    Draw(u32, u32),
    End,
}

#[repr(C)]
struct DeviceDouble {
    table: *const Table,
    references: AtomicU32,
    events: Mutex<Vec<Event>>,
    mode: f32,
}

unsafe extern "system" fn set_mode(this: Device, mode: f32) -> HRESULT {
    unsafe { (*this.cast::<DeviceDouble>()).mode = mode };
    HRESULT(17)
}

unsafe extern "system" fn get_mode(this: Device) -> f32 {
    unsafe { (*this.cast::<DeviceDouble>()).mode }
}

unsafe extern "system" fn add_ref(this: Device) -> u32 {
    unsafe { (*this.cast::<DeviceDouble>()).references.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: Device) -> u32 {
    unsafe { (*this.cast::<DeviceDouble>()).references.fetch_sub(1, Ordering::Relaxed) - 1 }
}

unsafe fn record(this: Device, event: Event) -> HRESULT {
    if !stream::on_worker() {
        return E_FAIL;
    }
    unsafe { (*this.cast::<DeviceDouble>()).events.lock().unwrap().push(event) };
    S_OK
}

unsafe extern "system" fn begin(this: Device) -> HRESULT {
    unsafe { record(this, Event::Begin) }
}

unsafe extern "system" fn end(this: Device) -> HRESULT {
    unsafe { record(this, Event::End) }
}

unsafe extern "system" fn draw(this: Device, _: D3DPRIMITIVETYPE, start: u32, count: u32) -> HRESULT {
    unsafe { record(this, Event::Draw(start, count)) }
}

unsafe extern "system" fn set_constants(this: Device, _: u32, src: *const f32, _: u32) -> HRESULT {
    unsafe { record(this, Event::Constants(src.cast::<[f32; 4]>().read())) }
}

unsafe extern "system" fn get_constants(_: Device, _: u32, _: *mut f32, _: u32) -> HRESULT {
    // The projection should already be available on the producer.
    E_FAIL
}

#[test]
fn the_view_forwards_queries_and_owns_draw_data_until_replay() {
    struct Detach;
    impl Drop for Detach {
        fn drop(&mut self) {
            stream::stop();
            invalidate();
            VIEW.device.store(ptr::null_mut(), Ordering::Release);
        }
    }
    let mut table = forwarding::table();
    table.base__.AddRef = add_ref;
    table.base__.Release = release;
    table.SetNPatchMode = set_mode;
    table.GetNPatchMode = get_mode;
    table.BeginScene = begin;
    table.EndScene = end;
    table.DrawPrimitive = draw;
    table.SetVertexShaderConstantF = set_constants;
    table.GetVertexShaderConstantF = get_constants;
    let mut device = DeviceDouble { table: &table, references: AtomicU32::new(1), events: Mutex::default(), mode: 0.0 };
    let raw = ptr::from_mut(&mut device).cast();
    assert_eq!(producer(raw), raw);
    VIEW.device.store(raw, Ordering::Release);
    let guard = Detach;
    let borrowed = producer(raw);
    assert_ne!(borrowed, raw);
    assert_eq!(real(borrowed), raw);
    assert_eq!(real(raw), raw);
    assert!(producer(ptr::null_mut()).is_null());

    let values = [1.0, 2.0, 3.0, 4.0];
    unsafe {
        let methods = &**borrowed.cast::<*const Table>();
        assert_eq!((methods.base__.AddRef)(borrowed), 2);
        assert_eq!((methods.base__.Release)(borrowed), 1);
        assert_eq!((methods.SetNPatchMode)(borrowed, 2.5), HRESULT(17));
        assert!(stream::start(raw));
        assert_eq!((methods.BeginScene)(borrowed), S_OK);
        assert!((methods.BeginScene)(borrowed).is_err());
        let mut source = values;
        assert_eq!((methods.SetVertexShaderConstantF)(borrowed, 0, source.as_ptr(), 1), S_OK);
        source.fill(0.0);
        let mut output = [0.0; 4];
        assert_eq!((methods.GetVertexShaderConstantF)(borrowed, 0, output.as_mut_ptr(), 1), S_OK);
        assert_eq!(output, values);
        assert_eq!((methods.DrawPrimitive)(borrowed, D3DPT_TRIANGLELIST, 12, 2), S_OK);
        assert_eq!((methods.EndScene)(borrowed), S_OK);
        assert!(device.events.lock().unwrap().is_empty());
        // A non-shadowed state query must synchronously consume the prefix.
        assert_eq!((methods.GetNPatchMode)(borrowed), 2.5);
        // A sent message retires the worker and reattaches the very same
        // raw pointer. Neither pointer equality nor active() detects this.
        fn reset_during_wait() {
            assert!(stream::record(0, |_| S_OK));
            stream::ON_WAIT.set(Some(|| {
                assert!(stop());
                assert!(unsafe { stream::start(real(view())) });
            }));
        }
        reset_during_wait();
        assert_eq!((methods.SetNPatchMode)(borrowed, 9.0), DEVICE_LOST);
        assert_eq!((methods.GetNPatchMode)(borrowed), 2.5);
        reset_during_wait();
        assert_eq!((methods.GetNPatchMode)(borrowed), 0.0);
        reset_during_wait();
        assert_eq!((methods.GetVertexShaderConstantF)(borrowed, 0, output.as_mut_ptr(), 1), DEVICE_LOST);
        reset_during_wait();
        assert_eq!((methods.SetViewport)(borrowed, &Default::default()), DEVICE_LOST);
        assert!(stream::record(0, |_| S_OK));
        stream::ON_WAIT.set(Some(|| {
            assert!(stop());
            clear_view();
        }));
        assert_eq!((methods.SetNPatchMode)(borrowed, 9.0), DEVICE_LOST);
        assert!(real(borrowed).is_null());
    }
    assert_eq!(*device.events.lock().unwrap(), [Event::Begin, Event::Constants(values), Event::Draw(12, 2), Event::End]);
    drop(guard);
    assert_eq!(device.references.load(Ordering::Relaxed), 1);
    assert_eq!(producer(raw), raw);
}
