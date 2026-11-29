//! The map icons follow the drawing's camera (docs/plans/README.md#drawing,
//! T3a). The interface places each map icon's window (a unit's flag and
//! number, a trade node's, a siege's and the rest) where its point on the
//! map shows with the camera of its update (`0x132e300`,
//! docs/game/interface/frame-lifecycle.md, "Where the map icons are
//! placed"); the drawing thread moves the camera between updates, and the
//! icons stayed behind the map. Each placing is kept as the game makes it,
//! and handed on with the frame prepared; before it draws, the drawing
//! thread works each point out again with the camera as it is then, and
//! moves the window by the difference.
use crate::base::called_by_game;
use crate::native::memory::Memory;
use crate::native::objects::gui::globals::SCALE as GRAPHICS;
use crate::native::points::Point;
use std::sync::Mutex;

/// In the placing, the window put at its place: `mov rdx, [rsp + 0xb8]`, the
/// place's two i32, before `call r8`, the window's slot `+0x30`. Here
/// `r14` is the window, `[rsp + 0xc0]` the point's place on the screen in
/// pixels (two f32), `[rsp + 0xd8]` the point on the map (three f32) and
/// `[rsp + 0xe0]` what the matrix it was projected with is in: the camera's
/// view (the camera's `+0x30`, seen in the game), which the drawing thread's
/// camera moves.
const PLACED: usize = 0x132e5c4;
const PLACED_GOES_ON: usize = 0x132e5cc;
resume!(PLACED_RESUME: PLACED_GOES_ON_AT = PLACED_GOES_ON);
/// The projection (`0x132e210`): the point times the 4×4 matrix at `+0x80`
/// of the object it is given, the rows at `+0x80`, `+0x90`, `+0xa0` and
/// `+0xb0`, the last times the constant at `0x1dc25c0` (all ones); x and y
/// over w.
const PROJECTION: usize = 0x132e210;
const MATRIX: usize = 0x80;
/// The screen's place from the projection: x × 0.5 + 0.5 and y × −0.5 + 0.5
/// (`0x1d99d94`, `0x1dc19fc`), times the screen's size in pixels at the
/// graphics object's `+0x490` (two i32), the object that also scales the
/// GUI's units ([`GRAPHICS`]).
const HALF: usize = 0x1d99d94;
const MINUS_HALF: usize = 0x1dc19fc;
const SCREEN_SIZE: usize = 0x490;
/// The window's slot that puts it at a place (`0x132e58c`).
const SET_PLACE: usize = 0x30;
/// `CFixedWindow`'s embedded `CGuiObject::dead` flag (`+0x30 + 0xc4 = +0xf4`),
/// checked when retiring a map icon (`0x132e11d`).
const ICON_DEAD: usize = 0xf4;

/// One icon placed: its window, where the window was put originally, where the
/// drawing thread last moved it, where the point showed on the screen, the
/// point on the map, and what the matrix is in.
#[derive(Clone, Copy, Debug)]
struct Icon {
    window: usize,
    put: [i32; 2],
    last_put: [i32; 2],
    screen: [f32; 2],
    point: [f32; 3],
    matrix: usize,
}

/// The icons the current update placed, and those of the frame prepared.
static PLACING: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
static PREPARED: Mutex<Vec<Icon>> = Mutex::new(Vec::new());

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::jump(PLACED, "48 8b 94 24 b8 00 00 00", "a map icon's window put at its place", placed_stub as *const () as usize, &PLACED_RESUME),
        Point::keep(0x132e58c, "4c 8b 40 30", "a map icon's window's slot that puts it").uses(&[SET_PLACE]),
        Point::keep(PROJECTION, "48 83 ec 28 0f 10 81 90 00 00 00", "a map icon's projection"),
        // movups xmm0, [rcx + 0xb0]; mulps xmm0, [ones]: the matrix's last row.
        Point::keep(0x132e25f, "0f 10 81 b0 00 00 00 0f 59 05 53 43 a9 00", "a map icon's projection, the matrix's last row").uses(&[MATRIX + 0x30]),
        Point::keep(0x132e3ee, "f3 0f 59 1d 06 36 a9 00", "a map icon's place, y").uses(&[MINUS_HALF]),
        Point::keep(0x132e40e, "f3 44 0f 10 0d 7d b9 a6 00", "a map icon's place, the half").uses(&[HALF]),
        // mov rax, [graphics]; ...; mov rbp, [rax + 0x490]: the screen's size.
        Point::keep(0x132e3d5, "48 8b 05 dc b0 01 01", "a map icon's place, the graphics").uses(&[GRAPHICS]),
        Point::keep(0x132e3fe, "48 8b a8 90 04 00 00", "a map icon's place, the screen's size").uses(&[SCREEN_SIZE]),
        Point::keep(0x132e11d, "80 bb f4 00 00 00 00", "a retired map icon's dead flag").uses(&[ICON_DEAD]),
    ]
}

#[unsafe(naked)]
extern "C" fn placed_stub() {
    std::arch::naked_asm!(
        call_rust!("mov rcx, r14", "lea rdx, [rbp + 8]", call placed),
        "mov rdx, qword ptr [rsp + 0xb8]",
        "jmp qword ptr [rip + {goes_on}]",
        placed = sym placed,
        goes_on = sym PLACED_GOES_ON_AT,
    );
}

/// Whether a map icon placement should be recorded for the drawing thread:
/// only while the in-game idler has a prepared drawing-thread frame, so
/// `CFrontEnd` (main menu / country select / lobby) and `CNudge` never grow
/// `PLACING` unboundedly.
fn should_record(on_main: bool, drawing_on: bool, has_prepared_idler: bool, window: usize) -> bool {
    on_main && drawing_on && has_prepared_idler && window != 0
}

/// A map icon's window is put at its place, on the main thread; `frame` is
/// the placing's stack.
#[called_by_game]
extern "C" fn placed(window: usize, frame: usize) {
    if !should_record(super::on_main(), super::drawing_on(), super::has_prepared_idler(), window) {
        return;
    }
    let m = crate::native::hooked_memory();
    let read = || -> crate::base::Result<Icon> {
        let put = m.u64(frame + 0xb8)?;
        let point_at = m.ptr(frame + 0xd8)?;
        let put = [put as u32 as i32, (put >> 32) as u32 as i32];
        Ok(Icon {
            window,
            put,
            last_put: put,
            screen: [f32::from_bits(m.u32(frame + 0xc0)?), f32::from_bits(m.u32(frame + 0xc4)?)],
            point: [f32::from_bits(m.u32(point_at)?), f32::from_bits(m.u32(point_at + 4)?), f32::from_bits(m.u32(point_at + 8)?)],
            matrix: m.ptr(frame + 0xe0)?,
        })
    };
    match read() {
        Ok(icon) => PLACING.lock().unwrap_or_else(|e| e.into_inner()).push(icon),
        Err(e) => log!("drawing: a map icon's placing could not be read: {e}"),
    }
}

/// The frame is prepared: the icons its update placed go with it.
pub(super) fn prepared() {
    let placed = std::mem::take(&mut *PLACING.lock().unwrap_or_else(|e| e.into_inner()));
    *PREPARED.lock().unwrap_or_else(|e| e.into_inner()) = placed;
}

/// Discards icons staged during an update whose frame was drawn on the main
/// thread or aborted before publication, preventing stale windows from
/// accumulating into the next prepared frame.
pub(super) fn discard_placing() {
    PLACING.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Clears both staged and prepared icons on idler switch or shutdown.
pub(super) fn clear() {
    PLACING.lock().unwrap_or_else(|e| e.into_inner()).clear();
    PREPARED.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Before the drawing thread draws a frame, under the lock: each icon of the
/// frame prepared moved to where its point shows now. Returns whether any icon
/// changed position.
pub(super) fn follow_camera(m: &Memory) -> crate::base::Result<bool> {
    let mut icons = PREPARED.lock().unwrap_or_else(|e| e.into_inner());
    if icons.is_empty() {
        return Ok(false);
    }
    let f32_at = |at: usize| m.u32(at).map(f32::from_bits);
    let (half, minus_half) = (f32_at(m.at(HALF))?, f32_at(m.at(MINUS_HALF))?);
    let size = m.u64(m.ptr(m.at(GRAPHICS))? + SCREEN_SIZE)?;
    let (width, height) = (size as u32 as i32 as f32, (size >> 32) as u32 as i32 as f32);
    let mut cached_matrix: Option<(usize, [[f32; 4]; 4])> = None;
    let mut any_moved = false;
    for icon in icons.iter_mut() {
        let row = match cached_matrix {
            Some((addr, row)) if addr == icon.matrix => row,
            _ => {
                let mut raw = [0u8; 64];
                m.read_into(icon.matrix + MATRIX, &mut raw)?;
                let row: [[f32; 4]; 4] = std::array::from_fn(|r| {
                    std::array::from_fn(|c| {
                        let at = (r * 4 + c) * 4;
                        f32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]])
                    })
                });
                cached_matrix = Some((icon.matrix, row));
                row
            }
        };
        let [x, y, z] = icon.point;
        let v: [f32; 4] = std::array::from_fn(|c| x * row[0][c] + y * row[1][c] + z * row[2][c] + row[3][c]);
        if v[3] == 0.0 {
            continue;
        }
        let screen = [(v[0] / v[3] * half + half) * width, (v[1] / v[3] * minus_half + half) * height];
        let put = [moved(icon.put[0], icon.screen[0], screen[0]), moved(icon.put[1], icon.screen[1], screen[1])];
        if put == icon.last_put {
            continue;
        }
        if icon.window == 0 || m.u8(icon.window + ICON_DEAD)? != 0 {
            continue;
        }
        let vtable = m.ptr(icon.window)?;
        if vtable == 0 {
            continue;
        }
        let set_addr = m.ptr(vtable + SET_PLACE)?;
        if set_addr == 0 {
            continue;
        }
        let set: unsafe extern "C" fn(usize, u64) = unsafe { std::mem::transmute(set_addr) };
        unsafe { set(icon.window, put[0] as u32 as u64 | (put[1] as u32 as u64) << 32) };
        icon.last_put = put;
        any_moved = true;
    }
    Ok(any_moved)
}

/// Where a window put at `put` for a point shown at `was` goes for the point
/// shown at `now`.
fn moved(put: i32, was: f32, now: f32) -> i32 {
    (put as f32 + (now - was)).round() as i32
}

#[cfg(test)]
mod tests {
    use super::{moved, should_record};

    #[test]
    fn a_window_moves_by_what_its_point_moved() {
        assert_eq!(moved(100, 140.0, 140.0), 100);
        assert_eq!(moved(100, 140.0, 152.4), 112);
        assert_eq!(moved(-5, 10.0, 0.0), -15);
    }

    #[test]
    fn front_end_and_null_windows_are_not_recorded_without_a_prepared_idler() {
        assert!(!should_record(true, true, false, 0x1000));
        assert!(!should_record(true, true, true, 0));
        assert!(!should_record(false, true, true, 0x1000));
        assert!(!should_record(true, false, true, 0x1000));
        assert!(should_record(true, true, true, 0x1000));
    }
}
