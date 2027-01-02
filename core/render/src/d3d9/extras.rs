//! The back end also uses D3DX outside the device methods. Its line helper
//! changes drawing state internally. The two file writers read a surface
//! or texture and immediately use the result on the calling thread.
use super::{front, stream};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{hooked_memory, hooks::Call, memory::Memory, objects::Renderer, points::Point};
use std::{
    cell::RefCell,
    ffi::c_void,
    mem::{offset_of, size_of_val},
};
use windows::core::{IUnknown, Interface, HRESULT};
use windows::Win32::Foundation::{E_POINTER, S_OK};
use windows::Win32::Graphics::Direct3D9::IDirect3DDevice9;

const CREATE_LINE: usize = 0x1b67108;
const MOST_POINTS: usize = 50;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::observe(
            0x16d9750,
            "48 89 5c 24 10 55 56 57 41 54 41 55 41 56 41 57",
            "read the back buffer for a native screenshot",
            2,
            Some(before_read),
            None,
        ),
        Point::observe(0x16da460, "48 89 5c 24 10 55 56 57 48 8d 6c 24 a0", "save a native texture to a file", 2, Some(before_read), None),
        Point::replace_hook(0x16d50e0, "48 89 5c 24 08 48 89 6c 24 10", "draw a screen line with D3DX", &DRAW_LINE),
        Point::keep(0x16d50f4, "48 8b 19 49 8b f1 0f 29 74 24 20 8b ea 0f 28 f2", "line renderer, points, count and width"),
        Point::keep(0x16d5110, "48 8b 4b 08 48 8d 93 c8 01 00 00 ff 15 e7 1f 49 00", "create the line helper on the renderer's device")
            .uses(&[Renderer::DEVICE, CREATE_LINE]),
        Point::keep(0x16d5128, "48 8b 01 0f 28 ce ff 50 58 48 8b 8b c8 01 00 00 48 8b 01 ff 50 20", "set the line width and begin drawing")
            .uses(&[offset_of!(Methods, set_width), offset_of!(Methods, begin)]),
        Point::keep(
            0x16d513e,
            "4c 8b 44 24 60 f3 0f 10 0d ad c7 6e 00 4c 8b 93 c8 01 00 00 f3 41 0f 10 40 0c f3 0f 59 c1 4d 8b 1a f3 4c 0f 2c c8",
            "line color from the fifth argument, alpha times 255 truncated to an integer",
        ),
        Point::keep(0x1dc18f8, "00 00 7f 43", "line color channel scale"),
        Point::keep(0x16d51b4, "48 8b d6 41 ff 53 28", "draw the screen points").uses(&[offset_of!(Methods, draw)]),
        Point::keep(0x16d51de, "48 ff a0 88 00 00 00", "end drawing the line").uses(&[offset_of!(Methods, end)]),
        Point::keep(0x6ebf1d, "ba 05 00 00 00 48 8b c8 ff 15 cd 52 8e 01", "five-point outline"),
        Point::keep(0x1414414, "ba 01 00 00 00 48 8b c8 ff 15 d6 cd bb 00", "one-point graph call"),
        Point::keep(0x14144a0, "ba 32 00 00 00 48 8b c8 ff 15 4a cd bb 00", "graph points per line").uses(&[MOST_POINTS]),
    ]
}

fn before_read(_: &mut Call) {
    stream::drain();
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ScreenPoint {
    x: f32,
    y: f32,
}

struct Line {
    points: Box<[ScreenPoint]>,
    width: f32,
    argb: u32,
}

impl Line {
    fn copy(m: &Memory, points: usize, count: u32, width: f32, color: usize) -> Result<Self> {
        // The three callers use stack arrays. Only the explicit count,
        // not the entire array, is passed to ID3DXLine::Draw.
        if !(1..=MOST_POINTS).contains(&(count as usize)) {
            return Err(format!("unexpected D3DX line length {count}"));
        }
        let mut values = vec![ScreenPoint::default(); count as usize].into_boxed_slice();
        let bytes = size_of_val(&*values);
        // ScreenPoint is two adjacent f32s with no padding or invalid bit patterns.
        m.read_into(points, unsafe { std::slice::from_raw_parts_mut(values.as_mut_ptr().cast(), bytes) })?;
        let mut rgba = [[0; 4]; 4];
        m.read_into(color, rgba.as_flattened_mut())?;
        let [r, g, b, a] = rgba.map(|channel| {
            // CVTTSS2SI truncates before the native mask, without clamping.
            let value = f32::from_le_bytes(channel) * 255.0;
            if value >= i64::MAX as f32 {
                0
            } else {
                value as i64 as u8
            }
        });
        Ok(Self { points: values, width, argb: u32::from_be_bytes([a, r, g, b]) })
    }
}

type CreateLine = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;

// The part of ID3DXLine used by the game. Its IUnknown reference and
// private state block stay on the same thread for the helper's lifetime.
#[repr(C)]
struct Methods {
    unknown_and_get_device: [usize; 4],
    begin: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    draw: unsafe extern "system" fn(*mut c_void, *const ScreenPoint, u32, u32) -> HRESULT,
    transform_and_pattern: [usize; 5],
    set_width: unsafe extern "system" fn(*mut c_void, f32) -> HRESULT,
    width_and_style: [usize; 5],
    end: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

struct Helper(IUnknown);

impl Helper {
    fn create(create: CreateLine, device: &IDirect3DDevice9) -> std::result::Result<Self, HRESULT> {
        let mut raw = std::ptr::null_mut();
        let result = unsafe { create(device.as_raw(), &mut raw) };
        if result.is_err() {
            return Err(result);
        }
        if raw.is_null() {
            return Err(E_POINTER);
        }
        Ok(Self(unsafe { IUnknown::from_raw(raw) }))
    }

    fn draw(&self, line: &Line) -> HRESULT {
        let raw = self.0.as_raw();
        // The only constructor takes ownership of D3DXCreateLine's result.
        unsafe {
            let methods = &**raw.cast::<*const Methods>();
            let width = (methods.set_width)(raw, line.width);
            if width.is_err() {
                return width;
            }
            let begin = (methods.begin)(raw);
            if begin.is_err() {
                return begin;
            }
            let draw = (methods.draw)(raw, line.points.as_ptr(), line.points.len() as u32, line.argb);
            let end = (methods.end)(raw);
            // The graph deliberately passes a single point before the
            // actual series. It draws no segment and ignores Draw's status.
            if draw.is_err() && line.points.len() > 1 {
                draw
            } else {
                end
            }
        }
    }
}

thread_local! {
    static HELPER: RefCell<Option<Helper>> = {
        // A listener-only reset can recreate the helper many times on one worker.
        stream::on_exit(release_line);
        RefCell::new(None)
    };
}

fn release_line() {
    HELPER.take();
}

pub(crate) fn before_reset() {
    if stream::active() {
        stream::record(0, |_| {
            release_line();
            S_OK
        });
    }
}

fn replay(device: &IDirect3DDevice9, create: CreateLine, line: &Line) -> HRESULT {
    HELPER.with_borrow_mut(|slot| {
        if slot.is_none() {
            let helper = match Helper::create(create, device) {
                Ok(helper) => helper,
                Err(hr) => return hr,
            };
            *slot = Some(helper);
        }
        slot.as_ref().unwrap().draw(line)
    })
}

replace_hook! {
    DRAW_LINE(ctx) => {
        let m = hooked_memory();
        let Ok(renderer) = m.ptr(ctx.rcx) else { return Replace::Original };
        let Ok(raw) = m.ptr(renderer + Renderer::DEVICE) else { return Replace::Original };
        let device = front::real(raw as *mut c_void);
        let recording = stream::recording(device);
        if !recording && device == raw as *mut c_void {
            return Replace::Original;
        }
        let capture = || -> Result<_> {
            let import = m.ptr(m.at(CREATE_LINE))?;
            if import == 0 {
                return Err("missing D3DXCreateLine".into());
            }
            let line = Line::copy(&m, ctx.r9, ctx.edx(), ctx.xmm_f32(2), m.ptr(ctx.stack_addr(0x28))?)?;
            Ok((line, unsafe { std::mem::transmute::<usize, CreateLine>(import) }))
        };
        match capture() {
            Ok((line, create)) if recording => {
                stream::record(size_of_val(&*line.points), move |device| replay(device, create, &line));
            }
            Ok((line, create)) => {
                // Never give D3DX a recording device, even while the
                // renderer is switching between synchronous and queued work.
                if !stream::drain() {
                    return Replace::Return;
                }
                let result = unsafe { IDirect3DDevice9::from_raw_borrowed(&device) }
                    .ok_or(E_POINTER)
                    .and_then(|device| Helper::create(create, device))
                    .map_or_else(|hr| hr, |helper| helper.draw(&line));
                if result.is_err() {
                    log_once!("drawing: synchronous D3DX line failed: {result:?}");
                }
            }
            Err(e) => log_once!("drawing: cannot copy a D3DX line: {e}"),
        }
        Replace::Return
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graph_point_count_and_truncated_color_survive_reuse_of_the_stack_arrays() {
        let m = Memory { base: 0 };
        let mut graph = [[0f32; 2]; MOST_POINTS * 2];
        graph[MOST_POINTS - 1] = [15.5, -4.0];
        let mut rgba = [1f32, 0.5, 0.25, 0.75];
        let line = Line::copy(&m, graph.as_ptr() as usize, MOST_POINTS as u32, 1.0, rgba.as_ptr() as usize).unwrap();
        graph.fill([0.0; 2]);
        rgba.fill(0.0);
        assert_eq!(line.points.len(), MOST_POINTS);
        let last = line.points.last().unwrap();
        assert_eq!((last.x, last.y), (15.5, -4.0));
        assert_eq!(line.argb, 0xbfff7f3f);
    }

    #[test]
    fn reject_out_of_range_counts_before_reading_the_line() {
        let m = Memory { base: 0 };
        for count in [0, MOST_POINTS as u32 + 1, u32::MAX] {
            assert!(Line::copy(&m, 0, count, 1.0, 0).is_err_and(|e| e.contains("length")));
        }
    }
}
