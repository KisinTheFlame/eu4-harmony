//! The simulation publishes route visibility and effects. The GUI binds
//! graphics and repeats the box test for each camera view.
use super::{glyphs, icons::province::Frustum, producing_layers, vertices, Application, APP, WORLD};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::{
    containers,
    memory::Memory,
    objects::{gui::globals::SCALE as GRAPHICS_CONTEXT, Camera},
    points::{GameFunction, Point},
};
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard};

const ROUTES: usize = 0x4b8;
const FADE: usize = 0x100;
const CAMERA: usize = 0x20;
pub(super) const CLASS: usize = 0x1d82450;
const STYLE: usize = 8;
const STYLE_INDEX: usize = 0x128;
const FLAGS: usize = 0x50;
const MODE: usize = 0x58;
const MESH: usize = 0x60;
const MAP: usize = 0x68;
const CONSTANTS: usize = 0x70;
const BOX: usize = 0xe0;
const LISTS: usize = 0x2358730;
const DEBUG: usize = 0x233ff32;
const BUILD_ROUTES: GameFunction<1> = GameFunction::at(0x10afa70);
const RENDERER_OFFSET: usize = 0x88;
const MANAGED_OFFSET: usize = 0x30d;
const PRELOAD_SLOT: usize = 0x48;
const ROUTE_VERTEX_STRIDE: usize = 0x20;
const WORLD_IN_GAME: usize = 0x7484;
const WORLD_RNW_GENERATING: usize = 0x7485;
const FRONTEND_TRADE_ROUTES: usize = 0x233fe9d;

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::keep(0x10a6d5c, "e8 5f 01 00 00 4c 8b c3 0f 28 ce 48 8b cd e8 21 0d 00 00", "trade route update before the province markers"),
        Point::keep(0x10a6f26, "80 ba 84 74 00 00 00 75 09 80 3d 67 8f 29 01 00", "construct trade routes once in game")
            .uses(&[WORLD_IN_GAME, FRONTEND_TRADE_ROUTES]),
        Point::keep(BUILD_ROUTES, "48 89 4c 24 08 53 55 56 57 41 54 41 55 41 56 41 57", "build trade routes"),
        Point::keep(0x10afa92, "80 b8 85 74 00 00 00", "skip trade route construction during random new world generation")
            .uses(&[WORLD_RNW_GENERATING]),
        Point::mid_hook(0x13fae0f, "48 8b 5e 60 48 8b 05 9e e6 f4 00", "stage trade route mesh vertices off the main thread", &STAGE_MESH)
            .uses(&[MESH, GRAPHICS_CONTEXT]),
        Point::keep(0x13fae1a, "4c 8b 15 87 63 bd 00", "create trade route vertex buffer"),
        Point::keep(0x13fae80, "48 8b 9d a0 07 00 00", "epilogue of trade route mesh build"),
        Point::keep(0x10a6f47, "48 8b 57 20 80 ba 78 07 00 00 00 48 8d 42 30 48 89 44 24 40 74 1a 48 8d 82 48 02 00 00 48 89 44 24 48 48 8d 82 60 04 00 00 48 89 44 24 50", "trade routes use both wrap views when the map wraps").uses(&[CAMERA]),
        Point::mid_hook(0x10a6f80, "48 2b 8f b8 04 00 00", "begin the complete trade route list after construction", &BEGIN).uses(&[ROUTES]),
        Point::keep(0x10a6f87, "48 c1 f9 03 48 63 c1 48 89 44 24 58 85 c9 0f 8e 0b 05 00 00", "test for an empty route list after beginning capture"),
        Point::mid_hook(0x10a7012, "f3 0f 10 87 00 01 00 00", "defer the trade route fade test to each draw", &HEIGHT).uses(&[FADE]),
        Point::keep(0x10a701a, "41 0f 2f c2 0f 86 21 04 00 00", "skip trade routes at zero fade"),
        Point::keep(0x10a710f, "48 8b 87 b8 04 00 00 49 8b d7 48 8b 0c f0 48 8b 01 ff 50 08", "test a trade route against the current view"),
        Point::mid_hook_after_call(0x10a7123, "45 84 f6 0f 84 cd 01 00 00", "retain offscreen routes before checking the player", &CULL),
        Point::keep(0x10a712c, "84 c0 74 63", "check restricted route visibility"),
        Point::keep(0x10a72f9, "84 c0 0f 84 92 fe ff ff", "check ordinary route visibility"),
        Point::keep(0x10a73c0, "f3 0f 10 44 24 38 f3 0f 10 74 24 34 f3 0f 10 4c 24 30 f3 0f 59 f6 f3 0f 59 c0 f3 0f 59 c9 f3 0f 58 f0 f3 0f 58 f1 0f 2f fe 76 03 0f 28 fe", "trade icon distance adds y, z and x in that order"),
        Point::mid_hook(0x10a73ee, "48 8b 87 b8 04 00 00", "capture each eligible trade route once", &SUBMIT).uses(&[ROUTES]),
        Point::keep(0x10a73f5, "4d 8b c7 41 8b d5 48 8b 0c f0 48 8b 01 ff 50 78", "submit the route to its view"),
        Point::keep(0x10a7405, "44 0f 2f c6 49 8b c4 48 0f 46 85 88 00 00 00", "retain the first equally near trade route view"),
        Point::method(CLASS, 8, 0x13fb0a0, "test the trade route box"),
        Point::method(CLASS, 0x50, 0x13f6000, "read the trade route bounds"),
        Point::method(CLASS, 0x78, 0x13f9c80, "append a trade route by style"),
        Point::keep(0x13f6007, "48 8d 91 e0 00 00 00 48 8b c8 e8 ea 24 be ff b0 01", "trade route minimum and maximum").uses(&[BOX]),
        Point::keep(0x13fb0fd, "48 8d 9e bc 01 00 00", "trade route plane cursor"),
        Point::keep(0x13fb383, "f3 0f 59 33 f3 44 0f 59 43 fc f3 0f 59 43 04 f3 41 0f 58 f0 f3 0f 58 f0 f3 0f 58 73 08 0f 2f f7 77 15 48 ff c7 48 83 c3 10 48 83 ff 04 0f 8c 6c fd ff ff", "trade routes use the four side planes"),
        Point::keep(0x13f9c80, "48 83 ec 28 48 8b 41 08 4c 8b d1 48 89 4c 24 30 48 8d 0d 99 ea f5 00 44 0f bf 88 28 01 00 00 48 63 c2 49 c1 e1 05 48 8d 04 40 48 8b 0c c1 48 83 c1 08", "index trade route styles within a view").uses(&[STYLE,STYLE_INDEX,LISTS]),
        Point::replace_hook(0x13f6020, "48 89 5c 24 08 48 89 6c 24 10", "retire route bindings before mesh destruction", &RELEASE),
        Point::keep(0x13f6043, "48 8d 05 06 c4 98 00 48 89 01 48 8b 49 60 48 85 c9 74 05 e8 95 ed ee ff", "release the route mesh").uses(&[CLASS,MESH]),
        Point::mid_hook_after_call(0x13f9587, "48 8b 15 ea 68 f4 00", "use the renderer's map for trade route drawing", &GRAPHICS).uses(&[WORLD]),
        Point::keep(0x13f958e, "48 8b 82 00 1e 00 00 48 8b 88 30 03 00 00 48 8b 81 60 03 00 00", "find the graphical map for inline drawing").uses(&[Application::MAP]),
        Point::keep(0x13f95a3, "4c 8b 60 58 4c 89 65 28 f3 0f 10 80 fc 00 00 00", "trade route map layers and frame fade"),
        Point::mid_hook(0x13f9617, "48 8d 15 12 f1 f5 00", "use projected trade routes", &FIRST).uses(&[LISTS]),
        Point::keep(0x13f961e, "48 8b 44 ca 08 48 2b 04 ca 48 c1 f8 05", "count trade route styles"),
        Point::mid_hook(0x13f9c39, "48 8d 15 f0 ea f5 00", "advance through projected trade routes", &NEXT).uses(&[LISTS]),
        Point::keep(0x13f9c40, "48 8b 4d 30 4c 8b 65 28 48 83 c7 20", "next trade route style"),
        Point::keep(0x13f9759, "41 f6 46 50 01 0f 84 c4 04 00 00 41 83 7e 58 00", "trade route visibility and effect variant").uses(&[FLAGS,MODE]),
        Point::keep(0x13f97bc, "f3 41 0f 10 46 70 f3 0f 11 85 80 00 00 00 f3 41 0f 10 4e 74 f3 0f 11 8d 84 00 00 00 49 8b 46 68 f3 0f 10 80 00 01 00 00", "trade route constants and current camera fade").uses(&[CONSTANTS,MAP,FADE]),
        Point::keep(0x13f986d, "49 8b d5 49 8b 4e 60 e8 07 39 1c 00 80 3d b2 66 f4 00 00", "trade route mesh and native debug geometry switch").uses(&[MESH,DEBUG]),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Bounds {
    min: [f32; 3],
    max: [f32; 3],
}

impl Bounds {
    pub(super) fn read(m: &Memory, route: usize) -> Result<Self> {
        let mut bytes = [0; 24];
        m.read_into(route + BOX, &mut bytes)?;
        let value = |i| f32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
        Ok(Self { min: std::array::from_fn(|i| value(4 * i)), max: std::array::from_fn(|i| value(12 + 4 * i)) })
    }

    pub(super) fn intersects(&self, view: &Frustum) -> bool {
        (0..3).all(|i| self.min[i] <= self.max[i]) && view.intersects_box(self.min, self.max)
    }

    pub(super) fn choose<'a>(&self, point: [f32; 3], views: impl Iterator<Item = (usize, &'a Frustum)>) -> Option<usize> {
        let mut nearest = None;
        let mut distance = f32::MAX;
        for (index, view) in views {
            if self.intersects(view) {
                let [dx, dy, dz] = std::array::from_fn(|i| point[i] - view.eye[i]);
                let d = dy * dy + dz * dz + dx * dx;
                if d < distance {
                    distance = d;
                    nearest = Some(index);
                }
            }
        }
        nearest
    }
}

fn graphical_map(m: &Memory) -> Result<usize> {
    m.ptr(m.ptr(m.at(APP))? + Application::MAP)
}

pub(super) fn visible(m: &Memory) -> Result<bool> {
    Ok(f32::from_bits(m.u32(graphical_map(m)? + FADE)?) > 0.0)
}

#[derive(Clone, Copy)]
struct Route {
    bounds: Bounds,
    mode: u32,
    constants: u64,
}

#[derive(Clone, Default)]
pub(super) struct Snapshot(Arc<Vec<Route>>);

// Never retain the route object. The style and vertex buffer belong to
// the map renderer and are revoked before any route can release its mesh.
struct Entry {
    route: Route,
    index: u16,
    style: usize,
    mesh: usize,
}

#[derive(Default)]
struct Builder {
    entries: Vec<Entry>,
    faded_in: bool,
    native: bool,
    failed: bool,
}

impl Builder {
    fn append(&mut self, m: &Memory, address: usize) -> Result<()> {
        if m.u8(address + FLAGS)? & 1 == 0 {
            return Ok(());
        }
        self.append_graphics(m, address, m.u32(address + MODE)?, m.u64(address + CONSTANTS)?)
    }

    fn append_graphics(&mut self, m: &Memory, address: usize, mode: u32, constants: u64) -> Result<()> {
        if self.entries.len() >= containers::MOST || m.ptr(address)? != m.at(CLASS) {
            return Err("unexpected trade route".into());
        }
        let style = m.ptr(address + STYLE)?;
        let index = m.u16(style + STYLE_INDEX)?;
        let mesh = m.ptr(address + MESH)?;
        if index > i16::MAX as u16 || mesh == 0 {
            return Err("missing trade route graphics".into());
        }
        let route = Route { bounds: Bounds::read(m, address)?, mode, constants };
        self.entries.push(Entry { route, index, style, mesh });
        Ok(())
    }

    fn finish(mut self, map: usize) -> Result<Resident> {
        if self.failed {
            return Err("incomplete trade routes".into());
        }
        // The native draw walks styles in ascending order, then the
        // original insertion order within a style.
        self.entries.sort_by_key(|e| e.index);
        let routes = Snapshot(Arc::new(self.entries.iter().map(|e| e.route).collect()));
        let mut styles = Vec::new();
        let mut objects = Vec::with_capacity(self.entries.len());
        for group in self.entries.chunk_by(|a, b| a.index == b.index) {
            let start = objects.len();
            objects.extend(group.iter().map(|e| Object::new(e, map)));
            styles.push(Style { address: group[0].style, range: start..objects.len() });
        }
        Ok(Resident { map, routes, objects, styles })
    }
}

thread_local! {
    static BUILD: RefCell<Option<Builder>> = const { RefCell::new(None) };
    static ACTIVE: RefCell<Option<Draw>> = const { RefCell::new(None) };
}

mid_hook! {
    BEGIN(ctx) -> Count = 0x10a6f87 => {
        ctx.rcx = ctx.rcx.wrapping_sub(unsafe { *((ctx.rdi + ROUTES) as *const usize) });
        // The following shift replaces the arithmetic flags. Native
        // diagnostics need full control points and retain inline drawing.
        let m = eu4_harmony_core_native::hooked_memory();
        let collect = super::on_main() && super::recording_icons() && m.u8(m.at(DEBUG)) == Ok(0);
        BUILD.replace(collect.then(Builder::default));
        Exit::Count
    }
}

mid_hook! {
    HEIGHT(ctx) -> Compare = 0x10a701a => {
        let fade = unsafe { *((ctx.rdi + FADE) as *const f32) };
        ctx.xmm[0] = [0;16];
        ctx.set_xmm_f32(0, BUILD.with_borrow_mut(|slot| {
            let Some(builder) = slot else { return fade };
            builder.faded_in = fade > 0.0;
            1.0
        }));
        Exit::Compare
    }
}

mid_hook! {
    CULL(ctx) -> Restricted = 0x10a712c, Ordinary = 0x10a72f9 => {
        BUILD.with_borrow_mut(|slot| {
            if let Some(builder) = slot {
                builder.native = builder.faded_in && ctx.rax as u8 != 0;
                ctx.rax = 1;
            }
        });
        // Both paths test al next. The two country checks on restricted
        // routes still run before either the update or the submission.
        if ctx.r14 as u8 != 0 { Exit::Restricted } else { Exit::Ordinary }
    }
}

mid_hook! {
    SUBMIT(ctx) -> Native = 0x10a73f5, Distance = 0x10a7405 => {
        ctx.rax = unsafe { *((ctx.rdi + ROUTES) as *const usize) };
        BUILD.with_borrow_mut(|slot| {
            let Some(builder) = slot else { return Exit::Native };
            // View zero always runs first and sees all eligible routes.
            if ctx.r13 == 0 && !builder.failed {
                let route = unsafe { *((ctx.rax as *const usize).add(ctx.rsi)) };
                if let Err(e) = builder.append(&eu4_harmony_core_native::hooked_memory(),route) {
                    builder.failed = true;
                    log_once!("drawing: trade routes need inline drawing: {e}");
                }
            }
            // Preserve the inline recovery lists, including the old fade.
            if builder.native { Exit::Native } else { Exit::Distance }
        })
    }
}

#[repr(C)]
struct Object {
    prefix: [u8; FLAGS],
    flags: u64,
    mode: u64,
    mesh: usize,
    map: usize,
    constants: u64,
}

struct Style {
    address: usize,
    range: std::ops::Range<usize>,
}

impl Object {
    fn new(entry: &Entry, map: usize) -> Self {
        Self { prefix: [0; FLAGS], flags: 1, mode: entry.route.mode.into(), mesh: entry.mesh, map, constants: entry.route.constants }
    }
}

struct Resident {
    map: usize,
    routes: Snapshot,
    objects: Vec<Object>,
    styles: Vec<Style>,
}

impl Resident {
    fn matches(&self, snapshot: &Snapshot) -> bool {
        Arc::ptr_eq(&self.routes.0, &snapshot.0)
    }
}

struct PendingMesh {
    mesh: usize,
    count: usize,
    data: Vec<u8>,
}

#[derive(Default)]
struct Staging {
    pending: Vec<PendingMesh>,
    retired_handles: Vec<usize>,
}

static STAGING: Mutex<Staging> = Mutex::new(Staging { pending: Vec::new(), retired_handles: Vec::new() });

fn stage_pending_mesh(m: &Memory, mesh: usize, count: usize, vertices_ptr: usize) {
    if mesh == 0 || count == 0 {
        return;
    }
    let Some(bytes) = count.checked_mul(ROUTE_VERTEX_STRIDE).and_then(|n| m.bytes(vertices_ptr, n).ok()) else {
        return;
    };
    let _ = m.write(mesh, &(count as u32).to_le_bytes());
    let _ = m.write(mesh + 0x08, &(ROUTE_VERTEX_STRIDE as u32).to_le_bytes());
    let _ = m.write(mesh + 0x10, &0usize.to_le_bytes());
    let mut staging = STAGING.lock().unwrap_or_else(|e| e.into_inner());
    staging.pending.retain(|p| p.mesh != mesh);
    staging.pending.push(PendingMesh { mesh, count, data: bytes });
}

mid_hook! {
    STAGE_MESH(ctx) -> Native = 0x13fae1a, Epilogue = 0x13fae80 => {
        let m = eu4_harmony_core_native::hooked_memory();
        let mesh = unsafe { *((ctx.rsi + MESH) as *const usize) };
        ctx.rbx = mesh;
        if !producing_layers() {
            ctx.rax = unsafe { *(m.at(GRAPHICS_CONTEXT) as *const usize) };
            return Exit::Native;
        }
        stage_pending_mesh(&m, mesh, ctx.r12d() as usize, ctx.rdi);
        Exit::Epilogue
    }
}

pub(super) fn ensure_constructed(m: &Memory, map: usize) -> Result<()> {
    if map == 0 {
        return Ok(());
    }
    let begin = m.ptr(map + ROUTES)?;
    let end = m.ptr(map + ROUTES + 8)?;
    if end.wrapping_sub(begin) >= 8 {
        return Ok(());
    }
    let world = m.ptr(m.at(WORLD))?;
    if world == 0 || m.u8(world + WORLD_RNW_GENERATING)? != 0 {
        return Ok(());
    }
    if m.u8(world + WORLD_IN_GAME)? == 0 && m.u8(m.at(FRONTEND_TRADE_ROUTES))? == 0 {
        return Ok(());
    }
    STAGING.lock().unwrap_or_else(|e| e.into_inner()).pending.clear();
    BUILD_ROUTES.call(m, [map])?;
    Ok(())
}

fn drain_retired_handles(m: &Memory) {
    debug_assert!(super::on_main());
    let handles = {
        let mut staging = STAGING.lock().unwrap_or_else(|e| e.into_inner());
        if staging.retired_handles.is_empty() {
            return;
        }
        std::mem::take(&mut staging.retired_handles)
    };
    for handle in handles {
        if handle != 0 {
            if let Err(e) = glyphs::RELEASE_VERTICES.call(m, [handle]) {
                log_once!("drawing: releasing retired trade route vertex buffer failed: {e}");
            }
        }
    }
}

pub(super) fn submit_pending(m: &Memory) -> Result<()> {
    if !super::on_main() {
        return Ok(());
    }
    drain_retired_handles(m);
    let pending = {
        let mut staging = STAGING.lock().unwrap_or_else(|e| e.into_inner());
        if staging.pending.is_empty() {
            return Ok(());
        }
        std::mem::take(&mut staging.pending)
    };
    let restore = |items: Vec<PendingMesh>| {
        let mut staging = STAGING.lock().unwrap_or_else(|e| e.into_inner());
        let mut merged = items;
        merged.retain(|p| !staging.pending.iter().any(|n| n.mesh == p.mesh));
        merged.append(&mut staging.pending);
        staging.pending = merged;
    };
    let context = m.ptr(m.at(GRAPHICS_CONTEXT)).unwrap_or(0);
    let renderer = if context != 0 { m.ptr(context + RENDERER_OFFSET).unwrap_or(0) } else { 0 };
    if renderer == 0 {
        restore(pending);
        return Err("missing trade route renderer".into());
    }
    let managed = m.u8(renderer + MANAGED_OFFSET)? != 0;
    let mut iter = pending.into_iter();
    while let Some(item) = iter.next() {
        let install = || -> Result<()> {
            let handle = glyphs::CREATE_VERTICES.call(m, [renderer, 0, item.count, ROUTE_VERTEX_STRIDE, 0, 0])?;
            if handle == 0 {
                return Err("trade route vertex buffer creation failed".into());
            }
            if let Err(e) = vertices::upload(m, handle, 0, ROUTE_VERTEX_STRIDE, &item.data, 0).and_then(|()| {
                if managed {
                    let buffer = m.ptr(handle)?;
                    m.call(m.vslot(buffer, PRELOAD_SLOT)?, &[buffer])?;
                }
                if let Ok(old) = m.ptr(item.mesh + 0x10) {
                    if old != 0 {
                        let _ = glyphs::RELEASE_VERTICES.call(m, [old]);
                    }
                }
                m.write(item.mesh + 0x10, &handle.to_le_bytes())?;
                m.write(item.mesh + 0x08, &(ROUTE_VERTEX_STRIDE as u32).to_le_bytes())?;
                m.write(item.mesh, &(item.count as u32).to_le_bytes())
            }) {
                let _ = glyphs::RELEASE_VERTICES.call(m, [handle]);
                return Err(e);
            }
            Ok(())
        };
        if let Err(e) = install() {
            let mut remaining = Vec::with_capacity(1 + iter.len());
            remaining.push(item);
            remaining.extend(iter);
            restore(remaining);
            return Err(e);
        }
    }
    Ok(())
}

static CURRENT: Mutex<Option<Arc<Resident>>> = Mutex::new(None);

fn current() -> MutexGuard<'static, Option<Arc<Resident>>> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn clear_frame() {
    if super::on_main() {
        BUILD.take();
    }
    *current() = None;
}

pub(super) fn reset() {
    clear_frame();
    if super::on_main() {
        if let Some(m) = eu4_harmony_core_native::memory() {
            drain_retired_handles(m);
        }
    }
}

fn retire_route(m: &Memory, route_addr: usize) {
    let mesh = if route_addr != 0 { m.ptr(route_addr + MESH).unwrap_or(0) } else { 0 };
    if mesh != 0 {
        let mut staging = STAGING.lock().unwrap_or_else(|e| e.into_inner());
        staging.pending.retain(|p| p.mesh != mesh);
        if !super::on_main() {
            if let Ok(handle) = m.ptr(mesh + 0x10) {
                if handle != 0 && m.write(mesh + 0x10, &0usize.to_le_bytes()).is_ok() {
                    staging.retired_handles.push(handle);
                }
            }
        }
    }
    clear_frame();
    if super::on_main() {
        drain_retired_handles(m);
    }
}

replace_hook! {
    RELEASE(ctx) => {
        retire_route(&eu4_harmony_core_native::hooked_memory(), ctx.rcx);
        Replace::Original
    }
}

pub(super) fn capture() -> Result<Snapshot> {
    let map = graphical_map(&eu4_harmony_core_native::hooked_memory())?;
    let resident = BUILD.take().ok_or("missing trade route update")?.finish(map)?;
    install(resident)
}
pub(super) fn capture_reconciled<'a>(m: &Memory, map: usize, routes: impl Iterator<Item = (usize, &'a super::scene::PublishedTradeRoute)>) -> Result<Snapshot> {
    submit_pending(m)?;
    let mut builder = Builder::default();
    for (route, value) in routes {
        if route != 0 && value.visible {
            builder.append_graphics(m, route, value.mode, value.constants)?;
        }
    }
    install(builder.finish(map)?)
}
fn install(resident: Resident) -> Result<Snapshot> {
    let snapshot = resident.routes.clone();
    *current() = Some(Arc::new(resident));
    Ok(snapshot)
}

#[repr(C)]
#[derive(Default)]
struct Span {
    start: usize,
    end: usize,
    capacity: usize,
}

impl Span {
    fn of<T>(slice: &[T]) -> Self {
        let start = slice.as_ptr() as usize;
        let end = start + std::mem::size_of_val(slice);
        Self { start, end, capacity: end }
    }
}

#[repr(C)]
struct Group {
    style: usize,
    members: Span,
}

const _: () = {
    use std::mem::offset_of;
    assert!(offset_of!(Object, flags) == FLAGS);
    assert!(offset_of!(Object, mode) == MODE);
    assert!(offset_of!(Object, mesh) == MESH);
    assert!(offset_of!(Object, map) == MAP);
    assert!(offset_of!(Object, constants) == CONSTANTS);
    assert!(size_of::<Span>() == 0x18);
    assert!(size_of::<Group>() == 0x20);
    assert!(offset_of!(Group, members) == 8);
};

struct Draw {
    resident: Arc<Resident>,
    headers: [Span; 3],
    _groups: Vec<Group>,
    _members: Vec<usize>,
}

impl Draw {
    fn project(resident: Arc<Resident>, views: [Option<Frustum>; 3]) -> Self {
        // Each route can appear once per view. Reserve the full capacity
        // before binding any native spans so their addresses cannot move.
        let count = views.iter().flatten().count();
        let mut members = Vec::with_capacity(resident.objects.len() * count);
        let mut groups = Vec::with_capacity(resident.styles.len() * count);
        let headers = views.map(|view| {
            let first = groups.len();
            if let Some(view) = view {
                for style in &resident.styles {
                    let start = members.len();
                    for index in style.range.clone() {
                        if resident.routes.0[index].bounds.intersects(&view) {
                            members.push(std::ptr::from_ref(&resident.objects[index]) as usize);
                        }
                    }
                    if members.len() > start {
                        groups.push(Group { style: style.address, members: Span::of(&members[start..]) });
                    }
                }
            }
            Span::of(&groups[first..])
        });
        Self { resident, headers, _groups: groups, _members: members }
    }
}

pub(super) fn activate(m: &Memory, snapshot: &Snapshot) -> Result<impl Drop> {
    let resident = current().as_ref().filter(|r| r.matches(snapshot)).cloned().ok_or("retired trade routes")?;
    if m.u8(m.at(DEBUG))? != 0 || graphical_map(m)? != resident.map {
        return Err("trade route renderer changed".into());
    }
    // Submission precedes the current draw's fade increment. The shaders
    // read the incremented value from this same renderer in the draw.
    let mut views = [None; 3];
    if visible(m)? {
        let camera = Camera::from_addr(m.ptr(resident.map + CAMERA)?).ok_or("missing trade route camera")?;
        let count = if camera.wraps(m)? { 3 } else { 1 };
        for (slot, address) in views.iter_mut().take(count).zip(camera.views(m)?.all_addrs()) {
            *slot = Some(Frustum::read(m, address)?);
        }
    }
    struct Restore(Option<Draw>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ACTIVE.replace(self.0.take());
        }
    }
    Ok(Restore(ACTIVE.replace(Some(Draw::project(resident, views))), std::marker::PhantomData))
}

mid_hook! {
    GRAPHICS(ctx) -> Native = 0x13f958e, Map = 0x13f95a3 => {
        if let Some(map) = ACTIVE.with_borrow(|slot| slot.as_ref().map(|draw| draw.resident.map)) {
            ctx.rax = map;
            Exit::Map
        } else {
            ctx.rdx = unsafe { *(eu4_harmony_core_native::hooked_memory().at(WORLD) as *const usize) };
            Exit::Native
        }
    }
}

fn headers() -> usize {
    ACTIVE.with_borrow(|slot| slot.as_ref().map_or_else(|| eu4_harmony_core_native::hooked_memory().at(LISTS), |draw| draw.headers.as_ptr() as usize))
}

mid_hook! { FIRST(ctx) -> Draw = 0x13f961e => { ctx.rdx = headers(); Exit::Draw } }
mid_hook! { NEXT(ctx) -> Draw = 0x13f9c40 => { ctx.rdx = headers(); Exit::Draw } }

#[cfg(test)]
mod tests {
    use super::*;

    fn view(x: f32) -> Frustum {
        Frustum { eye: [x, 0., 0.], planes: [[1., 0., 0., -x - 2.], [-1., 0., 0., x - 2.], [0.; 4], [0.; 4]] }
    }

    fn entry(index: u16, mesh: usize, x: f32) -> Entry {
        let bounds = Bounds { min: [x, 0., 0.], max: [x + 1., 1., 1.] };
        Entry { route: Route { bounds, mode: 1, constants: 42 }, style: 100 + index as usize, index, mesh }
    }

    #[test]
    fn reconciled_routes_use_the_published_effect_even_when_native_fields_disagree() {
        use super::super::scene::PublishedTradeRoute;
        use eu4_harmony_core_native::test_image::{Image, Object};
        let _guard = super::super::panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let route = Object::new(0x100).u64(0, m.at(CLASS) as u64).points_to(STYLE, Object::new(0x130)).u64(MESH, 7);
        let shown = PublishedTradeRoute { visible: true, mode: 3, constants: 42 };
        let hidden = PublishedTradeRoute { visible: false, mode: 0, constants: 0 };
        let snapshot = capture_reconciled(m, 1, [(route.at(), &shown), (route.at(), &hidden)].into_iter()).unwrap();
        assert_eq!(snapshot.0.len(), 1);
        assert_eq!(snapshot.0[0].mode, 3);
        assert_eq!(snapshot.0[0].constants, 42);
        reset();
    }

    #[test]
    fn empty_submissions_are_valid_but_never_reuse_an_earlier_binding() {
        let previous = Builder::default().finish(77).unwrap();
        let empty = Builder::default().finish(77).unwrap();
        assert!(empty.matches(&empty.routes));
        assert!(!empty.matches(&previous.routes));
        let draw = Draw::project(Arc::new(empty), [Some(view(0.)); 3]);
        assert!(draw.headers.iter().all(|s| s.start == s.end));
        assert!(Builder { failed: true, ..Default::default() }.finish(77).is_err());
    }

    #[test]
    fn route_icons_choose_the_closest_intersecting_view_and_keep_first_ties() {
        let bounds = entry(0, 0, 2.).route.bounds;
        let views = [view(6.), view(0.), view(4.)];
        assert_eq!(bounds.choose([2., 0., 0.], views.iter().enumerate()), Some(1));
        assert_eq!(bounds.choose([3., 0., 0.], views.iter().enumerate()), Some(2));
        assert_eq!(bounds.choose([6., 0., 0.], views[..1].iter().enumerate()), None);
        let empty = Bounds { min: [f32::MAX; 3], max: [f32::MIN; 3] };
        assert_eq!(empty.choose([0.; 3], views.iter().enumerate()), None);
    }

    #[test]
    fn one_publication_can_fade_out_jump_and_return_with_both_wraps() {
        let builder = Builder { entries: vec![entry(2, 1, 0.), entry(0, 2, 2.), entry(2, 3, 100.), entry(2, 4, 1.)], ..Default::default() };
        let resident = Arc::new(builder.finish(77).unwrap());
        let check = |views, expected: &[Vec<(usize, Vec<usize>)>; 3]| {
            let draw = Draw::project(resident.clone(), views);
            for (span, expected) in draw.headers.iter().zip(expected) {
                // Follow exactly the native style and object addresses.
                let groups = unsafe { std::slice::from_raw_parts(span.start as *const Group, (span.end - span.start) / size_of::<Group>()) };
                assert_eq!(groups.len(), expected.len());
                for (group, (style, meshes)) in groups.iter().zip(expected) {
                    assert_eq!(group.style, *style);
                    let list = &group.members;
                    let members = unsafe { std::slice::from_raw_parts(list.start as *const usize, (list.end - list.start) / size_of::<usize>()) };
                    assert_eq!(members.len(), meshes.len());
                    for (&member, &mesh) in members.iter().zip(meshes) {
                        let object = unsafe { &*(member as *const Object) };
                        assert_eq!((object.mesh, object.map, object.constants, object.mode, object.flags), (mesh, 77, 42, 1, 1));
                    }
                }
            }
        };
        let near = vec![(100, vec![2]), (102, vec![1, 4])];
        let distant = vec![(102, vec![3])];
        check([Some(view(0.)), None, None], &[near.clone(), vec![], vec![]]);
        check([None; 3], &[vec![], vec![], vec![]]);
        check([Some(view(100.)), Some(view(0.)), None], &[distant.clone(), near.clone(), vec![]]);
        check([Some(view(0.)), Some(view(-100.)), Some(view(100.))], &[near, vec![], distant]);
    }

    #[test]
    fn staged_route_meshes_survive_frame_clear_and_retire_cleanly_on_destruction() {
        use eu4_harmony_core_native::test_image::{Image, Object};
        let _guard = super::super::panels::test_publication_lock();
        let image = Image::new();
        let m = image.memory();
        let mesh_a = Object::new(0x28);
        let mesh_b = Object::new(0x28).u64(0x10, 0x999);
        let route_a = Object::new(0x100).u64(MESH, mesh_a.at() as u64);
        let route_b = Object::new(0x100).u64(MESH, mesh_b.at() as u64);
        let raw_vertices = [7u8; ROUTE_VERTEX_STRIDE * 3];
        stage_pending_mesh(m, mesh_a.at(), 3, raw_vertices.as_ptr() as usize);
        assert_eq!(m.u32(mesh_a.at()).unwrap(), 3);
        assert_eq!(m.u32(mesh_a.at() + 0x08).unwrap(), ROUTE_VERTEX_STRIDE as u32);
        assert_eq!(m.ptr(mesh_a.at() + 0x10).unwrap(), 0);
        // Transient frame clears must not discard unsubmitted route meshes.
        clear_frame();
        assert_eq!(STAGING.lock().unwrap().pending.len(), 1);
        // Destroying `route_a` removes its unsubmitted mesh immediately.
        retire_route(m, route_a.at());
        assert!(STAGING.lock().unwrap().pending.is_empty());
        // Destroying `route_b` off the main thread detaches its D3D9 handle for main-thread release.
        retire_route(m, route_b.at());
        assert_eq!(m.ptr(mesh_b.at() + 0x10).unwrap(), 0);
        assert_eq!(STAGING.lock().unwrap().retired_handles.pop(), Some(0x999));
        reset();
    }
}
