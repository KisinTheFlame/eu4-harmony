//! Skeletal animation on GUI frames shares its clocks with native frames.
//! [`advance_visible`] uses the mesh projection for this draw. Clip time
//! continues outside the view, but only visible poses need bone matrices.
//!
//! On native frames, [`enter_dt_guard`] replaces only the `dt` argument of
//! `0x169bd80` and `0x16b57b0` with the remaining wall-clock delta since the
//! previous animation step so animations and particles progress at uniform
//! 1.0x wall-clock time without altering `0x14f8180` (`CPdxEntitySystem::Update`),
//! which still observes the full elapsed range for animation events.
use super::{on_main, particles, APP};
use eu4_harmony_core_base::{called_by_game, Result};
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::{Function, Point};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Instant;

/// `CApplication` engine-services table pointer (`[app + 0x348]`), holding
/// `CAnimationManager` at `+0x08` and `CPdxParticleSystemManager` at `+0x18`.
pub(super) use eu4_harmony_core_panels::layout::APP_SERVICES;
const SERVICES_ANIM_MGR: usize = 0x08;

/// Engine global gating `0x169bd80` in `CApplication::Update`.
const ANIM_ENABLED: usize = 0x1fc23db;

/// `CAnimationManager::Update(mgr, dt_f64)` (`0x169bd80`), sole caller `0x14c5a2e`.
const ANIM_UPDATE: usize = 0x169bd80;
type AnimUpdate = unsafe extern "C" fn(usize, f64);
static ORIGINAL_ANIM_UPDATE: Function<AnimUpdate> = Function::new();

/// Single-instance skeletal animation worker (`0x169bf90`), tail-called by
/// `0x16a2f10`. Pure keyframe/quaternion/bone-matrix/AABB math with zero heap
/// allocations, locks, or D3D9/world/RNG access.
const ANIM_STEP_ONE: usize = 0x169bf90;
const POSE_VISIBLE: usize = 0x20;
/// `CAnimationManager` layout: `std::vector<AnimInstance*>` at `+0x00..+0x10`,
/// accumulated `f64` clock at `+0x18`.
const ANIM_MGR_BEGIN: usize = 0x00;
const ANIM_MGR_END: usize = 0x08;
const ANIM_MGR_TIME: usize = 0x18;

/// Sanity cap on instance vector lengths walked during GUI frames.
pub(super) const MAX_INSTANCES: usize = 65_536;
/// Matches EU4's per-substep particle cap (`0x1dc1528` = `0.1f`) and `WallClockDt`.
pub(super) const MAX_ANIM_DT: f64 = 0.1;

/// Override state for `anim_update_hook`: `0` = passthrough, `1` = override `dt`.
static ANIM_DT_OVERRIDE: AtomicU32 = AtomicU32::new(0);
static ANIM_DT_VALUE: AtomicU64 = AtomicU64::new(0);

/// Double-precision wall-clock delta tracker for 3D animation and particle
/// updates, keeping GUI and native frames aligned to 1.0x wall time.
pub(super) struct WallClockDt64 {
    last_step: Option<Instant>,
    min_native_dt: f64,
    max_dt: f64,
}

impl WallClockDt64 {
    pub(super) const fn new(min_native_dt: f64, max_dt: f64) -> Self {
        Self { last_step: None, min_native_dt, max_dt }
    }

    pub(super) fn take_unclamped(&mut self, now: Instant) -> Option<f64> {
        let dt = self.last_step.map(|prev| now.saturating_duration_since(prev).as_secs_f64().min(self.max_dt));
        self.last_step = Some(now);
        dt
    }

    pub(super) fn take_clamped(&mut self, now: Instant) -> Option<f64> {
        let dt = self.last_step.map(|prev| now.saturating_duration_since(prev).as_secs_f64().clamp(self.min_native_dt, self.max_dt));
        self.last_step = Some(now);
        dt
    }

    pub(super) fn reset(&mut self) {
        self.last_step = None;
    }
}

thread_local! {
    static ANIM_CLOCK: RefCell<WallClockDt64> = const { RefCell::new(WallClockDt64::new(0.0, MAX_ANIM_DT)) };
}

/// RAII scope active across `CInGameIdler::Update` (`0x8137c0`) so `0x169bd80`
/// and `0x16b57b0` advance by the remaining wall-clock delta after GUI frames.
pub(super) struct AnimDtGuard;

impl Drop for AnimDtGuard {
    fn drop(&mut self) {
        ANIM_DT_OVERRIDE.store(0, Ordering::Release);
        particles::disarm();
    }
}

const ANIM_DESTROYED: usize = 0x169e6d0;
pub(super) const ANIM_UPDATED_NOW: usize = 0x169e780;

replace_hook! {
    ANIM_DESTROYED_HOOK(ctx) => {
        if ctx.rcx != 0 { super::meshes::retire(ctx.rcx); }
        Replace::Original
    }
}

pub(super) fn points() -> Vec<Point> {
    vec![
        Point::replace_hook(ANIM_DESTROYED, "48 85 c9 0f 84 9d 00 00 00 53 48 83 ec 20", "an animation instance destroyed", &ANIM_DESTROYED_HOOK),
        Point::keep(ANIM_UPDATED_NOW, "48 85 c9 0f 84 5b 21 00 00 48 89 4c 24 08", "an animation instance updated immediately"),
        // `CApplication::Update` calls `CAnimationManager::Update` (`[app+0x348]+0x08`, gated by `0x1fc23db`).
        Point::keep(
            0x14c5a12,
            "48 8b 83 48 03 00 00 48 8b 48 08 48 85 c9 74 18 80 3d b2 c9 af 00 00 74 0f 0f 28 ce e8 4d 63 1d 00",
            "animation manager update call",
        )
        .uses(&[APP_SERVICES, SERVICES_ANIM_MGR, ANIM_ENABLED]),
        Point::replace(
            ANIM_UPDATE,
            "48 89 5c 24 10 48 89 74 24 18 55 57 41 56",
            "skeletal animation manager update",
            anim_update_hook as AnimUpdate,
            &ORIGINAL_ANIM_UPDATE,
        ),
        // `CAnimationManager::Update` clock accumulation (`+0x18`) and vector bounds (`+0x00`, `+0x08`).
        Point::keep(
            0x169bd9a,
            "48 89 4d 67 f2 0f 58 49 18 f2 0f 11 49 18 48 8b 45 67 48 8b 58 08 48 2b 18 48 c1 fb 03",
            "animation manager clock and instance list",
        )
        .uses(&[ANIM_MGR_BEGIN, ANIM_MGR_END, ANIM_MGR_TIME]),
        Point::keep(ANIM_STEP_ONE, "4c 89 44 24 18 55 53 56 57 41 54 41 55 41 56 41 57", "skeletal animation single-instance worker"),
        Point::keep(0x153dbd0, "48 8b 51 58 48 85 d2 74 0e 0f b6 41 50 24 03 3c 03 0f 94 c0 88 42 20 c3", "enable the pose for an enabled mesh in view")
            .uses(&[POSE_VISIBLE]),
        Point::keep(
            0x169c0c5,
            "48 8b 43 18 49 89 46 40 84 c9 0f 84 c2 1f 00 00 45 38 66 20 0f 84 b8 1f 00 00",
            "skip unchanged or hidden poses after advancing time",
        )
        .uses(&[POSE_VISIBLE]),
        Point::keep(0x169e92f, "49 8b 46 18 49 89 47 40 45 38 67 20 0f 84 73 1f 00 00", "immediate update computes visible poses even at clip end")
            .uses(&[POSE_VISIBLE]),
    ]
}

/// Disarm both clocks even on nested quiesce inside `CInGameIdler::Update`.
pub(super) fn reset() {
    ANIM_DT_OVERRIDE.store(0, Ordering::Release);
    ANIM_CLOCK.with(|c| c.borrow_mut().reset());
    particles::reset();
}

/// Scopes wall-clock `dt` overrides for `0x169bd80` and `0x16b57b0` around
/// `CInGameIdler::Update` (`0x8137c0`). Inline frames keep the native delta.
pub(super) fn enter_dt_guard(now: Instant, capture_for_display: bool) -> AnimDtGuard {
    particles::arm(now, capture_for_display);
    if !capture_for_display {
        ANIM_DT_OVERRIDE.store(0, Ordering::Release);
        ANIM_CLOCK.with(|c| c.borrow_mut().reset());
        return AnimDtGuard;
    }
    let anim_dt = ANIM_CLOCK.with(|c| c.borrow_mut().take_clamped(now));
    if let Some(dt) = anim_dt {
        ANIM_DT_VALUE.store(dt.to_bits(), Ordering::Relaxed);
        ANIM_DT_OVERRIDE.store(1, Ordering::Release);
    } else {
        ANIM_DT_OVERRIDE.store(0, Ordering::Release);
    }

    AnimDtGuard
}

#[called_by_game]
unsafe extern "C" fn anim_update_hook(mgr: usize, dt: f64) {
    let effective_dt = if on_main() && ANIM_DT_OVERRIDE.load(Ordering::Acquire) != 0 { f64::from_bits(ANIM_DT_VALUE.load(Ordering::Relaxed)) } else { dt };
    unsafe { ORIGINAL_ANIM_UPDATE.get()(mgr, effective_dt) };
}

pub(super) fn vec_ptr_count(begin: usize, end: usize) -> Option<usize> {
    if begin == 0 || end <= begin {
        return None;
    }
    let bytes = end - begin;
    if !bytes.is_multiple_of(8) {
        return None;
    }
    let count = bytes / 8;
    (count <= MAX_INSTANCES).then_some(count)
}

/// Called once per GUI draw on the GUI thread, with the current
/// mesh binding checked for retirement after all native scene setters.
pub(super) fn advance_visible(m: &Memory, instances: impl Iterator<Item = (usize, bool)>) -> Result<()> {
    let now = Instant::now();
    let app = m.ptr(m.at(APP))?;
    if app == 0 {
        return Ok(());
    }
    let services = m.ptr(app + APP_SERVICES)?;
    if services == 0 {
        return Ok(());
    }
    // A view can change with no elapsed time. Still resolve its visible poses.
    let dt = ANIM_CLOCK.with(|c| c.borrow_mut().take_unclamped(now)).unwrap_or_default();
    if m.u8(m.at(ANIM_ENABLED))? == 0 {
        return Ok(());
    }
    let anim_mgr = m.ptr(services + SERVICES_ANIM_MGR)?;
    if anim_mgr == 0 {
        return Ok(());
    }
    let cur_time = f64::from_bits(m.u64(anim_mgr + ANIM_MGR_TIME)?);
    if !cur_time.is_finite() {
        return Ok(());
    }
    let next_time = cur_time + dt;
    m.write_in_process(anim_mgr + ANIM_MGR_TIME, &next_time.to_bits().to_le_bytes())?;

    let begin = m.ptr(anim_mgr + ANIM_MGR_BEGIN)?;
    let end = m.ptr(anim_mgr + ANIM_MGR_END)?;
    let Some(count) = vec_ptr_count(begin, end) else {
        return Ok(());
    };
    let regular = m.at(ANIM_STEP_ONE);
    let immediate = m.at(ANIM_UPDATED_NOW);
    let ptr_to_mgr = std::ptr::from_ref(&anim_mgr);
    let env = std::ptr::from_ref(&ptr_to_mgr) as usize;
    step_instances(m, begin, count, instances, |worker| {
        match worker {
            Worker::Regular(index) => m.call(regular, &[env, index, 0]),
            Worker::Immediate(instance) => m.call(immediate, &[instance]),
        }
        .map(|_| ())
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Worker {
    Regular(usize),
    Immediate(usize),
}

fn step_instances(
    m: &Memory,
    begin: usize,
    count: usize,
    instances: impl Iterator<Item = (usize, bool)>,
    mut step: impl FnMut(Worker) -> Result<()>,
) -> Result<()> {
    // Several placements can share one skeleton. Use addresses only as
    // keys for this draw. Only the live manager supplies pointers to touch.
    let mut projected = HashMap::with_capacity(count);
    for (instance, visible) in instances {
        *projected.entry(instance).or_insert(false) |= visible;
    }
    for idx in 0..count {
        let instance = m.ptr(begin + idx * 8)?;
        let Some(&visible) = projected.get(&instance) else {
            // Other scenes, including combat reports, keep native visibility.
            step(Worker::Regular(idx))?;
            continue;
        };
        // The normal worker skips unchanged clip times. A one-shot clip
        // may have finished off screen, so use the immediate worker in its
        // place for visible poses. Both workers advance time exactly once.
        let worker = if visible { Worker::Immediate(instance) } else { Worker::Regular(idx) };
        let latch = instance + POSE_VISIBLE;
        let old = m.u8(latch)?;
        if (old != 0) == visible {
            step(worker)?;
        } else {
            // The native mesh only refreshes this latch on a bit change.
            // Leave it paired with the native mesh even if the worker fails.
            m.write(latch, &[u8::from(visible)])?;
            let result = step(worker);
            m.write(latch, &[old])?;
            result?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn camera_changes_step_each_live_skeleton_once_and_restore_native_visibility() {
        let m = Memory { base: 0 };
        let mut storage = [[0u8; POSE_VISIBLE + 1]; 3];
        storage[0][POSE_VISIBLE] = 1;
        storage[2][POSE_VISIBLE] = 1;
        let live = storage.each_mut().map(|row| row.as_mut_ptr() as usize);
        let [west, east, report] = live;
        let begin = live.as_ptr() as usize;
        let visibility = || live.map(|p| m.u8(p + POSE_VISIBLE).unwrap());

        for toward_east in [true, false, true] {
            // The wrapped placement can be the only one in view. A stale
            // key outside the manager must never be dereferenced.
            let projected = [(east, false), (west, !toward_east), (east, toward_east), (east, false), (1, true)];
            let mut calls = Vec::new();
            step_instances(&m, begin, live.len(), projected.into_iter(), |worker| {
                calls.push((worker, visibility()));
                Ok(())
            })
            .unwrap();
            let expected = if toward_east {
                [(Worker::Regular(0), [0, 0, 1]), (Worker::Immediate(east), [1, 1, 1])]
            } else {
                [(Worker::Immediate(west), [1, 0, 1]), (Worker::Regular(1), [1, 0, 1])]
            };
            assert_eq!(&calls[..2], &expected);
            assert_eq!(calls[2..], [(Worker::Regular(2), [1, 0, 1])]);
            assert_eq!(visibility(), [1, 0, 1]);
        }
        // An address reused in a new binding has no inherited override.
        let mut calls = Vec::new();
        step_instances(&m, begin, live.len(), [(report, true)].into_iter(), |worker| {
            calls.push(worker);
            Ok(())
        })
        .unwrap();
        assert_eq!(calls, [Worker::Regular(0), Worker::Regular(1), Worker::Immediate(report)]);
    }

    #[test]
    fn failed_pose_update_restores_the_native_latch() {
        let m = Memory { base: 0 };
        let mut storage = [0u8; POSE_VISIBLE + 1];
        let instance = storage.as_mut_ptr() as usize;
        let result = step_instances(&m, std::ptr::from_ref(&instance) as usize, 1, [(instance, true)].into_iter(), |worker| {
            assert_eq!(worker, Worker::Immediate(instance));
            assert_eq!(m.u8(instance + POSE_VISIBLE)?, 1);
            Err("pose failed".into())
        });
        assert_eq!(result.unwrap_err(), "pose failed");
        assert_eq!(storage[POSE_VISIBLE], 0);
    }

    #[test]
    fn wall_clock_dt64_accumulates_uniform_wall_time_enforces_native_floor_and_clamps_spikes() {
        let t0 = Instant::now();
        let mut anim = WallClockDt64::new(0.0, MAX_ANIM_DT);
        assert_eq!(anim.take_unclamped(t0), None);

        let mut total = 0.0_f64;
        for ms in [7u64, 14, 21, 28, 35, 42] {
            total += anim.take_unclamped(t0 + Duration::from_millis(ms)).expect("delta after seed");
        }
        assert!((total - 0.042).abs() < 1e-9, "expected 0.042 s wall time, got {total}");

        // Large stall (e.g. month-start or alt-tab) is capped at MAX_ANIM_DT.
        assert_eq!(anim.take_clamped(t0 + Duration::from_millis(542)), Some(MAX_ANIM_DT));

        // Reset discards anchor so the next frame falls back to native dt.
        anim.reset();
        assert_eq!(anim.take_unclamped(t0 + Duration::from_millis(550)), None);
    }

    #[test]
    fn dt_guard_drop_and_nested_reset_disarm_override_atomics() {
        reset();
        let t0 = Instant::now();
        // Paused / non-staged inline frames skip particle snapshotting entirely.
        let guard_inline = enter_dt_guard(t0, false);
        assert_eq!(ANIM_DT_OVERRIDE.load(Ordering::Acquire), 0);
        drop(guard_inline);

        let guard1 = enter_dt_guard(t0, true);
        assert_eq!(ANIM_DT_OVERRIDE.load(Ordering::Acquire), 0);
        drop(guard1);
        assert_eq!(ANIM_DT_OVERRIDE.load(Ordering::Acquire), 0);

        let guard2 = enter_dt_guard(t0 + Duration::from_millis(10), true);
        assert_eq!(ANIM_DT_OVERRIDE.load(Ordering::Acquire), 1);

        // Nested quiesce/reset while guard is live disarms overrides immediately.
        reset();
        assert_eq!(ANIM_DT_OVERRIDE.load(Ordering::Acquire), 0);
        drop(guard2);
    }

    #[test]
    fn vec_ptr_count_rejects_empty_misaligned_and_oversized_ranges() {
        assert_eq!(vec_ptr_count(0, 0), None);
        assert_eq!(vec_ptr_count(0, 16), None);
        assert_eq!(vec_ptr_count(0x1000, 0x1000), None);
        assert_eq!(vec_ptr_count(0x1000, 0x0ff8), None);
        assert_eq!(vec_ptr_count(0x1000, 0x1004), None);
        assert_eq!(vec_ptr_count(0x1000, 0x1000 + (MAX_INSTANCES + 1) * 8), None);
        assert_eq!(vec_ptr_count(0x1000, 0x1000 + 8 * 42), Some(42));
    }
}
