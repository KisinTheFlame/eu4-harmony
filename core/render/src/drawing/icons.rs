//! Single-player receives icon values and geometry with the scene. The
//! native path records placement as each marker fills its own controls.
//! A pooled window loses its binding before the next occupant can use it.
mod batch;
mod builder;
mod presentation;
mod published;
pub(super) mod values;
pub(super) use published::{drain_retired, icon_tooltip, reconcile_published};
mod projection;
pub(super) mod province;
mod scaling;

use crate::drawing::routes;
pub(super) use presentation::follow_camera;
use province::MARKER_STATE;

use batch::{Batch, Bindings, Placement, Window};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    memory::Memory,
    mid_hook::MidContext,
    objects::{CameraViews, GuiWindow, InGameIdler},
    points::Point,
};

#[cfg(feature = "dev")]
use projection::Position;
use projection::{Anchor, Camera, Size};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

const POSITION_OUT: usize = 0x20;
const SAVED_XMM9: usize = 0x40;
const SAVED_RBP: usize = 0xa0;
const POOL: usize = 0xf0;
const POINT: usize = 0xd8;
const VIEW: usize = 0xe0;
const NEAR: usize = 0xf8;
const FAR: usize = 0x100;
const UNIT_RETURN: usize = 0x133220a;
const COMBAT_RETURN: usize = 0x1335251;
const ROUTE: usize = 2;

pub(super) fn points() -> Vec<Point> {
    let mut points = projection::points();
    points.extend(province::points());
    points.extend(published::points());
    points.extend(presentation::points());
    points.extend(scaling::points());
    points.extend([
        Point::mid_hook(0x815816,"4d 8b cd f3 41 0f 10 95 58 16 00 00 48 8b 88 60 03 00 00","use published markers in single-player",&SKIP_MARKERS),
        Point::keep(0x132e300,"48 89 5c 24 10 48 89 74 24 18 57 41 56 41 57 48 81 ec 80 00 00 00","map icon placement frame and three saved registers").uses(&[0x80]),
        Point::keep(0x132e32c,"44 8b f9","map icon kind retained in r15d"),
        Point::keep(0x1332200,"b9 06 00 00 00 e8 f6 c0 ff ff","land and naval unit icon kind").uses(&[6]),
        Point::keep(UNIT_RETURN,"84 c0 0f 84 0e 24 00 00","skip unit label refresh on failed placement"),
        Point::keep(0x1327d81,"49 8d 8c 24 b0 08 00 00 48 8b 85 70 05 00 00 48 89 44 24 28 48 8b 85 68 05 00 00 48 89 44 24 20 4c 8d 4c 24 48 4c 8b 85 60 05 00 00 48 8b 96 c0 00 00 00 e8 77 d3 00 00","province combat icon holder, view and midpoint"),
        Point::keep(0x133521d,"48 8b 85 90 00 00 00 48 89 44 24 40 48 89 7c 24 38","pass the province view and combat point to placement"),
        Point::keep(0x1335244,"4d 8b ce 4c 8b c6 33 c9 e8 af 90 ff ff","combat strength icon kind and placement"),
        Point::keep(COMBAT_RETURN,"84 c0 0f 84 76 11 00 00 48 8b 0e 4c 8b 61 08 4c 89 65 98 48 8b 01 49 8b d6 ff 50 28","skip both combat labels on failure and bind the battle after acceptance"),
        Point::keep(0x132e38f,"48 8b 94 24 d8 00 00 00 4c 8d 84 24 c0 00 00 00 48 8b 8c 24 e0 00 00 00 e8 64 fe ff ff","project the marker's point in its native view").uses(&[POINT,VIEW]),
        Point::mid_hook_after_call(0x132e3ac,"f3 44 0f 10 84 24 f8 00 00 00","defer camera depth rejection until after the native marker fill",&DEPTH).uses(&[NEAR]),
        Point::keep(0x132e3b6,"0f 28 f0 44 0f 2f c0 0f 87 58 03 00 00 f3 0f 10 bc 24 00 01 00 00 0f 2f c7 0f 87 46 03 00 00","test the marker's inclusive depth interval").uses(&[FAR]),
        Point::keep(0x132e541,"48 8d 94 24 b8 00 00 00 4c 8b 70 08 49 8b ce 49 8b 06 ff 90 58 01 00 00","map icon holder window and measured size"),
        Point::keep(0x132e559,"48 8d 94 24 b8 00 00 00 49 8b ce 8b 38 49 8b 06 ff 90 58 01 00 00","capture the map icon width"),
        Point::keep(0x132e57b,"66 0f 6e cf 0f 5b c9 8b 58 04 49 8b 06 66 0f 6e c3 4c 8b 40 30","capture the map icon height and position method").uses(&[GuiWindow::SET_POSITION]),
        Point::keep(0x132e590,"0f 5b c0 f3 41 0f 59 c9 f3 41 0f 59 c1 f3 0f 5c d0 f3 0f 10 84 24 c0 00 00 00 f3 0f 5c c1 f3 0f 2c c0 89 84 24 b8 00 00 00 f3 0f 2c c2 89 84 24 bc 00 00 00","truncate the projected point minus half the measured size"),
        Point::keep(0x132e5c4,"48 8b 94 24 b8 00 00 00 41 ff d0 49 8b 46 30","put the map icon at its native position"),
        Point::keep(0x132e5d3,"49 8d 4e 30 48 8d 54 24 20 ff 90 98 00 00 00","read back the icon's placed position").uses(&[POSITION_OUT]),
        Point::mid_hook_after_call(0x132e5e2,"48 8b 44 24 20 44 0f 28 4c 24 40","defer rectangle rejection until after the native marker fill",&PLACED).uses(&[POSITION_OUT,SAVED_XMM9]),
        Point::keep(0x132e3f6,"48 89 ac 24 a0 00 00 00","save the caller frame pointer before window acquisition").uses(&[SAVED_RBP]),
        Point::keep(0x132e5ed,"48 89 84 24 b8 00 00 00 8b 94 24 bc 00 00 00 03 d3 44 8d 04 38 3b c5 48 8b ac 24 a0 00 00 00","native rectangle test restores the saved frame pointer").uses(&[SAVED_RBP]),
        Point::keep(0x132e612,"8b 44 24 3c 39 44 24 24 0f 8f f0 00 00 00 45 85 c0 0f 88 e7 00 00 00 85 d2 0f 88 df 00 00 00","map icon screen bounds are inclusive"),
        Point::keep(0x132e631,"48 8b 0e 48 8b 01 4c 8b 48 20 48 8b 05 36 18 01 01 48 8b 90 00 1e 00 00 44 8b 42 2c 48 8d 94 24 b8 00 00 00 41 ff d1","ask the current holder for its map mode sort priority"),
        Point::mid_hook_after_call(0x132e658,"0f 57 c0 66 0f 6e 08","keep the native marker sort adjustment with its placement",&PRIORITY),
        Point::keep(0x132e65f,"0f 5b c9 f3 0f 5e 0d ce 32 a9 00 0f 2e c8 7a 02 74 26 0f 28 c7 f3 41 0f 5c c0 f3 0f 59 c1 0f 28 cf f3 0f 5c c8 44 0f 2f c1 76 06 41 0f 28 f0 eb 07 0f 28 f7 f3 0f 5d f1","zero uses camera depth, nonzero clamps within the marker range"),
        Point::keep(0x1dc1938, "00 00 7a 44","map icon priority divisor"),
        Point::keep(0x132e723,"8b 94 24 f0 00 00 00","map icon pool index").uses(&[POOL]),
        Point::keep(0x10a71c3,"49 8b 46 78 48 63 88 dc 00 00 00 48 8b 47 70 48 8d 14 89 48 c1 e2 0a","trade route and source marker index"),
        Point::mid_hook(0x10a71da,"8b 8c 02 f8 13 00 00","defer the trade branch source province visibility test",&BRANCH).uses(&[MARKER_STATE]),
        Point::keep(0x10a71e1,"c1 e9 05 f6 c1 01 0f 84 3f 02 00 00","previous marker visibility gates the trade branch icon"),
        Point::keep(0x10a72b5,"48 8d 87 48 06 00 00 4d 8b c5 48 89 44 24 28 4d 8d 8e c8 00 00 00 49 8d 8e c0 00 00 00 4c 89 64 24 20 49 8b d6 e8 e1 05 29 00","trade route point, holder and chosen view"),
        Point::keep(0x1337984,"b9 02 00 00 00 e8 72 69 ff ff","trade branch icon kind").uses(&[ROUTE]),
        Point::keep(0x132e6f9,"41 80 be f5 00 00 00 00 75 09 49 8b 06 49 8b ce ff 50 40","show an accepted map icon").uses(&[GuiWindow::OPEN]),
        Point::keep(0x132e710,"49 8b 06 49 8b ce ff 50 48","hide an offscreen icon"),
        Point::mid_hook(0x132e118,"48 89 5c 24 40","retire the icon binding before pooling or killing its window",&RETIRED),
        Point::keep(0x132e11d,"80 bb f4 00 00 00 00","a retired map icon's dead flag").uses(&[GuiWindow::DEAD]),
    ]);
    points
}

#[derive(Clone, Copy)]
struct Capture {
    idler: usize,
    views: CameraViews,
    province: Option<province::Province>,
    branch: Option<Branch>,
}

#[derive(Clone, Copy)]
struct Branch {
    source: province::Province,
    bounds: routes::Bounds,
}

#[derive(Default)]
struct State {
    capture: Option<Capture>,
    frames: Bindings,
    provinces: Vec<province::Province>,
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
        let address = m.ptr(idler + InGameIdler::CAMERA)?;
        let views = CameraViews::read(m, address)?;
        let camera = Camera::from_views(m, address, views)?;
        let mut state = state();
        state.frames.begin(camera);
        state.provinces.clear();
        state.capture = Some(Capture { idler, views, province: None, branch: None });
        Ok(())
    };
    if let Err(e) = read() {
        discard_placing();
        log_once!("drawing: could not capture the icon camera: {e}");
    }
}

fn retire_frame_window(window: Window) {
    state().frames.retire(window);
}

/// Called at both ends of a window's useful lifetime, including an icon
/// returned alive to the pool. Reusing its address never revives an old key.
pub fn retire_map_icon(window: usize) {
    if window != 0 {
        retire_frame_window(Window(window));
        published::forget(Window(window));
    }
}

// The arrows observer checks the call and the seven bytes at the skip
// destination. Its return hook still runs on both paths.
mid_hook! {
    SKIP_MARKERS(ctx) -> Native = 0x815829, Skip = 0x81582e => {
        if super::on_main() && super::panels::uses_ordered_inputs() {
            return Exit::Skip;
        }
        ctx.r9 = ctx.r13;
        ctx.set_xmm_f32(2, unsafe { *((ctx.r13 + 0x1658) as *const f32) });
        ctx.rcx = unsafe { *((ctx.rax + 0x360) as *const usize) };
        Exit::Native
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
    BRANCH(ctx) -> Native = 0x10a71e1 => {
        let index = ctx.rcx;
        ctx.rcx = unsafe { *((ctx.rax + ctx.rdx + MARKER_STATE) as *const u32) } as usize;
        if super::on_main() && super::recording_icons() {
            let m = eu4_harmony_core_native::hooked_memory();
            let read = || -> Result<Branch> {
                Ok(Branch { source: province::Province::read(&m, ctx.rdi, index)?, bounds: routes::Bounds::read(&m, ctx.r14)? })
            };
            if let Some(capture) = state().capture.as_mut() {
                capture.branch = read().map_err(|e| log_once!("drawing: could not capture a trade branch: {e}")).ok();
                // 0x10a6ec0 precedes the province pass. A new branch may
                // have no prior visible province, even in a near view.
                if capture.branch.is_some() { ctx.rcx |= 1 << 5; }
            }
        }
        Exit::Native
    }
}

fn recording(ctx: &MidContext) -> bool {
    if !super::on_main() || !super::recording_icons() {
        return false;
    }
    let Some(capture) = state().capture else { return false };
    let view = unsafe { *(ctx.stack_addr(VIEW as isize) as *const usize) };
    capture.views.all_addrs().contains(&view) && if ctx.r15 == ROUTE { capture.branch.is_some() } else { capture.province.is_some() }
}

mid_hook! {
    DEPTH(ctx) -> Native = 0x132e3b6, Acquire = 0x132e3d5 => {
        let near = unsafe { *(ctx.stack_addr(NEAR as isize) as *const f32) };
        ctx.xmm[8] = [0; 16];
        ctx.set_xmm_f32(8, near);
        if recording(ctx) {
            // The native null and template tests still run. Defer just the
            // two camera comparisons and preserve the three depth registers.
            ctx.xmm[6] = ctx.xmm[0];
            ctx.xmm[7] = [0; 16];
            ctx.set_xmm_f32(7, unsafe { *(ctx.stack_addr(FAR as isize) as *const f32) });
            return Exit::Acquire;
        }
        Exit::Native
    }
}

mid_hook! {
    PLACED(ctx) -> Native = 0x132e5ed, Fill = 0x132e631 => {
        ctx.rax = unsafe { (ctx.stack_addr(POSITION_OUT as isize) as *const usize).read_unaligned() };
        ctx.xmm[9] = unsafe { (ctx.stack_addr(SAVED_XMM9 as isize) as *const [u8; 16]).read_unaligned() };
        if recording(ctx) {
            // The skipped rectangle test restores the caller's rbp.
            ctx.rbp = unsafe { *(ctx.stack_addr(SAVED_RBP as isize) as *const usize) };
            return Exit::Fill;
        }
        Exit::Native
    }
}

mid_hook! {
    PRIORITY(ctx) -> Native = 0x132e65f => {
        let priority = unsafe { *(ctx.rax as *const i32) };
        ctx.xmm[0] = [0; 16];
        ctx.xmm[1] = [0; 16];
        ctx.xmm[1][..4].copy_from_slice(&priority.to_le_bytes());
        if recording(ctx) {
            record(ctx, priority);
        }
        Exit::Native
    }
}

fn adjusted_depth(priority: i32, near: f32, far: f32) -> Option<f32> {
    (priority != 0).then(|| (far - (far - near) * (priority as f32 / 1000.)).max(near).min(far))
}

fn record(ctx: &MidContext, priority: i32) {
    let mut state = state();
    let Some(capture) = state.capture else { return };
    let branch = if ctx.r15 == ROUTE { capture.branch } else { None };
    // The projection consumed this point on the stack of the marker
    // producer. Never borrow a holder, province, route or unit afterwards.
    let anchor = unsafe {
        let point = *(ctx.stack_addr(POINT as isize) as *const usize);
        Anchor {
            point: (point as *const [f32; 3]).read_unaligned(),
            near: ctx.xmm_f32(8),
            far: ctx.xmm_f32(7),
            province: branch.map(|v| v.source).or(capture.province),
            route: branch.map(|v| v.bounds),
        }
    };
    let placement = Placement {
        anchor,
        size: Size { width: ctx.edi() as i32, height: ctx.ebx() as i32 },
        screen_offset: [0, 0],
        #[cfg(feature = "dev")]
        pool: unsafe { *(ctx.stack_addr(POOL as isize) as *const u32) } as usize,
        depth_override: adjusted_depth(priority, anchor.near, anchor.far),
        scale: scaling::Scale::Fixed,
    };
    #[cfg(feature = "dev")]
    if placement.pool <= 3 {
        if let Some(camera) = &state.frames.building.origin {
            let view = unsafe { *(ctx.stack_addr(VIEW as isize) as *const usize) };
            let actual = unsafe { *(ctx.stack_addr(POSITION_OUT as isize) as *const u64) };
            if let Some(projected) = camera.project(anchor, placement.size) {
                let chosen = anchor.province.and_then(|province| camera.province_view(province));
                if chosen.map(|i| capture.views.all_addrs()[i]) != Some(view) || projected.position != Position::from_raw(actual) {
                    log_once!("drawing: strength label mismatch, native {:?}, projected {:?}", Position::from_raw(actual), projected.position);
                }
            }
        }
    }
    state.frames.building.insert(Window(ctx.r14), placement);
}

#[derive(Default, Clone)]
pub(super) struct Snapshot(Option<Arc<Batch>>);

impl Snapshot {
    pub(super) fn active(&self) -> bool {
        self.0.as_ref().is_none_or(|batch| batch.active())
    }
}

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
    state.provinces = Vec::new();
    state.frames.discard();
}

pub(super) fn clear() {
    published::clear();
    let mut state = state();
    state.capture = None;
    state.provinces = Vec::new();
    state.frames.clear();
}

#[test]
fn only_a_nonzero_native_priority_overrides_the_projected_depth() {
    assert_eq!(adjusted_depth(0, 0.2, 0.8), None);
    assert_eq!(adjusted_depth(-1, 0.2, 0.8), Some(0.8));
    assert_eq!(adjusted_depth(500, 0.2, 0.8), Some(0.5));
    assert_eq!(adjusted_depth(1200, 0.2, 0.8), Some(0.2));
}
