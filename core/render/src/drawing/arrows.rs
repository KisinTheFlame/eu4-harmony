//! Movement arrows are submitted for all three map cameras, even when
//! neither wrap is active. Keep native route construction and draw the same
//! completed mesh from immutable style, bounds, order and progress values.
pub(super) use scene::published::POSITION as POSITION_MESH;
mod scene;

use super::publication::{MapUnitId, PublicationData as Publication};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{GameFunction, Point};
use scene::*;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) use scene::Snapshot;

const VIEWS: usize = 0x2367fd0;
const PROGRESS_READER: usize = 0x2349658;
const READ: usize = 0x1449d50;
const MARKER_PANEL: usize = 0x5b98;
#[cfg(feature = "dev")]
const OFFSET_SLOT: usize = 0x44;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x885b4, "ba 18 00 00 00 48 8d 05 a0 00 e7 00 4c 8d 0d 59 65 00 00 48 89 44 24 20 48 8d 0d fd f9 2d 02 44 8d 42 ee e8 3c ad 9a 01", "six arrow view lists").uses(&[VIEWS, VECTOR]),
        Point::keep(0x815829, "e8 d2 14 89 00", "update markers and submit arrows"),
        Point::mid_hook_after_call(0x81582e, "49 8b 8d 98 5b 00 00", "capture movement arrow lists after marker submission", &CAPTURE).uses(&[MARKER_PANEL]),
        Point::keep(0x815835, "48 85 c9 74 22", "next marker panel test"),
        Point::keep(0x10a6e01, "48 8b cf ff 50 78 48 8b 07 45 33 c0 48 8b cf 41 8d 50 01 ff 50 78 48 8b 07 45 33 c0 48 8b cf 41 8d 50 02 ff 50 78", "submit each movement arrow to all map views"),
        Point::keep(0x15ab5e0, "48 83 ec 28 48 8b 41 08 4c 8b d1 48 89 4c 24 30 48 8d 0d d9 c9 db 00 44 0f bf 48 38 48 63 c2", "index movement arrows by camera and style").uses(&[VIEWS, STYLE, STYLE_INDEX]),
        Point::mid_hook(0x15aa501, "4c 8d 35 c8 da db 00", "select arrow view lists", &VIEWS_BEGIN).uses(&[VIEWS]),
        Point::keep(0x15aa508, "48 8b d9 4d 8b f8 49 8b cc 48 8d 3c 40", "index arrow view by its camera number"),
        Point::keep(0x15aa520, "49 8b 44 fe 08 49 2b 04 fe 48 c1 f8 05", "count arrow style records"),
        Point::keep(0x15aa570, "4d 8b 34 fe 4c 89 74 24 50 4a 8b 44 36 10 4a 2b 44 36 08", "test the arrow pointer span").uses(&[MEMBERS]),
        Point::keep(0x15aa58f, "4a 8b 3c 36 48 63 87 58 01 00 00", "arrow style effect").uses(&[EFFECT]),
        Point::keep(0x15aa60c, "8b 97 28 01 00 00", "first arrow style texture").uses(&[TEXTURES]),
        Point::keep(0x15aa623, "8b 97 2c 01 00 00", "second arrow style texture"),
        Point::keep(0x15aa640, "8b 97 30 01 00 00", "third arrow style texture"),
        Point::keep(0x15aa65d, "8b 97 34 01 00 00", "fourth arrow style texture"),
        Point::keep(0x15aa6e0, "4a 8b 44 36 08 4e 8b 2c e8 41 f6 45 50 01", "read an arrow and its visibility flag").uses(&[VISIBLE]),
        Point::keep(0x15aa6fb, "49 8d 9d 88 00 00 00", "primary arrow bounds").uses(&[BOUNDS]),
        Point::keep(0x15aa9b6, "41 80 bd 84 00 00 00 00", "second arrow box enabled").uses(&[WRAPPED]),
        Point::keep(0x15aa9c4, "49 8d 9d a0 00 00 00", "second arrow bounds").uses(&[WRAP_BOUNDS]),
        Point::keep(0x15aac96, "49 83 7d 58 00 0f 84 e3 00 00 00 48 8b 05 b0 e9 d9 00", "gate arrow progress on the finished mesh").uses(&[MESH, PROGRESS_READER]),
        Point::keep(0x15aaca8, "48 8d 4d 14 48 89 4c 24 30 4c 8d 4d 08 48 8d 4d 10 48 89 4c 24 28 4c 8d 45 04 48 8d 4d 0c 48 89 4c 24 20 48 8d 55 00 49 8b 4d 60 ff d0", "six progress outputs and the place argument").uses(&[PLACE]),
        #[cfg(feature = "dev")]
        Point::mid_hook_after_call(0x15aacd5, "c7 44 24 44 00 00 00 00", "initialize the second wrap offset", &VERIFIED).uses(&[OFFSET_SLOT]),
        Point::keep(0x15aacdd, "84 db 74 0b f3 41 0f 10 85 b8 00 00 00", "choose the shifted arrow only").uses(&[SHIFT]),
        Point::keep(0x15aad03, "f3 41 0f 10 85 b8 00 00 00 bf 02 00 00 00", "choose both arrow copies").uses(&[SHIFT]),
        Point::keep(0x15aadbe, "48 83 c6 20", "advance one arrow style").uses(&[GROUP]),
        Point::mid_hook(0x15aadc2, "4c 8d 35 07 d2 db 00", "select the same arrow lists on the next style", &VIEWS_NEXT).uses(&[VIEWS]),
        Point::keep(0x15aadc9, "49 83 ed 01 48 89 74 24 48 4c 89 6c 24 68 0f 85 93 f7 ff ff", "continue the style loop"),
        Point::mid_hook(0x15aa2a9, "48 8b 49 58 48 85 c9 74 05", "retire a movement arrow mesh before destruction", &DESTROY).uses(&[MESH]),
        Point::keep(0x15aa2b2, "e8 39 ab d3 ff", "original arrow mesh release"),
        Point::keep(0x15aa2b7, "48 8d 4b 68 e8 40 e7 e6 fe", "release the path independent of mesh ownership").uses(&[PATH]),
        Point::mid_hook(0x15aae57, "48 85 c9 74 09", "retire a replaced arrow mesh", &REBUILD),
        Point::keep(0x15aae5c, "e8 8f 9f d3 ff", "release the previous mesh before rebuilding"),
        Point::keep(0x15aae61, "48 89 7b 58 48 8b 46 08", "clear the previous mesh even for short routes").uses(&[MESH]),
        Point::keep(0x15aae69, "48 b9 ab aa aa aa aa aa aa aa 48 2b 06 48 c1 f8 02 48 0f af c1 8d 04 80 44 8d 34 c5 00 00 00 00 45 8d 7e 8a 45 85 ff 0f 88 f2 00 00 00", "forty vertices per path sample minus 118"),
        Point::keep(0x15aaf2a, "48 8b 15 87 e5 d9 00 41 b9 14 00 00 00 49 63 c6 45 8b c7 48 8d 0c 80 8b 84 8f c8 f6 ff ff 48 8b 4b 58 89 83 80 00 00 00 48 8b 92 88 00 00 00 e8 72 21 01 00", "create the resolved movement arrow vertex buffer").uses(&[STRIDE, MESH]),
        Point::keep(READ, "8b 41 20 89 02 8b 41 24 41 89 00 8b 41 30 41 89 01 48 8b 44 24 28 44 8b 41 34 44 89 00 80 79 78 00 74 15 48 8b 44 24 30 c7 00 00 00 00 00 48 8b 44 24 38 8b 0a 89 08 c3 48 8b 44 24 38 c7 00 00 00 80 bf 48 8b 44 24 30 c7 00 00 00 80 bf c3", "read the four progress words and conditional endpoints").uses(&[PROGRESS, CURRENT, SECONDARY, ADVANCE, FLAG]),
        Point::keep(0x10b2938, "48 8d 05 11 74 39 00 48 89 05 12 6d 29 01", "install the arrow progress reader").uses(&[READ, PROGRESS_READER]),
        Point::keep(0x15bd107, "89 33 48 8b 74 24 48 48 89 43 10 89 7b 08", "set the mesh vertex count and stride"),
        Point::keep(0x15aa312, "48 8b 49 68 48 8d 97 88 00 00 00 48 39 4f 70", "path sample vector beginning and end").uses(&[PATH, PATH + 8]),
        Point::keep(0x15aad1f, "33 db f3 0f 10 44 9c 40", "load the chosen wrap offset"),
    ];
    points.extend(published::points());
    points
}

#[derive(Default)]
struct Store {
    current: Option<Arc<Resident>>,
    fresh: bool,
    readers: usize,
    retired: Vec<usize>,
    generation: u64,
    cache: Option<published::Cache>,
}

static STORE: Mutex<Store> = Mutex::new(Store { current: None, fresh: false, readers: 0, retired: Vec::new(), generation: 0, cache: None });

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Store {
    // A unit can be removed on the simulation thread. The original place
    // and route vector can go immediately. A detached device mesh must wait
    // for the last draw and can only be destroyed on the main thread.
    fn detach(&mut self, mesh: usize, simulation: bool) -> bool {
        if self.readers == 0 && !simulation && !self.current.as_ref().is_some_and(|r| r.owns(mesh)) {
            return false;
        }
        self.retired.push(mesh);
        true
    }

    fn take_ready(&mut self) -> Vec<usize> {
        let mut ready = Vec::new();
        // A reset can retire current before the drawing stack unwinds.
        // Cover that interval on every thread, including simulation workers.
        if self.readers != 0 {
            return ready;
        }
        self.retired.retain(|&mesh| {
            if self.current.as_ref().is_some_and(|r| r.owns(mesh)) {
                return true;
            }
            ready.push(mesh);
            false
        });
        ready
    }
}

fn detach(mesh: usize) -> bool {
    if mesh == 0 {
        return false;
    }
    store().detach(mesh, super::on_sim_work())
}

fn collect(m: &Memory) {
    if !super::on_main() {
        return;
    }
    // Off-main resets invalidate ownership immediately. Only the main thread
    // takes the objects out of the store and invokes their destructors.
    let stale = {
        let mut state = store();
        if state.cache.as_ref().is_some_and(|cache| cache.generation != state.generation) {
            state.cache.take()
        } else {
            None
        }
    };
    drop(stale);
    // Never enter the native resource destructor while holding STORE.
    let ready = store().take_ready();
    if !ready.is_empty() {
        let release = super::direct1(m, GameFunction::at(super::straits::RELEASE_MESH));
        for mesh in ready {
            unsafe { release(mesh) };
        }
    }
}

pub(super) fn clear_frame() {
    {
        let mut state = store();
        state.current = None;
        state.fresh = false;
    }
    if let Some(m) = eu4_harmony_core_native::memory::memory() {
        collect(m);
    }
}

pub(super) fn reset() {
    {
        let mut state = store();
        state.current = None;
        state.fresh = false;
        state.generation = state.generation.wrapping_add(1);
    }
    if let Some(m) = eu4_harmony_core_native::memory::memory() {
        collect(m);
    }
}

#[cfg(test)]
mod frame_clear_tests {
    use super::*;
    use crate::drawing::publication::{PublicationRoot, Revision, SessionId, Viewer, ViewerSerial, WorldIncarnation};
    use eu4_harmony_core_world::Tag;

    #[test]
    fn frame_clear_retires_active_resident_without_invalidating_cached_sweeps() {
        let _lock = crate::drawing::panels::test_publication_lock();
        let root = PublicationRoot {
            session: SessionId::FIRST,
            incarnation: WorldIncarnation::new(1),
            viewer: Viewer::Player(Tag(1)),
            viewer_serial: ViewerSerial::new(1),
            revision: Revision::new(1),
        };
        let generation = {
            let mut state = store();
            let g = state.generation;
            state.current = Some(Arc::new(Resident::test_empty()));
            state.fresh = true;
            state.cache = Some(published::Cache::new(g, 0x100, root));
            g
        };

        crate::drawing::snapshot::clear_frame();
        {
            let state = store();
            assert!(state.current.is_none());
            assert!(!state.fresh);
            assert_eq!(state.generation, generation);
            assert!(state.cache.as_ref().is_some_and(|c| c.matches(generation, 0x100, root)));
        }

        crate::drawing::snapshot::reset();
        {
            let mut state = store();
            assert_eq!(state.generation, generation.wrapping_add(1));
            assert!(state.cache.as_ref().is_none_or(|c| !c.matches(state.generation, 0x100, root)));
            state.cache = None;
        }
    }
}

pub(super) fn reconcile_published(m: &Memory, idler: usize, p: &Publication, selected: &[MapUnitId], dt: f32) -> Result<Snapshot> {
    if !super::on_main() {
        return Err("movement arrows require the main thread".into());
    }
    let (generation, cache) = {
        let mut state = store();
        (state.generation, state.cache.take())
    };
    let mut cache = cache.filter(|c| c.matches(generation, idler, p.root())).unwrap_or_else(|| published::Cache::new(generation, idler, p.root()));
    if !selected.is_empty() && !p.arrows().is_empty() && m.ptr(m.at(PROGRESS_READER))? != m.at(READ) {
        return Err("movement arrow progress reader unavailable".into());
    }
    let resident = Arc::new(cache.reconcile(m, p.arrows(), selected, dt)?);
    let result = resident.snapshot();
    {
        let mut state = store();
        if state.generation != generation || state.cache.is_some() {
            return Err("movement arrows retired during presentation".into());
        }
        state.current = Some(resident);
        state.cache = Some(cache);
        state.fresh = false;
    }
    collect(m);
    Ok(result)
}

pub(super) fn snapshot() -> Result<Snapshot> {
    store().current.as_ref().map(|r| r.snapshot()).ok_or_else(|| "missing arrow submission".into())
}

struct Active {
    resident: Arc<Resident>,
    #[cfg(feature = "dev")]
    mode: &'static str,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>>=const { RefCell::new(None) };
}

fn enter(resident: Option<Arc<Resident>>, _mode: &'static str) -> impl Drop {
    struct Restore(Option<Active>, std::marker::PhantomData<*const ()>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if ACTIVE.replace(self.0.take()).is_some() {
                store().readers -= 1;
                if let Some(m) = eu4_harmony_core_native::memory::memory() {
                    collect(m);
                }
            }
        }
    }
    Restore(
        ACTIVE.replace(resident.map(|resident| Active {
            resident,
            #[cfg(feature = "dev")]
            mode: _mode,
        })),
        std::marker::PhantomData,
    )
}

// Consume each marker submission once. A skipped marker update (for
// instance after device loss) cannot supply an earlier frame's arrows.
// Keep the same list alive through any inline recovery in this call.
pub(super) fn begin_draw(m: &Memory) -> impl Drop {
    if super::panels::uses_ordered_inputs() {
        collect(m);
        return enter(None, "inline");
    }
    let current = {
        let mut state = store();
        if !std::mem::take(&mut state.fresh) {
            state.current = None;
        }
        if state.current.is_some() {
            state.readers += 1;
        }
        state.current.clone()
    };
    collect(m);
    enter(current, "inline")
}

pub(super) fn activate(snapshot: &Snapshot, is_display: bool) -> Option<impl Drop> {
    let mut state = store();
    let resident = state.current.as_ref().filter(|r| r.matches(snapshot)).cloned()?;
    state.readers += 1;
    drop(state);
    Some(enter(Some(resident), if is_display { "GUI" } else { "native" }))
}

fn headers() -> usize {
    static EMPTY: [usize; CAMERAS * 3] = [0; CAMERAS * 3];
    if let Some(address) = ACTIVE.with_borrow(|a| a.as_ref().map(|a| a.resident.headers())) {
        address
    } else if super::panels::uses_ordered_inputs() {
        EMPTY.as_ptr() as usize
    } else {
        eu4_harmony_core_native::hooked_memory().at(VIEWS)
    }
}

mid_hook! {
    CAPTURE(ctx) -> Next = 0x815835 => {
        // Preserve the following panel load. The original marker update just
        // finished, so the GUI has not freed any of its places yet.
        ctx.rcx = unsafe { *((ctx.r13 + MARKER_PANEL) as *const usize) };
        if super::on_main() && !super::panels::uses_ordered_inputs() && super::TURN.with(|t| t.should_stage_draw()) {
            let m = eu4_harmony_core_native::hooked_memory();
            let next = if m.ptr(m.at(PROGRESS_READER)).is_ok_and(|p| p == m.at(READ)) {
                Resident::capture(&m, m.at(VIEWS))
            } else {
                Err("movement arrow progress reader unavailable".into())
            };
            let current = match next {
                Ok(view) => Some(Arc::new(view)),
                Err(e) => {
                    log_once!("drawing: movement arrows need inline drawing: {e}");
                    None
                }
            };
            let mut state = store();
            state.current = current;
            state.fresh = true;
        }
        Exit::Next
    }
}

mid_hook! {
    VIEWS_BEGIN(ctx) -> Next = 0x15aa508 => {
        ctx.r14 = headers();
        Exit::Next
    }
}

mid_hook! {
    VIEWS_NEXT(ctx) -> Next = 0x15aadc9 => {
        ctx.r14 = headers();
        Exit::Next
    }
}

mid_hook! {
    DESTROY(ctx) -> Release = 0x15aa2b2, Path = 0x15aa2b7 => {
        ctx.rcx = unsafe { *((ctx.rcx + MESH) as *const usize) };
        if ctx.rcx == 0 || detach(ctx.rcx) {
            Exit::Path
        } else {
            Exit::Release
        }
    }
}

mid_hook! {
    REBUILD(ctx) -> Release = 0x15aae5c, Clear = 0x15aae61, Build = 0x15aae65 => {
        // The zero store is required even if the new route has no mesh.
        if ctx.rcx == 0 {
            Exit::Build
        } else if detach(ctx.rcx) {
            Exit::Clear
        } else {
            Exit::Release
        }
    }
}

#[cfg(feature = "dev")]
mid_hook! {
    VERIFIED(ctx) -> Next = 0x15aacdd => {
        // The six words just returned by the native reader are contiguous
        // at rbp. Check the actual culled draw, including the camera wraps.
        unsafe {
            *(ctx.stack_addr(OFFSET_SLOT as isize) as *mut u32) = 0;
        }
        ACTIVE.with_borrow(|active| {
            if let Some(a) = active {
                let words = unsafe { (ctx.rbp as *const [u32; 6]).read_unaligned() };
                if !a.resident.check_draw(ctx.r13, words) {
                    log_once!("drawing: arrow progress mismatch");
                } else {
                    use std::sync::atomic::{AtomicUsize, Ordering};
                    static COUNTS: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
                    let index = match a.mode {
                        "native" => 0,
                        "GUI" => 1,
                        _ => 2,
                    };
                    let n = COUNTS[index].fetch_add(1, Ordering::Relaxed) + 1;
                    if n.is_power_of_two() {
                        log!("drawing: arrow progress matched on {} draw {n}, {} arrows", a.mode, a.resident.count());
                    }
                }
            }
        });
        Exit::Next
    }
}
