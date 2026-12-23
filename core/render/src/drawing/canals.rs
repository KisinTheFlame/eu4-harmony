//! The simulation still applies canal effects in game order. Ambient visibility
//! is an input to the next entity update (0x815829), before frame preparation.
//! The name list and bitmap are inputs to the next edit as well. Intercept only
//! the final rebuild, after vanilla has decided the layer actually changed.
//! A complete bitmap supersedes any number of edits between publications.
mod layer;

use super::{crossings, on_sim, on_sim_work, panels, producing_layers};
use eu4_harmony_core_base::Result;
use eu4_harmony_core_native::memory::Memory;
use eu4_harmony_core_native::points::Point;
use layer::{Bitmap, Layer};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

const REBUILD: usize = 0x12e0dd0;
const AFTER_REBUILD: usize = 0x78f22b;
// The day scanner can see the native call site or its saved return address.
pub(super) const GUARDED: (u32, u32) = (0x78f225, AFTER_REBUILD as u32 + 1);
const AFTER_EFFECT: usize = 0x78fd15;
const CANAL_VTABLE: usize = 0x1d748c8;
const RELEASE: usize = 0x12e0ce0;
const BUILD: usize = 0x12e0c50;

pub(super) fn points() -> Vec<Point> {
    let mut points = vec![
        Point::keep(0x78fd10, "e8 2b f3 ff ff 90", "a canal effect applies its map changes"),
        Point::keep(
            0x78f040,
            "48 89 5c 24 08 48 89 6c 24 18 48 89 74 24 20 57 41 54 41 55 41 56 41 57 48 83 ec 40",
            "canal changes save five registers and reserve 64 bytes",
        ),
        Point::keep(
            0x78f1fc,
            "45 84 ed 74 2a 48 8b 44 24 78 48 8b 80 30 03 00 00 48 8b 88 60 03 00 00 48 8b 49 58 48 81 c1 e8 11 00 00 80 79 20 00 74 06 48 8b 01 ff 50 30",
            "rebuild the initialized canal layer only after a membership change",
        )
        .uses(&[layer::BUILT]),
        Point::keep(AFTER_REBUILD, "4c 8d 5c 24 40 49 8b 5b 30", "return from the canal layer rebuild"),
        Point::keep(0x12d9d92, "48 8d 05 2f ab a9 00 49 89 45 00", "the canal layer's vtable").uses(&[CANAL_VTABLE]),
        Point::method(CANAL_VTABLE, 0x20, BUILD, "build the canal layer"),
        Point::method(CANAL_VTABLE, 0x28, RELEASE, "release the canal layer"),
        Point::method(CANAL_VTABLE, 0x30, REBUILD, "rebuild the canal layer"),
        Point::method(CANAL_VTABLE, 0x38, 0x12e42a0, "the canal layer's source bitmap"),
        Point::replace_hook(BUILD, "48 89 5c 24 08 48 89 74 24 10", "river or canal layer creation", &RETIRE),
        Point::replace_hook(RELEASE, "48 89 5c 24 08 48 89 6c 24 10", "river or canal layer release", &FREE),
        Point::replace_hook(REBUILD, "48 89 5c 24 08 48 89 74 24 10", "river or canal layer geometry update", &UPDATE),
        Point::replace_hook(0x12e0e40, "f3 0f 11 5c 24 20 4c 89 44 24 18", "draw a complete river or canal layer", &DRAW),
    ];
    points.extend(layer::points());
    points
}

// Only graphics-side state holds the destination. No pointers to the game,
// its bitmap or its buffers survive in the published frame.
struct Update {
    target: Layer,
    bitmap: Arc<Bitmap>,
}

#[derive(Default)]
pub(super) struct Snapshot {
    revision: u64,
    bitmap: Option<Arc<Bitmap>>,
}

#[derive(Default, PartialEq, Eq)]
enum Status {
    #[default]
    Current,
    Ready,
    Building,
    Retry,
}

#[derive(Default)]
struct State {
    revision: u64,
    adopted: u64,
    staged: Option<Update>,
    published: Option<Update>,
    status: Status,
    superseded: bool,
}

impl State {
    fn retire(&mut self) {
        let revision = self.revision.wrapping_add(1);
        *self = Self { revision, adopted: revision, superseded: true, ..Self::default() };
    }

    fn capture(&mut self) -> Snapshot {
        self.capture_for(producing_layers())
    }

    fn capture_for(&mut self, ordered: bool) -> Snapshot {
        // An in-progress publication need not reach the GUI. Until adoption,
        // its bitmap must leave the previous revision and retry state usable.
        if let Some(update) = self.staged.take() {
            if self.published.as_ref().is_some_and(|u| u.target != update.target) {
                self.retire();
            }
            self.revision = self.revision.wrapping_add(1);
            self.published = Some(update);
        }
        if !ordered && self.revision != self.adopted {
            self.adopted = self.revision;
            self.status = Status::Ready;
        }
        self.superseded = false;
        Snapshot { revision: self.revision, bitmap: self.published.as_ref().map(|u| u.bitmap.clone()) }
    }

    fn blocked(&self, layer: Layer) -> bool {
        matches!(self.status, Status::Building | Status::Retry) && self.published.as_ref().is_some_and(|u| u.target == layer)
    }
}

#[derive(Default)]
struct Slot(Mutex<State>);

impl Slot {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn stage(&self, target: Layer, bitmap: Bitmap) {
        let next = Update { target, bitmap: Arc::new(bitmap) };
        let old = self.lock().staged.replace(next);
        drop(old);
    }

    fn submit_with(&self, frame: &Snapshot, build: impl FnOnce(Layer, &Bitmap) -> Result<()>, verify: impl FnOnce(Layer) -> Result<()>) -> Result<()> {
        let stale = || "canal layer superseded".to_owned();
        let (target, bitmap) = {
            let mut state = self.lock();
            if !(state.adopted..=state.revision).contains(&frame.revision) {
                return Err(stale());
            }
            if state.status == Status::Building {
                return Err("recursive canal rebuild".into());
            }
            if frame.revision != state.adopted {
                state.adopted = frame.revision;
                state.status = Status::Ready;
            }
            if state.status == Status::Current {
                return Ok(());
            }
            let update = state.published.as_ref().ok_or_else(stale)?;
            let target = update.target;
            let bitmap = frame.bitmap.as_ref().ok_or_else(stale)?;
            state.status = Status::Building;
            (target, bitmap)
        };

        // Never hold the slot through native allocation, release or device
        // calls. A reentrant reset retires the layer even at the same address.
        let result = build(target, bitmap);
        let mut state = self.lock();
        if state.adopted != frame.revision {
            return Err(stale());
        }
        let result = result.and_then(|()| verify(target));
        state.status = if result.is_ok() { Status::Current } else { Status::Retry };
        result
    }
}

static SLOT: LazyLock<Slot> = LazyLock::new(Slot::default);

impl Snapshot {
    pub(super) fn capture() -> Self {
        SLOT.lock().capture()
    }

    pub(super) fn submit(&self, m: &Memory) -> Result<()> {
        SLOT.submit_with(self, |layer, bitmap| layer.build(m, bitmap), |layer| layer.verify(m))
    }
}

pub(super) fn retrying() -> bool {
    SLOT.lock().status == Status::Retry
}

pub(super) fn superseded() -> bool {
    SLOT.lock().superseded
}

pub(super) fn flush_inline(m: &Memory) {
    if let Err(e) = Snapshot::capture().submit(m) {
        log_once!("drawing: inline canal rebuild failed: {e}");
    }
}

pub(super) fn drain(m: &Memory) {
    flush_inline(m);
    let mut state = SLOT.lock();
    if state.status == Status::Current && state.staged.is_none() {
        state.retire();
    }
}

pub(super) fn current_revision() -> u64 {
    SLOT.lock().revision
}
pub(super) fn reset() {
    super::scene::reset();
    super::ambient::reset();
    SLOT.lock().retire();
}

fn is_canal(m: &Memory, layer: usize) -> bool {
    m.ptr(layer).is_ok_and(|v| v == m.at(CANAL_VTABLE))
}

replace_hook! {
    UPDATE(ctx) => {
        let m = eu4_harmony_core_native::hooked_memory();
        let from_changes = unsafe { *(ctx.stack_addr(0) as *const usize) } == m.at(AFTER_REBUILD);
        if !from_changes && !is_canal(&m, ctx.rcx) {
            return Replace::Original;
        }
        if producing_layers() || ((on_sim() || on_sim_work()) && panels::uses_ordered_inputs()) {
            match Bitmap::capture(&m) {
                Ok(bitmap) => SLOT.stage(Layer(ctx.rcx), bitmap),
                Err(e) => log!("drawing: cannot stage canal bitmap: {e}"),
            }
            return Replace::Return;
        }
        if on_sim_work() {
            // Return address, five saved registers and 0x40 bytes of locals.
            // Save initialization (0x790386) must still finish synchronously.
            if from_changes && m.ptr(ctx.stack_addr(8 + 5 * 8 + 0x40)) == Ok(m.at(AFTER_EFFECT)) {
                match Bitmap::capture(&m) {
                    Ok(bitmap) => {
                        SLOT.stage(Layer(ctx.rcx), bitmap);
                        return Replace::Return;
                    }
                    Err(e) => log!("drawing: using native canal rebuild: {e}"),
                }
            }
            // Still before any mutation of the batch or buffer vectors.
            crossings::crossing(m.at(REBUILD));
        }
        reset();
        Replace::Original
    }
}

// Both operations use the native bitmap and own their full resource lifetime.
// Their trampolines have distinct prologues and must never share a hook.
replace_hook! {
    RETIRE(ctx) => {
        if is_canal(&eu4_harmony_core_native::hooked_memory(), ctx.rcx) {
            reset();
        }
        Replace::Original
    }
}

replace_hook! {
    FREE(ctx) => {
        if is_canal(&eu4_harmony_core_native::hooked_memory(), ctx.rcx) {
            reset();
        }
        Replace::Original
    }
}

replace_hook! {
    DRAW(ctx) => {
        // Inline recovery still runs the game's device check and Present.
        // Never hand its layer draw a batch with either buffer missing.
        if SLOT.lock().blocked(Layer(ctx.rcx)) { Replace::Return } else { Replace::Original }
    }
}

#[cfg(test)]
pub(in crate::drawing) mod tests {
    use super::*;

    const CANALS: Layer = Layer(1);

    #[test]
    fn simulation_capture_does_not_adopt_or_unblock_a_failed_layer() {
        let slot = Slot::default();
        slot.stage(CANALS, Bitmap::sample(1));
        let first = slot.lock().capture_for(true);
        assert!(slot.submit_with(&first, |_, _| Err("device unavailable".into()), |_| unreachable!()).is_err());
        slot.stage(CANALS, Bitmap::sample(2));
        let next = slot.lock().capture_for(true);
        assert!(slot.lock().blocked(CANALS));
        slot.submit_with(
            &first,
            |_, b| {
                assert!(std::ptr::eq(b, first.bitmap.as_deref().unwrap()));
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        slot.submit_with(
            &next,
            |_, b| {
                assert!(std::ptr::eq(b, next.bitmap.as_deref().unwrap()));
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        assert!(slot.submit_with(&first, |_, _| unreachable!(), |_| unreachable!()).is_err());
    }

    pub(in crate::drawing) fn check_skipped_frame() {
        use crate::drawing::snapshot;
        SLOT.stage(CANALS, Bitmap::sample(1));
        let frame = Snapshot::capture();
        snapshot::finish_skipped(|| panic!("a canal alone can wait"));
        assert!(snapshot::ready_for_native_pass());
        assert!(SLOT.submit_with(&frame, |_, _| Err("device unavailable".into()), |_| unreachable!()).is_err());
        assert!(!snapshot::ready_for_native_pass());
        SLOT.submit_with(&frame, |_, _| Ok(()), |_| Ok(())).unwrap();
        assert!(snapshot::ready_for_native_pass());
    }

    #[test]
    fn the_published_frame_is_independent_of_the_next_edit_and_skipped_updates() {
        let slot = Slot::default();
        let initial = slot.lock().capture();
        slot.stage(CANALS, Bitmap::sample(1));
        slot.submit_with(&initial, |_, _| panic!("early L1 rebuild"), |_| unreachable!()).unwrap();
        let first = slot.lock().capture();
        slot.stage(CANALS, Bitmap::sample(2));
        let skipped = Arc::downgrade(&slot.lock().staged.as_ref().unwrap().bitmap);
        slot.stage(CANALS, Bitmap::sample(3));
        assert!(skipped.upgrade().is_none());
        slot.submit_with(
            &first,
            |_, b| {
                assert!(std::ptr::eq(b, first.bitmap.as_deref().unwrap()));
                assert!(slot.lock().blocked(CANALS));
                assert!(!slot.lock().blocked(Layer(2)));
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        slot.submit_with(&first, |_, _| panic!("duplicate L1 rebuild"), |_| unreachable!()).unwrap();
        let next = slot.lock().capture();
        assert!(slot.submit_with(&first, |_, _| panic!("old frame"), |_| unreachable!()).is_err());
        slot.submit_with(
            &next,
            |_, b| {
                assert!(!std::ptr::eq(b, first.bitmap.as_deref().unwrap()));
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        assert!(!slot.lock().blocked(CANALS));
    }

    #[test]
    fn a_failed_pair_blocks_only_the_affected_layer_and_retries_the_complete_image() {
        let slot = Slot::default();
        slot.stage(CANALS, Bitmap::sample(1));
        let frame = slot.lock().capture();
        assert!(slot.submit_with(&frame, |_, _| Err("device unavailable".into()), |_| unreachable!()).is_err());
        assert!(slot.lock().blocked(CANALS));
        assert!(slot.submit_with(&frame, |_, _| Ok(()), |_| Err("missing index buffer".into())).is_err());
        assert!(slot.lock().blocked(CANALS));
        assert!(!slot.lock().blocked(Layer(2)));
        let retry = slot.lock().capture();
        slot.submit_with(
            &retry,
            |_, b| {
                assert!(std::ptr::eq(b, frame.bitmap.as_deref().unwrap()));
                Ok(())
            },
            |_| Ok(()),
        )
        .unwrap();
        assert!(!slot.lock().blocked(CANALS));
    }

    #[test]
    fn release_during_submission_retires_the_target_even_if_its_address_is_reused() {
        let slot = Slot::default();
        slot.stage(CANALS, Bitmap::sample(1));
        let frame = slot.lock().capture();
        let result = slot.submit_with(
            &frame,
            |_, _| {
                slot.lock().retire();
                slot.stage(CANALS, Bitmap::sample(2));
                Ok(())
            },
            |_| panic!("accessed a released layer"),
        );
        assert!(result.is_err());
        assert!(slot.lock().superseded);
        let current = slot.lock().capture();
        assert!(!slot.lock().superseded);
        assert!(slot.submit_with(&frame, |_, _| panic!("replayed retired bitmap"), |_| unreachable!()).is_err());
        slot.submit_with(&current, |_, _| Ok(()), |_| Ok(())).unwrap();
    }
}
