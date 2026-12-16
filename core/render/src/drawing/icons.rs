//! The original marker update has the world, the representative and
//! aggregate strength together. It builds the window under the main
//! thread's ownership. Repeat draws only need a revocable window binding
//! and the point, measured size and projection limits from that update.
mod batch;
mod projection;
mod province;

use super::IDLER_CAMERA;
use batch::{Batch, Bindings, Placement, Window};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    mid_hook::MidContext,
    objects::{
        camera::CameraViews,
        gui::{functions::SET_POSITION, window},
    },
    points::Point,
};
use projection::{Anchor, Camera, Position, Size};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

const POSITION_OUT: usize = 0x20;
const SAVED_XMM9: usize = 0x40;
const POINT: usize = 0xd8;
const VIEW: usize = 0xe0;
const NEAR: usize = 0xf8;
const FAR: usize = 0x100;
const UNIT: usize = 6;
const COMBAT: usize = 0;
const UNIT_RETURN: usize = 0x133220a;
const COMBAT_RETURN: usize = 0x1335251;
const LOCAL_SPACE: usize = 0x80;
const CALLER: isize = (LOCAL_SPACE + 3 * size_of::<usize>()) as isize;

// Both holders use the province's selected view, but combat has its own
// caller, point and label fill. Other marker families keep their own policy.
fn is_strength_label(kind: usize, return_rva: usize) -> bool {
    matches!((kind, return_rva), (UNIT, UNIT_RETURN) | (COMBAT, COMBAT_RETURN))
}

pub(super) fn points() -> Vec<Point> {
    let mut points = projection::points();
    points.extend(province::points());
    points.extend([
        Point::keep(0x815816,"4d 8b cd f3 41 0f 10 95 58 16 00 00 48 8b 88 60 03 00 00","in-game idler passed to the marker update"),
        Point::keep(0x132e300,"48 89 5c 24 10 48 89 74 24 18 57 41 56 41 57 48 81 ec 80 00 00 00","map icon placement frame and three saved registers").uses(&[LOCAL_SPACE]),
        Point::keep(0x132e32c,"44 8b f9","map icon kind retained in r15d"),
        Point::keep(0x1332200,"b9 06 00 00 00 e8 f6 c0 ff ff","land and naval unit icon kind").uses(&[UNIT]),
        Point::keep(UNIT_RETURN,"84 c0 0f 84 0e 24 00 00","skip unit label refresh on failed placement"),
        Point::keep(0x1327d81,"49 8d 8c 24 b0 08 00 00 48 8b 85 70 05 00 00 48 89 44 24 28 48 8b 85 68 05 00 00 48 89 44 24 20 4c 8d 4c 24 48 4c 8b 85 60 05 00 00 48 8b 96 c0 00 00 00 e8 77 d3 00 00","province combat icon holder, view and midpoint"),
        Point::keep(0x133521d,"48 8b 85 90 00 00 00 48 89 44 24 40 48 89 7c 24 38","pass the province view and combat point to placement"),
        Point::keep(0x1335244,"4d 8b ce 4c 8b c6 33 c9 e8 af 90 ff ff","combat strength icon kind and placement"),
        Point::keep(COMBAT_RETURN,"84 c0 0f 84 76 11 00 00 48 8b 0e 4c 8b 61 08 4c 89 65 98 48 8b 01 49 8b d6 ff 50 28","skip both combat labels on failure and bind the battle after acceptance"),
        Point::keep(0x132e38f,"48 8b 94 24 d8 00 00 00 4c 8d 84 24 c0 00 00 00 48 8b 8c 24 e0 00 00 00 e8 64 fe ff ff","project the marker's point in its native view").uses(&[POINT,VIEW]),
        Point::mid_hook_after_call(0x132e3ac,"f3 44 0f 10 84 24 f8 00 00 00","observe unit points rejected before window assignment",&DEPTH).uses(&[NEAR]),
        Point::keep(0x132e3b6,"0f 28 f0 44 0f 2f c0 0f 87 58 03 00 00 f3 0f 10 bc 24 00 01 00 00 0f 2f c7 0f 87 46 03 00 00","test the marker's inclusive depth interval").uses(&[FAR]),
        Point::keep(0x132e541,"48 8d 94 24 b8 00 00 00 4c 8b 70 08 49 8b ce 49 8b 06 ff 90 58 01 00 00","map icon holder window and measured size"),
        Point::keep(0x132e559,"48 8d 94 24 b8 00 00 00 49 8b ce 8b 38 49 8b 06 ff 90 58 01 00 00","capture the map icon width"),
        Point::keep(0x132e57b,"66 0f 6e cf 0f 5b c9 8b 58 04 49 8b 06 66 0f 6e c3 4c 8b 40 30","capture the map icon height and position method").uses(&[window::SET_POSITION]),
        Point::keep(0x132e590,"0f 5b c0 f3 41 0f 59 c9 f3 41 0f 59 c1 f3 0f 5c d0 f3 0f 10 84 24 c0 00 00 00 f3 0f 5c c1 f3 0f 2c c0 89 84 24 b8 00 00 00 f3 0f 2c c2 89 84 24 bc 00 00 00","truncate the projected point minus half the measured size"),
        Point::keep(0x132e5c4,"48 8b 94 24 b8 00 00 00 41 ff d0 49 8b 46 30","put the map icon at its native position"),
        Point::keep(0x132e5d3,"49 8d 4e 30 48 8d 54 24 20 ff 90 98 00 00 00","read back the icon's placed position").uses(&[POSITION_OUT]),
        Point::mid_hook_after_call(0x132e5e2,"48 8b 44 24 20 44 0f 28 4c 24 40","record the map icon's position before screen culling",&PLACED).uses(&[POSITION_OUT,SAVED_XMM9]),
        Point::keep(0x132e5f5,"8b 94 24 bc 00 00 00 03 d3 44 8d 04 38 3b c5","compute the far edges of the icon rectangle"),
        Point::keep(0x132e612,"8b 44 24 3c 39 44 24 24 0f 8f f0 00 00 00 45 85 c0 0f 88 e7 00 00 00 85 d2 0f 88 df 00 00 00","map icon screen bounds are inclusive"),
        Point::keep(0x132e6f9,"41 80 be f5 00 00 00 00 75 09 49 8b 06 49 8b ce ff 50 40","show an accepted map icon").uses(&[window::OPEN]),
        Point::keep(0x132e710,"49 8b 06 49 8b ce ff 50 48","hide an offscreen icon"),
        Point::mid_hook(0x132e118,"48 89 5c 24 40","retire the icon binding before pooling or killing its window",&RETIRED),
        Point::keep(0x132e11d,"80 bb f4 00 00 00 00","a retired map icon's dead flag").uses(&[window::DEAD]),
    ]);
    points
}

#[derive(Clone, Copy)]
struct Capture {
    idler: usize,
    views: CameraViews,
    province: Option<province::Province>,
}

#[derive(Default)]
struct State {
    capture: Option<Capture>,
    frames: Bindings,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Called by the native marker observer, before that pass replaces its
/// visibility and depth lists. Only this producer knows native view addresses.
pub fn begin_map_icons(m: &Memory, idler: usize) {
    if !super::drawing_on() || !super::recording_icons() || idler == 0 {
        return;
    }
    let read = || -> Result<()> {
        let views = CameraViews::read(m, m.ptr(idler + IDLER_CAMERA)?)?;
        let camera = Camera::from_views(m, views)?;
        let mut state = state();
        state.frames.begin(camera);
        state.capture = Some(Capture { idler, views, province: None });
        Ok(())
    };
    if let Err(e) = read() {
        discard_placing();
        log_once!("drawing: could not capture the icon camera: {e}");
    }
}

/// Called at both ends of a window's useful lifetime, including an icon
/// returned alive to the pool. Reusing its address never revives an old key.
pub fn retire_map_icon(window: usize) {
    if window != 0 {
        state().frames.retire(Window(window));
    }
}

mid_hook! {
    RETIRED(ctx) -> Native = 0x132e11d => {
        unsafe { (ctx.stack_addr(0x40) as *mut usize).write_unaligned(ctx.rbx) };
        retire_map_icon(ctx.rbx);
        Exit::Native
    }
}

mid_hook! {
    DEPTH(ctx) -> Native = 0x132e3b6 => {
        let near = unsafe { *(ctx.stack_addr(NEAR as isize) as *const f32) };
        ctx.xmm[8] = [0; 16];
        ctx.set_xmm_f32(8, near);
        if matches!(ctx.r15, UNIT | COMBAT) && super::on_main() && super::recording_icons() {
            let depth = ctx.xmm_f32(0);
            let far = unsafe { *(ctx.stack_addr(FAR as isize) as *const f32) };
            if depth < near || depth > far {
                record(ctx, None);
            }
        }
        Exit::Native
    }
}

mid_hook! {
    PLACED(ctx) -> Native = 0x132e5ed => {
        ctx.rax = unsafe { (ctx.stack_addr(POSITION_OUT as isize) as *const usize).read_unaligned() };
        ctx.xmm[9] = unsafe { (ctx.stack_addr(SAVED_XMM9 as isize) as *const [u8; 16]).read_unaligned() };
        if ctx.r14 != 0 && super::on_main() && super::recording_icons() {
            record(ctx, Some(Window(ctx.r14)));
        }
        Exit::Native
    }
}

fn record(ctx: &MidContext, window: Option<Window>) {
    let caller = unsafe { *(ctx.stack_addr(CALLER) as *const usize) };
    let unit = is_strength_label(ctx.r15, caller.wrapping_sub(eu4_harmony_core_native::hooked_memory().base));
    if !unit && window.is_none() {
        return;
    }
    let mut state = state();
    let Some(capture) = state.capture else { return };
    let view = unsafe { *(ctx.stack_addr(VIEW as isize) as *const usize) };
    let (addresses, count) = capture.views.active_addrs();
    // An unrelated projection is not a live map camera. Keep the native
    // position and never follow an unclassified matrix address after release.
    let Some(_view) = addresses[..count].iter().position(|&addr| addr == view) else {
        if let Some(window) = window {
            state.frames.retire(window);
        }
        return;
    };
    // The projection we just intercepted already consumed this point. Copy
    // the three values now, never its pointer or a pointer to the holder.
    let anchor = unsafe {
        let point = *(ctx.stack_addr(POINT as isize) as *const usize);
        Anchor {
            point: (point as *const [f32; 3]).read_unaligned(),
            near: *(ctx.stack_addr(NEAR as isize) as *const f32),
            far: *(ctx.stack_addr(FAR as isize) as *const f32),
            province: if unit { capture.province } else { None },
        }
    };
    if let Some(window) = window {
        let placement =
            Placement { anchor, original: Position::from_raw(ctx.rax as u64), size: Size { width: ctx.edi() as i32, height: ctx.ebx() as i32 }, unit };
        #[cfg(feature = "dev")]
        if let Some(camera) = &state.frames.building.origin {
            verify_projection(camera, _view, placement, ctx.r15 == COMBAT);
        }
        state.frames.building.insert(window, placement);
    } else {
        state.frames.building.depth_rejected(anchor);
    }
}

#[derive(Default)]
pub(super) struct Snapshot(Option<Arc<Batch>>);

pub(super) fn capture(idler: usize) -> Snapshot {
    let mut state = state();
    if state.capture.take().is_some_and(|source| source.idler == idler) {
        Snapshot(Some(state.frames.finish()))
    } else {
        state.frames.discard();
        Snapshot::default()
    }
}

pub(super) fn discard_placing() {
    let mut state = state();
    state.capture = None;
    state.frames.discard();
}

pub(super) fn clear() {
    let mut state = state();
    state.capture = None;
    state.frames.clear();
}

fn put(m: &Memory, Window(window): Window, position: Position) -> Result<bool> {
    // Only use the audited position method. It updates the scene transform
    // without opening, hiding, sorting or reconstructing any control.
    if m.u8(window + window::DEAD)? != 0
        || m.u8(window + window::OPEN)? == 0
        || m.u64(window + window::POSITION)? == position.packed() as u64
        || m.ptr(m.ptr(window)? + window::SET_POSITION)? != m.at(SET_POSITION.rva())
    {
        return Ok(false);
    }
    SET_POSITION.call(m, [window, position.packed()])?;
    Ok(true)
}

pub(super) fn follow_camera(m: &Memory, idler: usize, snapshot: &Snapshot) -> Result<bool> {
    let Some(batch) = &snapshot.0 else { return Ok(false) };
    let camera = Camera::read(m, idler)?;
    if !state().frames.begin_follow(batch, &camera) {
        return Ok(false);
    }
    // A setter may retire another icon or even trigger teardown. The batch
    // owns its keys until this read ends. No lock crosses a native call.
    let changes = batch.follow(&camera, |window, position| put(m, window, position))?;
    let request = state().frames.complete(batch, camera, changes.needs_update);
    if request {
        // Use the existing best-effort refresh signal. It coalesces with
        // hover and does not relatch like a pending click.
        super::WORLD_EXECUTOR.request_input();
        #[cfg(feature = "dev")]
        log_once!("drawing: a unit icon re-entered, requested native marker refresh");
    }
    #[cfg(feature = "dev")]
    if changes.units > 0 || request {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_power_of_two() {
            log!("drawing: map icon camera updates={n}, units={}, moved={}, requested refresh={request}", changes.units, changes.moved);
        }
    }
    Ok(changes.moved)
}

#[cfg(feature = "dev")]
fn verify_projection(camera: &Camera, view: usize, placement: Placement, combat: bool) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static UNITS: AtomicU64 = AtomicU64::new(0);
    if !placement.unit || !placement.original.intersects(placement.size, camera.viewport) {
        return;
    }
    let chosen = placement.anchor.province.and_then(|province| camera.province_view(province));
    let actual = camera.place(placement.anchor, placement.size);
    if chosen != Some(view) || actual != Some(placement.original) {
        log_once!("drawing: unit icon projection mismatch: native {:?} view {view}, derived {actual:?} view {chosen:?}", placement.original);
    } else {
        if combat {
            log_once!("drawing: combat strength labels matched the native view and position");
        }
        if view != 0 {
            log_once!("drawing: unit icon matched the native wrap view and position");
        }
        let n = UNITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n.is_power_of_two() {
            log!("drawing: unit icon placements matched native projection, count={n}");
        }
    }
}

#[test]
fn only_the_two_strength_label_callers_follow_the_province() {
    assert!(is_strength_label(UNIT, UNIT_RETURN));
    assert!(is_strength_label(COMBAT, COMBAT_RETURN));
    assert!(!is_strength_label(COMBAT, UNIT_RETURN));
    assert!(!is_strength_label(UNIT, COMBAT_RETURN));
    assert!(!is_strength_label(COMBAT, 0));
    assert!(!is_strength_label(1, COMBAT_RETURN));
}
