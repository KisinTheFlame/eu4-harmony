//! A holder's window can survive a trip offscreen. Only its native contents,
//! captured placement and revocable binding survive between camera changes.
//! No GUI or device resource is owned here.
use super::{
    projection::{Anchor, Camera, Projected, Size},
    scaling::Scale,
};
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
    pub screen_offset: [i32; 2],
    #[cfg(feature = "dev")]
    pub pool: usize,
    pub depth_override: Option<f32>,
    pub scale: Scale,
}

impl Placement {
    pub fn project(&self, camera: &Camera) -> Option<Projected> {
        let mut p = camera.project(self.anchor, self.size)?;
        if !p.position.intersects(self.size, camera.viewport) {
            return None;
        }
        p.position.x = p.position.x.wrapping_add(self.screen_offset[0]);
        p.position.y = p.position.y.wrapping_add(self.screen_offset[1]);
        Some(p)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub(super) struct Slot(usize);

struct Entry {
    window: AtomicUsize,
    placement: Placement,
}

#[derive(Default)]
pub(super) struct Batch {
    pub origin: Option<Camera>,
    retired: AtomicBool,
    by_window: HashMap<Window, Slot>,
    entries: Vec<Entry>,
}

impl Batch {
    fn reset(&mut self) {
        self.origin = None;
        self.retired.store(false, Ordering::Release);
        self.by_window.clear();
        self.entries.clear();
    }

    pub fn insert(&mut self, window: Window, placement: Placement) {
        self.retire(window);
        if self.entries.len() < containers::MOST {
            self.by_window.insert(window, Slot(self.entries.len()));
            self.entries.push(Entry { window: AtomicUsize::new(window.0), placement });
        }
    }

    pub fn set_scale(&mut self, window: Window, scale: Scale) {
        if let Some(&slot) = self.by_window.get(&window) {
            self.entries[slot.0].placement.scale = scale;
        }
    }

    pub fn retire(&self, window: Window) {
        if let Some(slot) = self.by_window.get(&window) {
            self.entries[slot.0].window.store(0, Ordering::Release);
        }
    }

    pub fn active(&self) -> bool {
        !self.retired.load(Ordering::Acquire)
    }

    pub fn slot(&self, window: Window) -> Option<Slot> {
        self.by_window.get(&window).copied()
    }

    pub fn slots(&self) -> impl Iterator<Item = Slot> + '_ {
        (0..self.entries.len()).map(Slot)
    }

    pub fn placement(&self, slot: Slot) -> &Placement {
        &self.entries[slot.0].placement
    }

    // Every call into the game can retire a holder or reset the scene.
    // Reacquire the binding after a call, even when the address looks live.
    pub fn window(&self, slot: Slot) -> Option<Window> {
        let address = self.entries[slot.0].window.load(Ordering::Acquire);
        (address != 0 && self.active()).then_some(Window(address))
    }
}

#[derive(Default)]
pub(super) struct Bindings {
    pub building: Batch,
    sorting: Option<Arc<Batch>>,
    resident: Arc<Batch>,
    last: Option<Camera>,
}

impl Bindings {
    pub fn begin(&mut self, origin: Camera) {
        self.discard();
        self.building.origin = Some(origin);
    }

    pub fn retire(&self, window: Window) {
        self.building.retire(window);
        if let Some(batch) = &self.sorting {
            batch.retire(window);
        }
        self.resident.retire(window);
    }

    // The native pass has filled every holder, including those out of view.
    // Let its visibility setters reenter retirement without holding the lock.
    pub fn before_sort(&mut self) -> Option<Arc<Batch>> {
        self.building.origin?;
        let batch = Arc::new(std::mem::take(&mut self.building));
        self.sorting = Some(batch.clone());
        Some(batch)
    }

    pub fn finish(&mut self) -> Arc<Batch> {
        let next = self.sorting.take().unwrap_or_default();
        self.last = next.origin;
        let previous = std::mem::replace(&mut self.resident, next);
        if let Ok(mut old) = Arc::try_unwrap(previous) {
            old.reset();
            self.building = old;
        }
        self.resident.clone()
    }

    pub fn begin_follow(&mut self, batch: &Arc<Batch>, camera: &Camera) -> bool {
        if !Arc::ptr_eq(batch, &self.resident) || !batch.active() || self.last.as_ref() == Some(camera) {
            return false;
        }
        // A failed pass may already have moved some windows.
        self.last = None;
        true
    }

    pub fn complete(&mut self, batch: &Arc<Batch>, camera: Camera) {
        if Arc::ptr_eq(batch, &self.resident) && batch.active() {
            self.last = Some(camera);
        }
    }

    pub fn discard(&mut self) {
        if let Some(batch) = self.sorting.take() {
            batch.retired.store(true, Ordering::Release);
        }
        self.resident.retired.store(true, Ordering::Release);
        self.last = None;
        self.building.reset();
    }

    pub fn clear(&mut self) {
        self.discard();
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::icons::projection::Position;

    const UNIT: Placement = Placement {
        anchor: Anchor { point: [0., 0., 0.], near: 0., far: 0.995, province: None, route: None },
        size: Size { width: 31, height: 17 },
        screen_offset: [0, 0],
        #[cfg(feature = "dev")]
        pool: 0,
        depth_override: None,
        scale: Scale::Fixed,
    };

    #[test]
    fn screen_and_depth_rejections_can_reenter_without_a_second_marker_pass() {
        let mut frames = Bindings::default();
        let origin = Camera::test(2., 0.5);
        frames.begin(origin);
        frames.building.insert(Window(1), UNIT);
        let initial = frames.before_sort().unwrap();
        assert!(initial.placement(Slot(0)).project(&origin).is_none());
        let batch = frames.finish();
        assert!(Arc::ptr_eq(&initial, &batch));
        assert!(!frames.begin_follow(&batch, &origin));
        for (camera, expected) in [
            (Camera::test(0., 0.5), Some(Position { x: 944, y: 531 })),
            (Camera::test(0., 1.1), None),
            (Camera::test(0.25, 0.5), Some(Position { x: 1184, y: 531 })),
            (origin, None),
        ] {
            assert!(frames.begin_follow(&batch, &camera));
            assert_eq!(batch.window(Slot(0)), Some(Window(1)));
            assert_eq!(batch.placement(Slot(0)).project(&camera).map(|p| p.position), expected);
            frames.complete(&batch, camera);
            assert!(!frames.begin_follow(&batch, &camera));
        }
    }

    #[test]
    fn each_rebind_retires_the_previous_slot_even_while_sorting() {
        let mut frames = Bindings::default();
        let origin = Camera::test(0., 0.5);
        frames.begin(origin);
        for window in [Window(1), Window(1), Window(2)] {
            frames.building.insert(window, UNIT);
        }
        let initial = frames.before_sort().unwrap();
        assert_eq!(initial.window(Slot(0)), None);
        assert_eq!(initial.window(Slot(1)), Some(Window(1)));
        frames.retire(Window(2));
        assert_eq!(initial.window(Slot(2)), None);
        let batch = frames.finish();
        frames.retire(Window(1));
        assert_eq!(batch.window(Slot(1)), None);
        frames.begin(origin);
        frames.building.insert(Window(1), UNIT);
        let next = frames.before_sort().unwrap();
        assert_eq!(next.window(Slot(0)), Some(Window(1)));
        frames.clear();
        assert_eq!(next.window(Slot(0)), None);
        assert!(!batch.active());
    }

    #[test]
    fn a_failed_pass_retries_and_a_reentrant_reset_invalidates_in_flight_slots() {
        let mut frames = Bindings::default();
        let origin = Camera::test(0., 0.5);
        frames.begin(origin);
        frames.building.insert(Window(1), UNIT);
        frames.before_sort().unwrap();
        let batch = frames.finish();
        assert!(frames.begin_follow(&batch, &Camera::test(0.2, 0.5)));
        assert!(frames.begin_follow(&batch, &origin));
        frames.clear();
        frames.complete(&batch, origin);
        assert_eq!(batch.window(Slot(0)), None);
        assert!(!frames.begin_follow(&batch, &origin));
    }
}
