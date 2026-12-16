//! The native marker pass determines the participating windows, their order,
//! and the text to display. The camera follower gets owned geometry and
//! revocable keys into that pass's main-thread bindings.
use super::projection::{Anchor, Camera, Position, Size};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::containers;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Window(pub usize);

#[derive(Clone, Copy, Debug)]
pub(super) struct Placement {
    pub anchor: Anchor,
    pub size: Size,
    pub original: Position,
    pub unit: bool,
}

#[derive(Clone, Copy, Debug)]
struct Slot(usize);

#[derive(Default)]
struct Windows {
    by_window: HashMap<Window, Slot>,
    by_slot: Vec<AtomicUsize>,
}

impl Windows {
    fn bind(&mut self, window: Window) -> Slot {
        let slot = Slot(self.by_slot.len());
        if let Some(old) = self.by_window.insert(window, slot) {
            self.by_slot[old.0].store(0, Ordering::Release);
        }
        self.by_slot.push(AtomicUsize::new(window.0));
        slot
    }

    fn retire(&self, window: Window) {
        if let Some(slot) = self.by_window.get(&window) {
            self.by_slot[slot.0].store(0, Ordering::Release);
        }
    }

    fn get(&self, slot: Slot) -> Option<Window> {
        let window = self.by_slot[slot.0].load(Ordering::Acquire);
        (window != 0).then_some(Window(window))
    }
}

#[derive(Default)]
pub(super) struct Batch {
    pub origin: Option<Camera>,
    retired: AtomicBool,
    windows: Windows,
    placed: Vec<Placement>,
    outside_depth: Vec<Anchor>,
}

#[derive(Default)]
pub(super) struct Changes {
    pub moved: bool,
    pub needs_update: bool,
    #[cfg(feature = "dev")]
    pub units: usize,
}

impl Batch {
    fn reset(&mut self) {
        self.origin = None;
        self.retired.store(false, Ordering::Release);
        self.windows.by_window.clear();
        self.windows.by_slot.clear();
        self.placed.clear();
        self.outside_depth.clear();
    }

    pub fn insert(&mut self, window: Window, placement: Placement) {
        if self.placed.len() >= containers::MOST {
            self.windows.retire(window);
            return;
        }
        let slot = self.windows.bind(window);
        debug_assert_eq!(slot.0, self.placed.len());
        self.placed.push(placement);
    }

    pub fn depth_rejected(&mut self, anchor: Anchor) {
        if self.outside_depth.len() < containers::MOST {
            self.outside_depth.push(anchor);
        }
    }

    pub fn follow(&self, camera: &Camera, mut put: impl FnMut(Window, Position) -> Result<bool>) -> Result<Changes> {
        let mut result = Changes::default();
        let Some(origin) = self.origin.as_ref() else { return Ok(result) };
        let original = camera == origin;
        for (i, entry) in self.placed.iter().enumerate() {
            if self.retired.load(Ordering::Acquire) {
                break;
            }
            let Some(window) = self.windows.get(Slot(i)) else { continue };
            let projected = if original { Some(entry.original) } else { camera.place(entry.anchor, entry.size) };
            if !entry.original.intersects(entry.size, origin.viewport) {
                // A failed placement returns before the unit's number, flag
                // and morale have been filled. Only the next native pass can
                // open the window and refresh those values together.
                result.needs_update |= entry.unit && projected.is_some_and(|pos| pos.intersects(entry.size, camera.viewport));
                continue;
            }
            #[cfg(feature = "dev")]
            if entry.unit {
                result.units += 1;
            }
            let position = projected.unwrap_or(Position::PARKED);
            result.moved |= put(window, position)?;
        }
        // Depth rejection precedes acquisition and layout. There is no
        // window to measure yet, so wait for the actual point to enter.
        let point = Size { width: 0, height: 0 };
        if !original && !result.needs_update {
            result.needs_update = self.outside_depth.iter().any(|&anchor| camera.place(anchor, point).is_some_and(|p| p.intersects(point, camera.viewport)));
        }
        Ok(result)
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    pub building: Batch,
    resident: Arc<Batch>,
    last: Option<Camera>,
    requested: bool,
}

impl Bindings {
    pub fn begin(&mut self, origin: Camera) {
        self.building.reset();
        self.building.origin = Some(origin);
    }

    pub fn retire(&self, window: Window) {
        self.building.windows.retire(window);
        self.resident.windows.retire(window);
    }

    pub fn finish(&mut self) -> Arc<Batch> {
        self.resident.retired.store(true, Ordering::Release);
        self.requested = false;
        self.last = self.building.origin;
        let next = std::mem::take(&mut self.building);
        let previous = std::mem::replace(&mut self.resident, Arc::new(next));
        if let Ok(mut old) = Arc::try_unwrap(previous) {
            old.reset();
            self.building = old;
        }
        self.resident.clone()
    }

    pub fn begin_follow(&mut self, batch: &Arc<Batch>, camera: &Camera) -> bool {
        if !Arc::ptr_eq(batch, &self.resident) || batch.retired.load(Ordering::Acquire) || self.last.as_ref() == Some(camera) {
            return false;
        }
        // A later setter can fail after earlier windows have already moved.
        // Only a completed pass may suppress a retry, including at the origin.
        self.last = None;
        true
    }

    pub fn complete(&mut self, batch: &Arc<Batch>, camera: Camera, needs_update: bool) -> bool {
        if !Arc::ptr_eq(batch, &self.resident) || batch.retired.load(Ordering::Acquire) {
            return false;
        }
        self.last = Some(camera);
        if needs_update && !self.requested {
            self.requested = true;
            return true;
        }
        false
    }

    pub fn discard(&mut self) {
        self.resident.retired.store(true, Ordering::Release);
        self.last = None;
        self.building.reset();
    }

    pub fn clear(&mut self) {
        self.resident.retired.store(true, Ordering::Release);
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const UNIT: Placement = Placement {
        anchor: Anchor { point: [0., 0., 0.], near: 0., far: 0.995, province: None },
        size: Size { width: 31, height: 17 },
        original: Position { x: 944, y: 531 },
        unit: true,
    };

    #[test]
    fn only_the_resident_frame_follows_and_a_round_trip_preserves_native_pixels() {
        let origin = Camera::test(0., 0.5);
        let moved = Camera::test(0.25, 0.5);
        let mut frames = Bindings::default();
        let prior = frames.finish();
        frames.begin(origin);
        frames.building.insert(Window(1), UNIT);
        let batch = frames.finish();
        assert!(!frames.begin_follow(&batch, &origin));
        assert!(!frames.begin_follow(&prior, &moved));
        let mut positions = Vec::new();
        for camera in [moved, Camera::test(0., 1.1), origin] {
            assert!(frames.begin_follow(&batch, &camera));
            let changes = batch
                .follow(&camera, |window, pos| {
                    assert_eq!(window, Window(1));
                    positions.push(pos);
                    Ok(true)
                })
                .unwrap();
            assert!(changes.moved && !changes.needs_update);
            assert!(!frames.complete(&batch, camera, false));
            assert!(!frames.begin_follow(&batch, &camera));
        }
        assert_eq!(positions, [Position { x: 1184, y: 531 }, Position::PARKED, UNIT.original]);
    }

    #[test]
    fn no_old_label_is_revealed_before_the_next_update_and_requests_coalesce() {
        let mut frames = Bindings::default();
        frames.begin(Camera::test(2., 0.5));
        for window in [Window(1), Window(2)] {
            frames.building.insert(window, Placement { original: Position { x: 2700, y: 531 }, ..UNIT });
        }
        let batch = frames.finish();
        for (offset, request) in [(1.5, false), (0.25, true), (0., false)] {
            let camera = Camera::test(offset, 0.5);
            assert!(frames.begin_follow(&batch, &camera));
            let changes = batch.follow(&camera, |_, _| panic!("screen-rejected window reused")).unwrap();
            assert_eq!(frames.complete(&batch, camera, changes.needs_update), request);
            assert!(!frames.begin_follow(&batch, &camera));
        }
    }

    #[test]
    fn depth_rejection_requests_reentry_without_borrowing_a_window() {
        let mut frames = Bindings::default();
        for _ in 0..2 {
            frames.begin(Camera::test(0., 1.1));
            frames.building.depth_rejected(UNIT.anchor);
            let batch = frames.finish();
            for (offset, depth, request) in [(0., 1., false), (2., 0.4, false), (0., 0.4, true)] {
                let camera = Camera::test(offset, depth);
                assert!(frames.begin_follow(&batch, &camera));
                let changes = batch.follow(&camera, |_, _| panic!("depth-rejected window reused")).unwrap();
                assert_eq!(frames.complete(&batch, camera, changes.needs_update), request);
            }
        }
    }

    #[test]
    fn replacing_or_recycling_a_window_revokes_its_previous_binding() {
        let mut frames = Bindings::default();
        let origin = Camera::test(0., 0.5);
        let camera = Camera::test(0.25, 0.5);
        frames.begin(origin);
        frames.building.insert(Window(1), UNIT);
        frames.building.insert(Window(1), Placement { size: Size { width: 100, height: 100 }, ..UNIT });
        frames.building.insert(Window(2), UNIT);
        let batch = frames.finish();
        assert!(frames.begin_follow(&batch, &camera));
        let mut calls = 0;
        batch
            .follow(&camera, |window, pos| {
                assert_eq!(window, Window(1));
                assert_eq!(pos, Position { x: 1150, y: 490 });
                frames.retire(Window(2));
                calls += 1;
                Ok(true)
            })
            .unwrap();
        assert_eq!(calls, 1);
        frames.retire(Window(1));
        frames.begin(origin);
        frames.building.insert(Window(1), UNIT);
        batch.follow(&camera, |_, _| panic!("used a previous occupant")).unwrap();
        let next = frames.finish();
        assert!(!frames.begin_follow(&batch, &camera));
        assert!(!frames.complete(&batch, camera, true));
        assert!(next.follow(&camera, |_, _| Ok(true)).unwrap().moved);
    }

    #[test]
    fn failed_moves_retry_and_discard_or_teardown_revokes_in_flight_entries() {
        let mut frames = Bindings::default();
        let camera = Camera::test(0.2, 0.5);
        for teardown in [false, true] {
            frames.begin(Camera::test(0., 0.5));
            frames.building.insert(Window(1), UNIT);
            frames.building.insert(Window(2), UNIT);
            let batch = frames.finish();
            assert!(frames.begin_follow(&batch, &camera));
            let mut updated = false;
            assert!(batch
                .follow(&camera, |window, _| {
                    if window == Window(2) {
                        return Err("setter failed".into());
                    }
                    updated = true;
                    Ok(true)
                })
                .is_err());
            assert!(updated);
            assert!(frames.begin_follow(&batch, &Camera::test(0., 0.5)));
            assert!(frames.begin_follow(&batch, &camera));
            batch
                .follow(&camera, |window, _| {
                    assert_eq!(window, Window(1));
                    if teardown {
                        frames.clear()
                    } else {
                        frames.discard()
                    }
                    Ok(true)
                })
                .unwrap();
            assert!(!frames.begin_follow(&batch, &camera));
            assert!(!frames.complete(&batch, camera, true));
        }
    }
}
