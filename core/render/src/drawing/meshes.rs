//! Bind geometry, textures and animations to the reconciled scene. Each
//! draw selects its views and detail levels. A publication's mesh stamp
//! identifies the objects that can be released after reconciliation.
mod markers;
pub(super) use markers::{CAPITAL_HEIGHT, DETAIL_RANGE};
pub(super) use rings::LOOKUP as MESH_TYPE;
pub(in crate::drawing) use scene::{MESH_CLASS, PLAYING};
pub(in crate::drawing) mod picking;
pub(super) mod projection;
mod records;
mod rings;
mod scene;
#[cfg(test)]
mod tests;
#[cfg(feature = "dev")]
mod validation;

use super::{
    ambient, animations,
    icons::province::Frustum,
    particles,
    prepare::{MESH_DRAW_ITEM_MESH, MESH_DRAW_ITEM_SIZE, MESH_OPAQUE_LISTS, MESH_TRANSPARENT_LISTS, MESH_VIEW_COUNT},
};
use eu4_harmony_core_base::{called_by_game, Result};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{Function, Point};
use projection::Projected;
use records::*;
use std::cell::Cell;
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) fn guarded_rvas() -> &'static [u32] {
    &[MESH_LET_GO as u32]
}

pub(super) fn guarded_ranges() -> &'static [(u32, u32)] {
    &[(0x15407ea, 0x15407f2), (0x1540d94, 0x1540d9b), (0x1541154, 0x154115b), (0x1327dbd, 0x1327dc7)]
}

pub(super) const MANAGER: usize = 0x2349518;
const SHADOW: usize = 0x2358960;
const PART_CACHE: usize = 0x38;
const DEBUG: [usize; 7] = [0x233ff3a, 0x233ff3b, 0x233ff3f, 0x233ff3e, 0x233ff43, 0x233ff42, 0x233ff47];
#[cfg(feature = "dev")]
const TYPE_NAME: usize = 0x10;

pub(super) fn points() -> Vec<Point> {
    let mut points = scene::points();
    points.extend(picking::points());
    points.extend(markers::points());
    points.extend(rings::points());
    points.extend([
        Point::replace(
            MESH_LET_GO,
            "48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18",
            "a mesh object's destructor",
            mesh_let_go as MeshLetGo,
            &ORIGINAL_MESH_LET_GO,
        ),
        #[cfg(feature = "dev")]
        Point::keep(0x10a7c52, "48 8b 4e 20 48 8d 41 30", "camera for comparing native mesh submissions").uses(&[validation::CAMERA]),
        Point::keep(0x15407b8, "80 bd 98 02 00 00 00 4c 8d 0c 76", "select the current map view and pass"),
        Point::keep(0x15407ca, "48 8d 0d 6f 80 e1 00", "select opaque mesh submissions").uses(&[MESH_OPAQUE_LISTS]),
        Point::keep(0x15407d5, "4c 8d 05 f4 80 e1 00", "select transparent mesh submissions").uses(&[MESH_TRANSPARENT_LISTS]),
        Point::keep(0x15407e6, "4c 0f 44 c1", "select the mesh pass without changing the flags"),
        Point::mid_hook(0x15407ea, "49 8b dc 48 89 5c 24 38", "use the completed mesh list and reset the active part", &CHOOSE).uses(&[PART_CACHE]),
        Point::keep(0x15407f2, "4d 8b ec", "clear the cached mesh shader"),
        Point::keep(0x15407f9, "4c 89 45 98 4b 8b 4c c8 08 4b 2b 0c c8", "read the selected mesh list"),
        Point::keep(0x1540840, "4b 8b 3c c8 4c 8b 7c 3e 08 4d 8b 47 58", "resolve the object and skeleton").uses(&[MESH_DRAW_ITEM_MESH, SKELETON]),
        Point::keep(
            0x154089c,
            "0f 10 44 3e 10 c7 44 24 30 02 00 00 00 0f 11 45 00 0f 10 4c 3e 20 0f 11 4d 10 0f 10 44 3e 30 0f 11 45 20 0f 10 4c 3e 40 0f 11 4d 30",
            "copy a submitted mesh transform",
        )
        .uses(&[TRANSFORM]),
        Point::keep(0x15408c8, "49 8b 97 90 00 00 00 48 85 d2 74 18 4d 63 87 98 00 00 00 48 8d 4d 40 e8 6c 4e 4f 00", "copy the object constants")
            .uses(&[CONSTANTS, CONSTANT_SIZE]),
        Point::keep(0x15408ec, "8b 04 3e", "read the submitted detail level"),
        Point::keep(0x15408fd, "49 8b 47 08 4c 89 4d 88 4c 8b 50 48 49 8b 87 a0 00 00 00", "select geometry and material levels")
            .uses(&[KIND, GEOMETRY, MATERIALS]),
        Point::keep(0x1540960, "48 8b 44 24 78 4b 8b 3c ca 48 03 fa 4a 8b 34 c8 48 03 f1 41 0f b6 4f 60", "pair submesh geometry and materials")
            .uses(&[TRANSLUCENT]),
        Point::keep(0x1540ae1, "48 8b 84 1e b8 00 00 00 4d 63 8f e8 00 00 00", "resolve the six extra texture bindings").uses(&[TEXTURES, SAMPLER]),
        Point::keep(0x1540b3a, "ff c7 48 83 c3 08 83 ff 06 7c 9c", "compare all six texture handles"),
        Point::keep(0x1540d8d, "48 63 85 40 02 00 00", "shadow view index"),
        Point::mid_hook(0x1540d94, "48 8d 1d c5 7b e1 00", "select shadow submissions", &SHADOW_FIRST).uses(&[SHADOW]),
        Point::keep(0x1540d9b, "45 33 c9", "clear the cached shadow effect"),
        Point::keep(0x1540dbb, "4a 8b 4c c3 08 4a 2b 0c c3", "count the shadow meshes"),
        Point::keep(0x1540e30, "4a 8b 3c c3 4d 8b 74 3f 08 4d 8b 46 58", "resolve the shadow object and skeleton"),
        Point::keep(0x1540f0a, "49 8b 8e a0 00 00 00", "select shadow material levels"),
        Point::keep(0x1540f20, "4c 8b 34 d1 48 8b 44 d1 08 49 8b 3c d0 49 2b c6 48 c1 f8 04 49 03 fd 49 0f af c3 3b d8", "check each shadow material span"),
        Point::keep(0x1541106, "49 81 c5 08 01 00 00 4c 8b 44 24 68 49 83 c7 30", "step to the next submesh and shadow material")
            .uses(&[PART_SIZE, MATERIAL_SIZE]),
        Point::keep(0x154114f, "4c 8b 44 24 70", "restore the shadow view index"),
        Point::mid_hook(0x1541154, "48 8d 1d 05 78 e1 00", "continue on the same shadow submission list", &SHADOW_NEXT).uses(&[SHADOW]),
        Point::keep(0x154115b, "49 83 c7 50", "advance one shadow record"),
        Point::keep(0x14dce4f, "0f b6 0d e4 30 e6 00", "all diagnostic mesh passes").uses(&[DEBUG[0]]),
        Point::keep(0x14dce5a, "38 0d db 30 e6 00", "diagnostic mesh surfaces").uses(&[DEBUG[1]]),
        Point::keep(0x14dce8e, "0f b6 05 aa 30 e6 00", "first diagnostic shape flag").uses(&[DEBUG[2]]),
        Point::keep(0x14dce99, "38 05 9f 30 e6 00", "second diagnostic shape flag").uses(&[DEBUG[3]]),
        Point::keep(0x14dcf00, "80 3d 3c 30 e6 00 00", "diagnostic skeletons").uses(&[DEBUG[4]]),
        Point::keep(0x14dcf2a, "44 0f b6 35 10 30 e6 00", "first diagnostic bounds flag").uses(&[DEBUG[5]]),
        Point::keep(0x14dcf32, "0f b6 3d 0e 30 e6 00", "second diagnostic bounds flag").uses(&[DEBUG[6]]),
        Point::keep(0x153e2d8, "4c 89 b3 a0 00 00 00 4c 89 b3 a8 00 00 00 4c 89 b3 b0 00 00 00", "material level vector").uses(&[MATERIALS, MATERIALS_END]),
        Point::keep(0x153dd1f, "4d 8b 45 50 4d 2b 45 48", "geometry levels").uses(&[GEOMETRY]),
        Point::keep(0x153e348, "0f 11 83 b8 00 00 00 0f 11 83 c8 00 00 00 0f 11 83 d8 00 00 00", "object texture bindings"),
        #[cfg(feature = "dev")]
        Point::keep(0x1540457, "48 8b 53 08 48 83 c2 10 48 83 7a 18 10", "mesh type name").uses(&[TYPE_NAME]),
    ]);
    points
}

// Diagnostic overlays call virtual methods on complete mesh objects. They
// require exclusive world access on the native path, including the frame on
// which the console command toggles the setting.
pub(super) fn diagnostics(m: &Memory) -> bool {
    let mut bytes = [0; DEBUG[6] - DEBUG[0] + 1];
    m.read_into(m.at(DEBUG[0]), &mut bytes).is_err() || DEBUG.iter().any(|&rva| bytes[rva - DEBUG[0]] != 0)
}

#[derive(Clone, Default)]
pub(super) struct Snapshot(Arc<Values>);

#[derive(Default)]
struct Store {
    current: Option<Arc<Resident>>,
    spare: Option<Box<Projected>>,
    retired: bool,
    epoch: u64,
}

static STORE: Mutex<Store> = Mutex::new(Store { current: None, spare: None, retired: false, epoch: 0 });

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Store {
    fn usable(&self) -> Option<&Arc<Resident>> {
        self.current.as_ref().filter(|_| !self.retired)
    }

    fn retire(&mut self, resource: usize) {
        // The same address can be reused before the next draw. Invalidate
        // the binding, never look it up again by heap address.
        if self.usable().is_some_and(|r| r.contains(resource)) {
            self.retired = true;
        }
    }

    fn reset(&mut self) {
        *self = Self { epoch: self.epoch.wrapping_add(1), ..Default::default() };
    }
}

pub(super) fn retire(resource: usize) {
    rings::retire(resource);
    store().retire(resource);
}

pub(super) fn clear_frame() {
    store().reset();
}

pub(super) fn reset() {
    store().reset();
    // Native destruction can reenter retire. Never hold STORE here.
    rings::reset();
}

impl Snapshot {
    pub(super) fn capture(&mut self, m: &Memory, map: usize) -> Result<()> {
        self.collect(m, map, None)
    }
    pub(super) fn capture_reconciled(&mut self, m: &Memory, map: usize, units: &[super::publication::PublishedMapUnit]) -> Result<()> {
        self.collect(m, map, Some(units))
    }
    fn collect(&mut self, m: &Memory, map: usize, units: Option<&[super::publication::PublishedMapUnit]>) -> Result<()> {
        // Recycle the last binding and the publication's arrays independently.
        let (epoch, mut next) = {
            let mut state = store();
            (state.epoch, state.current.take().unwrap_or_default())
        };
        if Arc::get_mut(&mut next).is_none() {
            next = Arc::default();
        }
        let resident = Arc::get_mut(&mut next).unwrap();
        if Arc::get_mut(&mut self.0).is_none() {
            self.0 = Arc::default();
        }
        let values = Arc::get_mut(&mut self.0).unwrap();
        #[cfg(feature = "dev")]
        let start = std::time::Instant::now();
        scene::capture(m, map, resident, values, units)?;
        resident.bind(self.0.clone());
        #[cfg(feature = "dev")]
        if units.is_none() {
            validation::check(m, map, resident, start.elapsed())?;
        }
        let mut state = store();
        if state.epoch != epoch {
            return Err("scene reset while binding meshes".into());
        }
        state.current = Some(next);
        state.retired = false;
        Ok(())
    }

    // A map repaint after callbacks must reuse the original scene. A
    // callback may already have removed one of its native mesh instances.
    pub(super) fn current(&self) -> bool {
        store().usable().is_some_and(|r| Arc::ptr_eq(&r.values, &self.0))
    }
}

#[derive(Clone, Copy)]
struct Lists {
    bases: [usize; 3],
    #[cfg(feature = "dev")]
    is_display: bool,
}
thread_local! {
    static ACTIVE: Cell<Option<Lists>> = const { Cell::new(None) };
}

pub(super) fn activate(
    m: &Memory,
    idler: usize,
    frame: &Snapshot,
    is_display: bool,
    selected: &[super::publication::MapUnitId],
    units: &[super::publication::PublishedMapUnit],
) -> Result<impl Drop> {
    if diagnostics(m) {
        #[cfg(feature = "dev")]
        log_once!("drawing: retired mesh lists for native diagnostics");
        return Err("native mesh diagnostics require an exclusive frame".into());
    }
    let (bound, mut projected, epoch) = {
        let mut state = store();
        let bound = state.usable().filter(|r| Arc::ptr_eq(&r.values, &frame.0)).cloned().ok_or("retired mesh resources")?;
        (bound, state.spare.take().unwrap_or_default(), state.epoch)
    };
    let views = projection::views(m, m.ptr(idler + eu4_harmony_core_native::objects::InGameIdler::CAMERA)?)?;
    projected.select(&bound, &views, &rings::selected(selected, units))?;
    if is_display || super::panels::uses_ordered_inputs() {
        let object_anims =
            bound.objects.iter().zip(&projected.visible).filter_map(|(object, &visible)| (object.animation != 0).then_some((object.animation, visible)));
        let attach_anims = bound.attachment_animations.iter().zip(&projected.visible).filter_map(|(&anim, &visible)| (anim != 0).then_some((anim, visible)));
        animations::advance_visible(m, object_anims.chain(attach_anims))?;
        projected.update_attachments(m, &bound)?;
    }
    let particles = bound.particles.project(m, idler, &projected.roots, is_display)?;
    #[cfg(feature = "dev")]
    super::camera_test::meshes(projected.units, projected.models);
    let lists = Lists {
        bases: std::array::from_fn(|i| projected.headers[i].as_ptr() as usize),
        #[cfg(feature = "dev")]
        is_display,
    };
    struct Restore<P> {
        _particles: P,
        old: Option<Lists>,
        _bound: Arc<Resident>,
        projected: Option<Box<Projected>>,
        epoch: u64,
        _main: std::marker::PhantomData<*const ()>,
    }
    impl<P> Drop for Restore<P> {
        fn drop(&mut self) {
            ACTIVE.set(self.old);
            let mut state = store();
            if self.epoch == state.epoch && state.spare.is_none() {
                state.spare = self.projected.take();
            }
        }
    }
    Ok(Restore { _particles: particles, old: ACTIVE.replace(Some(lists)), _bound: bound, projected: Some(projected), epoch, _main: std::marker::PhantomData })
}

fn select(pass: usize, view_stride: usize, original: usize) -> usize {
    // The fourth and later slots are separate scenes (e.g. combat reports).
    if view_stride >= MESH_VIEW_COUNT * 3 {
        return original;
    }
    let Some(lists) = ACTIVE.get() else { return original };
    #[cfg(feature = "dev")]
    validation::draw(lists, pass, view_stride / 3);
    lists.bases[pass]
}

mid_hook! {
    CHOOSE(ctx) -> Next = 0x15407f2 => {
        // cmove just chose between rcx (opaque) and the other list
        // (transparent). Do not disturb the native effect and texture caches.
        ctx.r8 = select(usize::from(ctx.r8 != ctx.rcx), ctx.r9, ctx.r8);
        ctx.rbx = ctx.r12;
        unsafe { *(ctx.stack_addr(PART_CACHE as isize) as *mut usize) = ctx.rbx; }
        Exit::Next
    }
}

mid_hook! {
    SHADOW_FIRST(ctx) -> Next = 0x1540d9b => {
        let native = eu4_harmony_core_native::hooked_memory().at(SHADOW);
        ctx.rbx = select(2, ctx.rax.wrapping_mul(3), native);
        Exit::Next
    }
}

mid_hook! {
    SHADOW_NEXT(ctx) -> Next = 0x154115b => {
        // The shadow loop reuses rbx. The camera index times three was
        // restored to r8 just before this load.
        ctx.rbx = match ACTIVE.get() {
            Some(lists) if ctx.r8 < MESH_VIEW_COUNT * 3 => lists.bases[2],
            _ => eu4_harmony_core_native::hooked_memory().at(SHADOW),
        };
        Exit::Next
    }
}

// Stop admitting new batches at the threshold. A running batch must always
// be able to record every destructor.
const MAX_DEFERRED_MESHES: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct MeshStamp(u64);

struct RetiredMesh {
    stamp: MeshStamp,
    mesh: usize,
    free: u32,
}

#[derive(Default)]
struct Retirements {
    latest: MeshStamp,
    pending: Vec<RetiredMesh>,
}

impl Retirements {
    fn push(&mut self, mesh: usize, free: u32) {
        self.latest.0 += 1;
        self.pending.push(RetiredMesh { stamp: self.latest, mesh, free });
    }

    fn take_through(&mut self, through: MeshStamp) -> Vec<RetiredMesh> {
        let end = self.pending.partition_point(|item| item.stamp <= through);
        if end == 0 {
            return Vec::new();
        }
        let newer = self.pending.split_off(end);
        std::mem::replace(&mut self.pending, newer)
    }

    fn pressured(&self) -> bool {
        self.pending.len() >= MAX_DEFERRED_MESHES
    }
}

static RETIREMENTS: Mutex<Retirements> = Mutex::new(Retirements { latest: MeshStamp(0), pending: Vec::new() });

fn retirements() -> MutexGuard<'static, Retirements> {
    RETIREMENTS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn mesh_backpressure() -> bool {
    retirements().pressured()
}

pub(super) fn mesh_stamp() -> MeshStamp {
    retirements().latest
}

// A scalar deleting destructor removes the object from its mesh and frees
// its allocation. A marker can still reference it until scene reconciliation.
const MESH_LET_GO: usize = 0x153e560;
type MeshLetGo = unsafe extern "C" fn(usize, u32) -> usize;
static ORIGINAL_MESH_LET_GO: Function<MeshLetGo> = Function::new();
#[called_by_game]
unsafe extern "C" fn mesh_let_go(mesh: usize, free: u32) -> usize {
    if free & 1 != 0 && super::on_sim_work() {
        retirements().push(mesh, free);
        return mesh;
    }

    retire(mesh);
    unsafe { ORIGINAL_MESH_LET_GO.get()(mesh, free) }
}

fn release_through(through: MeshStamp) {
    // Destructors can reenter the game. Detach the prefix before calling them.
    let freed = retirements().take_through(through);
    for item in freed {
        retire(item.mesh);
        unsafe { ORIGINAL_MESH_LET_GO.get()(item.mesh, item.free) };
    }
}

pub(super) fn free_meshes(m: &Memory) {
    rings::drain_retired(m);
    release_through(MeshStamp(u64::MAX));
}

pub(super) fn needs_mesh_release(through: MeshStamp) -> bool {
    retirements().pending.first().is_some_and(|item| item.stamp <= through)
}

pub(super) fn release_reconciled(_m: &Memory, through: MeshStamp) {
    if needs_mesh_release(through) {
        // The old marker lists are gone. Finish any recorded draws using
        // their resources before running destructors without the queue lock.
        if !crate::present::drain() {
            return;
        }
        release_through(through);
        super::WORLD_EXECUTOR.capacity_released();
    }
}
