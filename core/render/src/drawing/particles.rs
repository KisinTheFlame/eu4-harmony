//! Draw and step particles for the current camera on the GUI thread.
mod projection;
use super::animations::{vec_ptr_count, WallClockDt64, APP_SERVICES, MAX_ANIM_DT, MAX_INSTANCES};
use super::on_main;
use eu4_harmony_core_base::called_by_game;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::objects::{Camera, InGameIdler};
use eu4_harmony_core_native::points::{Function, Point};
pub(super) use projection::Bindings;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

const SERVICES_PARTICLE_MGR: usize = 0x18;
const PARTICLE_ENABLED: usize = 0x1fc23da;

/// `CPdxParticleSystemManager::Update(mgr, dt_f64, cam_pos, cam_dir)` (`0x16b57b0`),
/// sole caller `0x14c5a78`.
const PARTICLE_UPDATE: usize = 0x16b57b0;
type ParticleUpdate = unsafe extern "C" fn(usize, f64, *const [f32; 3], *const [f32; 3]);
static ORIGINAL_PARTICLE_UPDATE: Function<ParticleUpdate> = Function::new();

/// Single-threaded range workers called by `0x16b57b0` when parallel dispatch
/// is off: pure particle physics/emission (`0x16b1570`) and camera-relative
/// transparent sorting (`0x16b16a0`).
const PARTICLE_STEP_RANGE: usize = 0x16b1570;
const PARTICLE_SORT_RANGE: usize = 0x16b16a0;
/// `CPdxParticleSystemManager` layout: accumulated `f64` clock at `+0x00`,
/// `std::vector<ParticleInstance*>` at `+0x08..+0x18`, max particle scratch
/// count (`u32`) at `+0x38`, visibility-cull update flag (`u8`) at `+0x3c`.
const PARTICLE_MGR_TIME: usize = 0x00;
const PARTICLE_MGR_BEGIN: usize = 0x08;
const PARTICLE_MGR_END: usize = 0x10;
const PARTICLE_MGR_MAX_PARTICLES: usize = 0x38;
const PARTICLE_MGR_CULL_FLAG: usize = 0x3c;
/// `ParticleInstance` flags: active (`+0x54`) and rendered-visible latch
/// (`+0x55`, set during native frame `0x14f5c40` -> `0x15a75d0` and cleared by
/// `0x16b1570`).
const PARTICLE_INST_ACTIVE: usize = 0x54;
const PARTICLE_INST_VISIBLE: usize = 0x55;

/// Minimum native frame `dt` fed to `0x16b57b0` so its `while (dt != 0.0)`
/// loop always runs `0x16b1570` and clears `particle_inst + 0x55`, even when
/// a native frame lands on the same `Instant` tick as the preceding GUI frame.
/// Remains strictly positive after `0x16b57b0`'s `f32` conversion.
const NATIVE_FRAME_MIN_PARTICLE_DT: f64 = 1e-6;

/// Frame guard state for `particle_update_hook`:
/// - `0`: outside `CInGameIdler::Update` (passthrough, no snapshot);
/// - `1`: inside `CInGameIdler::Update`, keep native `dt` and snapshot visible particles;
/// - `2`: inside `CInGameIdler::Update`, override `dt` and snapshot visible particles.
const PARTICLE_GUARD_OFF: u32 = 0;
const PARTICLE_GUARD_CAPTURE_ONLY: u32 = 1;
const PARTICLE_GUARD_OVERRIDE_DT: u32 = 2;
static PARTICLE_FRAME_STATE: AtomicU32 = AtomicU32::new(PARTICLE_GUARD_OFF);
static PARTICLE_DT_VALUE: AtomicU64 = AtomicU64::new(0);

/// Visible particle instances captured right before the native frame's
/// `0x16b57b0` clears their `+0x55` visibility latch.
#[derive(Default)]
struct VisibleParticlesSnapshot {
    part_mgr: usize,
    count: usize,
    entries: Vec<(usize, usize)>,
}

impl VisibleParticlesSnapshot {
    /// Clears entries while retaining capacity for per-frame reuse.
    fn clear(&mut self) {
        self.part_mgr = 0;
        self.count = 0;
        self.entries.clear();
    }

    /// Clears entries and releases the backing allocation on quiesce/reset/shutdown.
    fn release(&mut self) {
        self.part_mgr = 0;
        self.count = 0;
        self.entries = Vec::new();
    }
}

/// Context struct passed as `rcx` to `0x16b1570` (`[rbp-0x69]` in `0x16b58d1`).
#[repr(C)]
struct ParticleStepCtx {
    part_mgr: usize,
    dt: f32,
    max_particles: u32,
}

/// Range struct passed as `rdx` to `0x16b1570` and `0x16b16a0`.
#[repr(C)]
struct ParticleRange {
    start: u32,
    end: u32,
    grain: u32,
}

/// Context struct passed as `rcx` to `0x16b16a0` (`[rbp-0x49]` in `0x16b59df`).
#[repr(C)]
struct ParticleSortCtx {
    part_mgr: usize,
    cam_pos: [f32; 3],
    cam_dir_norm: [f32; 3],
}

thread_local! {
    static PARTICLE_CLOCK: RefCell<WallClockDt64> = const { RefCell::new(WallClockDt64::new(NATIVE_FRAME_MIN_PARTICLE_DT, MAX_ANIM_DT)) };
    static VISIBLE_PARTICLES: RefCell<VisibleParticlesSnapshot> = const { RefCell::new(VisibleParticlesSnapshot { part_mgr: 0, count: 0, entries: Vec::new() }) };
}

const PARTICLE_DESTROYED: usize = 0x16b79a0;

replace_hook! {
    PARTICLE_DESTROYED_HOOK(ctx) => {
        if ctx.rcx != 0 { super::meshes::retire(ctx.rcx); }
        Replace::Original
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(PARTICLE_DESTROYED, "48 85 c9 0f 84 a6 00 00 00 53 48 83 ec 20", "a particle instance destroyed", &PARTICLE_DESTROYED_HOOK),
        // `CApplication::Update` calls `CPdxParticleSystemManager::Update` (`[app+0x348]+0x18`, gated by `0x1fc23da`).
        Point::keep(
            0x14c5a52,
            "48 8b 83 48 03 00 00 48 8b 48 18 48 85 c9 74 22 80 3d 71 c9 af 00 00 74 19 4c 8d 4c 24 50 0f 28 ce 4c 8d 44 24 30 e8 33 fd 1e 00",
            "particle manager update call",
        )
        .uses(&[APP_SERVICES, SERVICES_PARTICLE_MGR, PARTICLE_ENABLED]),
        Point::replace(
            PARTICLE_UPDATE,
            "48 8b c4 48 89 58 10 48 89 70 18 55 57 41 54 41 55 41 57",
            "particle system manager update",
            particle_update_hook as ParticleUpdate,
            &ORIGINAL_PARTICLE_UPDATE,
        ),
        // `CPdxParticleSystemManager::Update` vector bounds (`+0x08`, `+0x10`), max particles (`+0x38`), and clock epilogue (`+0x00`).
        Point::keep(0x16b57ce, "48 8b 59 10", "particle manager instance end").uses(&[PARTICLE_MGR_END]),
        Point::keep(0x16b581a, "48 2b 59 08 48 c1 fb 03", "particle manager instance begin").uses(&[PARTICLE_MGR_BEGIN]),
        Point::keep(0x16b58d1, "8b 47 38 89 45 a3 f3 0f 11 4d 9f 48 89 7d 97 44 89 6d 87 89 5d 8b 89 75", "particle step context setup")
            .uses(&[PARTICLE_MGR_MAX_PARTICLES]),
        Point::keep(
            0x16b59d8,
            "44 38 2d 13 b7 91 00 f2 0f 10 45 87 8b 45 8f f2 0f 11 45 cb f3 0f 11 75 bf f3 0f 11 7d c3 f3 44 0f 11 45 c7 48 89 7d b7 89 45 d3",
            "particle sort context setup",
        ),
        Point::keep(0x16b5a4d, "f2 44 0f 58 1f", "particle manager clock accumulate").uses(&[PARTICLE_MGR_TIME]),
        Point::keep(PARTICLE_STEP_RANGE, "4c 8b dc 55 41 54 41 55 41 57 48 83 ec 58 48 8b 01", "particle range update worker"),
        Point::keep(0x16b158a, "44 0f b6 68 3c", "particle manager visibility cull flag").uses(&[PARTICLE_MGR_CULL_FLAG]),
        Point::keep(0x16b15cd, "80 7b 54 00 0f 84 8c 00 00 00 45 84 ed 74 0a 80 7b 55 00", "particle instance active and visible flags")
            .uses(&[PARTICLE_INST_ACTIVE, PARTICLE_INST_VISIBLE]),
        Point::keep(0x16b165f, "c6 43 55 00", "particle instance visible flag clear").uses(&[PARTICLE_INST_VISIBLE]),
        Point::keep(PARTICLE_SORT_RANGE, "40 55 41 56 41 57 48 83 ec 20 44 8b 7a 04", "particle range depth sort worker"),
    ]
    .into_iter()
    .chain(projection::points())
    .collect()
}

pub(super) fn reset() {
    disarm();
    projection::reset();
    PARTICLE_CLOCK.with(|c| c.borrow_mut().reset());
    VISIBLE_PARTICLES.with(|v| v.borrow_mut().release());
}

pub(super) fn disarm() {
    PARTICLE_FRAME_STATE.store(PARTICLE_GUARD_OFF, Ordering::Release);
}

pub(super) fn arm(now: Instant, capture_for_display: bool) {
    VISIBLE_PARTICLES.with_borrow_mut(VisibleParticlesSnapshot::clear);
    if !capture_for_display {
        disarm();
        PARTICLE_CLOCK.with(|c| c.borrow_mut().reset());
        return;
    }
    let part_dt = PARTICLE_CLOCK.with(|c| c.borrow_mut().take_clamped(now));
    if let Some(dt) = part_dt {
        PARTICLE_DT_VALUE.store(dt.to_bits(), Ordering::Relaxed);
        PARTICLE_FRAME_STATE.store(PARTICLE_GUARD_OVERRIDE_DT, Ordering::Release);
    } else {
        PARTICLE_FRAME_STATE.store(PARTICLE_GUARD_CAPTURE_ONLY, Ordering::Release);
    }
}

#[called_by_game]
unsafe extern "C" fn particle_update_hook(mgr: usize, dt: f64, cam_pos: *const [f32; 3], cam_dir: *const [f32; 3]) {
    let mut effective_dt = dt;
    if on_main() {
        let state = PARTICLE_FRAME_STATE.load(Ordering::Acquire);
        if state != PARTICLE_GUARD_OFF {
            if state == PARTICLE_GUARD_OVERRIDE_DT {
                effective_dt = f64::from_bits(PARTICLE_DT_VALUE.load(Ordering::Relaxed));
            }
            let m = eu4_harmony_core_native::hooked_memory();
            snapshot_visible_particles(&m, mgr);
        }
    }
    unsafe { ORIGINAL_PARTICLE_UPDATE.get()(mgr, effective_dt, cam_pos, cam_dir) };
}

/// Captures every active particle instance whose `+0x55` visibility latch is
/// set before the native frame's `0x16b57b0` consumes and clears it.
fn snapshot_visible_particles(m: &Memory, part_mgr: usize) {
    VISIBLE_PARTICLES.with(|cell| {
        let mut snap = cell.borrow_mut();
        snap.clear();
        if part_mgr == 0 {
            return;
        }
        let Ok(cull) = m.u8(part_mgr + PARTICLE_MGR_CULL_FLAG) else {
            return;
        };
        if cull == 0 {
            return;
        }
        let (Ok(begin), Ok(end)) = (m.ptr(part_mgr + PARTICLE_MGR_BEGIN), m.ptr(part_mgr + PARTICLE_MGR_END)) else {
            return;
        };
        let Some(count) = vec_ptr_count(begin, end) else {
            return;
        };
        snap.part_mgr = part_mgr;
        snap.count = count;
        for idx in 0..count {
            let Ok(inst) = m.ptr(begin + idx * 8) else {
                continue;
            };
            if inst == 0 {
                continue;
            }
            if m.u8(inst + PARTICLE_INST_ACTIVE).is_ok_and(|b| b != 0) && m.u8(inst + PARTICLE_INST_VISIBLE).is_ok_and(|b| b != 0) {
                snap.entries.push((idx, inst));
            }
        }
    });
}

fn normalized_camera_dir(pos: [f32; 3], look_at: [f32; 3]) -> [f32; 3] {
    let dir = [look_at[0] - pos[0], look_at[1] - pos[1], look_at[2] - pos[2]];
    let len_sq = dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2];
    if len_sq > 0.0 && len_sq.is_finite() {
        let len = len_sq.sqrt();
        [dir[0] / len, dir[1] / len, dir[2] / len]
    } else {
        dir
    }
}

fn read_vec3(m: &Memory, addr: usize) -> eu4_harmony_core_base::Result<[f32; 3]> {
    Ok([f32::from_bits(m.u32(addr)?), f32::from_bits(m.u32(addr + 4)?), f32::from_bits(m.u32(addr + 8)?)])
}

fn advance_visible_particles(m: &Memory, idler: usize, part_mgr: usize, visible: &[usize]) -> eu4_harmony_core_base::Result<()> {
    let now = Instant::now();
    let Some(dt) = PARTICLE_CLOCK.with(|c| c.borrow_mut().take_unclamped(now)) else {
        return Ok(());
    };
    if !dt.is_finite() || dt <= 0.0 {
        return Ok(());
    }
    if m.u8(m.at(PARTICLE_ENABLED))? == 0 {
        return Ok(());
    }
    if part_mgr == 0 {
        return Ok(());
    }
    let begin = m.ptr(part_mgr + PARTICLE_MGR_BEGIN)?;
    let end = m.ptr(part_mgr + PARTICLE_MGR_END)?;
    let count = vec_ptr_count(begin, end).unwrap_or(0);

    if count > 0 {
        let cull = m.u8(part_mgr + PARTICLE_MGR_CULL_FLAG)? != 0;
        if !cull || !visible.is_empty() {
            let max_particles = m.u32(part_mgr + PARTICLE_MGR_MAX_PARTICLES)?;
            let range = ParticleRange { start: 0, end: count as u32, grain: (count / 16).max(1) as u32 };
            let step_ctx = ParticleStepCtx { part_mgr, dt: dt as f32, max_particles };
            let step_range: unsafe extern "C" fn(*const ParticleStepCtx, *const ParticleRange) = unsafe { std::mem::transmute(m.at(PARTICLE_STEP_RANGE)) };
            if cull {
                latch(m, visible)?;
            }
            unsafe { step_range(&step_ctx, &range) };

            let camera = m.ptr(idler + InGameIdler::CAMERA)?;
            if camera != 0 {
                let cam_pos = read_vec3(m, camera + Camera::POSITION)?;
                let cam_look = read_vec3(m, camera + Camera::LOOK_AT)?;
                let sort_ctx = ParticleSortCtx { part_mgr, cam_pos, cam_dir_norm: normalized_camera_dir(cam_pos, cam_look) };
                let sort_range: unsafe extern "C" fn(*const ParticleSortCtx, *const ParticleRange) = unsafe { std::mem::transmute(m.at(PARTICLE_SORT_RANGE)) };
                unsafe { sort_range(&sort_ctx, &range) };
            }
        }
    }

    let cur_time = f64::from_bits(m.u64(part_mgr + PARTICLE_MGR_TIME)?);
    if !cur_time.is_finite() {
        return Ok(());
    }
    let next_time = cur_time + dt;
    m.write_in_process(part_mgr + PARTICLE_MGR_TIME, &next_time.to_bits().to_le_bytes())?;
    Ok(())
}

// One native range consumes the latches for all three map cameras and
// the other scenes. Roll back on error so a later frame cannot inherit
// an incomplete selection.
fn latch(m: &Memory, visible: &[usize]) -> eu4_harmony_core_base::Result<()> {
    for (index, &instance) in visible.iter().enumerate() {
        if let Err(error) = m.write(instance + PARTICLE_INST_VISIBLE, &[1]) {
            for &previous in &visible[..index] {
                let _ = m.write(previous + PARTICLE_INST_VISIBLE, &[0]);
            }
            return Err(error);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of, size_of};
    use std::time::Duration;

    #[test]
    fn native_particle_struct_layouts_match_disassembly() {
        assert_eq!(size_of::<ParticleStepCtx>(), 0x10);
        assert_eq!(offset_of!(ParticleStepCtx, part_mgr), 0x00);
        assert_eq!(offset_of!(ParticleStepCtx, dt), 0x08);
        assert_eq!(offset_of!(ParticleStepCtx, max_particles), 0x0c);

        assert_eq!(size_of::<ParticleRange>(), 0x0c);
        assert_eq!(offset_of!(ParticleRange, start), 0x00);
        assert_eq!(offset_of!(ParticleRange, end), 0x04);
        assert_eq!(offset_of!(ParticleRange, grain), 0x08);

        assert_eq!(size_of::<ParticleSortCtx>(), 0x20);
        assert_eq!(offset_of!(ParticleSortCtx, part_mgr), 0x00);
        assert_eq!(offset_of!(ParticleSortCtx, cam_pos), 0x08);
        assert_eq!(offset_of!(ParticleSortCtx, cam_dir_norm), 0x14);
    }

    #[test]
    fn particle_dt_advances_after_an_immediate_native_frame() {
        let t0 = Instant::now();
        // Particle clock floors immediate native frames to a strictly positive f32-surviving step
        // so `0x16b57b0` always executes `0x16b1570` and clears `+0x55`.
        let mut part = WallClockDt64::new(NATIVE_FRAME_MIN_PARTICLE_DT, MAX_ANIM_DT);
        assert_eq!(part.take_unclamped(t0), None);
        let t1 = t0 + Duration::from_millis(7);
        assert!((part.take_unclamped(t1).unwrap() - 0.007).abs() < 1e-6);
        let native_dt = part.take_clamped(t1).expect("immediate full delta");
        assert_eq!(native_dt, NATIVE_FRAME_MIN_PARTICLE_DT);
        assert!((native_dt as f32) > 0.0);
        assert_eq!(part.take_clamped(t1 + Duration::from_millis(500)), Some(MAX_ANIM_DT));
    }

    #[test]
    fn visible_particles_snapshot_clear_reuses_and_release_reclaims_capacity() {
        let mut snap = VisibleParticlesSnapshot { part_mgr: 0x1000, count: 4, entries: vec![(0, 0x2000), (2, 0x2100)] };
        let cap = snap.entries.capacity();
        assert!(cap >= 2);

        snap.clear();
        assert_eq!(snap.part_mgr, 0);
        assert_eq!(snap.count, 0);
        assert!(snap.entries.is_empty());
        assert_eq!(snap.entries.capacity(), cap);

        snap.entries.push((1, 0x2200));
        snap.release();
        assert_eq!(snap.part_mgr, 0);
        assert_eq!(snap.count, 0);
        assert!(snap.entries.is_empty());
        assert_eq!(snap.entries.capacity(), 0);
    }

    #[test]
    fn normalized_camera_dir_normalizes_nonzero_and_preserves_zero_vector() {
        let dir = normalized_camera_dir([10.0, 20.0, 30.0], [13.0, 24.0, 30.0]);
        assert!((dir[0] - 0.6).abs() < 1e-6);
        assert!((dir[1] - 0.8).abs() < 1e-6);
        assert!((dir[2] - 0.0).abs() < 1e-6);

        assert_eq!(normalized_camera_dir([1.0, 2.0, 3.0], [1.0, 2.0, 3.0]), [0.0, 0.0, 0.0]);
    }
}
